//! Actualizaciones en la interfaz: pregunta de la primera apertura, comprobación y descarga en
//! un hilo de fondo, y preguntas/aplicación según el modo elegido (ver `crate::updater`).
//!
//! Modos (`settings.json`):
//! 1. Desactivado (nunca preguntar): no se consulta nada.
//! 2. Desactivado (preguntar): en cada apertura se consulta; si hay versión nueva se pregunta si
//!    actualizar (sin versión nueva no se dice nada).
//! 3. Activado: se descarga sola y se pregunta si aplicarla.
//! 4. Siempre: se descarga, se aplica sin preguntar (también al iniciar con Windows) y el
//!    programa se reinicia ya actualizado.

use super::*;
use crate::settings::UpdateMode;
use crate::update::Release;
use crate::updater;
use std::sync::Mutex;

pub(super) const WM_APP_UPDATER: u32 = WM_APP + 7;

/// Resultado de un paso hecho en el hilo de fondo.
pub(super) enum Stage {
    Checked(Result<Option<Release>, String>),
    Downloaded(Release, Result<Vec<u8>, String>),
}

/// Buzón compartido con el hilo de fondo.
pub(super) type Mailbox = Arc<Mutex<Option<Stage>>>;

fn post(hwnd: HWND) {
    // SAFETY: PostMessageW es seguro entre hilos.
    unsafe { PostMessageW(hwnd, WM_APP_UPDATER, 0, 0) };
}

fn spawn(hwnd: HWND, mailbox: Mailbox, work: impl FnOnce() -> Stage + Send + 'static) {
    let target = hwnd as isize;
    let _ = std::thread::Builder::new()
        .name("kps-update".into())
        .spawn(move || {
            let stage = work();
            if let Ok(mut m) = mailbox.lock() {
                *m = Some(stage);
            }
            post(target as HWND);
        });
}

/// Pregunta de la primera apertura: qué modo prefiere el usuario (lista clicable).
fn ask_mode(owner: HWND) -> Option<UpdateMode> {
    let chosen = std::rc::Rc::new(std::cell::Cell::new(None::<usize>));
    let out = chosen.clone();
    let items: Vec<String> = [T::UpdNever, T::UpdAsk, T::UpdDownload, T::UpdAlways]
        .map(|t| tr(t).to_owned())
        .to_vec();
    let specs = vec![
        form::spec(
            form::Kind::Bold,
            tr(T::UpdFirstHeading),
            (12, 12, 496, 20),
            1000,
        ),
        form::spec(
            form::Kind::Label,
            tr(T::UpdFirstNote),
            (12, 36, 496, 52),
            1001,
        ),
    ];
    form::run(
        owner,
        tr(T::UpdFirstTitle),
        (520, 250),
        (12, 94, 496, 104),
        specs,
        move |ctx, event| match event {
            form::Event::Init => {
                ctx.set_list(&items);
                ctx.select(Some(1));
                out.set(Some(1));
            }
            form::Event::Select(i) => out.set(i),
            _ => {}
        },
    );
    chosen.get().and_then(|i| UpdateMode::ALL.get(i).copied())
}

/// Al arrancar (con la ventana ya creada): pregunta inicial y comprobación si toca.
pub(super) fn startup(hwnd: HWND, hidden: bool) {
    let Some((path, settings, mailbox)) = with_app(|app| {
        (
            app.settings_path.clone(),
            crate::settings::load(&app.settings_path),
            app.fx.updates.clone(),
        )
    }) else {
        return;
    };
    let mut mode = settings.update_mode;
    if mode.is_none() && !hidden {
        // Primera apertura: se pregunta una sola vez (cerrar sin elegir deja el predeterminado).
        let picked = ask_mode(hwnd).unwrap_or_else(|| settings.updates());
        if let Err(e) = crate::settings::update(&path, |s| s.update_mode = Some(picked)) {
            notify(hwnd, Some(trf(T::ErrSaveFailed, &[&path.display(), &e])));
        }
        mode = Some(picked);
    }
    let mode = mode.unwrap_or_else(|| settings.updates());
    // Al iniciar con Windows solo actúa el modo «Siempre» (los demás preguntarían algo con la
    // ventana oculta).
    if mode == UpdateMode::Never || (hidden && mode != UpdateMode::Always) {
        return;
    }
    spawn(hwnd, mailbox, || Stage::Checked(updater::check()));
}

/// Mensaje del hilo de fondo.
pub(super) fn on_message(hwnd: HWND) {
    let Some((stage, mode, visible)) = with_app(|app| {
        let stage = app.fx.updates.lock().ok().and_then(|mut m| m.take());
        let mode = crate::settings::load(&app.settings_path).updates();
        (stage, mode, app.is_visible())
    }) else {
        return;
    };
    let Some(stage) = stage else { return };
    let mailbox = match with_app(|app| app.fx.updates.clone()) {
        Some(m) => m,
        None => return,
    };
    match stage {
        // Sin conexión o sin versión nueva: no se dice nada.
        Stage::Checked(Err(_)) | Stage::Checked(Ok(None)) => {}
        Stage::Checked(Ok(Some(release))) => {
            if mode == UpdateMode::Ask {
                let text = trf(
                    T::UpdAvailable,
                    &[&release.version, &updater::current_version()],
                );
                if win::ask(hwnd, &text, MB_YESNO | MB_ICONQUESTION) != IDYES {
                    return;
                }
            }
            let r = release.clone();
            spawn(hwnd, mailbox, move || {
                let data = updater::download(&r);
                Stage::Downloaded(r, data)
            });
        }
        Stage::Downloaded(release, Err(e)) => {
            let version = release.version.to_string();
            let log = updater::write_log(
                &version,
                &[
                    format!("release: {} ({})", release.tag, release.exe_url),
                    format!(
                        "expected SHA-256: {}",
                        release.sha256.as_deref().unwrap_or("(none)")
                    ),
                    format!("download failed: {e}"),
                    "nothing was replaced".into(),
                ],
            );
            report(
                hwnd,
                visible,
                trf(T::UpdFailed, &[&version, &e, &log_text(log)]),
            );
        }
        Stage::Downloaded(release, Ok(data)) => {
            if mode == UpdateMode::Download {
                let text = trf(
                    T::UpdDownloaded,
                    &[&release.version, &updater::current_version()],
                );
                if win::ask(hwnd, &text, MB_YESNO | MB_ICONQUESTION) != IDYES {
                    return;
                }
            }
            apply(hwnd, visible, &release, &data);
        }
    }
}

fn log_text(path: Option<PathBuf>) -> String {
    path.map_or_else(|| "-".to_owned(), |p| p.display().to_string())
}

/// Muestra un aviso (o lo aplaza si la ventana está oculta tras el inicio automático).
fn report(hwnd: HWND, visible: bool, text: String) {
    if visible {
        notify(hwnd, Some(text));
    } else {
        with_app(|app| app.pending_notices.push(text));
    }
}

/// Guarda el perfil, sustituye el ejecutable y relanza el programa.
fn apply(hwnd: HWND, visible: bool, release: &Release, data: &[u8]) {
    with_app(|app| app.save_now());
    let version = release.version.to_string();
    let mut log = vec![
        format!("release: {} ({})", release.tag, release.exe_url),
        format!(
            "SHA-256 verified: {}",
            release.sha256.as_deref().unwrap_or("-")
        ),
    ];
    let result = updater::apply(data, &mut log).and_then(|exe| {
        log.push(format!("relaunch {}", exe.display()));
        updater::relaunch(&exe)
    });
    match result {
        Ok(()) => {
            // El proceso nuevo espera a que este termine (y libere el perfil).
            // SAFETY: ventana propia.
            unsafe { DestroyWindow(hwnd) };
        }
        Err(e) => {
            log.push(format!("error: {e}"));
            let path = updater::write_log(&version, &log);
            report(
                hwnd,
                visible,
                trf(T::UpdFailed, &[&version, &e, &log_text(path)]),
            );
        }
    }
}
