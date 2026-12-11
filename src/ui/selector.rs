//! Selector de presets: aparece al iniciar el programa y desde «Cambiar de preset…».
//!
//! Tres alternativas:
//! - **A · New Config**: crea un preset nuevo con valores predeterminados y el nombre indicado.
//! - **B · Latest Config**: abre el último preset utilizado (preferencias y memoria completas).
//! - **C · Custom Config**: lista todos los presets compatibles de la carpeta, con buscador
//!   (coincidencia parcial, sin distinguir mayúsculas) e información de cada uno. La lista se
//!   actualiza sola cuando aparecen, cambian o desaparecen archivos.
//!
//! Ventana con controles estándar de Windows (Common Controls 6 mediante el manifiesto).
//! Se ejecuta con su propio bucle de mensajes modal; la ventana propietaria queda deshabilitada.
//!
//! Perfiles en uso: un perfil abierto en otra instancia (otro proceso) aparece marcado como «en
//! uso» y no se puede abrir (ni desde la lista ni con Latest Config). Se comprueba consultando su
//! bloqueo (ver `win::SingleInstance`) sin tomarlo; la comprobación definitiva es la adquisición
//! atómica del bloqueo al abrir, así que dos aperturas casi simultáneas nunca coinciden.

use crate::i18n::{tr, trf, T};
use crate::preset::{self, Catalog, Loaded, Preset, Source};
use crate::win::{self, wide};
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, DeleteObject, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, COLOR_BTNFACE,
    DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HFONT,
    OUT_DEFAULT_PRECIS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, EM_SETCUEBANNER, EM_SETSEL, ICC_LISTVIEW_CLASSES, ICC_STANDARD_CLASSES,
    INITCOMMONCONTROLSEX, LVCFMT_LEFT, LVCFMT_RIGHT, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW,
    LVIF_TEXT, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_DELETEALLITEMS, LVM_ENSUREVISIBLE,
    LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETITEMSTATE, LVM_SETITEMTEXTW, LVNI_SELECTED, LVN_ITEMACTIVATE, LVN_ITEMCHANGED,
    LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_REPORT, LVS_SHOWSELALWAYS, LVS_SINGLESEL, NMHDR,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS_NAME: &str = "KPSCounterPresetSelector";
const ID_NAME: usize = 101;
const ID_CREATE: usize = 102;
const ID_LATEST: usize = 103;
const ID_SEARCH: usize = 104;
const ID_LIST: usize = 105;
const ID_OPEN: usize = 106;
const ID_FOLDER: usize = 107;
const TIMER_REFRESH: usize = 1;
const ID_INFO: usize = 108;
/// Estilos de STATIC (winuser.h): recorte con «…» y aviso de clic.
const SS_ENDELLIPSIS: u32 = 0x4000;
const SS_NOTIFY: u32 = 0x0100;
const STN_CLICKED: u32 = 0;
/// Cada cuánto se vuelve a leer la carpeta para detectar presets nuevos o modificados (solo se
/// releen los archivos cuya fecha o tamaño cambió).
const REFRESH_MS: u32 = 1500;
/// Tamaño del área de cliente a 96 ppp (se escala con la configuración de pantalla).
const WIDTH: i32 = 520;
const HEIGHT: i32 = 422;

/// Preset elegido: ruta del archivo y contenido ya validado.
pub struct Selection {
    pub path: PathBuf,
    pub loaded: Loaded,
}

struct State {
    owner: HWND,
    dir: PathBuf,
    catalog: Catalog,
    /// Índices de `catalog.entries` mostrados (en el orden de la lista).
    visible: Vec<usize>,
    /// Preset abierto en la ventana que muestra el selector («Cambiar de preset…»).
    current: Option<PathBuf>,
    /// Rutas de los presets abiertos en alguna instancia (se actualiza periódicamente).
    busy: Vec<PathBuf>,
    name: HWND,
    search: HWND,
    list: HWND,
    latest: HWND,
    open: HWND,
    info: HWND,
    fonts: [HFONT; 2],
    result: Option<Selection>,
    done: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|c| c.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

/// `12345678` → `12 345 678`.
pub fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{202F}'); // espacio fino de no separación
        }
        out.push(c);
    }
    out
}

fn last_used(p: &Preset) -> String {
    p.memory
        .last_used_at
        .map_or_else(|| tr(T::SelNever).to_owned(), win::format_local)
}

fn window_text(hwnd: HWND) -> String {
    // SAFETY: búfer local del tamaño indicado; GetWindowTextW escribe como máximo ese tamaño.
    unsafe {
        let len = GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buf = vec![0u16; len + 1];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..n])
    }
}

fn set_text(hwnd: HWND, text: &str) {
    let w = wide(text);
    // SAFETY: cadena terminada en NUL que vive durante la llamada.
    unsafe { SetWindowTextW(hwnd, w.as_ptr()) };
}

/// Muestra el selector. Devuelve `None` si el usuario lo cierra sin elegir. `current`: preset
/// abierto en la ventana propietaria (se marca como «abierto en esta ventana»).
pub fn run(owner: HWND, dir: &Path, current: Option<&Path>) -> Option<Selection> {
    // SAFETY: inicialización de Common Controls con una estructura completa.
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&icc);
    }
    let hwnd = create_window(owner, dir, current)?;
    // SAFETY: bucle de mensajes modal del hilo de interfaz. IsDialogMessageW da navegación con
    // Tab, Intro (IDOK) y Esc (IDCANCEL). Si llega WM_QUIT se reenvía al bucle principal.
    unsafe {
        let mut msg: MSG = zeroed();
        while !with_state(|s| s.done).unwrap_or(true) {
            let r = GetMessageW(&mut msg, null_mut(), 0, 0);
            if r == 0 {
                PostQuitMessage(msg.wParam as i32);
                break;
            }
            if r == -1 {
                break;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
    }
    let state = STATE.with(|c| c.borrow_mut().take())?;
    for font in state.fonts {
        // SAFETY: fuentes propias; los controles que las usaban ya se destruyeron.
        unsafe { DeleteObject(font) };
    }
    state.result
}

/// ¿Está abierto el preset en alguna instancia? (consulta su bloqueo sin tomarlo).
fn in_use(path: &Path) -> bool {
    win::SingleInstance::is_taken(&super::instance_id(path))
}

fn create_window(owner: HWND, dir: &Path, current: Option<&Path>) -> Option<HWND> {
    let class = wide(CLASS_NAME);
    // SAFETY: registro de clase y creación de ventanas con estructuras y cadenas válidas
    // durante las llamadas.
    unsafe {
        let hinstance = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as usize as HBRUSH,
            lpszClassName: class.as_ptr(),
            // Icono personalizado (barra de título y barra de tareas). La clase se registra una
            // sola vez por proceso, así que estos iconos viven hasta el final.
            hIcon: super::tray::app_icon(GetSystemMetrics(SM_CXICON).max(32)).unwrap_or(null_mut()),
            hIconSm: super::tray::app_icon(GetSystemMetrics(SM_CXSMICON).max(16))
                .unwrap_or(null_mut()),
            ..zeroed()
        };
        if RegisterClassExW(&wc) == 0 && GetLastError() != 1410 {
            win::message_box(owner, tr(T::SelErrCreate), MB_ICONERROR);
            return None;
        }
        let dpi = GetDpiForSystem().max(96) as i32;
        let s = |v: i32| v * dpi / 96;
        let (cw, ch) = (s(WIDTH), s(HEIGHT));
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        AdjustWindowRectEx(&mut r, style, 0, 0);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let x = (GetSystemMetrics(SM_CXSCREEN) - w).max(0) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - h).max(0) / 2;
        let title = wide(&format!("KPS Counter · {}", tr(T::SelTitle)));
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            owner,
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return None;
        }

        let face = wide("Segoe UI");
        let font = |px: i32, weight: u32| {
            CreateFontW(
                -s(px),
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH as u32) | (FF_DONTCARE as u32),
                face.as_ptr(),
            )
        };
        let body = font(12, FW_NORMAL);
        let heading = font(15, FW_SEMIBOLD);
        let child = |class: &str,
                     text: &str,
                     style: u32,
                     ex: u32,
                     rect: (i32, i32, i32, i32),
                     id: usize,
                     f: HFONT| {
            let c = wide(class);
            let t = wide(text);
            let h = CreateWindowExW(
                ex,
                c.as_ptr(),
                t.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                s(rect.0),
                s(rect.1),
                s(rect.2),
                s(rect.3),
                hwnd,
                id as _,
                hinstance,
                null(),
            );
            SendMessageW(h, WM_SETFONT, f as usize, 0);
            h
        };
        let tab = WS_TABSTOP;
        let edit = ES_AUTOHSCROLL as u32 | tab;
        let group = BS_GROUPBOX as u32;
        let button = BS_PUSHBUTTON as u32 | tab;
        // Medidas en píxeles a 96 ppp: margen exterior, margen dentro de cada grupo y ancho útil.
        let (m, p) = (12, 10);
        let (gw, x0) = (WIDTH - 2 * m, m + p);
        let iw = gw - 2 * p;
        let label = 54; // «Nombre:» / «Buscar:»
        let (create_w, open_w, folder_w) = (120, 120, 112);

        child(
            "STATIC",
            tr(T::SelHeading),
            0,
            0,
            (m, 8, gw, 24),
            0,
            heading,
        );
        // A · New Config
        child(
            "BUTTON",
            tr(T::SelGroupNew),
            group,
            0,
            (m, 36, gw, 58),
            0,
            body,
        );
        child("STATIC", tr(T::SelName), 0, 0, (x0, 61, label, 20), 0, body);
        let name = child(
            "EDIT",
            "",
            edit,
            WS_EX_CLIENTEDGE,
            (x0 + label + 2, 58, iw - label - 2 - 8 - create_w, 24),
            ID_NAME,
            body,
        );
        child(
            "BUTTON",
            tr(T::SelCreate),
            button,
            0,
            (x0 + iw - create_w, 57, create_w, 26),
            ID_CREATE,
            body,
        );
        // B · Latest Config
        child(
            "BUTTON",
            tr(T::SelGroupLatest),
            group,
            0,
            (m, 100, gw, 58),
            0,
            body,
        );
        let latest = child("BUTTON", "", button, 0, (x0, 122, iw, 26), ID_LATEST, body);
        // C · Custom Config
        child(
            "BUTTON",
            tr(T::SelGroupCustom),
            group,
            0,
            (m, 164, gw, 248),
            0,
            body,
        );
        child(
            "STATIC",
            tr(T::SelSearch),
            0,
            0,
            (x0, 189, label, 20),
            0,
            body,
        );
        let search = child(
            "EDIT",
            "",
            edit,
            WS_EX_CLIENTEDGE,
            (x0 + label + 2, 186, iw - label - 2, 24),
            ID_SEARCH,
            body,
        );
        let list_style = LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | tab;
        let list = child(
            "SysListView32",
            "",
            list_style,
            WS_EX_CLIENTEDGE,
            (x0, 218, iw, 150),
            ID_LIST,
            body,
        );
        // Recuento (clic: detalle de los archivos ignorados). La carpeta se abre con su botón;
        // su ruta no se muestra.
        let info = child(
            "STATIC",
            "",
            SS_ENDELLIPSIS | SS_NOTIFY,
            0,
            (x0, 380, iw - open_w - folder_w - 16, 20),
            ID_INFO,
            body,
        );
        child(
            "BUTTON",
            tr(T::SelOpenFolder),
            button,
            0,
            (x0 + iw - open_w - 8 - folder_w, 376, folder_w, 26),
            ID_FOLDER,
            body,
        );
        let open = child(
            "BUTTON",
            tr(T::SelOpenSelected),
            button,
            0,
            (x0 + iw - open_w, 376, open_w, 26),
            ID_OPEN,
            body,
        );

        let cue = |h: HWND, text: &str| {
            let t = wide(text);
            SendMessageW(h, EM_SETCUEBANNER, 1, t.as_ptr() as isize);
        };
        cue(name, tr(T::SelNameCue));
        cue(search, tr(T::SelSearchCue));

        let ext = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
        SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, ext as isize);
        let columns: [(&str, i32, i32); 5] = [
            (tr(T::SelColName), 138, LVCFMT_LEFT),
            (tr(T::SelColPresses), 76, LVCFMT_RIGHT),
            (tr(T::SelColRecord), 74, LVCFMT_RIGHT),
            (tr(T::SelColEntries), 58, LVCFMT_RIGHT),
            (tr(T::SelColLastUsed), 104, LVCFMT_LEFT),
        ];
        for (i, (text, cx, fmt)) in columns.iter().enumerate() {
            let mut t = wide(text);
            let mut col: LVCOLUMNW = zeroed();
            col.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT;
            col.fmt = *fmt;
            col.cx = s(*cx);
            col.pszText = t.as_mut_ptr();
            SendMessageW(
                list,
                LVM_INSERTCOLUMNW,
                i,
                &col as *const LVCOLUMNW as isize,
            );
        }

        let catalog = Catalog::scan(dir);
        let state = State {
            owner,
            dir: dir.to_owned(),
            busy: catalog
                .entries
                .iter()
                .filter(|e| in_use(&e.path))
                .map(|e| e.path.clone())
                .collect(),
            catalog,
            visible: Vec::new(),
            current: current.map(Path::to_path_buf),
            name,
            search,
            list,
            latest,
            open,
            info,
            fonts: [body, heading],
            result: None,
            done: false,
        };
        STATE.with(|c| *c.borrow_mut() = Some(state));
        with_state(|st| {
            set_text(st.name, &st.suggested_name());
            st.refill();
        });

        if !owner.is_null() {
            EnableWindow(owner, 0);
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
        let has_latest = with_state(|st| st.latest_available().is_some()).unwrap_or(false);
        // El nombre sugerido queda seleccionado: al escribir se sustituye.
        SendMessageW(name, EM_SETSEL, 0, -1);
        SetFocus(if has_latest { latest } else { name });
        SetTimer(hwnd, TIMER_REFRESH, REFRESH_MS, None);
        Some(hwnd)
    }
}

impl State {
    fn is_busy(&self, path: &Path) -> bool {
        self.busy.iter().any(|p| p == path)
    }

    fn is_current(&self, path: &Path) -> bool {
        self.current
            .as_deref()
            .is_some_and(|c| super::instance_id(c) == super::instance_id(path))
    }

    /// Latest Config, si se puede abrir (no está en uso en otra instancia).
    fn latest_available(&self) -> Option<&preset::Entry> {
        self.catalog
            .latest()
            .filter(|e| !self.is_busy(&e.path) || self.is_current(&e.path))
    }

    /// Vuelve a consultar qué presets están abiertos. Devuelve `true` si algo cambió.
    fn refresh_busy(&mut self) -> bool {
        let busy: Vec<PathBuf> = self
            .catalog
            .entries
            .iter()
            .filter(|e| in_use(&e.path))
            .map(|e| e.path.clone())
            .collect();
        let changed = busy != self.busy;
        self.busy = busy;
        changed
    }

    fn suggested_name(&self) -> String {
        (self.catalog.entries.len() + 1..)
            .map(|n| format!("Config {n}"))
            .find(|n| !self.catalog.name_taken(n))
            .unwrap_or_else(|| "Config".to_owned())
    }

    fn selected_row(&self) -> Option<usize> {
        // SAFETY: mensaje de consulta a la lista propia.
        let r = unsafe {
            SendMessageW(
                self.list,
                LVM_GETNEXTITEM,
                usize::MAX,
                LVNI_SELECTED as isize,
            )
        };
        usize::try_from(r).ok().filter(|&r| r < self.visible.len())
    }

    fn selected_path(&self) -> Option<PathBuf> {
        self.selected_row()
            .map(|row| self.catalog.entries[self.visible[row]].path.clone())
    }

    /// Reconstruye la lista según el texto de búsqueda, conservando la selección.
    fn refill(&mut self) {
        let keep = self.selected_path();
        let query = window_text(self.search);
        self.visible = self.catalog.search(&query);
        // SAFETY: mensajes a la lista propia; los textos viven durante cada llamada.
        unsafe {
            SendMessageW(self.list, LVM_DELETEALLITEMS, 0, 0);
            for (row, &idx) in self.visible.iter().enumerate() {
                let e = &self.catalog.entries[idx];
                let p = &e.preset;
                let mut name = p.name.clone();
                if e.source != Source::Main {
                    name.push_str(tr(T::SelRecovered));
                }
                if self.is_current(&e.path) {
                    name.push_str(tr(T::SelOpenHere));
                } else if self.is_busy(&e.path) {
                    name.push_str(tr(T::SelInUse));
                }
                let cells = [
                    name,
                    group_thousands(p.memory.total_presses),
                    p.memory.max_kps.to_string(),
                    p.config.keys.len().to_string(),
                    last_used(p),
                ];
                for (col, text) in cells.iter().enumerate() {
                    let mut t = wide(text);
                    let mut item: LVITEMW = zeroed();
                    item.mask = LVIF_TEXT;
                    item.iItem = row as i32;
                    item.iSubItem = col as i32;
                    item.pszText = t.as_mut_ptr();
                    let ptr = &item as *const LVITEMW as isize;
                    if col == 0 {
                        SendMessageW(self.list, LVM_INSERTITEMW, 0, ptr);
                    } else {
                        SendMessageW(self.list, LVM_SETITEMTEXTW, row, ptr);
                    }
                }
            }
            if let Some(row) = keep.and_then(|k| {
                self.visible
                    .iter()
                    .position(|&i| self.catalog.entries[i].path == k)
            }) {
                let mut item: LVITEMW = zeroed();
                item.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
                item.state = LVIS_SELECTED | LVIS_FOCUSED;
                SendMessageW(
                    self.list,
                    LVM_SETITEMSTATE,
                    row,
                    &item as *const LVITEMW as isize,
                );
                SendMessageW(self.list, LVM_ENSUREVISIBLE, row, 0);
            }
        }
        self.update_labels();
    }

    fn update_labels(&self) {
        let latest = self.catalog.latest();
        let text = match latest {
            Some(e) if self.is_busy(&e.path) && !self.is_current(&e.path) => {
                trf(T::SelLatestInUse, &[&e.preset.name])
            }
            Some(e) => trf(
                T::SelLatestButton,
                &[
                    &e.preset.name,
                    &last_used(&e.preset),
                    &group_thousands(e.preset.memory.total_presses),
                ],
            ),
            None => tr(T::SelNoLatest).to_owned(),
        };
        set_text(self.latest, &text.replace('&', "&&"));
        let n = self.catalog.entries.len();
        let mut info = trf(T::SelCount, &[&self.visible.len(), &n]);
        match self.catalog.rejected.len() {
            0 => {}
            k => info.push_str(&trf(T::SelIgnored, &[&k])),
        }
        set_text(self.info, &info);
        // Un preset en uso en otra instancia no se puede abrir.
        let selectable = self
            .selected_path()
            .is_some_and(|p| !self.is_busy(&p) || self.is_current(&p));
        // SAFETY: habilitar/deshabilitar controles propios.
        unsafe {
            EnableWindow(self.latest, i32::from(self.latest_available().is_some()));
            EnableWindow(self.open, i32::from(selectable));
        }
    }
}

enum Action {
    None,
    Create(String),
    Open(Option<PathBuf>),
    Close,
    Folder(PathBuf),
    Info(String),
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            let action = with_state(|s| match (id, code) {
                (ID_SEARCH, EN_CHANGE) => {
                    s.refill();
                    Action::None
                }
                (ID_CREATE, _) => Action::Create(window_text(s.name)),
                (ID_LATEST, _) => Action::Open(s.latest_available().map(|e| e.path.clone())),
                (ID_OPEN, _) => Action::Open(s.selected_path()),
                (ID_FOLDER, _) => Action::Folder(s.dir.clone()),
                (ID_INFO, STN_CLICKED) if !s.catalog.rejected.is_empty() => {
                    let lines: Vec<String> = s
                        .catalog
                        .rejected
                        .iter()
                        .map(|r| {
                            let file = r.path.file_name().unwrap_or_default().to_string_lossy();
                            format!("• {file}: {}", r.reason)
                        })
                        .collect();
                    Action::Info(trf(T::SelIgnoredDetail, &[&lines.join("\n")]))
                }
                (i, _) if i == IDOK as usize => {
                    let focus = GetFocus();
                    if focus == s.name {
                        Action::Create(window_text(s.name))
                    } else if focus == s.latest {
                        Action::Open(s.latest_available().map(|e| e.path.clone()))
                    } else {
                        Action::Open(s.selected_path())
                    }
                }
                (i, _) if i == IDCANCEL as usize => Action::Close,
                _ => Action::None,
            })
            .unwrap_or(Action::None);
            perform(hwnd, action);
            0
        }
        WM_NOTIFY => {
            let nm = &*(lparam as *const NMHDR);
            if nm.idFrom == ID_LIST {
                if nm.code == LVN_ITEMACTIVATE {
                    let path = with_state(|s| s.selected_path()).flatten();
                    perform(hwnd, Action::Open(path));
                } else if nm.code == LVN_ITEMCHANGED {
                    with_state(|s| s.update_labels());
                }
            }
            0
        }
        WM_TIMER if wparam == TIMER_REFRESH => {
            with_state(|s| {
                // Presets nuevos o modificados, o instancias que se abrieron o cerraron.
                let files = s.catalog.refresh();
                if s.refresh_busy() || files {
                    s.refill();
                }
            });
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_REFRESH);
            if let Some(owner) = with_state(|s| {
                s.done = true;
                s.owner
            }) {
                if !owner.is_null() {
                    EnableWindow(owner, 1);
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Ejecuta la acción fuera de cualquier préstamo del estado (los cuadros de mensaje son modales).
fn perform(hwnd: HWND, action: Action) {
    match action {
        Action::None => {}
        Action::Info(text) => win::message_box(hwnd, &text, MB_ICONINFORMATION),
        Action::Close => {
            // SAFETY: ventana propia, destruida fuera de cualquier préstamo.
            unsafe { DestroyWindow(hwnd) };
        }
        Action::Folder(dir) => {
            let (op, path) = (wide("open"), wide(&dir.to_string_lossy()));
            // SAFETY: cadenas terminadas en NUL; abre la carpeta en el Explorador.
            unsafe {
                ShellExecuteW(
                    hwnd,
                    op.as_ptr(),
                    path.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                )
            };
        }
        Action::Create(name) => {
            let name = name.trim().to_owned();
            let check = with_state(|s| (s.dir.clone(), s.catalog.name_taken(&name)));
            let Some((dir, taken)) = check else { return };
            if name.is_empty() {
                win::message_box(hwnd, tr(T::SelNeedName), MB_ICONINFORMATION);
                return;
            }
            if taken {
                win::message_box(hwnd, &trf(T::SelNameTaken, &[&name]), MB_ICONINFORMATION);
                return;
            }
            let preset = Preset::new(&name, preset::now_unix());
            match preset::create_preset(&dir, &preset) {
                Ok(path) => finish(
                    hwnd,
                    path,
                    Loaded {
                        preset,
                        warnings: Vec::new(),
                        source: Source::Main,
                        schema: preset::SCHEMA_VERSION,
                    },
                ),
                Err(e) => win::message_box(hwnd, &trf(T::SelErrCreatePreset, &[&e]), MB_ICONERROR),
            }
        }
        Action::Open(None) => {
            win::message_box(hwnd, tr(T::SelPickOne), MB_ICONINFORMATION);
        }
        // Abierto en otra instancia: nunca se abre (ni se lee para usarlo) desde aquí.
        Action::Open(Some(path))
            if with_state(|s| s.is_busy(&path) && !s.is_current(&path)).unwrap_or(false) =>
        {
            let name = with_state(|s| {
                s.catalog
                    .entries
                    .iter()
                    .find(|e| e.path == path)
                    .map(|e| e.preset.name.clone())
            })
            .flatten()
            .unwrap_or_default();
            win::message_box(hwnd, &trf(T::PresetInUse, &[&name]), MB_ICONINFORMATION);
        }
        Action::Open(Some(path)) => match preset::open_preset(&path) {
            Ok(loaded) => {
                if !loaded.warnings.is_empty() {
                    let mut text = trf(
                        T::SelOpenedWithFixes,
                        &[
                            &loaded.preset.name,
                            &loaded
                                .warnings
                                .iter()
                                .take(12)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join("\n• "),
                        ],
                    );
                    if loaded.warnings.len() > 12 {
                        text.push_str(&trf(T::SelMoreWarnings, &[&(loaded.warnings.len() - 12)]));
                    }
                    win::message_box(hwnd, &text, MB_ICONWARNING);
                }
                finish(hwnd, path, loaded);
            }
            Err(e) => {
                win::message_box(
                    hwnd,
                    &trf(T::ErrOpenPreset, &[&path.display(), &e]),
                    MB_ICONERROR,
                );
                with_state(|s| {
                    s.catalog.refresh();
                    s.refill();
                });
            }
        },
    }
}

fn finish(hwnd: HWND, path: PathBuf, loaded: Loaded) {
    with_state(|s| s.result = Some(Selection { path, loaded }));
    // SAFETY: ventana propia, destruida fuera de cualquier préstamo.
    unsafe { DestroyWindow(hwnd) };
}

#[cfg(test)]
mod tests {
    use super::group_thousands;

    #[test]
    fn thousands_grouping() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(group_thousands(1000), "1\u{202F}000");
        assert_eq!(group_thousands(12_345_678), "12\u{202F}345\u{202F}678");
    }
}
