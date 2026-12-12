//! Punto de entrada de KPS Counter.
//!
//! Uso: `KPS-Counter.exe [--presets-dir <carpeta>] [--preset <archivo.json>] [--autostart]`
//!
//! - `--autostart` (lo registra la opción «Iniciar con Windows en modo oculto»): abre «Latest
//!   Config» sin mostrar ninguna ventana.
//!
//! - Sin argumentos se muestra el selector de presets (New / Latest / Custom).
//! - Los presets se guardan en `presets\config\` junto al ejecutable; si esa carpeta no admite
//!   escritura (p. ej. dentro de Archivos de programa), en `%APPDATA%\KPS-Counter\presets\config\`.
//! - `--preset` abre directamente un preset sin mostrar el selector.
//! - `--config <archivo>` (formato antiguo): un `.json` equivale a `--preset`;
//!   un `.ini` antiguo se importa como preset nuevo (sin modificarlo) y se abre.

// Aplicación gráfica: sin ventana de consola.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("KPS Counter solo funciona en Windows.");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    use kps_counter::i18n::{tr, trf, T};
    use kps_counter::{config::Config, preset, settings, ui, win};
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_ICONINFORMATION};

    // Sin consola, un pánico pasaría desapercibido: se muestra en un cuadro de diálogo. El hilo de
    // guardado captura los suyos y los notifica él mismo en la ventana (sin bloquearse aquí).
    std::panic::set_hook(Box::new(|info| {
        if std::thread::current().name() == Some(preset::SAVER_THREAD) {
            return;
        }
        win::message_box(
            std::ptr::null_mut(),
            &kps_counter::i18n::trf(kps_counter::i18n::T::ErrInternal, &[&info]),
            MB_ICONERROR,
        );
    }));
    let error = |text: &str| win::message_box(std::ptr::null_mut(), text, MB_ICONERROR);

    win::enable_dpi_awareness();
    win::set_app_user_model_id();
    // Nombre legible de cada entrada en los archivos JSON (campo informativo «label»).
    preset::set_labeler(win::key_label);

    let mut args = std::env::args_os().skip(1);
    let (mut dir_arg, mut preset_arg, mut config_arg) = (None, None, None);
    let mut autostart = false;
    while let Some(arg) = args.next() {
        let mut value = || args.next().map(PathBuf::from);
        match arg.to_str() {
            Some("--presets-dir") => dir_arg = value(),
            Some("--preset") => preset_arg = value(),
            Some("--config") => config_arg = value(),
            // Inicio automático con Windows (ver `startup`): oculto y con «Latest Config».
            Some(kps_counter::startup::AUTOSTART_ARG) => autostart = true,
            // Relanzado tras una actualización: espera a que termine la versión anterior (que
            // tenía abierto el perfil) antes de abrir nada.
            Some(kps_counter::updater::WAIT_PID_ARG) => {
                if let Some(pid) = args.next().and_then(|v| v.to_str()?.parse().ok()) {
                    kps_counter::updater::wait_for_pid(pid);
                }
            }
            _ => {}
        }
    }

    // Carpeta de presets.
    let presets_dir = match resolve_presets_dir(dir_arg) {
        Ok(dir) => dir,
        Err(e) => {
            error(&trf(T::ErrNoPresetsDir, &[&e]));
            std::process::exit(1);
        }
    };

    // Idioma de la interfaz: preferencia global (no del perfil), compartida por todas las
    // instancias. Se aplica antes de mostrar cualquier ventana.
    kps_counter::i18n::set_lang(settings::load(&settings::path_for(&presets_dir)).language);

    // Inicio automático: se abre «Latest Config» con exactamente el mismo mecanismo que el botón
    // «B · Latest Config» del selector (`Catalog::latest`, el preset con el último uso más
    // reciente). Nunca se crea un preset nuevo ni se elige otro: si no hay ninguno utilizado
    // todavía, el programa termina sin mostrar nada. Tampoco se ejecuta la migración de la
    // configuración INI antigua (crearía un preset).
    if autostart {
        let catalog = preset::Catalog::scan(&presets_dir);
        let Some(latest) = catalog.latest().map(|e| e.path.clone()) else {
            return;
        };
        let loaded = match preset::open_preset(&latest) {
            Ok(loaded) => loaded,
            Err(e) => {
                // Único caso en que el inicio automático muestra algo: un error real.
                error(&trf(T::ErrAutostartOpen, &[&latest.display(), &e]));
                return;
            }
        };
        let instance = match win::SingleInstance::acquire(&ui::instance_id(&latest)) {
            Ok(instance) => instance,
            // Ya abierto en otra instancia: no se hace nada (sin avisos al iniciar Windows).
            Err(win::LockError::InUse) => return,
            // No se puede garantizar que ninguna otra instancia lo use: no se abre y se avisa.
            Err(win::LockError::Unavailable(code)) => {
                error(&trf(T::ErrProfileLock, &[&loaded.preset.name, &code]));
                return;
            }
        };
        let selection = ui::Selection {
            path: latest,
            loaded,
        };
        if let Err(e) = ui::run(presets_dir, selection, instance, true) {
            error(&trf(T::ErrStartup, &[&e]));
            std::process::exit(1);
        }
        return;
    }

    // Migración del formato INI antiguo: si todavía no hay presets, el antiguo config.ini se importa
    // como preset «Configuración anterior». El archivo INI no se modifica ni se elimina.
    let catalog = preset::Catalog::scan(&presets_dir);
    if catalog.entries.is_empty() && catalog.rejected.is_empty() {
        if let Some(legacy) =
            Config::default_path().and_then(|ini| preset::from_legacy_ini(&ini, preset::now_unix()))
        {
            let _ = preset::create_preset(&presets_dir, &legacy);
        }
    }

    // Preset indicado en la línea de órdenes (sin selector).
    let mut direct: Option<PathBuf> = preset_arg;
    if let Some(cfg) = config_arg {
        let is_ini = cfg
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ini"));
        if is_ini {
            match preset::from_legacy_ini(&cfg, preset::now_unix()) {
                Some(mut p) => {
                    p.name = cfg
                        .file_stem()
                        .map_or_else(|| p.name.clone(), |s| s.to_string_lossy().into_owned());
                    match preset::create_preset(&presets_dir, &p) {
                        Ok(path) => direct = Some(path),
                        Err(e) => error(&trf(T::ErrImport, &[&cfg.display(), &e])),
                    }
                }
                None => error(&trf(T::ErrNotFound, &[&cfg.display()])),
            }
        } else {
            direct = Some(cfg);
        }
    }

    loop {
        let selection = match direct.take() {
            Some(path) => match preset::open_preset(&path) {
                Ok(loaded) => Some(ui::Selection { path, loaded }),
                Err(e) => {
                    error(&trf(T::ErrOpenPreset, &[&path.display(), &e]));
                    continue; // se muestra el selector
                }
            },
            None => ui::select_preset(&presets_dir),
        };
        let Some(selection) = selection else {
            return; // selector cerrado sin elegir
        };
        // Un preset solo puede estar abierto en una instancia (las dos escribirían su memoria).
        let instance = match win::SingleInstance::acquire(&ui::instance_id(&selection.path)) {
            Ok(instance) => instance,
            Err(e) => {
                let name = &selection.loaded.preset.name;
                let icon = match e {
                    win::LockError::InUse => MB_ICONINFORMATION,
                    win::LockError::Unavailable(_) => MB_ICONERROR,
                };
                win::message_box(std::ptr::null_mut(), &ui::lock_notice(e, name), icon);
                continue;
            }
        };
        if let Err(e) = ui::run(presets_dir, selection, instance, false) {
            error(&trf(T::ErrStartup, &[&e]));
            std::process::exit(1);
        }
        return;
    }

    /// `--presets-dir`, o `presets\config` junto al ejecutable, o `%APPDATA%\KPS-Counter\...`.
    fn resolve_presets_dir(arg: Option<PathBuf>) -> std::io::Result<PathBuf> {
        if let Some(dir) = arg {
            preset::ensure_writable_dir(&dir)?;
            return Ok(dir);
        }
        let beside_exe = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .map(|d| d.join("presets").join("config"));
        if let Some(dir) = beside_exe {
            if preset::ensure_writable_dir(&dir).is_ok() {
                return Ok(dir);
            }
        }
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, tr(T::ErrNoAppData))
            })?;
        let dir = appdata.join("KPS-Counter").join("presets").join("config");
        preset::ensure_writable_dir(&dir)?;
        Ok(dir)
    }
}
