//! Controles de las funciones de la 2.0.0 en la ventana «Open Settings»:
//! - Página «Funciones» (este perfil): prueba de tapping, gráfica en vivo, duración de la
//!   pulsación, balance entre manos y mapa de calor.
//! - Página «Extras» (este perfil): aviso de récord, atajo para reiniciar la sesión, programa del
//!   cambio automático e imágenes/vídeo.
//! - Página «Colores»: temas predefinidos. Página «General»: cambio automático de perfil, salida
//!   para OBS e imagen universal (todo en `settings.json`).
//!
//! Los diálogos de lista (manos, niveles del mapa de calor, imagen de cada tecla) usan `form`.

use super::*;
use crate::assets;
use crate::features::{self, Hand, HeatLevel, MAX_HEAT_LEVELS, MIN_HEAT_LEVELS};
use crate::tapping::{self, Consistency};
use crate::ui::form::{self, spec, Event, Kind};
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

/// Firma del creador de controles de `create` (página, clase, texto, estilo, estilo extendido,
/// rectángulo, id, fuente).
pub(super) type Child<'a> =
    dyn FnMut(Option<usize>, &str, &str, u32, u32, (i32, i32, i32, i32), usize, HFONT) -> HWND + 'a;

pub(super) const PAGE_FEATURES: usize = 3;
pub(super) const PAGE_EXTRAS: usize = 4;
const GRAPH_STEPS: [u32; 5] = [10, 15, 20, 25, 30];

#[derive(Clone, Copy)]
pub(super) struct FxCtl {
    features_note: HWND,
    extras_note: HWND,
    // Tapping.
    bpm_factor: HWND,
    bpm_snap: HWND,
    bpm_decimals: HWND,
    consistency: HWND,
    // En vivo.
    graph: HWND,
    graph_seconds: HWND,
    hold: HWND,
    hands: HWND,
    hands_edit: HWND,
    // Mapa de calor.
    heat_keys: HWND,
    heat_big: HWND,
    heat_fps: HWND,
    heat_levels: HWND,
    // Extras.
    flash: HWND,
    sound: HWND,
    sound_pick: HWND,
    sound_test: HWND,
    sound_path: HWND,
    reset_label: HWND,
    reset_change: HWND,
    reset_remove: HWND,
    auto_exe: HWND,
    img_background: HWND,
    img_bg_pick: HWND,
    img_bg_remove: HWND,
    img_cells: HWND,
    img_cells_edit: HWND,
    img_status: HWND,
    // Colores.
    theme: HWND,
    theme_apply: HWND,
    // General.
    auto_switch: HWND,
    obs: HWND,
    obs_port: HWND,
    obs_url: HWND,
    universal: HWND,
    universal_pick: HWND,
    universal_remove: HWND,
}

fn theme_name(id: &str) -> &'static str {
    tr(match id {
        "midnight" => T::ThemeMidnight,
        "forest" => T::ThemeForest,
        "sunset" => T::ThemeSunset,
        "mono" => T::ThemeMono,
        "light" => T::ThemeLight,
        _ => T::ThemeDefault,
    })
}

/// Crea los controles nuevos. `col2`: segunda columna de las páginas.
pub(super) fn create(child: &mut Child, c: &mut FxCtl, body: HFONT, bold: HFONT) {
    let tab = WS_TABSTOP;
    let check = STYLE_CHECKBOX | tab;
    let combo = STYLE_DROPDOWNLIST | WS_VSCROLL | tab;
    let push = STYLE_PUSH | tab;
    let edit = WS_BORDER | STYLE_EDIT_AUTOHSCROLL | tab;

    // --- Página «Funciones» ---
    let p = Some(PAGE_FEATURES);
    c.features_note = child(p, "STATIC", "", 0, 0, (16, 52, 492, 18), 0, body);
    child(
        p,
        "STATIC",
        tr(T::SetTapping),
        0,
        0,
        (16, 72, 492, 18),
        0,
        bold,
    );
    child(
        p,
        "STATIC",
        tr(T::SetBpmFactor),
        0,
        0,
        (16, 98, 92, 18),
        0,
        body,
    );
    c.bpm_factor = child(p, "EDIT", "", edit, 0, (110, 94, 58, 24), 0, body);
    // SAFETY: control recién creado.
    unsafe { SendMessageW(c.bpm_factor, MSG_SETLIMITTEXT, 7, 0) };
    c.bpm_snap = child(p, "COMBOBOX", "", combo, 0, (174, 94, 166, 200), 0, body);
    combo_fill(
        c.bpm_snap,
        &tapping::BPM_SNAPS
            .iter()
            .map(|(name, f)| format!("{name}  (×{f})"))
            .collect::<Vec<_>>(),
    );
    child(
        p,
        "STATIC",
        tr(T::SetDecimals),
        0,
        0,
        (350, 98, 70, 18),
        0,
        body,
    );
    c.bpm_decimals = child(p, "COMBOBOX", "", combo, 0, (422, 94, 86, 160), 0, body);
    combo_fill(
        c.bpm_decimals,
        &(0..=tapping::MAX_BPM_DECIMALS)
            .map(|d| format!("{d}  ({})", tapping::format_bpm(222.22, d)))
            .collect::<Vec<_>>(),
    );
    child(
        p,
        "STATIC",
        tr(T::SetConsistency),
        0,
        0,
        (16, 126, 92, 18),
        0,
        body,
    );
    c.consistency = child(p, "COMBOBOX", "", combo, 0, (110, 122, 230, 120), 0, body);
    combo_fill(
        c.consistency,
        &[
            T::SetConsistencyMs,
            T::SetConsistencyUr,
            T::SetConsistencyBoth,
        ]
        .map(|t| tr(t).to_owned()),
    );
    child(
        p,
        "STATIC",
        tr(T::SetTapHint),
        0,
        0,
        (350, 126, 158, 18),
        0,
        body,
    );

    child(
        p,
        "STATIC",
        tr(T::SetLive),
        0,
        0,
        (16, 154, 492, 18),
        0,
        bold,
    );
    c.graph = child(
        p,
        "BUTTON",
        tr(T::SetGraph),
        check,
        0,
        (16, 176, 236, 20),
        0,
        body,
    );
    child(
        p,
        "STATIC",
        tr(T::SetGraphSeconds),
        0,
        0,
        (262, 178, 80, 18),
        0,
        body,
    );
    c.graph_seconds = child(p, "COMBOBOX", "", combo, 0, (346, 174, 90, 160), 0, body);
    combo_fill(c.graph_seconds, &GRAPH_STEPS.map(|s| format!("{s} s")));
    c.hold = child(
        p,
        "BUTTON",
        tr(T::SetHold),
        check,
        0,
        (16, 200, 492, 20),
        0,
        body,
    );
    c.hands = child(
        p,
        "BUTTON",
        tr(T::SetHands),
        check,
        0,
        (16, 224, 236, 20),
        0,
        body,
    );
    c.hands_edit = child(
        p,
        "BUTTON",
        tr(T::SetHandsEdit),
        push,
        0,
        (262, 221, 174, 25),
        0,
        body,
    );

    child(
        p,
        "STATIC",
        tr(T::SetHeat),
        0,
        0,
        (16, 254, 492, 18),
        0,
        bold,
    );
    c.heat_keys = child(
        p,
        "BUTTON",
        tr(T::SetHeatKeys),
        check,
        0,
        (16, 276, 236, 20),
        0,
        body,
    );
    c.heat_big = child(
        p,
        "BUTTON",
        tr(T::SetHeatBig),
        check,
        0,
        (262, 276, 246, 20),
        0,
        body,
    );
    child(
        p,
        "STATIC",
        tr(T::SetHeatFps),
        0,
        0,
        (16, 304, 92, 18),
        0,
        body,
    );
    c.heat_fps = child(p, "COMBOBOX", "", combo, 0, (110, 300, 90, 200), 0, body);
    combo_fill(
        c.heat_fps,
        &(features::MIN_HEAT_FPS..=features::MAX_HEAT_FPS)
            .map(|f| format!("{f} fps"))
            .collect::<Vec<_>>(),
    );
    c.heat_levels = child(
        p,
        "BUTTON",
        tr(T::SetHeatLevels),
        push,
        0,
        (262, 299, 174, 25),
        0,
        body,
    );
    child(
        p,
        "STATIC",
        tr(T::SetHeatNote),
        0,
        0,
        (16, 330, 492, 34),
        0,
        body,
    );

    // --- Página «Extras» ---
    let p = Some(PAGE_EXTRAS);
    c.extras_note = child(p, "STATIC", "", 0, 0, (16, 52, 492, 18), 0, body);
    child(
        p,
        "STATIC",
        tr(T::SetAlert),
        0,
        0,
        (16, 72, 492, 18),
        0,
        bold,
    );
    c.flash = child(
        p,
        "BUTTON",
        tr(T::SetAlertFlash),
        check,
        0,
        (16, 94, 110, 20),
        0,
        body,
    );
    c.sound = child(
        p,
        "BUTTON",
        tr(T::SetAlertSound),
        check,
        0,
        (130, 94, 110, 20),
        0,
        body,
    );
    c.sound_pick = child(
        p,
        "BUTTON",
        tr(T::SetAlertPick),
        push,
        0,
        (246, 91, 150, 25),
        0,
        body,
    );
    c.sound_test = child(
        p,
        "BUTTON",
        tr(T::SetAlertTest),
        push,
        0,
        (402, 91, 106, 25),
        0,
        body,
    );
    c.sound_path = child(
        p,
        "STATIC",
        "",
        0x4000, /* SS_ENDELLIPSIS */
        0,
        (34, 120, 474, 18),
        0,
        body,
    );

    child(
        p,
        "STATIC",
        tr(T::SetResetHotkey),
        0,
        0,
        (16, 146, 492, 18),
        0,
        bold,
    );
    c.reset_label = child(p, "STATIC", "", 0, 0, (16, 172, 236, 18), 0, body);
    c.reset_change = child(
        p,
        "BUTTON",
        tr(T::SetHotkeyChange),
        push,
        0,
        (262, 168, 120, 25),
        0,
        body,
    );
    c.reset_remove = child(
        p,
        "BUTTON",
        tr(T::SetRemove),
        push,
        0,
        (388, 168, 120, 25),
        0,
        body,
    );

    child(
        p,
        "STATIC",
        tr(T::SetAuto),
        0,
        0,
        (16, 200, 492, 18),
        0,
        bold,
    );
    child(
        p,
        "STATIC",
        tr(T::SetAutoExe),
        0,
        0,
        (16, 226, 150, 18),
        0,
        body,
    );
    c.auto_exe = child(p, "EDIT", "", edit, 0, (170, 222, 170, 24), 0, body);
    // SAFETY: control recién creado.
    unsafe { SendMessageW(c.auto_exe, MSG_SETLIMITTEXT, 120, 0) };
    child(
        p,
        "STATIC",
        tr(T::SetAutoNote),
        0,
        0,
        (350, 220, 158, 34),
        0,
        body,
    );

    child(
        p,
        "STATIC",
        tr(T::SetImages),
        0,
        0,
        (16, 258, 492, 18),
        0,
        bold,
    );
    c.img_background = child(
        p,
        "BUTTON",
        tr(T::SetImgBackground),
        check,
        0,
        (16, 282, 236, 20),
        0,
        body,
    );
    c.img_bg_pick = child(
        p,
        "BUTTON",
        tr(T::SetChooseFile),
        push,
        0,
        (262, 279, 120, 25),
        0,
        body,
    );
    c.img_bg_remove = child(
        p,
        "BUTTON",
        tr(T::SetRemove),
        push,
        0,
        (388, 279, 120, 25),
        0,
        body,
    );
    c.img_cells = child(
        p,
        "BUTTON",
        tr(T::SetImgCells),
        check,
        0,
        (16, 310, 236, 20),
        0,
        body,
    );
    c.img_cells_edit = child(
        p,
        "BUTTON",
        tr(T::SetImgCellsEdit),
        push,
        0,
        (262, 307, 246, 25),
        0,
        body,
    );
    c.img_status = child(p, "STATIC", "", 0, 0, (16, 336, 492, 34), 0, body);

    // --- Página «Colores»: temas ---
    let p = Some(1);
    child(
        p,
        "STATIC",
        tr(T::SetTheme),
        0,
        0,
        (16, 240, 104, 18),
        0,
        body,
    );
    c.theme = child(p, "COMBOBOX", "", combo, 0, (124, 236, 194, 200), 0, body);
    combo_fill(
        c.theme,
        &features::THEMES
            .iter()
            .map(|t| theme_name(t.id).to_owned())
            .collect::<Vec<_>>(),
    );
    c.theme_apply = child(
        p,
        "BUTTON",
        tr(T::SetThemeApply),
        push,
        0,
        (330, 235, 178, 26),
        0,
        body,
    );
    child(
        p,
        "STATIC",
        tr(T::SetThemeNote),
        0,
        0,
        (16, 270, 492, 34),
        0,
        body,
    );

    // --- Página «General»: funciones globales ---
    let p = Some(2);
    child(
        p,
        "STATIC",
        tr(T::SetGlobalFeatures),
        0,
        0,
        (16, 320, 492, 18),
        0,
        bold,
    );
    c.auto_switch = child(
        p,
        "BUTTON",
        tr(T::SetAutoSwitch),
        check,
        0,
        (16, 342, 492, 20),
        0,
        body,
    );
    c.obs = child(
        p,
        "BUTTON",
        tr(T::SetObs),
        check,
        0,
        (16, 366, 236, 20),
        0,
        body,
    );
    child(
        p,
        "STATIC",
        tr(T::SetObsPort),
        0,
        0,
        (262, 368, 44, 18),
        0,
        body,
    );
    c.obs_port = child(
        p,
        "EDIT",
        "",
        edit | STYLE_EDIT_NUMBER,
        0,
        (306, 364, 60, 24),
        0,
        body,
    );
    // SAFETY: control recién creado.
    unsafe { SendMessageW(c.obs_port, MSG_SETLIMITTEXT, 5, 0) };
    c.obs_url = child(
        p,
        "EDIT",
        "",
        WS_BORDER | STYLE_EDIT_AUTOHSCROLL | 0x0800 /* ES_READONLY */ | tab,
        0,
        (372, 364, 136, 24),
        0,
        body,
    );
    c.universal = child(
        p,
        "BUTTON",
        tr(T::SetUniversal),
        check,
        0,
        (16, 392, 160, 20),
        0,
        body,
    );
    c.universal_pick = child(
        p,
        "BUTTON",
        tr(T::SetChooseFile),
        push,
        0,
        (182, 389, 200, 25),
        0,
        body,
    );
    c.universal_remove = child(
        p,
        "BUTTON",
        tr(T::SetRemove),
        push,
        0,
        (388, 389, 120, 25),
        0,
        body,
    );
}

/// Pone los valores actuales en los controles nuevos.
pub(super) fn refresh(
    c: &FxCtl,
    cfg: &Config,
    s: &crate::settings::Settings,
    name: &str,
    root: &Path,
) {
    let f = &cfg.features;
    set_text(c.features_note, &trf(T::SetProfileNote, &[&name]));
    set_text(c.extras_note, &trf(T::SetProfileNote, &[&name]));
    // Tapping (el campo del factor no se toca si ya representa el valor: no se pierde lo que se
    // está escribiendo, como «7.»).
    if parse_factor(&window_text(c.bpm_factor)) != Some(f.tapping.bpm_factor) {
        set_text(c.bpm_factor, &format_factor(f.tapping.bpm_factor));
    }
    match tapping::BPM_SNAPS
        .iter()
        .position(|(_, x)| (*x - f.tapping.bpm_factor).abs() < 1e-9)
    {
        Some(i) => combo_set(c.bpm_snap, i),
        None => combo_set(c.bpm_snap, usize::MAX),
    }
    combo_set(c.bpm_decimals, usize::from(f.tapping.bpm_decimals));
    combo_set(
        c.consistency,
        Consistency::ALL
            .iter()
            .position(|&x| x == f.tapping.consistency)
            .unwrap_or(0),
    );
    // En vivo.
    set_check(c.graph, f.live_graph.enabled);
    combo_set(
        c.graph_seconds,
        GRAPH_STEPS
            .iter()
            .position(|&x| x >= f.live_graph.seconds)
            .unwrap_or(GRAPH_STEPS.len() - 1),
    );
    enable(c.graph_seconds, f.live_graph.enabled);
    set_check(c.hold, f.hold_time);
    set_check(c.hands, f.hands.show);
    // Mapa de calor.
    set_check(c.heat_keys, f.heatmap.per_key);
    set_check(c.heat_big, f.heatmap.universal);
    combo_set(
        c.heat_fps,
        usize::from(f.heatmap.fps - features::MIN_HEAT_FPS),
    );
    enable(c.heat_fps, f.heatmap.enabled());
    // Extras.
    let ra = &f.record_alert;
    set_check(c.flash, ra.flash);
    set_check(c.sound, ra.sound);
    enable(c.sound_test, !ra.sound_path.is_empty());
    set_text(
        c.sound_path,
        &if ra.sound_path.is_empty() {
            tr(T::SetAlertNoFile).to_owned()
        } else {
            ra.sound_path.clone()
        },
    );
    set_text(
        c.reset_label,
        &match f.reset_hotkey {
            Some(hk) => win::hotkey_label(hk),
            None => tr(T::SetNone).to_owned(),
        },
    );
    enable(c.reset_remove, f.reset_hotkey.is_some());
    if features::clean_exe(&window_text(c.auto_exe)) != f.auto_exe {
        set_text(c.auto_exe, &f.auto_exe);
    }
    set_check(c.img_background, f.images.background);
    set_check(c.img_cells, f.images.cells);
    let dir = assets::preset_dir(root, name);
    let local = assets::find(&dir, &assets::background_stem(name));
    let universal = assets::find(&assets::universal_dir(root), assets::UNIVERSAL_STEM);
    let file = |p: &Option<PathBuf>| {
        p.as_ref().and_then(|p| p.file_name()).map_or_else(
            || tr(T::SetNone).to_owned(),
            |n| n.to_string_lossy().into_owned(),
        )
    };
    let cells = cfg
        .keys
        .iter()
        .filter(|&&k| assets::find(&dir, &assets::cell_stem(name, &win::key_label(k))).is_some())
        .count();
    set_text(
        c.img_status,
        &trf(T::SetImgStatus, &[&file(&local), &cells, &cfg.keys.len()]),
    );
    enable(c.img_bg_remove, local.is_some());
    // General.
    set_check(c.auto_switch, s.auto_switch);
    set_check(c.obs, s.obs_enabled);
    if window_text(c.obs_port).parse::<u16>().ok() != Some(s.obs_port) {
        set_text(c.obs_port, &s.obs_port.to_string());
    }
    set_text(c.obs_url, &format!("http://127.0.0.1:{}/", s.obs_port));
    enable(c.obs_url, s.obs_enabled);
    set_check(c.universal, s.universal_image);
    set_text(
        c.universal_pick,
        &format!("{} ({})", tr(T::SetChooseFile), file(&universal)),
    );
    enable(c.universal_remove, universal.is_some());
}

fn parse_factor(text: &str) -> Option<f64> {
    let v: f64 = text.trim().replace(',', ".").parse().ok()?;
    (v.is_finite() && v > 0.0 && v <= 1000.0).then_some(v)
}

fn format_factor(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Archivo elegido por el usuario (`filter`: pares descripción/patrón separados por NUL).
pub(super) fn pick_file(owner: HWND, filter: &str) -> Option<PathBuf> {
    let mut file = [0u16; 1024];
    let filter: Vec<u16> = format!("{filter}\0\0").encode_utf16().collect();
    // SAFETY: estructura inicializada; búferes vivos durante la llamada modal.
    let ok = unsafe {
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
        GetOpenFileNameW(&mut ofn) != 0
    };
    if !ok {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
}

fn image_filter() -> String {
    format!(
        "{} (*.png;*.jpg;*.jpeg;*.gif;*.mp4)\0*.png;*.jpg;*.jpeg;*.gif;*.mp4",
        tr(T::SetImageFiles)
    )
}

/// Copia una imagen elegida a la carpeta de assets (avisando antes si es un vídeo).
fn import_image(owner: HWND, dir: &Path, stem: &str) -> Option<String> {
    let source = pick_file(owner, &image_filter())?;
    if assets::kind_of(&source) == Some(assets::MediaKind::Video) {
        let answer = win::ask(
            owner,
            tr(T::SetVideoWarning),
            MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2,
        );
        if answer != IDOK {
            return None;
        }
    }
    match assets::import(&source, dir, stem) {
        Ok(_) => {
            with_app(|app| app.fx_reload_media(true));
            with_app(|app| app.take_pending_notice()).flatten()
        }
        Err(e) => Some(trf(T::SetImportError, &[&source.display(), &e])),
    }
}

/// Cambia una preferencia del perfil y la guarda.
fn change(f: impl FnOnce(&mut Config)) -> Option<String> {
    with_app(|app| {
        f(&mut app.config);
        app.config.features.normalize();
        app.fx_sync();
        invalidate(app.hwnd);
        let saved = app.persist();
        saved.or_else(|| app.take_pending_notice())
    })
    .flatten()
}

/// Cambia una preferencia general (`settings.json`).
fn change_global(f: impl FnOnce(&mut crate::settings::Settings)) -> Option<String> {
    with_app(|app| {
        let result = crate::settings::update(&app.settings_path, f);
        app.fx_reload_globals();
        let err = result
            .err()
            .map(|e| trf(T::ErrSaveFailed, &[&app.settings_path.display(), &e]));
        err.or_else(|| app.take_pending_notice())
    })
    .flatten()
}

/// Resultado de `on_command`.
pub(super) enum Handled {
    No,
    Yes(Option<String>),
    /// Notificación de un control propio que no cambia nada (p. ej. `EN_UPDATE` mientras se
    /// escribe): no se refresca la ventana, que repondría el valor guardado sobre lo escrito.
    Quiet,
    /// Cerrar la ventana y asignar el atajo de reinicio en la ventana principal.
    BindReset,
}

/// Un control nuevo cambió. `Handled::No` si el control no es de este módulo.
pub(super) fn on_command(c: &FxCtl, me: HWND, src: HWND, code: u32) -> Handled {
    let clicked = code == NOTE_CLICKED;
    let picked = (code == NOTE_SELCHANGE).then(|| combo_get(src)).flatten();
    let (root, name) =
        match with_app(|app| (assets::root_for(&app.presets_dir), app.active.name.clone())) {
            Some(x) => x,
            None => return Handled::No,
        };
    let notice = match src {
        // --- Tapping ---
        h if h == c.bpm_factor => match code {
            NOTE_CHANGE => {
                if let Some(v) = parse_factor(&window_text(h)) {
                    with_app(|app| app.config.features.tapping.bpm_factor = v);
                }
                return Handled::Yes(None); // se guarda al salir del campo
            }
            NOTE_KILLFOCUS => change(|_| {}),
            _ => return Handled::Quiet,
        },
        h if h == c.bpm_snap => match picked.and_then(|i| tapping::BPM_SNAPS.get(i)) {
            Some(&(_, v)) => change(|cfg| cfg.features.tapping.bpm_factor = v),
            None => return Handled::Yes(None),
        },
        h if h == c.bpm_decimals => match picked {
            Some(i) => change(|cfg| cfg.features.tapping.bpm_decimals = i as u8),
            None => return Handled::Yes(None),
        },
        h if h == c.consistency => match picked.and_then(|i| Consistency::ALL.get(i)) {
            Some(&v) => change(|cfg| cfg.features.tapping.consistency = v),
            None => return Handled::Yes(None),
        },
        // --- En vivo ---
        h if clicked && h == c.graph => change(|cfg| cfg.features.live_graph.enabled ^= true),
        h if h == c.graph_seconds => match picked.and_then(|i| GRAPH_STEPS.get(i)) {
            Some(&v) => change(|cfg| cfg.features.live_graph.seconds = v),
            None => return Handled::Yes(None),
        },
        h if clicked && h == c.hold => change(|cfg| cfg.features.hold_time ^= true),
        h if clicked && h == c.hands => change(|cfg| cfg.features.hands.show ^= true),
        h if clicked && h == c.hands_edit => {
            hands_dialog(me);
            None
        }
        // --- Mapa de calor ---
        h if clicked && h == c.heat_keys => change(|cfg| cfg.features.heatmap.per_key ^= true),
        h if clicked && h == c.heat_big => change(|cfg| cfg.features.heatmap.universal ^= true),
        h if h == c.heat_fps => match picked {
            Some(i) => change(|cfg| cfg.features.heatmap.fps = features::MIN_HEAT_FPS + i as u8),
            None => return Handled::Yes(None),
        },
        h if clicked && h == c.heat_levels => {
            levels_dialog(me);
            None
        }
        // --- Aviso de récord ---
        h if clicked && h == c.flash => change(|cfg| cfg.features.record_alert.flash ^= true),
        h if clicked && h == c.sound => {
            let empty = with_app(|app| app.config.features.record_alert.sound_path.is_empty())
                .unwrap_or(true);
            let turning_on =
                with_app(|app| !app.config.features.record_alert.sound).unwrap_or(false);
            if turning_on && empty {
                // Sin archivo todavía: se elige ahora (el sonido es siempre un archivo propio).
                match pick_file(
                    me,
                    &format!("{} (*.wav;*.ogg)\0*.wav;*.ogg", tr(T::SetSoundFiles)),
                ) {
                    Some(path) => change(|cfg| {
                        cfg.features.record_alert.sound_path = path.to_string_lossy().into_owned();
                        cfg.features.record_alert.sound = true;
                    }),
                    None => None,
                }
            } else {
                change(|cfg| cfg.features.record_alert.sound ^= true)
            }
        }
        h if clicked && h == c.sound_pick => {
            match pick_file(
                me,
                &format!("{} (*.wav;*.ogg)\0*.wav;*.ogg", tr(T::SetSoundFiles)),
            ) {
                Some(path) => change(|cfg| {
                    cfg.features.record_alert.sound_path = path.to_string_lossy().into_owned()
                }),
                None => None,
            }
        }
        h if clicked && h == c.sound_test => {
            let path = with_app(|app| app.config.features.record_alert.sound_path.clone())
                .unwrap_or_default();
            match crate::media::audio::Sound::load(Path::new(&path)) {
                Ok(sound) => {
                    // El sonido se reproduce desde memoria: se conserva mientras suena.
                    with_app(|app| app.fx_play_test_sound(sound));
                    None
                }
                Err(e) => Some(trf(T::FxSoundError, &[&path, &e])),
            }
        }
        // --- Atajo de reinicio ---
        h if clicked && h == c.reset_change => return Handled::BindReset,
        h if clicked && h == c.reset_remove => {
            let n = change(|cfg| cfg.features.reset_hotkey = None);
            with_app(|app| app.register_reset_hotkey());
            n
        }
        // --- Cambio automático ---
        h if h == c.auto_exe => match code {
            NOTE_CHANGE => {
                let exe = features::clean_exe(&window_text(h));
                with_app(|app| app.config.features.auto_exe = exe);
                return Handled::Yes(None);
            }
            NOTE_KILLFOCUS => change(|_| {}),
            _ => return Handled::Quiet,
        },
        // --- Imágenes ---
        h if clicked && h == c.img_background => {
            change(|cfg| cfg.features.images.background ^= true)
        }
        h if clicked && h == c.img_cells => change(|cfg| cfg.features.images.cells ^= true),
        h if clicked && h == c.img_bg_pick => {
            let n = import_image(
                me,
                &assets::preset_dir(&root, &name),
                &assets::background_stem(&name),
            );
            n.or_else(|| change(|cfg| cfg.features.images.background = true))
        }
        h if clicked && h == c.img_bg_remove => {
            let r = assets::remove(
                &assets::preset_dir(&root, &name),
                &assets::background_stem(&name),
            );
            with_app(|app| app.fx_reload_media(true));
            r.err().map(|e| trf(T::SetImportError, &[&name, &e]))
        }
        h if clicked && h == c.img_cells_edit => {
            cells_dialog(me);
            None
        }
        // --- Temas ---
        h if clicked && h == c.theme_apply => {
            match combo_get(c.theme).and_then(|i| features::THEMES.get(i)) {
                Some(theme) => change(|cfg| features::apply_theme(cfg, theme)),
                None => return Handled::Yes(None),
            }
        }
        h if h == c.theme => return Handled::Yes(None),
        // --- General ---
        h if clicked && h == c.auto_switch => change_global(|s| s.auto_switch ^= true),
        h if clicked && h == c.obs => change_global(|s| s.obs_enabled ^= true),
        h if h == c.obs_port => match code {
            NOTE_KILLFOCUS => match window_text(h).trim().parse::<u16>() {
                Ok(p) if p >= crate::settings::MIN_OBS_PORT => change_global(|s| s.obs_port = p),
                _ => Some(trf(T::SetObsPortInvalid, &[&crate::settings::MIN_OBS_PORT])),
            },
            _ => return Handled::Quiet,
        },
        h if clicked && h == c.universal => change_global(|s| s.universal_image ^= true),
        h if clicked && h == c.universal_pick => {
            let n = import_image(me, &assets::universal_dir(&root), assets::UNIVERSAL_STEM);
            n.or_else(|| change_global(|s| s.universal_image = true))
        }
        h if clicked && h == c.universal_remove => {
            let r = assets::remove(&assets::universal_dir(&root), assets::UNIVERSAL_STEM);
            with_app(|app| app.fx_reload_media(true));
            r.err()
                .map(|e| trf(T::SetImportError, &[&assets::UNIVERSAL_STEM, &e]))
        }
        h if h == c.obs_url => return Handled::Yes(None),
        _ => return Handled::No,
    };
    Handled::Yes(notice)
}

// ---------------------------------------------------------------------------------------------
// Diálogos de lista
// ---------------------------------------------------------------------------------------------

const ID_HAND: usize = 1000;

/// «Manos…»: mano de cada entrada del perfil (Izquierda, Derecha o Default).
fn hands_dialog(owner: HWND) {
    let rows = move || -> Vec<String> {
        with_app(|app| {
            let cfg = &app.config;
            cfg.keys
                .iter()
                .map(|&k| {
                    let label = win::input_description(k);
                    let hand = super::features::hand_label(
                        cfg.features.hands.mark(k),
                        features::default_hand(cfg, k),
                    );
                    format!("{label}  —  {hand}")
                })
                .collect()
        })
        .unwrap_or_default()
    };
    let choices = move |key: Option<KeyId>| -> Vec<String> {
        let default = with_app(|app| key.map(|k| features::default_hand(&app.config, k)))
            .flatten()
            .unwrap_or(Hand::Left);
        vec![
            super::features::hand_label(None, default),
            tr(T::FxHandLeft).to_owned(),
            tr(T::FxHandRight).to_owned(),
        ]
    };
    let specs = vec![
        spec(Kind::Label, tr(T::SetHandsNote), (300, 14, 236, 70), 1001),
        spec(Kind::Bold, tr(T::SetHandsHand), (300, 96, 236, 18), 1002),
        spec(Kind::Combo, "", (300, 116, 236, 160), ID_HAND),
    ];
    form::run(
        owner,
        tr(T::SetHandsTitle),
        (548, 330),
        (12, 12, 276, 270),
        specs,
        move |ctx, event| {
            let key_at = |i: usize| with_app(|app| app.config.keys.get(i).copied()).flatten();
            match event {
                Event::Init => {
                    ctx.set_list(&rows());
                    ctx.select(Some(0));
                    let key = key_at(0);
                    ctx.fill_combo(ID_HAND, &choices(key), current_hand(key));
                }
                Event::Select(i) => {
                    let key = i.and_then(key_at);
                    ctx.fill_combo(ID_HAND, &choices(key), current_hand(key));
                    ctx.enable(ID_HAND, key.is_some());
                }
                Event::Pick(ID_HAND, choice) => {
                    let Some(key) = ctx.selected().and_then(key_at) else {
                        return;
                    };
                    let hand = match choice {
                        1 => Some(Hand::Left),
                        2 => Some(Hand::Right),
                        _ => None,
                    };
                    let notice = change(|cfg| cfg.features.hands.set(key, hand));
                    notify(ctx.hwnd, notice);
                    ctx.set_list(&rows());
                }
                _ => {}
            }
        },
    );
}

fn current_hand(key: Option<KeyId>) -> usize {
    with_app(
        |app| match key.and_then(|k| app.config.features.hands.mark(k)) {
            Some(Hand::Left) => 1,
            Some(Hand::Right) => 2,
            None => 0,
        },
    )
    .unwrap_or(0)
}

const ID_KPS: usize = 1100;
const ID_SWATCH: usize = 1101;
const ID_R: usize = 1102;
const ID_G: usize = 1103;
const ID_B: usize = 1104;
const ID_HEX: usize = 1105;
const ID_ADD: usize = 1106;
const ID_REMOVE: usize = 1107;
const ID_DEFAULTS: usize = 1108;

/// «Niveles…» del mapa de calor: KPS y color (RGB + HEX sincronizados) de cada nivel.
fn levels_dialog(owner: HWND) {
    let Some(start) = with_app(|app| app.config.features.heatmap.levels.clone()) else {
        return;
    };
    // Copia local sin ordenar mientras se escribe (escribir «1» camino de «16» no debe fundir
    // dos niveles); la configuración recibe siempre la versión ordenada.
    let levels = std::rc::Rc::new(RefCell::new(start));
    let rows = |levels: &[HeatLevel]| -> Vec<String> {
        levels
            .iter()
            .map(|l| format!("{:>4} KPS   {}", l.kps, crate::color::to_hex(l.color)))
            .collect()
    };
    let apply = |levels: &[HeatLevel]| -> Option<String> {
        let mut sorted = levels.to_vec();
        sorted.sort_by_key(|l| l.kps);
        change(|cfg| cfg.features.heatmap.levels = sorted)
    };
    let specs = vec![
        spec(Kind::Label, tr(T::SetLevelsNote), (230, 12, 306, 48), 1110),
        spec(Kind::Label, "KPS", (230, 70, 60, 18), 1111),
        spec(Kind::Number, "", (230, 90, 60, 24), ID_KPS),
        spec(Kind::Swatch, "", (300, 90, 44, 24), ID_SWATCH),
        spec(Kind::Label, "R", (230, 124, 44, 18), 1112),
        spec(Kind::Label, "G", (280, 124, 44, 18), 1113),
        spec(Kind::Label, "B", (330, 124, 44, 18), 1114),
        spec(Kind::Label, "HEX", (384, 124, 80, 18), 1115),
        spec(Kind::Number, "", (230, 144, 44, 24), ID_R),
        spec(Kind::Number, "", (280, 144, 44, 24), ID_G),
        spec(Kind::Number, "", (330, 144, 44, 24), ID_B),
        spec(Kind::Edit, "", (384, 144, 84, 24), ID_HEX),
        spec(
            Kind::Button,
            tr(T::SetLevelAdd),
            (230, 186, 150, 26),
            ID_ADD,
        ),
        spec(
            Kind::Button,
            tr(T::SetLevelRemove),
            (386, 186, 150, 26),
            ID_REMOVE,
        ),
        spec(
            Kind::Button,
            tr(T::SetLevelDefaults),
            (230, 218, 306, 26),
            ID_DEFAULTS,
        ),
    ];
    form::run(
        owner,
        tr(T::SetLevelsTitle),
        (548, 300),
        (12, 12, 206, 240),
        specs,
        move |ctx, event| {
            let fill = |ctx: &mut form::Ctx, l: Option<HeatLevel>| {
                let l = l.unwrap_or(HeatLevel { kps: 0, color: 0 });
                let (r, g, b) = crate::color::split(l.color);
                ctx.set_text(ID_KPS, &l.kps.to_string());
                ctx.set_text(ID_R, &r.to_string());
                ctx.set_text(ID_G, &g.to_string());
                ctx.set_text(ID_B, &b.to_string());
                ctx.set_text(ID_HEX, &crate::color::to_hex(l.color));
                ctx.set_color(ID_SWATCH, l.color);
            };
            let mut lv = levels.borrow_mut();
            match event {
                Event::Init => {
                    ctx.limit(ID_KPS, 4);
                    for id in [ID_R, ID_G, ID_B] {
                        ctx.limit(id, 3);
                    }
                    ctx.limit(ID_HEX, 7);
                    ctx.set_list(&rows(&lv));
                    ctx.select(Some(0));
                    fill(ctx, lv.first().copied());
                    ctx.enable(ID_ADD, lv.len() < MAX_HEAT_LEVELS);
                    ctx.enable(ID_REMOVE, lv.len() > MIN_HEAT_LEVELS);
                }
                Event::Select(i) => fill(ctx, i.and_then(|i| lv.get(i).copied())),
                Event::Change(id) => {
                    let Some(i) = ctx.selected().filter(|&i| i < lv.len()) else {
                        return;
                    };
                    let color = match id {
                        ID_KPS => {
                            let Ok(v) = ctx.text(ID_KPS).parse::<u32>() else {
                                return;
                            };
                            lv[i].kps = v.min(features::MAX_HEAT_KPS);
                            None
                        }
                        ID_HEX => crate::color::parse_hex(&ctx.text(ID_HEX)),
                        _ => crate::color::from_channels(
                            &ctx.text(ID_R),
                            &ctx.text(ID_G),
                            &ctx.text(ID_B),
                        ),
                    };
                    if let Some(rgb) = color {
                        lv[i].color = rgb;
                        let (r, g, b) = crate::color::split(rgb);
                        if id == ID_HEX {
                            ctx.set_text(ID_R, &r.to_string());
                            ctx.set_text(ID_G, &g.to_string());
                            ctx.set_text(ID_B, &b.to_string());
                        } else {
                            ctx.set_text(ID_HEX, &crate::color::to_hex(rgb));
                        }
                        ctx.set_color(ID_SWATCH, rgb);
                    }
                    let unique = {
                        let mut k: Vec<u32> = lv.iter().map(|l| l.kps).collect();
                        k.sort_unstable();
                        k.windows(2).all(|w| w[0] != w[1])
                    };
                    ctx.set_list(&rows(&lv));
                    if unique {
                        let notice = apply(&lv);
                        notify(ctx.hwnd, notice);
                    }
                }
                Event::Click(ID_ADD) if lv.len() < MAX_HEAT_LEVELS => {
                    let last = lv.iter().map(|l| l.kps).max().unwrap_or(0);
                    let color = lv.last().map_or(0xFFFFFF, |l| l.color);
                    lv.push(HeatLevel {
                        kps: (last + 8).min(features::MAX_HEAT_KPS),
                        color,
                    });
                    let n = lv.len();
                    ctx.set_list(&rows(&lv));
                    ctx.select(Some(n - 1));
                    fill(ctx, lv.last().copied());
                    let notice = apply(&lv);
                    notify(ctx.hwnd, notice);
                }
                Event::Click(ID_REMOVE) if lv.len() > MIN_HEAT_LEVELS => {
                    let Some(i) = ctx.selected().filter(|&i| i < lv.len()) else {
                        return;
                    };
                    lv.remove(i);
                    ctx.set_list(&rows(&lv));
                    let i = i.min(lv.len() - 1);
                    ctx.select(Some(i));
                    fill(ctx, lv.get(i).copied());
                    let notice = apply(&lv);
                    notify(ctx.hwnd, notice);
                }
                Event::Click(ID_DEFAULTS) => {
                    *lv = features::default_heat_levels();
                    ctx.set_list(&rows(&lv));
                    ctx.select(Some(0));
                    fill(ctx, lv.first().copied());
                    let notice = apply(&lv);
                    notify(ctx.hwnd, notice);
                }
                _ => {}
            }
            let n = lv.len();
            ctx.enable(ID_ADD, n < MAX_HEAT_LEVELS);
            ctx.enable(ID_REMOVE, n > MIN_HEAT_LEVELS);
        },
    );
}

const ID_CELL_PICK: usize = 1200;
const ID_CELL_REMOVE: usize = 1201;

/// Carpeta, nombre del perfil y (etiqueta, descripción) de cada entrada.
type CellsInfo = (PathBuf, String, Vec<(String, String)>);

/// «Imagen de cada tecla…»: elegir o quitar la imagen de cada entrada.
fn cells_dialog(owner: HWND) {
    let info = move || -> Option<CellsInfo> {
        with_app(|app| {
            let root = assets::root_for(&app.presets_dir);
            let name = app.active.name.clone();
            let dir = assets::preset_dir(&root, &name);
            let keys = app
                .config
                .keys
                .iter()
                .map(|&k| (win::key_label(k), win::input_description(k)))
                .collect();
            (dir, name, keys)
        })
    };
    let rows = move || -> Vec<String> {
        let Some((dir, name, keys)) = info() else {
            return Vec::new();
        };
        keys.iter()
            .map(|(label, desc)| {
                let file = assets::find(&dir, &assets::cell_stem(&name, label))
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .unwrap_or_else(|| tr(T::SetNone).to_owned());
                format!("{desc}  —  {file}")
            })
            .collect()
    };
    let specs = vec![
        spec(Kind::Label, tr(T::SetCellsNote), (300, 12, 236, 110), 1210),
        spec(
            Kind::Button,
            tr(T::SetChooseFile),
            (300, 130, 236, 26),
            ID_CELL_PICK,
        ),
        spec(
            Kind::Button,
            tr(T::SetRemove),
            (300, 162, 236, 26),
            ID_CELL_REMOVE,
        ),
    ];
    form::run(
        owner,
        tr(T::SetCellsTitle),
        (548, 330),
        (12, 12, 276, 270),
        specs,
        move |ctx, event| {
            let target = |i: Option<usize>| -> Option<(PathBuf, String)> {
                let (dir, name, keys) = info()?;
                let (label, _) = keys.get(i?)?;
                Some((dir, assets::cell_stem(&name, label)))
            };
            match event {
                Event::Init => {
                    ctx.set_list(&rows());
                    ctx.select(Some(0));
                }
                Event::Click(ID_CELL_PICK) => {
                    let Some((dir, stem)) = target(ctx.selected()) else {
                        return;
                    };
                    let notice = import_image(ctx.hwnd, &dir, &stem)
                        .or_else(|| change(|cfg| cfg.features.images.cells = true));
                    notify(ctx.hwnd, notice);
                    ctx.set_list(&rows());
                }
                Event::Click(ID_CELL_REMOVE) => {
                    let Some((dir, stem)) = target(ctx.selected()) else {
                        return;
                    };
                    if let Err(e) = assets::remove(&dir, &stem) {
                        notify(ctx.hwnd, Some(trf(T::SetImportError, &[&stem, &e])));
                    }
                    with_app(|app| app.fx_reload_media(true));
                    ctx.set_list(&rows());
                }
                _ => {}
            }
        },
    );
}
