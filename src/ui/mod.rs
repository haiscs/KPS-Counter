//! Interfaz gráfica nativa Win32 + GDI.
//!
//! Se eligió Win32/GDI en lugar de un framework (egui, iced, Electron...) porque:
//! - No crea un contexto OpenGL/Direct3D: no compite con el juego por la GPU.
//! - Consume ~1–3 MB de RAM privada y 0 % de CPU en reposo.
//! - Las funciones de overlay (siempre visible, opacidad, color clave, click-through, sin bordes)
//!   son estilos nativos de ventana (`WS_EX_LAYERED`, `WS_EX_TRANSPARENT`, `HWND_TOPMOST`).
//!
//! Repintado guiado por eventos: la ventana se repinta solo cuando el hilo de captura avisa de un
//! cambio o cuando una pulsación sale de la ventana de 1 s (un temporizador de un solo disparo
//! programado exactamente para ese instante). Sin pulsaciones recientes no hay ningún trabajo.
//!
//! El estado vive en un `thread_local` con `RefCell`. Las llamadas que ejecutan bucles modales
//! (menús, diálogos, cuadros de mensaje, mover/redimensionar) se hacen sin préstamo activo; si
//! llegase un mensaje reentrante con el estado prestado, se delega en `DefWindowProcW`.
//!
//! Organización: este módulo define el estado (`App`) y crea la ventana; cada responsabilidad
//! vive en su propio archivo:
//! - `window`: procedimiento de ventana (mensajes de Windows, ratón, zonas de la ventana).
//! - `commands`: menús y órdenes (menú contextual, asignación de teclas, colores, idioma).
//! - `arrange`: organizar entradas y pestañas (geometría, arrastrar y soltar).
//! - `profile`: perfil activo y guardado (normal y por pulsación), cambio de perfil.
//! - `view`: pintado, estilos de ventana, visibilidad y funciones en tiempo de ejecución.
//! - `settings`: ventana «Open Settings» (todas las preferencias, aplicadas al momento).
//! - `features`: funciones de la 2.0.0 en el overlay (gráfica, mapa de calor, tapping, imágenes,
//!   OBS, cambio automático de perfil…); `history`: ventana de historial con gráficas y CSV;
//!   `form`: formulario genérico de lista + controles.
//! - `render`, `menu`, `selector`, `prompt`, `interval`, `tray`: dibujo GDI, construcción de
//!   menús, selector de perfiles, cuadros de texto, diálogo de intervalo e icono de la bandeja.

mod arrange;
mod commands;
mod entries;
mod features;
mod form;
mod history;
mod interval;
mod menu;
mod profile;
mod prompt;
mod render;
mod selector;
mod settings;
mod tray;
mod updates;
mod view;
mod window;

pub use selector::Selection;

use crate::capture::{BindKind, BindResult, Callbacks, Capture, Command, Shared};
use crate::config::{AutosaveMode, Config, WindowGeometry};
use crate::engine::{format_kps, FractionalKps, Snapshot, MAX_KEYS};
use crate::i18n::{tr, trf, T};
use crate::keys::{Device, KeyId, Wheel};
use crate::layout::{self, Target};
use crate::preset::{self, Health, Preset, PressContext, PressSink, ProfileRun, Saver};
use crate::stats::Ledger;
use crate::ticker::{post_once, Ticker};
use crate::win::{self, wide, wide_no_nul, LockError, SingleInstance};
use commands::*;
use menu::*;
use render::{DragView, Renderer, Status, View};
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use window::*;
use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetDC, GetMonitorInfoW, InvalidateRect, MonitorFromRect,
    MonitorFromWindow, ReleaseDC, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL, PAINTSTRUCT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::{
    ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, RegisterHotKey, ReleaseCapture, SetCapture, UnregisterHotKey, MOD_NOREPEAT,
    VK_ESCAPE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS_NAME: &str = "KPSCounterOverlay";
const WM_APP_UPDATE: u32 = WM_APP + 1;
const WM_APP_BIND: u32 = WM_APP + 2;
const WM_APP_TRAY: u32 = WM_APP + 3;
/// El temporizador de 1 ms cambió el KPS con decimales mostrado: hay que repintar.
const WM_APP_TICK: u32 = WM_APP + 4;
/// Venció el intervalo de autoguardado.
const WM_APP_AUTOSAVE: u32 = WM_APP + 5;
/// Periodo de actualización del KPS con decimales (1000 Hz).
const PRECISION_PERIOD: Duration = Duration::from_millis(1);
const TIMER_DECAY: usize = 1;
const TIMER_FRAME: usize = 2;
const TIMER_SAVE: usize = 3;
/// Fotograma en memoria para OBS con la ventana oculta o minimizada (4–6: ver `features`).
const TIMER_OFFSCREEN: usize = 7;
/// Guardado periódico de la memoria del preset (solo si cambió algo). Un cierre inesperado
/// pierde como mucho las pulsaciones de este intervalo; un cierre normal no pierde ninguna.
const SAVE_INTERVAL_MS: u32 = 30_000;
const HOTKEY_ID: i32 = 1;
/// Intervalo mínimo entre fotogramas. En una ráfaga (cientos de eventos por segundo) repintar con
/// cada evento gastaría CPU sin ningún beneficio visible; con este límite la interfaz se actualiza
/// como máximo ~60–100 veces por segundo. La primera pulsación tras una pausa se dibuja al
/// instante. El conteo no se ve afectado: el motor KPS es independiente del repintado.
const MIN_FRAME: Duration = Duration::from_millis(10);
const BASE_WIDTH: i32 = 380;
const BASE_HEIGHT: i32 = 210;
/// Tamaño mínimo legible de una celda (a 96 ppp). Si una distribución lo deja por debajo, la
/// ventana crece lo necesario (ver `App::ensure_room`).
const MIN_CELL_W: i32 = 40;
const MIN_CELL_H: i32 = 30;

/// Identificador del mensaje «TaskbarCreated» (el Explorador se reinició: hay que volver a añadir
/// el icono de la bandeja).
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(u32::MAX);

/// Salida para OBS activa: con la ventana oculta o minimizada se sigue dibujando, en memoria.
static OBS_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Ya hay un fotograma en memoria programado (`TIMER_OFFSCREEN`): no se reinicia el temporizador,
/// o una ráfaga de pulsaciones lo retrasaría sin fin.
static OFFSCREEN_PENDING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Eq)]
enum BindTarget {
    AddKey,
    /// Añadir en el hueco elegido (x, y en cuartos; ver [`layout::Place`]) de la pestaña visible.
    AddKeyAt(i32, i32),
    ReplaceKey(usize),
    Hotkey,
    /// Atajo para reiniciar la sesión (2.0.0).
    ResetHotkey,
}

/// Preset abierto y contabilidad de la sesión actual frente a su memoria histórica (ver
/// [`ProfileRun`]: cada guardado escribe `memoria + lo retirado + sesión en curso`, así que
/// guardar varias veces nunca cuenta nada dos veces).
struct Active {
    path: PathBuf,
    name: String,
    created_at: i64,
    run: ProfileRun,
    /// Totales de la ejecución en el último guardado (para saber si hay algo nuevo que guardar).
    saved: (u64, u32),
    /// Impide abrir el mismo preset en dos instancias a la vez.
    _instance: SingleInstance,
}

/// Arrastre de una entrada en modo «Organizar entradas».
///
/// Transaccional: la configuración no cambia hasta soltar sobre un destino válido. El destino se
/// calcula siempre sobre la distribución `base` (la que se ve en pantalla, que no se reordena
/// durante el arrastre), así que la misma posición del cursor da siempre el mismo resultado.
struct Drag {
    /// Entrada arrastrada (índice en la lista plana).
    from: usize,
    /// Punto donde se pulsó (coordenadas de cliente).
    grab: (i32, i32),
    cursor: (i32, i32),
    /// `false` hasta superar la distancia mínima de arrastre (un clic no mueve nada).
    active: bool,
    target: Option<Target>,
    /// Sitio de cada entrada al soltar en `target` (`None`: no cambiaría nada).
    result: Option<Vec<layout::Place>>,
    base: Base,
    /// Distancia en píxeles (a lo largo de la línea, entre líneas) desde la esquina de la entrada
    /// hasta el punto agarrado: la entrada se coloca donde quedaría esa esquina.
    offset: (i32, i32),
    /// Otra pestaña bajo el cursor: soltar mueve allí la entrada.
    tab_target: Option<usize>,
}

/// Distribución de la pestaña al empezar un arrastre o un estirado. Mientras dura el gesto todo
/// se calcula y se dibuja sobre ella (la escala no cambia); si cambiase por otra causa, el
/// resultado se descarta.
#[derive(Clone, PartialEq)]
struct Base {
    keys: Vec<KeyId>,
    places: Vec<layout::Place>,
    vertical: bool,
}

/// Borde de una entrada que se arrastra para estirarla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    /// Izquierdo o derecho (se arrastra en horizontal).
    pub(super) fn is_horizontal(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }

    /// Lado en el sentido de las líneas (con columnas, los ejes se intercambian).
    fn side(self, vertical: bool) -> layout::Side {
        use layout::Side;
        match (self, vertical) {
            (Edge::Left, false) | (Edge::Top, true) => Side::Left,
            (Edge::Right, false) | (Edge::Bottom, true) => Side::Right,
            (Edge::Top, false) | (Edge::Left, true) => Side::Top,
            (Edge::Bottom, false) | (Edge::Right, true) => Side::Bottom,
        }
    }
}

/// Estirado de una entrada: como el arrastre, no cambia nada hasta soltar.
struct Resize {
    /// Entrada (índice en la pestaña visible).
    index: usize,
    edge: Edge,
    /// Punto donde se pulsó.
    grab: (i32, i32),
    base: Base,
    /// Píxeles por cuarto (horizontal, vertical).
    quarter: (f32, f32),
    /// Sitio provisional de cada entrada, el que se aplicará al soltar.
    result: Vec<layout::Place>,
}

/// Pulsación sobre la cabecera de una pestaña: un clic la activa; en modo «Organizar», un
/// arrastre horizontal la cambia de posición (transaccional, como el de las entradas).
struct TabDrag {
    from: usize,
    grab: (i32, i32),
    active: bool,
    /// Posición en la que quedaría al soltar (`None`: no cambiaría nada).
    to: Option<usize>,
}

struct App {
    hwnd: HWND,
    config: Config,
    presets_dir: PathBuf,
    active: Active,
    saver: Saver,
    shared: Arc<Shared>,
    ui_notify: Arc<AtomicBool>,
    capture: Option<Capture>,
    /// Nombre corto de cada entrada (en las celdas) y descripción con dispositivo (menús).
    labels: Vec<String>,
    descriptions: Vec<String>,
    labels_wide: Vec<Vec<u16>>,
    /// Entradas y líneas de la pestaña visible (lo que se dibuja y se reorganiza).
    view_keys: Vec<KeyId>,
    view_lines: Vec<usize>,
    /// Columna de cada entrada de la pestaña visible (con huecos; ver `layout`).
    view_cols: Vec<usize>,
    /// Tamaño de cada entrada de la pestaña visible (en cuartos).
    view_spans: Vec<layout::Span>,
    /// Estirado en curso (borde derecho o inferior de una entrada, en modo «Organizar»).
    resize: Option<Resize>,
    /// Celda vacía (línea, columna) donde se abrió el último menú en modo «Organizar».
    menu_cell: Option<(i32, i32)>,
    /// Nombres de las pestañas para la barra (vacío con una sola pestaña).
    tab_names: Vec<Vec<u16>>,
    tab_drag: Option<TabDrag>,
    /// `settings.json` (idioma, global para todas las instancias).
    settings_path: PathBuf,
    /// Modo «Organizar entradas».
    edit: bool,
    drag: Option<Drag>,
    /// El clic derecho que canceló un arrastre no debe abrir además un menú al soltarse.
    swallow_rbutton_up: bool,
    hotkey_label: String,
    hint: Vec<u16>,
    hotkey_ok: bool,
    binding: Option<BindTarget>,
    bind_prompt: Vec<u16>,
    renderer: Renderer,
    tray: tray::Tray,
    custom_colors: [u32; 16],
    last_paint: Option<Instant>,
    /// Último tamaño del área de cliente (minimizada, Windows devuelve 0 × 0).
    last_client: (i32, i32),
    frame_pending: bool,
    /// Último error de guardado mostrado (no se repite el mismo aviso cada 30 s).
    last_error: Option<String>,
    /// Avisos aplazados mientras la ventana está oculta tras un inicio automático (se muestran al
    /// abrirla: el arranque no debe mostrar ninguna ventana).
    pending_notices: Vec<String>,
    /// Inicio automático sin cambios todavía: no se escribe nada en el preset hasta que haya
    /// pulsaciones o el usuario cambie algo (el arranque no modifica «Latest Config»).
    quiet_start: bool,
    /// Modo «autoguardado por pulsación» activo en el hilo de guardado.
    press_live: bool,
    /// Autoguardado por intervalo: temporizador e intervalo (ms) con el que se creó.
    autosave_ticker: Option<(Ticker, u32)>,
    autosave_pending: Arc<AtomicBool>,
    /// KPS con decimales: temporizador de 1 ms (solo con la opción activa y la ventana visible).
    precision: Option<Precision>,
    /// Estimación fraccionaria calculada al pintar si el temporizador no está activo.
    fraction: FractionalKps,
    /// Fotogramas dibujados (para medir la frecuencia de dibujo real).
    paints: u64,
    /// Última muestra para medir frecuencias: (instante, ciclos de cálculo, fotogramas).
    meter: Option<(Instant, u64, u64)>,
    /// Frecuencias medidas en la última muestra: (cálculo Hz, dibujo fps).
    measured: Option<(f64, f64)>,
    /// Estado de las funciones de la 2.0.0 (ver `features`).
    fx: features::Fx,
}

/// Actualización del KPS con decimales a 1000 Hz en un hilo propio: calcula la estimación cada
/// milisegundo con las marcas temporales reales y pide un repintado solo cuando cambia el texto
/// mostrado (dibujar dos veces el mismo valor no aporta nada: la pantalla no cambiaría).
struct Precision {
    ticker: Ticker,
    /// Último valor calculado (bits de un `f64`).
    value: Arc<AtomicU64>,
    pending: Arc<AtomicBool>,
    decimals: u8,
    /// Pestaña (id y entradas) cuyo KPS se calcula; `None` = toda la instancia.
    scope: Option<(u32, Vec<KeyId>)>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        cell.try_borrow_mut()
            .ok()
            .and_then(|mut app| app.as_mut().map(f))
    })
}

/// Pide un repintado. Windows no envía WM_PAINT a una ventana oculta o minimizada: si la salida
/// para OBS está activa, se programa en su lugar un fotograma en memoria.
fn invalidate(hwnd: HWND) {
    // SAFETY: invalidar una ventana (válida o ya destruida) no tiene efectos adversos.
    unsafe { InvalidateRect(hwnd, null(), 0) };
    if OBS_ACTIVE.load(Ordering::Acquire) && !on_screen(hwnd) {
        schedule_offscreen(hwnd, MIN_FRAME);
    }
}

/// `true` si la ventana está visible y sin minimizar (recibe WM_PAINT).
fn on_screen(hwnd: HWND) -> bool {
    // SAFETY: consultas sin efectos; con una ventana ya destruida devuelven 0.
    unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

/// Programa el siguiente fotograma en memoria, si no hay ya uno en camino.
fn schedule_offscreen(hwnd: HWND, wait: Duration) {
    if !OFFSCREEN_PENDING.swap(true, Ordering::AcqRel) {
        // SAFETY: temporizador de la ventana propia (falla sin más si ya se destruyó).
        let id = unsafe { SetTimer(hwnd, TIMER_OFFSCREEN, wait.as_millis() as u32, None) };
        if id == 0 {
            OFFSCREEN_PENDING.store(false, Ordering::Release);
        }
    }
}

/// Esquina de una ventana de `w` × `h` centrada en (`cx`, `cy`), siempre entera dentro del área de
/// trabajo del monitor donde cae el centro.
fn place_centered(cx: i32, cy: i32, w: i32, h: i32) -> (i32, i32) {
    let around = RECT {
        left: cx,
        top: cy,
        right: cx + 1,
        bottom: cy + 1,
    };
    // SAFETY: consultas del monitor con estructuras locales de tamaño correcto.
    let work = unsafe {
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromRect(&around, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
            }
        }
    };
    (
        (cx - w / 2).clamp(work.left, (work.right - w).max(work.left)),
        (cy - h / 2).clamp(work.top, (work.bottom - h).max(work.top)),
    )
}

fn scale(value: i32, dpi: u32) -> i32 {
    value * dpi as i32 / 96
}

/// Muestra el selector de presets inicial (sin ventana propietaria).
pub fn select_preset(presets_dir: &std::path::Path) -> Option<Selection> {
    selector::run(null_mut(), presets_dir, None)
}

/// Identificador de un preset para el bloqueo entre procesos: hash FNV-1a de 64 bits de su ruta
/// canónica (resuelve enlaces simbólicos, uniones, nombres cortos 8.3, rutas relativas y
/// mayúsculas/minúsculas), así que el mismo archivo abierto por caminos distintos da el mismo
/// bloqueo. FNV-1a es estable entre compilaciones y versiones (a diferencia de `DefaultHasher`),
/// de modo que dos ejecutables distintos de KPS Counter también se excluyen entre sí.
pub fn instance_id(path: &std::path::Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    format!(
        "{:016x}",
        fnv1a(&canonical.to_string_lossy().to_lowercase())
    )
}

/// Aviso cuando no se pudo tomar el bloqueo de un perfil.
pub fn lock_notice(error: LockError, name: &str) -> String {
    match error {
        LockError::InUse => trf(T::PresetInUse, &[&name]),
        LockError::Unavailable(code) => trf(T::ErrProfileLock, &[&name, &code]),
    }
}

fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn window_title(preset: &str) -> Vec<u16> {
    wide(&format!("{} — {preset}", win::APP_NAME))
}

/// Crea la ventana con el preset elegido, arranca la captura y ejecuta el bucle de mensajes.
/// `start_hidden`: inicio automático con Windows. La ventana se crea sin mostrarse (no aparece ni
/// parpadea en la barra de tareas), los avisos se aplazan hasta que el usuario la abra y no se
/// escribe nada en el preset hasta que haya pulsaciones o cambios.
pub fn run(
    presets_dir: PathBuf,
    selection: Selection,
    instance: SingleInstance,
    start_hidden: bool,
) -> Result<(), String> {
    let Selection { path, loaded } = selection;
    let Preset {
        name,
        created_at,
        config,
        memory,
    } = loaded.preset;

    let class = wide(CLASS_NAME);
    let title = window_title(&name);
    // SAFETY: estructuras inicializadas por completo y cadenas terminadas en NUL vivas durante las
    // llamadas. La ventana pertenece a este hilo.
    let hwnd = unsafe {
        let hinstance = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            // Icono incrustado en el .exe (barra de tareas, Alt+Tab y Administrador de tareas).
            hIcon: tray::app_icon(GetSystemMetrics(SM_CXICON).max(32)).unwrap_or(null_mut()),
            hIconSm: tray::app_icon(GetSystemMetrics(SM_CXSMICON).max(16)).unwrap_or(null_mut()),
            ..zeroed()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err(trf(T::ErrWin32, &[&"RegisterClassExW", &GetLastError()]));
        }
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            Ordering::Relaxed,
        );
        let (x, y, w, h) = initial_geometry(&config, GetDpiForSystem());
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return Err(trf(T::ErrWin32, &[&"CreateWindowExW", &GetLastError()]));
        }
        hwnd
    };

    let shared = Arc::new(Shared::with_tabs(&config.keys, &config.key_tab_ids()));
    let settings_path = crate::settings::path_for(&presets_dir);
    let ui_notify = Arc::new(AtomicBool::new(false));
    // El hilo de guardado se crea antes que la captura para entregarle el canal de pulsaciones.
    let saver = Saver::new();
    let (capture, capture_error) = match Capture::start(
        shared.clone(),
        config.keys.clone(),
        callbacks(hwnd, ui_notify.clone(), saver.press_sink()),
    ) {
        Ok(c) => (Some(c), None),
        Err(e) => (None, Some(e)),
    };

    let tray = tray::Tray::new(config.accent_color, 0x16181D);
    let now = preset::now_unix();
    let mut app = App {
        hwnd,
        config,
        presets_dir,
        active: Active {
            path,
            name,
            created_at,
            run: ProfileRun::new(memory, now),
            saved: (u64::MAX, 0),
            _instance: instance,
        },
        saver,
        shared,
        ui_notify,
        capture,
        labels: Vec::new(),
        descriptions: Vec::new(),
        labels_wide: Vec::new(),
        view_keys: Vec::new(),
        view_lines: Vec::new(),
        view_cols: Vec::new(),
        view_spans: Vec::new(),
        resize: None,
        menu_cell: None,
        tab_names: Vec::new(),
        tab_drag: None,
        settings_path,
        edit: false,
        drag: None,
        swallow_rbutton_up: false,
        hotkey_label: String::new(),
        hint: Vec::new(),
        hotkey_ok: false,
        binding: None,
        bind_prompt: wide_no_nul(tr(T::BindPrompt)),
        renderer: Renderer::default(),
        tray,
        custom_colors: [0; 16],
        last_paint: None,
        last_client: (0, 0),
        frame_pending: false,
        last_error: None,
        pending_notices: Vec::new(),
        quiet_start: start_hidden,
        press_live: false,
        autosave_ticker: None,
        autosave_pending: Arc::new(AtomicBool::new(false)),
        precision: None,
        fraction: FractionalKps::default(),
        paints: 0,
        meter: None,
        measured: None,
        fx: features::Fx::default(),
    };
    app.fx.globals = crate::settings::load(&app.settings_path);
    app.refresh_labels();
    app.apply_window_style();
    app.register_hotkey();
    app.fx_preset_opened();
    app.tray.set_window_icons(hwnd);
    app.tray.add(hwnd, WM_APP_TRAY, &app.active.name);
    // La sesión queda registrada en el archivo desde el primer momento (nº de sesiones, último
    // uso), por si el programa se cerrase de forma inesperada. En el inicio automático no: el
    // arranque no debe modificar el preset «Latest» (se guardará en cuanto haya pulsaciones).
    let startup_notice = if start_hidden { None } else { app.persist() };
    // Autoguardado y KPS con decimales según las preferencias del preset (desactivados por
    // defecto). En el inicio automático, sin escribir nada todavía.
    app.sync_runtime(!start_hidden);
    // SAFETY: temporizador de la ventana propia.
    unsafe { SetTimer(hwnd, TIMER_SAVE, SAVE_INTERVAL_MS, None) };
    let capture_notice = capture_error.map(|e| trf(T::ErrCaptureStart, &[&e]));
    if start_hidden {
        app.pending_notices.extend(capture_notice.clone());
    }
    APP.with(|cell| *cell.borrow_mut() = Some(app));

    // SAFETY: ventana válida de este hilo; MSG es POD. GetMessageW bloquea hasta que hay mensajes.
    unsafe {
        // Inicio automático: la ventana no se muestra nunca durante el arranque (se creó sin
        // WS_VISIBLE). Queda el icono de la bandeja y el atajo para abrirla.
        if !start_hidden {
            ShowWindow(hwnd, SW_SHOWNORMAL);
            // Ya visible: arranca el cálculo de 1000 Hz si «KPS con decimales» está activo (el
            // `sync_runtime` anterior se hizo con la ventana todavía sin mostrar).
            with_app(|app| app.sync_runtime(false));
            notify(hwnd, startup_notice);
            if let Some(text) = capture_notice {
                win::message_box(hwnd, &text, MB_ICONERROR);
            }
        }
        // Actualizaciones: pregunta de la primera apertura y comprobación en segundo plano.
        updates::startup(hwnd, start_hidden);
        // Avisos de las funciones (imágenes, OBS…) reunidos al arrancar.
        if !start_hidden {
            let notice = with_app(|app| app.take_pending_notice()).flatten();
            notify(hwnd, notice);
        }
        let mut msg: MSG = zeroed();
        loop {
            let r = GetMessageW(&mut msg, null_mut(), 0, 0);
            if r == 0 || r == -1 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // Al soltar App se detiene el hilo de captura (Capture::drop espera a que termine).
    APP.with(|cell| cell.borrow_mut().take());
    Ok(())
}

/// Posición guardada, si es válida y está en algún monitor conectado.
fn saved_geometry(config: &Config) -> Option<(i32, i32, i32, i32)> {
    let g = config.window.filter(WindowGeometry::is_plausible)?;
    let rect = RECT {
        left: g.x,
        top: g.y,
        right: g.x + g.width,
        bottom: g.y + g.height,
    };
    // SAFETY: puntero a un RECT local.
    let on_screen = !unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) }.is_null();
    on_screen.then_some((g.x, g.y, g.width, g.height))
}

fn initial_geometry(config: &Config, dpi: u32) -> (i32, i32, i32, i32) {
    if let Some(g) = saved_geometry(config) {
        return g;
    }
    (
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        scale(BASE_WIDTH, dpi),
        scale(BASE_HEIGHT, dpi),
    )
}

/// Avisos del hilo de captura a la interfaz mediante mensajes (seguros entre hilos).
fn callbacks(hwnd: HWND, notify: Arc<AtomicBool>, press_sink: PressSink) -> Callbacks {
    let target = hwnd as isize;
    Callbacks {
        // Autoguardado por pulsación: el estado más reciente se deja al hilo de guardado sin
        // bloquear (él hace la escritura; si el disco no da abasto, agrupa las pulsaciones).
        on_press: Box::new(move |record| press_sink.send(record)),
        on_update: Box::new(move || {
            // Agrupa avisos: solo hay un WM_APP_UPDATE pendiente a la vez, así una ráfaga de
            // pulsaciones nunca satura la cola de mensajes de la interfaz.
            if !notify.swap(true, Ordering::AcqRel) {
                // SAFETY: PostMessageW es seguro entre hilos; si la ventana ya no existe, falla.
                if unsafe { PostMessageW(target as HWND, WM_APP_UPDATE, 0, 0) } == 0 {
                    notify.store(false, Ordering::Release);
                }
            }
        }),
        on_bind: Box::new(move |result| {
            let (wparam, lparam) = match result {
                Some(r) => (
                    r.key.code() as usize | (r.vk as usize) << 16,
                    ((r.mods as isize) << 1) | 1,
                ),
                None => (0, 0),
            };
            // SAFETY: igual que arriba.
            unsafe { PostMessageW(target as HWND, WM_APP_BIND, wparam, lparam) };
        }),
    }
}

fn decode_bind(wparam: WPARAM, lparam: LPARAM) -> Option<BindResult> {
    if lparam & 1 == 0 {
        return None;
    }
    Some(BindResult {
        key: KeyId::from_code((wparam & 0xFFFF) as u16)?,
        vk: ((wparam >> 16) & 0xFFFF) as u16,
        mods: (lparam >> 1) as u32,
    })
}
