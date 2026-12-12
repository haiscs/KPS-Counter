//! Menú contextual (clic derecho en la ventana o en el icono de la bandeja), menú de una entrada
//! en modo «Organizar» y menú de una pestaña. Todos los textos salen del catálogo de idiomas.

use crate::config::Config;
use crate::engine::MAX_KEYS;
use crate::i18n::{tr, trf, T};
use crate::keys::{KeyId, Wheel};
use crate::mouse::RAW_INPUT_BUTTONS;
use crate::tabs::MAX_TABS;
use crate::win::wide;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuRadioItem, CreatePopupMenu, DestroyMenu, HMENU, MF_BYCOMMAND, MF_CHECKED,
    MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING,
};

pub const CMD_TOGGLE_VISIBLE: u32 = 100;
pub const CMD_ADD_KEY: u32 = 101;
pub const CMD_RESET_KEYS: u32 = 102;
pub const CMD_CANCEL_BIND: u32 = 103;
pub const CMD_COMPACT: u32 = 110;
pub const CMD_BORDERLESS: u32 = 111;
pub const CMD_TOPMOST: u32 = 112;
pub const CMD_TRANSPARENT: u32 = 113;
pub const CMD_CLICK_THROUGH: u32 = 114;
pub const CMD_OPACITY_BASE: u32 = 120;
pub const CMD_BG_COLOR: u32 = 140;
pub const CMD_TEXT_COLOR: u32 = 141;
pub const CMD_ACCENT_COLOR: u32 = 142;
pub const CMD_HOTKEY: u32 = 150;
pub const CMD_RESET_STATS: u32 = 160;
pub const CMD_RESET_CONFIG: u32 = 161;
pub const CMD_SWITCH_PRESET: u32 = 170;
pub const CMD_SHOW_HISTORY: u32 = 171;
pub const CMD_SHOW_SESSION: u32 = 172;
pub const CMD_CLEAR_MEMORY: u32 = 173;
pub const CMD_STATS_INDEPENDENT: u32 = 176;
pub const CMD_STATS_SHARED: u32 = 177;
pub const CMD_AUTOSTART: u32 = 180;
pub const CMD_AUTOSAVE_OFF: u32 = 181;
pub const CMD_AUTOSAVE_INTERVAL: u32 = 182;
pub const CMD_AUTOSAVE_PER_PRESS: u32 = 183;
pub const CMD_ALWAYS_HIDE: u32 = 184;
pub const CMD_KPS_DECIMALS: u32 = 185;
/// + número de decimales (1–3).
pub const CMD_KPS_DECIMALS_BASE: u32 = 185;
pub const CMD_NEW_INSTANCE: u32 = 190;
pub const CMD_OPEN_SETTINGS: u32 = 191;
pub const CMD_TAP_TEST: u32 = 192;
pub const CMD_TAP_CANCEL: u32 = 193;
pub const CMD_HISTORY_WINDOW: u32 = 194;
pub const CMD_RESET_HOTKEY_BIND: u32 = 195;
pub const CMD_RENAME_PRESET: u32 = 196;
pub const CMD_EXIT: u32 = 199;
/// + índice de la entrada en la lista completa de la instancia.
pub const CMD_KEY_CHANGE_BASE: u32 = 200;
pub const CMD_KEY_REMOVE_BASE: u32 = 300;
/// + número de botón (1–5).
pub const CMD_ADD_MOUSE_BASE: u32 = 400;
/// + sentido de la rueda (1 arriba, 2 abajo, 3 izquierda, 4 derecha).
pub const CMD_ADD_WHEEL_BASE: u32 = 410;
pub const CMD_EDIT_LAYOUT: u32 = 420;
pub const CMD_LAYOUT_ROWS: u32 = 421;
pub const CMD_LAYOUT_COLUMNS: u32 = 422;
pub const CMD_LAYOUT_ONE_LINE: u32 = 423;
pub const CMD_LAYOUT_ONE_PER_LINE: u32 = 424;
pub const CMD_SPACING_FULL: u32 = 425;
pub const CMD_SPACING_HALF: u32 = 426;
pub const CMD_SPACING_QUARTER: u32 = 427;
/// Añadir una entrada en la celda vacía donde se hizo clic derecho (modo «Organizar»).
pub const CMD_ADD_HERE: u32 = 430;
/// + índice de la entrada: moverla a una línea nueva (menú de una celda en modo organizar).
pub const CMD_CELL_NEW_LINE_BASE: u32 = 500;
pub const CMD_TAB_NEW: u32 = 600;
/// + índice de pestaña.
pub const CMD_TAB_RENAME_BASE: u32 = 610;
pub const CMD_TAB_DELETE_BASE: u32 = 650;
pub const CMD_TAB_SELECT_BASE: u32 = 700;
pub const CMD_TAB_LEFT_BASE: u32 = 750;
pub const CMD_TAB_RIGHT_BASE: u32 = 800;
/// + índice del idioma en `Lang::ALL`.
pub const CMD_LANG_BASE: u32 = 900;
/// + índice en `MinimizeAction::ALL` / `CloseAction::ALL`.
pub const CMD_MINIMIZE_BASE: u32 = 930;
pub const CMD_CLOSE_BASE: u32 = 940;
/// + índice de la entrada × `MAX_TABS` + pestaña de destino.
pub const CMD_MOVE_TO_TAB_BASE: u32 = 1000;

pub const OPACITY_STEPS: [u8; 9] = [100, 90, 80, 70, 60, 50, 40, 30, 20];

/// Menú emergente; se destruye (con sus submenús) al salir de ámbito.
pub struct PopupMenu(HMENU);

impl PopupMenu {
    fn new() -> PopupMenu {
        // SAFETY: crea un menú vacío; la propiedad pasa a PopupMenu.
        PopupMenu(unsafe { CreatePopupMenu() })
    }

    pub fn handle(&self) -> HMENU {
        self.0
    }

    fn item(&self, id: u32, text: &str, checked: bool, enabled: bool) {
        let mut flags = MF_STRING;
        if checked {
            flags |= MF_CHECKED;
        }
        if !enabled {
            flags |= MF_GRAYED;
        }
        let text = wide(&text.replace('&', "&&"));
        // SAFETY: menú válido; cadena terminada en NUL (el menú copia el texto).
        unsafe { AppendMenuW(self.0, flags, id as usize, text.as_ptr()) };
    }

    /// Marca `checked` como la opción elegida (con un punto) del grupo `first..=last`.
    fn radio(&self, first: u32, last: u32, checked: u32) {
        // SAFETY: menú válido; los elementos se añadieron antes con esos identificadores.
        unsafe { CheckMenuRadioItem(self.0, first, last, checked, MF_BYCOMMAND) };
    }

    fn separator(&self) {
        // SAFETY: menú válido; los separadores no llevan texto.
        unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, std::ptr::null()) };
    }

    /// Inserta un submenú; el menú padre pasa a ser su propietario.
    fn submenu(&self, text: &str, sub: PopupMenu) {
        let text = wide(&text.replace('&', "&&"));
        // SAFETY: ambos menús válidos. Tras insertarlo, DestroyMenu del padre destruye el
        // submenú, así que se renuncia a su Drop con `forget`.
        unsafe { AppendMenuW(self.0, MF_POPUP, sub.0 as usize, text.as_ptr()) };
        std::mem::forget(sub);
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: menú propio, destruido una sola vez.
            unsafe { DestroyMenu(self.0) };
        }
    }
}

pub struct MenuState<'a> {
    pub config: &'a Config,
    /// Descripción de cada entrada de la instancia («KEY: Z», «MOUSE: MB4 (side 1)»), en el orden
    /// de `config.keys`.
    pub labels: &'a [String],
    pub edit: bool,
    /// Información sobre los ratones conectados (botones declarados).
    pub mouse_info: &'a str,
    pub visible: bool,
    pub binding: bool,
    pub capture_ok: bool,
    pub hotkey: &'a str,
    pub hotkey_ok: bool,
    pub preset_name: &'a str,
    /// Resumen de la memoria histórica (líneas informativas, no seleccionables).
    pub memory_summary: &'a [String],
    /// Hay una prueba de tapping en marcha (o su resultado en pantalla).
    pub tap_active: bool,
}

/// Submenú «Mover a la pestaña ▸» de una entrada (`flat`: índice en `config.keys`).
fn move_to_tab_menu(cfg: &Config, flat: usize) -> Option<PopupMenu> {
    if cfg.tabs.len() < 2 {
        return None;
    }
    let current = cfg.keys.get(flat).and_then(|&k| cfg.tab_of(k));
    let sub = PopupMenu::new();
    for (t, tab) in cfg.tabs.iter().enumerate() {
        sub.item(
            CMD_MOVE_TO_TAB_BASE + (flat * MAX_TABS + t) as u32,
            &tab.name,
            current == Some(t),
            current != Some(t),
        );
    }
    Some(sub)
}

pub fn build(s: &MenuState) -> PopupMenu {
    let cfg = s.config;
    let menu = PopupMenu::new();
    menu.item(0, &trf(T::MenuPreset, &[&s.preset_name]), false, false);
    menu.item(
        CMD_SWITCH_PRESET,
        tr(T::MenuSwitchPreset),
        false,
        !s.binding,
    );
    menu.item(
        CMD_RENAME_PRESET,
        tr(T::MenuRenamePreset),
        false,
        !s.binding,
    );
    menu.item(CMD_NEW_INSTANCE, tr(T::MenuNewInstance), false, true);
    menu.separator();
    let toggle = tr(if s.visible { T::MenuHide } else { T::MenuShow });
    let toggle = if s.hotkey_ok {
        format!("{toggle}\t{}", s.hotkey)
    } else {
        toggle.to_owned()
    };
    menu.item(CMD_TOGGLE_VISIBLE, &toggle, false, true);
    if s.binding {
        menu.item(CMD_CANCEL_BIND, tr(T::MenuCancelBind), false, true);
    }
    menu.separator();

    // --- Entradas (de todas las pestañas, agrupadas por pestaña) ---
    let keys = PopupMenu::new();
    let can_bind = s.capture_ok && !s.binding;
    let room = cfg.keys.len() < MAX_KEYS;
    let active_name = cfg.tabs.get(cfg.active_tab).map_or("", |t| t.name.as_str());
    let add_key = if cfg.tabs.len() >= 2 {
        trf(T::MenuAddKeyToTab, &[&active_name])
    } else {
        tr(T::MenuAddKey).to_owned()
    };
    keys.item(CMD_ADD_KEY, &add_key, false, can_bind && room);
    let buttons = PopupMenu::new();
    for n in 1..=RAW_INPUT_BUTTONS {
        let Some(key) = KeyId::mouse_button(n) else {
            continue;
        };
        let present = cfg.keys.contains(&key);
        let text = key.mouse_description().unwrap_or_default();
        buttons.item(
            CMD_ADD_MOUSE_BASE + u32::from(n),
            &text,
            present,
            room && !present,
        );
    }
    buttons.separator();
    buttons.item(0, s.mouse_info, false, false);
    keys.submenu(tr(T::MenuAddMouseButton), buttons);
    let wheel = PopupMenu::new();
    for w in Wheel::ALL {
        let key = KeyId::wheel(w);
        let present = cfg.keys.contains(&key);
        let text = key.mouse_description().unwrap_or_default();
        wheel.item(
            CMD_ADD_WHEEL_BASE + w as u32,
            &text,
            present,
            room && !present,
        );
    }
    keys.submenu(tr(T::MenuAddWheel), wheel);
    for (t, tab) in cfg.tabs.iter().enumerate() {
        let range = cfg.tab_key_range(t);
        if cfg.tabs.len() >= 2 {
            keys.separator();
            keys.item(0, &trf(T::MenuTabHeader, &[&tab.name]), false, false);
        } else if !range.is_empty() {
            keys.separator();
        }
        for flat in range {
            let label = s.labels.get(flat).map_or("", String::as_str);
            let sub = PopupMenu::new();
            let is_key = cfg.keys.get(flat).is_some_and(|k| k.is_keyboard());
            sub.item(
                CMD_KEY_CHANGE_BASE + flat as u32,
                tr(T::MenuChangeKey),
                false,
                can_bind && is_key,
            );
            if let Some(m) = move_to_tab_menu(cfg, flat) {
                sub.submenu(tr(T::MenuMoveToTab), m);
            }
            sub.item(
                CMD_KEY_REMOVE_BASE + flat as u32,
                tr(T::MenuRemove),
                false,
                true,
            );
            keys.submenu(&format!("{}. {label}", flat + 1), sub);
        }
    }
    keys.separator();
    keys.item(CMD_RESET_KEYS, tr(T::MenuResetKeys), false, true);
    menu.submenu(tr(T::MenuEntries), keys);

    // --- Pestañas ---
    let tabs = PopupMenu::new();
    tabs.item(
        CMD_TAB_NEW,
        tr(T::MenuTabNew),
        false,
        cfg.tabs.len() < MAX_TABS,
    );
    tabs.separator();
    for (t, tab) in cfg.tabs.iter().enumerate() {
        tabs.item(
            CMD_TAB_SELECT_BASE + t as u32,
            &trf(T::MenuTabItem, &[&tab.name, &cfg.tab_key_range(t).len()]),
            t == cfg.active_tab,
            true,
        );
    }
    tabs.separator();
    let a = cfg.active_tab as u32;
    tabs.item(
        CMD_TAB_RENAME_BASE + a,
        &trf(T::MenuTabRename, &[&active_name]),
        false,
        true,
    );
    tabs.item(
        CMD_TAB_LEFT_BASE + a,
        tr(T::MenuTabLeft),
        false,
        cfg.active_tab > 0,
    );
    tabs.item(
        CMD_TAB_RIGHT_BASE + a,
        tr(T::MenuTabRight),
        false,
        cfg.active_tab + 1 < cfg.tabs.len(),
    );
    tabs.item(
        CMD_TAB_DELETE_BASE + a,
        &trf(T::MenuTabDelete, &[&active_name]),
        false,
        cfg.tabs.len() > 1,
    );
    menu.submenu(tr(T::MenuTabs), tabs);

    // --- Organizar (la pestaña visible) ---
    let (view_keys, view_lines) = cfg.view(cfg.active_tab);
    let arrange = PopupMenu::new();
    arrange.item(
        CMD_EDIT_LAYOUT,
        tr(T::MenuArrange),
        s.edit,
        !s.binding && (!view_keys.is_empty() || cfg.tabs.len() >= 2),
    );
    // Paso al mover y estirar entradas: casilla entera, 1/2 o 1/4 (opciones excluyentes).
    let spacing = [
        (
            CMD_SPACING_FULL,
            T::MenuSpacingFull,
            crate::layout::Spacing::Full,
        ),
        (
            CMD_SPACING_HALF,
            T::MenuSpacingHalf,
            crate::layout::Spacing::Half,
        ),
        (
            CMD_SPACING_QUARTER,
            T::MenuSpacingQuarter,
            crate::layout::Spacing::Quarter,
        ),
    ];
    for (id, text, _) in spacing {
        arrange.item(id, tr(text), false, true);
    }
    if let Some(&(id, _, _)) = spacing.iter().find(|s| s.2 == cfg.spacing) {
        arrange.radio(CMD_SPACING_FULL, CMD_SPACING_QUARTER, id);
    }
    arrange.separator();
    arrange.item(CMD_LAYOUT_ROWS, tr(T::MenuRows), !cfg.vertical, true);
    arrange.item(CMD_LAYOUT_COLUMNS, tr(T::MenuColumns), cfg.vertical, true);
    arrange.separator();
    arrange.item(
        CMD_LAYOUT_ONE_LINE,
        tr(T::MenuOneLine),
        view_lines.len() == 1,
        !view_keys.is_empty(),
    );
    arrange.item(
        CMD_LAYOUT_ONE_PER_LINE,
        tr(T::MenuOnePerLine),
        view_lines.len() > 1 && view_lines.iter().all(|&n| n == 1),
        !view_keys.is_empty(),
    );
    menu.submenu(tr(T::MenuOrganize), arrange);

    // Estadísticas: resumen de la memoria y las dos acciones más usadas. El resto de opciones
    // (ámbito, qué se muestra, decimales…) está en la ventana «Open Settings».
    let stats = PopupMenu::new();
    for line in s.memory_summary {
        stats.item(0, line, false, false);
    }
    stats.separator();
    stats.item(CMD_HISTORY_WINDOW, tr(T::MenuHistoryWindow), false, true);
    stats.separator();
    stats.item(CMD_RESET_STATS, tr(T::MenuResetSession), false, true);
    stats.item(CMD_CLEAR_MEMORY, tr(T::MenuClearMemory), false, true);
    menu.submenu(tr(T::MenuStatistics), stats);
    if s.tap_active {
        menu.item(CMD_TAP_CANCEL, tr(T::MenuTapCancel), false, true);
    } else {
        menu.item(
            CMD_TAP_TEST,
            tr(T::MenuTapTest),
            false,
            s.capture_ok && !s.binding,
        );
    }
    menu.separator();
    menu.item(CMD_OPEN_SETTINGS, tr(T::MenuOpenSettings), false, true);
    menu.separator();
    menu.item(CMD_EXIT, tr(T::MenuExit), false, true);
    menu
}

/// Menú de una entrada en modo «Organizar entradas» (clic derecho sobre ella). `index`: índice
/// en la lista completa de la instancia.
pub fn build_cell(
    cfg: &Config,
    label: &str,
    index: usize,
    is_key: bool,
    can_bind: bool,
) -> PopupMenu {
    let menu = PopupMenu::new();
    menu.item(0, label, false, false);
    menu.separator();
    menu.item(
        CMD_CELL_NEW_LINE_BASE + index as u32,
        tr(T::MenuNewLine),
        false,
        true,
    );
    if let Some(m) = move_to_tab_menu(cfg, index) {
        menu.submenu(tr(T::MenuMoveToTab), m);
    }
    menu.item(
        CMD_KEY_CHANGE_BASE + index as u32,
        tr(T::MenuChangeKey),
        false,
        is_key && can_bind,
    );
    menu.item(
        CMD_KEY_REMOVE_BASE + index as u32,
        tr(T::MenuRemove),
        false,
        true,
    );
    menu.separator();
    menu.item(CMD_EDIT_LAYOUT, tr(T::MenuFinishArranging), false, true);
    menu
}

/// Menú de una celda vacía de la cuadrícula en modo «Organizar» (clic derecho sobre ella).
pub fn build_empty_cell(can_bind: bool) -> PopupMenu {
    let menu = PopupMenu::new();
    menu.item(CMD_ADD_HERE, tr(T::MenuAddHere), false, can_bind);
    menu.separator();
    menu.item(CMD_EDIT_LAYOUT, tr(T::MenuFinishArranging), false, true);
    menu
}

/// Menú de una pestaña (clic derecho sobre su cabecera).
pub fn build_tab(cfg: &Config, t: usize) -> PopupMenu {
    let menu = PopupMenu::new();
    let name = cfg.tabs.get(t).map_or("", |x| x.name.as_str());
    menu.item(0, name, false, false);
    menu.separator();
    if t != cfg.active_tab {
        menu.item(
            CMD_TAB_SELECT_BASE + t as u32,
            tr(T::MenuTabOpen),
            false,
            true,
        );
    }
    menu.item(
        CMD_TAB_RENAME_BASE + t as u32,
        tr(T::MenuTabRenameShort),
        false,
        true,
    );
    menu.item(
        CMD_TAB_NEW,
        tr(T::MenuTabNew),
        false,
        cfg.tabs.len() < MAX_TABS,
    );
    menu.item(
        CMD_TAB_LEFT_BASE + t as u32,
        tr(T::MenuTabLeft),
        false,
        t > 0,
    );
    menu.item(
        CMD_TAB_RIGHT_BASE + t as u32,
        tr(T::MenuTabRight),
        false,
        t + 1 < cfg.tabs.len(),
    );
    menu.separator();
    menu.item(
        CMD_TAB_DELETE_BASE + t as u32,
        tr(T::MenuTabDeleteShort),
        false,
        cfg.tabs.len() > 1,
    );
    menu
}
