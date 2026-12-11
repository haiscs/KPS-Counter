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

mod interval;
mod menu;
mod prompt;
mod render;
mod selector;
mod tray;

pub use selector::Selection;

use crate::capture::{BindKind, BindResult, Callbacks, Capture, Command, Shared};
use crate::config::{AutosaveMode, Config, WindowGeometry};
use crate::engine::{format_kps, FractionalKps, Snapshot, MAX_KEYS};
use crate::i18n::{tr, trf, T};
use crate::keys::{Device, KeyId, Wheel};
use crate::layout::{self, Target};
use crate::preset::{self, Memory, Preset, PressContext, PressSink, Saver, SessionRecord};
use crate::stats::Ledger;
use crate::ticker::{post_once, Ticker};
use crate::win::{self, wide, wide_no_nul, SingleInstance};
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
use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromRect, MonitorFromWindow,
    ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, PAINTSTRUCT,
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum BindTarget {
    AddKey,
    /// Añadir en la celda vacía elegida (línea, columna) de la pestaña visible.
    AddKeyAt(usize, usize),
    ReplaceKey(usize),
    Hotkey,
}

/// Preset abierto y contabilidad de la sesión actual frente a su memoria histórica.
///
/// `memory` es la memoria tal como se cargó y no cambia durante la sesión (salvo al borrarla).
/// Cada guardado escribe `memory + committed + sesión en curso`, así que guardar varias veces
/// nunca cuenta nada dos veces.
struct Active {
    path: PathBuf,
    name: String,
    created_at: i64,
    memory: Memory,
    /// Pulsaciones de esta ejecución ya retiradas de la sesión («Reiniciar estadísticas de la
    /// sesión»): siguen contando para el histórico.
    committed: Ledger,
    session_start: i64,
    /// Máximo de KPS de esta ejecución y cuándo se alcanzó.
    record: (u32, i64),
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
    /// Distribución resultante de soltar en `target` (`None`: no cambiaría nada).
    result: Option<(Vec<KeyId>, Vec<usize>, Vec<usize>)>,
    /// Distribución al empezar. Si cambiase durante el arrastre, el resultado se descarta.
    base: (Vec<KeyId>, Vec<usize>, bool),
    /// Columnas de `base` (con huecos).
    base_cols: Vec<usize>,
    /// Otra pestaña bajo el cursor: soltar mueve allí la entrada.
    tab_target: Option<usize>,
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
    /// Celda vacía (línea, columna) donde se abrió el último menú en modo «Organizar».
    menu_cell: Option<(usize, usize)>,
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

fn invalidate(hwnd: HWND) {
    // SAFETY: invalidar una ventana (válida o ya destruida) no tiene efectos adversos.
    unsafe { InvalidateRect(hwnd, null(), 0) };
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
            memory,
            committed: Ledger::default(),
            session_start: now,
            record: (0, now),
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
    };
    app.refresh_labels();
    app.apply_window_style();
    app.register_hotkey();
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
fn callbacks(hwnd: HWND, notify: Arc<AtomicBool>, press_sink: Option<PressSink>) -> Callbacks {
    let target = hwnd as isize;
    Callbacks {
        // Autoguardado por pulsación: una solicitud por pulsación, encolada sin bloquear (el
        // hilo de guardado hace la escritura).
        on_press: Box::new(move |record| {
            if let Some(sink) = &press_sink {
                sink.send(record);
            }
        }),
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

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_null() {
                with_app(|app| app.paint(hdc));
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            invalidate(hwnd);
            0
        }
        WM_APP_UPDATE => {
            with_app(|app| {
                app.ui_notify.store(false, Ordering::Release);
                app.request_frame();
            });
            0
        }
        WM_TIMER if wparam == TIMER_DECAY => {
            // Temporizador de un solo uso: el siguiente se programa al pintar.
            KillTimer(hwnd, TIMER_DECAY);
            invalidate(hwnd);
            0
        }
        WM_TIMER if wparam == TIMER_FRAME => {
            KillTimer(hwnd, TIMER_FRAME);
            with_app(|app| app.frame_pending = false);
            invalidate(hwnd);
            0
        }
        WM_TIMER if wparam == TIMER_SAVE => {
            let notice = with_app(|app| app.periodic_save()).flatten();
            notify(hwnd, notice);
            0
        }
        WM_APP_TICK => {
            with_app(|app| {
                if let Some(p) = &app.precision {
                    p.pending.store(false, Ordering::Release);
                }
                app.request_frame();
            });
            0
        }
        WM_APP_AUTOSAVE => {
            let notice = with_app(|app| {
                app.autosave_pending.store(false, Ordering::Release);
                app.periodic_save()
            })
            .flatten();
            notify(hwnd, notice);
            0
        }
        // Cierre de sesión o apagado de Windows: el proceso terminará sin recibir WM_DESTROY.
        WM_ENDSESSION => {
            if wparam != 0 {
                with_app(|app| app.save_now());
            }
            0
        }
        WM_NCHITTEST => hit_test(hwnd, wparam, lparam),
        // --- Organizar entradas (arrastrar y soltar). Solo hay área de cliente (HTCLIENT) sobre
        // las entradas y en ese modo; el resto de la ventana sigue sirviendo para moverla.
        WM_SETCURSOR if (lparam & 0xFFFF) as u32 == HTCLIENT => {
            let over_cell = with_app(|app| {
                let (x, y) = client_cursor(app.hwnd);
                app.cell_at(x, y).is_some()
            })
            .unwrap_or(false);
            SetCursor(LoadCursorW(
                null_mut(),
                if over_cell { IDC_SIZEALL } else { IDC_ARROW },
            ));
            1
        }
        WM_LBUTTONDOWN => {
            let (x, y) = client_point(lparam);
            let started =
                with_app(|app| app.begin_tab_press(x, y) || app.begin_drag(x, y)).unwrap_or(false);
            if started {
                SetCapture(hwnd);
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = client_point(lparam);
            if with_app(|app| app.update_tab_drag(x, y)).unwrap_or(false) {
                return 0;
            }
            if let Some(Some(valid)) = with_app(|app| app.update_drag(x, y)) {
                SetCursor(LoadCursorW(
                    null_mut(),
                    if valid { IDC_SIZEALL } else { IDC_NO },
                ));
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = client_point(lparam);
            // El arrastre se retira del estado antes de liberar la captura, de modo que el
            // WM_CAPTURECHANGED resultante no lo cancela por segunda vez.
            let notice = with_app(|app| {
                if app.tab_drag.is_some() {
                    app.finish_tab_press(x, y)
                } else {
                    app.finish_drag(x, y)
                }
            })
            .flatten();
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            notify(hwnd, notice);
            0
        }
        // Captura perdida (Alt+Tab, otra ventana, un diálogo del sistema...): se cancela sin
        // cambiar nada.
        WM_CAPTURECHANGED => {
            with_app(|app| app.cancel_drag());
            0
        }
        WM_CANCELMODE => {
            with_app(|app| app.cancel_drag());
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            0
        }
        WM_RBUTTONDOWN => {
            // Clic derecho durante un arrastre: lo cancela (y no abre ningún menú).
            if with_app(|app| app.cancel_drag_by_click()).unwrap_or(false) && GetCapture() == hwnd {
                ReleaseCapture();
            }
            0
        }
        WM_RBUTTONUP => {
            if !with_app(|app| std::mem::take(&mut app.swallow_rbutton_up)).unwrap_or(false) {
                let (x, y) = client_point(lparam);
                match with_app(|app| app.tab_at(x, y)).flatten() {
                    Some(t) => show_tab_menu(hwnd, t),
                    None => show_cell_menu(hwnd, x, y),
                }
            }
            0
        }
        WM_KEYDOWN if wparam == VK_ESCAPE as usize => {
            let had_drag = with_app(|app| app.cancel_drag()).unwrap_or(false);
            if had_drag {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
            } else {
                with_app(|app| app.set_edit(false));
            }
            0
        }
        WM_NCLBUTTONDBLCLK => 0, // evita maximizar con doble clic
        // Toda la superficie es «barra de título» (HTCAPTION) para poder arrastrarla, así que el
        // clic derecho llega como mensaje no-cliente. Sin bordes (WS_POPUP, sin menú de sistema)
        // DefWindowProc no genera WM_CONTEXTMENU: se muestra el menú propio directamente.
        WM_NCRBUTTONDOWN if wparam == HTCAPTION as usize => 0,
        WM_NCRBUTTONUP if wparam == HTCAPTION as usize => {
            let (x, y) = cursor_pos();
            show_menu(hwnd, x, y);
            0
        }
        WM_CONTEXTMENU => {
            let (x, y) = if lparam == -1 {
                cursor_pos()
            } else {
                (
                    (lparam & 0xFFFF) as i16 as i32,
                    ((lparam >> 16) & 0xFFFF) as i16 as i32,
                )
            };
            show_menu(hwnd, x, y);
            0
        }
        WM_APP_TRAY => {
            match (lparam & 0xFFFF) as u32 {
                WM_LBUTTONUP => {
                    let notice = with_app(|app| app.command(CMD_TOGGLE_VISIBLE)).flatten();
                    notify(hwnd, notice);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    let (x, y) = cursor_pos();
                    show_menu(hwnd, x, y);
                }
                _ => {}
            }
            0
        }
        WM_APP_BIND => {
            let notice = with_app(|app| app.finish_bind(decode_bind(wparam, lparam))).flatten();
            notify(hwnd, notice);
            0
        }
        WM_HOTKEY if wparam == HOTKEY_ID as usize => {
            let notice = with_app(|app| app.command(CMD_TOGGLE_VISIBLE)).flatten();
            notify(hwnd, notice);
            0
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd).max(96);
            info.ptMinTrackSize = POINT {
                x: scale(130, dpi),
                y: scale(64, dpi),
            };
            0
        }
        WM_EXITSIZEMOVE => {
            let notice = with_app(|app| {
                app.remember_geometry();
                app.persist()
            })
            .flatten();
            notify(hwnd, notice);
            0
        }
        WM_DPICHANGED => {
            let r = &*(lparam as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            0
        }
        // Botones Minimizar y Cerrar (también Alt+F4 y «Cerrar ventana» de la barra de tareas):
        // según la preferencia, comportamiento normal, ocultar en segundo plano o preguntar.
        // WM_CLOSE directo (salir desde el menú, fin de sesión...) siempre cierra.
        WM_SYSCOMMAND if matches!(wparam as u32 & 0xFFF0, SC_MINIMIZE | SC_CLOSE) => {
            if window_button(hwnd, wparam as u32 & 0xFFF0 == SC_CLOSE) {
                0
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            with_app(|app| app.on_destroy());
            PostQuitMessage(0);
            0
        }
        m if m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            with_app(|app| app.tray.add(hwnd, WM_APP_TRAY, &app.active.name));
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Frecuencia de refresco del monitor de la ventana (Hz), si Windows la informa.
fn monitor_refresh(hwnd: HWND) -> Option<u32> {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, VREFRESH};
    // SAFETY: DC de la ventana propia, liberado en el mismo bloque.
    unsafe {
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return None;
        }
        let hz = GetDeviceCaps(dc, VREFRESH as i32);
        ReleaseDC(hwnd, dc);
        (hz > 1).then_some(hz as u32)
    }
}

fn cursor_pos() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: puntero a un POINT local.
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Posición del cursor en coordenadas de cliente.
fn client_cursor(hwnd: HWND) -> (i32, i32) {
    let (x, y) = cursor_pos();
    let mut p = POINT { x, y };
    // SAFETY: ventana propia; puntero a un POINT local.
    unsafe { ScreenToClient(hwnd, &mut p) };
    (p.x, p.y)
}

/// Coordenadas de cliente de un mensaje de ratón (con signo: con captura pueden ser negativas).
fn client_point(lparam: LPARAM) -> (i32, i32) {
    (
        (lparam & 0xFFFF) as i16 as i32,
        ((lparam >> 16) & 0xFFFF) as i16 as i32,
    )
}

/// Distancia mínima (configuración de Windows) antes de que un clic se convierta en arrastre.
fn drag_threshold() -> (i32, i32) {
    // SAFETY: consultas sin punteros.
    unsafe {
        (
            GetSystemMetrics(SM_CXDRAG).max(2),
            GetSystemMetrics(SM_CYDRAG).max(2),
        )
    }
}

/// Clic derecho en modo «Organizar»: menú de la entrada bajo el cursor, o el menú general.
fn show_cell_menu(hwnd: HWND, x: i32, y: i32) {
    let info = with_app(|app| {
        app.cell_at(x, y).map(|i| {
            // Índice en la lista completa de la instancia (los comandos usan ese índice).
            let flat = app.config.tab_key_range(app.config.active_tab).start + i;
            (
                flat,
                app.descriptions.get(i).cloned().unwrap_or_default(),
                app.config.keys.get(flat).is_some_and(|k| k.is_keyboard()),
                app.capture.is_some() && app.binding.is_none(),
            )
        })
    })
    .flatten();
    let (sx, sy) = cursor_pos();
    // Celda vacía de la cuadrícula: menú para añadir una entrada justo ahí.
    let empty = with_app(|app| {
        let cell = app.empty_cell_at(x, y);
        app.menu_cell = cell;
        cell.map(|_| app.capture.is_some() && app.binding.is_none())
    })
    .flatten();
    if info.is_none() {
        if let Some(can_bind) = empty {
            let menu = menu::build_empty_cell(can_bind);
            let cmd = track_menu(hwnd, &menu, sx, sy);
            drop(menu);
            if cmd > 0 {
                dispatch(hwnd, cmd);
            }
            return;
        }
    }
    match info {
        Some((i, label, is_key, can_bind)) => {
            let Some(menu) =
                with_app(|app| menu::build_cell(&app.config, &label, i, is_key, can_bind))
            else {
                return;
            };
            let cmd = track_menu(hwnd, &menu, sx, sy);
            drop(menu);
            if cmd > 0 {
                dispatch(hwnd, cmd);
            }
        }
        None => show_menu(hwnd, sx, sy),
    }
}

/// Muestra un aviso (fuera de cualquier préstamo del estado: MessageBoxW es modal).
fn notify(hwnd: HWND, notice: Option<String>) {
    if let Some(text) = notice {
        win::message_box(hwnd, &text, MB_ICONINFORMATION);
    }
}

/// Toda la superficie sirve para arrastrar la ventana; sin bordes, los márgenes la redimensionan.
fn hit_test(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: delegación estándar en el procedimiento por defecto y consultas sobre la ventana.
    unsafe {
        let hit = DefWindowProcW(hwnd, WM_NCHITTEST, wparam, lparam);
        if hit != HTCLIENT as LRESULT {
            return hit;
        }
        let x = (lparam & 0xFFFF) as i16 as i32;
        let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
        let mut client = POINT { x, y };
        ScreenToClient(hwnd, &mut client);
        // Las cabeceras de pestaña reciben clics siempre (cambiar de pestaña); las entradas,
        // solo en modo «Organizar». El resto de la superficie sigue moviendo la ventana.
        let (borderless, edit_zone) = with_app(|app| {
            (
                app.config.borderless,
                app.in_edit_zone(client.x, client.y) || app.tab_at(client.x, client.y).is_some(),
            )
        })
        .unwrap_or((false, false));

        let fallback = if edit_zone { HTCLIENT } else { HTCAPTION };
        if !borderless {
            return fallback as LRESULT;
        }
        let mut r: RECT = zeroed();
        GetWindowRect(hwnd, &mut r);
        let edge = scale(6, GetDpiForWindow(hwnd).max(96));
        let left = x < r.left + edge;
        let right = x >= r.right - edge;
        let top = y < r.top + edge;
        let bottom = y >= r.bottom - edge;
        let code = match (top, bottom, left, right) {
            (true, _, true, _) => HTTOPLEFT,
            (true, _, _, true) => HTTOPRIGHT,
            (_, true, true, _) => HTBOTTOMLEFT,
            (_, true, _, true) => HTBOTTOMRIGHT,
            (true, ..) => HTTOP,
            (_, true, ..) => HTBOTTOM,
            (_, _, true, _) => HTLEFT,
            (_, _, _, true) => HTRIGHT,
            _ => fallback,
        };
        code as LRESULT
    }
}

fn show_menu(hwnd: HWND, x: i32, y: i32) {
    let Some(menu) = with_app(|app| {
        app.cancel_drag();
        // El idioma pudo cambiarse en otra instancia: se aplica antes de construir el menú.
        app.reload_language();
        app.build_menu()
    }) else {
        return;
    };
    let cmd = track_menu(hwnd, &menu, x, y);
    drop(menu);
    if cmd > 0 {
        dispatch(hwnd, cmd);
    }
}

/// Muestra un menú emergente (bucle modal: llamar sin el estado prestado) y devuelve el comando.
fn track_menu(hwnd: HWND, menu: &PopupMenu, x: i32, y: i32) -> u32 {
    // SAFETY: menú y ventana válidos. SetForegroundWindow + WM_NULL es el procedimiento
    // documentado para que el menú se cierre al hacer clic fuera de él.
    unsafe {
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu.handle(),
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            x,
            y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        cmd.max(0) as u32
    }
}

/// Botón Minimizar (`close == false`) o Cerrar pulsado. Devuelve `true` si ya se ha resuelto
/// (oculta en segundo plano o cancelada) y `false` si debe seguir el comportamiento normal de
/// Windows (minimizar a la barra de tareas o cerrar).
fn window_button(hwnd: HWND, close: bool) -> bool {
    use crate::settings::{CloseAction, MinimizeAction};
    let Some((path, hotkey, hotkey_ok)) = with_app(|app| {
        (
            app.settings_path.clone(),
            app.hotkey_label.clone(),
            app.hotkey_ok,
        )
    }) else {
        return false;
    };
    let settings = crate::settings::load(&path);
    // 0 = comportamiento normal, 1 = ocultar en segundo plano.
    let choice = match (close, settings.minimize, settings.close) {
        // «Always hide» (predeterminado): ambos botones ocultan, como el atajo.
        _ if settings.always_hide => 1,
        (false, MinimizeAction::Minimize, _) | (true, _, CloseAction::Exit) => 0,
        (false, MinimizeAction::Hide, _) | (true, _, CloseAction::Hide) => 1,
        _ => {
            let (instruction, normal, normal_note) = if close {
                (T::AskCloseTitle, T::AskCloseExit, T::AskCloseExitNote)
            } else {
                (
                    T::AskMinimizeTitle,
                    T::AskMinimizeNormal,
                    T::AskMinimizeNormalNote,
                )
            };
            // Solo se menciona el atajo si esta instancia lo tiene registrado.
            let note = if hotkey_ok {
                trf(T::AskHideNote, &[&hotkey])
            } else {
                tr(T::AskHideNoteTrayOnly).to_string()
            };
            let hide = format!("{}\n{}", tr(T::AskHide), note);
            let normal = format!("{}\n{}", tr(normal), tr(normal_note));
            let Some((choice, remember)) = win::choose(
                hwnd,
                tr(instruction),
                tr(T::AskContent),
                [&normal, &hide],
                tr(T::AskRemember),
            ) else {
                return true; // cancelado: no se hace nada
            };
            if remember {
                let saved = crate::settings::update(&path, |s| {
                    if close {
                        s.close = [CloseAction::Exit, CloseAction::Hide][choice];
                    } else {
                        s.minimize = [MinimizeAction::Minimize, MinimizeAction::Hide][choice];
                    }
                });
                if let Err(e) = saved {
                    notify(hwnd, Some(trf(T::ErrSaveFailed, &[&path.display(), &e])));
                }
            }
            choice
        }
    };
    if choice == 1 {
        with_app(|app| app.set_visible(false));
        return true;
    }
    if close {
        // Cerrar de verdad: el mismo camino que «Salir» (guarda y libera el perfil).
        // SAFETY: ventana propia; se destruye fuera de cualquier préstamo del estado.
        unsafe { DestroyWindow(hwnd) };
        return true;
    }
    false
}

fn dispatch(hwnd: HWND, cmd: u32) {
    match cmd {
        CMD_EXIT => {
            // SAFETY: ventana propia; se destruye fuera de cualquier préstamo del estado.
            unsafe { DestroyWindow(hwnd) };
        }
        CMD_BG_COLOR | CMD_TEXT_COLOR | CMD_ACCENT_COLOR => pick_color(hwnd, cmd),
        CMD_SWITCH_PRESET => switch_preset(hwnd),
        CMD_NEW_INSTANCE => {
            let notice = with_app(|app| app.open_new_instance()).flatten();
            notify(hwnd, notice);
        }
        CMD_TAB_NEW => {
            let Some(suggested) =
                with_app(|app| crate::config::default_tab_name(app.config.tabs.len() + 1))
            else {
                return;
            };
            if let Some(name) =
                prompt::ask(hwnd, tr(T::TabNewTitle), tr(T::TabNameLabel), &suggested)
            {
                let notice = with_app(|app| app.new_tab(&name)).flatten();
                notify(hwnd, notice);
            }
        }
        c if (CMD_TAB_RENAME_BASE..CMD_TAB_RENAME_BASE + crate::tabs::MAX_TABS as u32)
            .contains(&c) =>
        {
            let t = (c - CMD_TAB_RENAME_BASE) as usize;
            let Some(current) =
                with_app(|app| app.config.tabs.get(t).map(|x| x.name.clone())).flatten()
            else {
                return;
            };
            if let Some(name) =
                prompt::ask(hwnd, tr(T::TabRenameTitle), tr(T::TabNameLabel), &current)
            {
                let notice = with_app(|app| app.rename_tab(t, &name)).flatten();
                notify(hwnd, notice);
            }
        }
        c if (CMD_TAB_DELETE_BASE..CMD_TAB_DELETE_BASE + crate::tabs::MAX_TABS as u32)
            .contains(&c) =>
        {
            delete_tab(hwnd, (c - CMD_TAB_DELETE_BASE) as usize);
        }
        CMD_AUTOSAVE_INTERVAL => {
            // Campo numérico + unidad (diálogo modal, fuera de cualquier préstamo del estado).
            let Some(a) = with_app(|app| app.config.autosave) else {
                return;
            };
            if let Some((ms, unit)) = interval::ask(hwnd, a.interval_ms, a.unit) {
                let notice = with_app(|app| {
                    app.config.autosave.mode = AutosaveMode::Interval;
                    app.config.autosave.interval_ms = ms;
                    app.config.autosave.unit = unit;
                    app.option_changed()
                })
                .flatten();
                notify(hwnd, notice);
            }
        }
        CMD_AUTOSAVE_PER_PRESS => {
            if with_app(|app| app.config.autosave.mode == AutosaveMode::PerPress).unwrap_or(true) {
                return;
            }
            // Cuadro modal fuera de cualquier préstamo de la aplicación.
            let answer = win::ask(
                hwnd,
                tr(T::PerPressWarning),
                MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2,
            );
            if answer == IDOK {
                let notice = with_app(|app| {
                    app.config.autosave.mode = AutosaveMode::PerPress;
                    app.option_changed()
                })
                .flatten();
                notify(hwnd, notice);
            }
        }
        CMD_CLEAR_MEMORY => {
            let Some(name) = with_app(|app| app.active.name.clone()) else {
                return;
            };
            let answer = win::ask(
                hwnd,
                &trf(T::ClearMemoryConfirm, &[&name]),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
            );
            if answer == IDYES {
                let notice = with_app(|app| app.clear_memory()).flatten();
                notify(hwnd, notice);
            }
        }
        _ => {
            let notice = with_app(|app| app.command(cmd)).flatten();
            notify(hwnd, notice);
        }
    }
}

/// «Cambiar de preset…»: guarda el preset actual, muestra el selector y carga el elegido. La
/// memoria de cada preset queda en su propio archivo; nada se mezcla entre presets.
fn switch_preset(hwnd: HWND) {
    let Some((dir, current)) = with_app(|app| {
        app.save_now();
        (app.presets_dir.clone(), app.active.path.clone())
    }) else {
        return;
    };
    let Some(selection) = selector::run(hwnd, &dir, Some(&current)) else {
        return;
    };
    if instance_id(&selection.path) == instance_id(&current) {
        return; // es el preset que ya está abierto
    }
    let Some(instance) = SingleInstance::acquire(&instance_id(&selection.path)) else {
        let name = selection.loaded.preset.name;
        notify(hwnd, Some(trf(T::PresetInUse, &[&name])));
        return;
    };
    let notice = with_app(|app| app.load_preset(selection, instance)).flatten();
    notify(hwnd, notice);
}

/// Menú de una pestaña (clic derecho sobre su cabecera).
fn show_tab_menu(hwnd: HWND, t: usize) {
    let Some(menu) = with_app(|app| {
        app.cancel_drag();
        menu::build_tab(&app.config, t)
    }) else {
        return;
    };
    let (x, y) = cursor_pos();
    let cmd = track_menu(hwnd, &menu, x, y);
    drop(menu);
    if cmd > 0 {
        dispatch(hwnd, cmd);
    }
}

/// Eliminar una pestaña. Si tiene entradas, el usuario decide qué hacer con ellas (nunca se
/// eliminan en silencio): moverlas a otra pestaña con sus estadísticas, o dejar de monitorizarlas
/// (su recuento sigue en la memoria del perfil). Sin entradas, se pide confirmación.
fn delete_tab(hwnd: HWND, t: usize) {
    let Some((name, count, other)) = with_app(|app| {
        let c = &app.config;
        let other = if t == 0 { 1 } else { 0 };
        (
            c.tabs.get(t).map(|x| x.name.clone()).unwrap_or_default(),
            c.tab_key_range(t).len(),
            c.tabs.get(other).map(|x| (other, x.name.clone())),
        )
    }) else {
        return;
    };
    let Some((other, other_name)) = other else {
        notify(hwnd, Some(tr(T::TabLastCannotDelete).to_owned()));
        return;
    };
    // Cuadros modales fuera de cualquier préstamo de la aplicación.
    let what = if count == 0 {
        let answer = win::ask(
            hwnd,
            &trf(T::TabDeleteEmptyConfirm, &[&name]),
            MB_OKCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2,
        );
        if answer != IDOK {
            return;
        }
        crate::tabs::RemoveTab::DropEntries
    } else {
        let answer = win::ask(
            hwnd,
            &trf(T::TabDeleteWithEntries, &[&name, &count, &other_name]),
            MB_YESNOCANCEL | MB_ICONWARNING | MB_DEFBUTTON3,
        );
        match answer {
            IDYES => crate::tabs::RemoveTab::MoveTo(other),
            IDNO => crate::tabs::RemoveTab::DropEntries,
            _ => return,
        }
    };
    let notice = with_app(|app| app.delete_tab(t, what)).flatten();
    notify(hwnd, notice);
}

fn pick_color(hwnd: HWND, cmd: u32) {
    let Some((initial, mut custom)) = with_app(|app| (app.color(cmd), app.custom_colors)) else {
        return;
    };
    // SAFETY: CHOOSECOLORW es POD; `custom` (16 COLORREF) vive durante la llamada modal.
    let chosen = unsafe {
        let mut cc: CHOOSECOLORW = zeroed();
        cc.lStructSize = size_of::<CHOOSECOLORW>() as u32;
        cc.hwndOwner = hwnd;
        cc.rgbResult = render::colorref(initial);
        cc.lpCustColors = custom.as_mut_ptr();
        cc.Flags = CC_RGBINIT | CC_FULLOPEN;
        (ChooseColorW(&mut cc) != 0).then(|| render::rgb_from_colorref(cc.rgbResult))
    };
    let notice = with_app(|app| {
        app.custom_colors = custom;
        chosen.and_then(|c| app.set_color(cmd, c))
    })
    .flatten();
    notify(hwnd, notice);
}

impl App {
    /// Solicita un repintado respetando [`MIN_FRAME`].
    fn request_frame(&mut self) {
        if self.frame_pending {
            return;
        }
        // Con «KPS con decimales» el límite baja a 1 ms: el valor puede cambiar cada milisegundo.
        let min_frame = if self.precision.is_some() {
            PRECISION_PERIOD
        } else {
            MIN_FRAME
        };
        let since = self.last_paint.map_or(min_frame, |t| t.elapsed());
        if since >= min_frame {
            invalidate(self.hwnd);
        } else {
            let wait = (min_frame - since).as_millis() as u32 + 1;
            // SAFETY: temporizador de la ventana propia.
            unsafe { SetTimer(self.hwnd, TIMER_FRAME, wait, None) };
            self.frame_pending = true;
        }
    }

    /// Totales de esta ejecución del preset: lo ya retirado de la sesión + la sesión en curso.
    fn run_ledger(&self) -> Ledger {
        let mut run = self.active.committed.clone();
        run.absorb(&self.shared.session_ledger());
        run
    }

    /// Anota cuándo se alcanzó el máximo de KPS de esta ejecución (fecha del récord).
    fn note_record(&mut self, run_max: u32) {
        if run_max > self.active.record.0 {
            self.active.record = (run_max, preset::now_unix());
        }
    }

    /// Estadísticas por pestaña: con la opción «independientes» y al menos dos pestañas. Con una
    /// sola pestaña la cabecera muestra exactamente lo mismo que en versiones anteriores.
    fn tab_scope(&self) -> bool {
        self.config.stats_scope == crate::config::StatsScope::Independent
            && self.config.tabs.len() >= 2
    }

    fn active_tab_id(&self) -> u32 {
        self.config
            .tabs
            .get(self.config.active_tab)
            .map_or(1, |t| t.id)
    }

    /// Estadísticas históricas: memoria del preset + esta ejecución. En el ámbito por pestaña,
    /// el total es la suma de las entradas de la pestaña y el récord es el de la pestaña.
    fn historical(&self, session: &Snapshot) -> Snapshot {
        let a = &self.active;
        let mut d = *session;
        for (i, &key) in self.view_keys.iter().enumerate().take(MAX_KEYS) {
            d.per_key_total[i] =
                a.memory.get(key) + a.committed.get(key) + session.per_key_total[i];
        }
        if self.tab_scope() {
            let id = self.active_tab_id();
            d.total = d.per_key_total[..self.view_keys.len().min(MAX_KEYS)]
                .iter()
                .sum();
            d.max_kps = a
                .memory
                .tab(id)
                .map_or(0, |t| t.max_kps)
                .max(a.committed.tab_max(id))
                .max(session.max_kps);
        } else {
            d.total = a.memory.total_presses + a.committed.total + session.total;
            d.max_kps = a
                .memory
                .max_kps
                .max(a.committed.max_kps)
                .max(session.max_kps);
        }
        d
    }

    fn paint(&mut self, hdc: windows_sys::Win32::Graphics::Gdi::HDC) {
        let now = Instant::now();
        self.last_paint = Some(now);
        // Instantánea en el orden de la interfaz (ver `SessionStats::snapshot_for`).
        let (session, held) = if self.tab_scope() {
            self.shared
                .view_tab(&self.view_keys, self.active_tab_id(), now)
        } else {
            let v = self.shared.view(&self.view_keys, now);
            self.note_record(v.0.max_kps.max(self.active.committed.max_kps));
            v
        };
        let (snapshot, header_words) = if self.config.show_session_stats {
            (session, [tr(T::HeaderMax), tr(T::HeaderSession)])
        } else {
            (
                self.historical(&session),
                [tr(T::HeaderRecord), tr(T::HeaderTotal)],
            )
        };
        let capture_ok = self.capture.is_some() && self.shared.active.load(Ordering::Acquire);
        let status = match self.binding {
            Some(_) => Status::Binding(&self.bind_prompt),
            None if capture_ok => Status::Active,
            None => Status::Inactive,
        };
        let mut client: RECT = unsafe { zeroed() };
        // SAFETY: ventana propia; puntero a un RECT local.
        unsafe { GetClientRect(self.hwnd, &mut client) };
        // Con teclado y ratón a la vez, el KPS se desglosa por dispositivo.
        let keys = &self.view_keys;
        let has = |d: Device| keys.iter().any(|k| k.device() == d);
        let device_kps = (has(Device::Keyboard) && has(Device::Mouse)).then(|| {
            keys.iter()
                .zip(session.per_key_kps.iter())
                .fold((0, 0), |(kb, ms), (k, &n)| match k.device() {
                    Device::Keyboard => (kb + n, ms),
                    Device::Mouse => (kb, ms + n),
                })
        });
        let drag = self.drag_view().map(|d| DragView {
            label: self.labels_wide.get(d.from).map_or(&[][..], Vec::as_slice),
            ..d
        });
        self.paints += 1;
        // KPS con decimales: el último valor del temporizador de 1 ms (calculado hace menos de un
        // milisegundo) o, si no está en marcha, la misma estimación calculada ahora.
        let kps_text = self.config.kps_display.decimals_enabled.then(|| {
            let value = match &self.precision {
                Some(p) => f64::from_bits(p.value.load(Ordering::Acquire)),
                None => self.fraction.update(&session, now),
            };
            format_kps(value, self.config.kps_display.decimals)
        });
        let view = View {
            kps_text: kps_text.as_deref(),
            snapshot: &snapshot,
            labels: &self.labels_wide,
            held,
            config: &self.config,
            keys: &self.view_keys,
            lines: &self.view_lines,
            cols: &self.view_cols,
            tabs: &self.tab_names,
            active_tab: self.config.active_tab,
            tab_drag: self.tab_drag_view(),
            status,
            hint: &self.hint,
            header_words,
            edit: self.edit,
            drag,
            device_kps,
        };
        self.renderer.paint(hdc, client.right, client.bottom, &view);

        // Programa el repintado para el instante en que caduca la pulsación más antigua (nunca
        // antes de MIN_FRAME: en una ráfaga caducan pulsaciones cada milisegundo y se agrupan).
        // SAFETY: temporizador de la ventana propia.
        unsafe {
            match snapshot.next_change {
                Some(t) => {
                    let wait = t.saturating_duration_since(now).max(MIN_FRAME);
                    let ms = wait.as_millis().min(1000) as u32 + 1;
                    SetTimer(self.hwnd, TIMER_DECAY, ms, None);
                }
                None => {
                    KillTimer(self.hwnd, TIMER_DECAY);
                }
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Organizar entradas (arrastrar y soltar)
    // -----------------------------------------------------------------------------------------

    /// Zona de las entradas, separación y celdas: la misma geometría que dibuja el renderizador.
    fn geometry(&self) -> (layout::Rect, i32, Vec<layout::Rect>) {
        let mut client: RECT = unsafe { zeroed() };
        // SAFETY: ventana propia; puntero a un RECT local.
        unsafe { GetClientRect(self.hwnd, &mut client) };
        let (area, gap) = render::keys_area(
            client.right,
            client.bottom,
            self.config.compact,
            self.tab_names.len(),
        );
        let cells = layout::cells(
            area,
            gap,
            &self.view_lines,
            &self.view_cols,
            self.config.vertical,
        );
        (area, gap, cells)
    }

    /// Celda vacía de la cuadrícula bajo el punto, en modo «Organizar»: (línea, columna). Sirve
    /// para añadir una entrada justo ahí.
    fn empty_cell_at(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        if !self.can_arrange() || self.cell_at(x, y).is_some() {
            return None;
        }
        let (area, gap, _) = self.geometry();
        let lines = &self.view_lines;
        match layout::target_at(
            area,
            gap,
            lines,
            &self.view_cols,
            self.config.vertical,
            x,
            y,
        )? {
            Target::Cell { line, col } => Some((line, col)),
            Target::NewLine { .. } => None,
        }
    }

    /// Cabeceras de las pestañas (misma geometría que se dibuja).
    fn tab_rects(&self) -> Vec<layout::Rect> {
        let mut client: RECT = unsafe { zeroed() };
        // SAFETY: ventana propia; puntero a un RECT local.
        unsafe { GetClientRect(self.hwnd, &mut client) };
        render::tab_rects(
            client.right,
            client.bottom,
            self.config.compact,
            self.tab_names.len(),
        )
    }

    /// Pestaña bajo el punto (coordenadas de cliente).
    fn tab_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.is_visible() || self.binding.is_some() {
            return None;
        }
        self.tab_rects().iter().position(|r| r.contains(x, y))
    }

    fn can_arrange(&self) -> bool {
        self.edit && self.binding.is_none() && !self.view_keys.is_empty() && self.is_visible()
    }

    /// ¿Está el punto (coordenadas de cliente) en la zona de entradas, en modo organizar?
    fn in_edit_zone(&self, x: i32, y: i32) -> bool {
        if !self.can_arrange() {
            return false;
        }
        let (area, gap, _) = self.geometry();
        let m = gap.max(2);
        layout::Rect {
            left: area.left - m,
            top: area.top - m,
            right: area.right + m,
            bottom: area.bottom + m,
        }
        .contains(x, y)
    }

    fn cell_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.can_arrange() {
            return None;
        }
        let (_, _, cells) = self.geometry();
        layout::cell_at(&cells, x, y).filter(|&i| i < self.view_keys.len())
    }

    /// Pulsación sobre una entrada: arrastre pendiente (aún no activo).
    fn begin_drag(&mut self, x: i32, y: i32) -> bool {
        self.drag = None;
        let Some(from) = self.cell_at(x, y) else {
            return false;
        };
        self.drag = Some(Drag {
            from,
            grab: (x, y),
            cursor: (x, y),
            active: false,
            target: None,
            result: None,
            base: (
                self.view_keys.clone(),
                self.view_lines.clone(),
                self.config.vertical,
            ),
            base_cols: self.view_cols.clone(),
            tab_target: None,
        });
        true
    }

    /// Movimiento durante un arrastre. Devuelve `Some(destino válido)` si el arrastre está activo.
    /// No modifica la configuración ni escribe nada: solo recalcula el destino y repinta.
    fn update_drag(&mut self, x: i32, y: i32) -> Option<bool> {
        let (area, gap, _) = self.geometry();
        let active_tab = self.config.active_tab;
        let over_tab = self
            .tab_rects()
            .iter()
            .position(|r| r.contains(x, y))
            .filter(|&t| t != active_tab);
        let drag = self.drag.as_mut()?;
        drag.cursor = (x, y);
        if !drag.active {
            let (cx, cy) = drag_threshold();
            if (x - drag.grab.0).abs() < cx && (y - drag.grab.1).abs() < cy {
                return None;
            }
            drag.active = true;
        }
        let (keys, lines, vertical) = &drag.base;
        // Sobre otra pestaña: soltar mueve la entrada a esa pestaña.
        drag.tab_target = over_tab;
        let target = if over_tab.is_some() {
            None
        } else {
            layout::target_at(area, gap, lines, &drag.base_cols, *vertical, x, y)
        };
        if target != drag.target {
            drag.target = target;
            drag.result =
                target.and_then(|t| layout::apply(keys, lines, &drag.base_cols, drag.from, t));
        }
        let valid = drag.target.is_some() || drag.tab_target.is_some();
        self.request_frame();
        Some(valid)
    }

    /// Soltar: aplica el resultado (si lo hay) en una sola operación y lo guarda una vez.
    fn finish_drag(&mut self, x: i32, y: i32) -> Option<String> {
        if self.drag.as_ref().is_some_and(|d| d.active) {
            self.update_drag(x, y);
        }
        let drag = self.drag.take()?;
        invalidate(self.hwnd);
        if !drag.active {
            return None; // fue un clic, no un arrastre
        }
        let (base_keys, base_lines, base_vertical) = &drag.base;
        if self.view_keys != *base_keys
            || self.view_lines != *base_lines
            || self.view_cols != drag.base_cols
            || self.config.vertical != *base_vertical
        {
            return None; // la distribución cambió durante el arrastre: se descarta
        }
        if let Some(dst) = drag.tab_target {
            // Traslado a otra pestaña: la entrada (y sus estadísticas) pasan a esa pestaña.
            let key = *base_keys.get(drag.from)?;
            if !self.config.move_key_to_tab(key, dst) {
                return None;
            }
            return self.keys_changed();
        }
        let (keys, lines, cols) = drag.result?; // fuera de la zona o en el mismo sitio
        let t = self.config.active_tab;
        if !self.config.set_view(t, &keys, &lines, &cols) {
            return None;
        }
        self.keys_changed()
    }

    // -----------------------------------------------------------------------------------------
    // Pestañas
    // -----------------------------------------------------------------------------------------

    /// Pulsación sobre la cabecera de una pestaña (un clic la activa al soltar).
    fn begin_tab_press(&mut self, x: i32, y: i32) -> bool {
        let Some(from) = self.tab_at(x, y) else {
            return false;
        };
        self.drag = None;
        self.tab_drag = Some(TabDrag {
            from,
            grab: (x, y),
            active: false,
            to: None,
        });
        true
    }

    /// Movimiento con una cabecera pulsada: en modo «Organizar», arrastrarla la reordena.
    fn update_tab_drag(&mut self, x: i32, y: i32) -> bool {
        let rects = self.tab_rects();
        let edit = self.edit;
        let Some(d) = self.tab_drag.as_mut() else {
            return false;
        };
        if !edit {
            return true;
        }
        if !d.active {
            let (cx, cy) = drag_threshold();
            if (x - d.grab.0).abs() < cx && (y - d.grab.1).abs() < cy {
                return true;
            }
            d.active = true;
        }
        // Posición de inserción: antes de la primera cabecera cuyo centro queda a la derecha.
        let slot = rects
            .iter()
            .take_while(|r| (r.left + r.right) / 2 < x)
            .count();
        let to = if slot > d.from { slot - 1 } else { slot };
        d.to = (to != d.from && to < rects.len()).then_some(to);
        self.request_frame();
        true
    }

    fn finish_tab_press(&mut self, x: i32, y: i32) -> Option<String> {
        let d = self.tab_drag.take()?;
        invalidate(self.hwnd);
        if !d.active {
            return if self.tab_at(x, y) == Some(d.from) {
                self.select_tab(d.from)
            } else {
                None
            };
        }
        let to = d.to?;
        if !self.config.move_tab(d.from, to) {
            return None;
        }
        self.keys_changed()
    }

    fn tab_drag_view(&self) -> Option<render::TabDragView> {
        let d = self.tab_drag.as_ref().filter(|d| d.active)?;
        let rects = self.tab_rects();
        let indicator = d.to.and_then(|to| {
            // Barra en el borde por el que entraría la pestaña.
            let r = rects.get(to)?;
            let x = if to > d.from { r.right + 1 } else { r.left - 2 };
            Some(RECT {
                left: x - 1,
                top: r.top,
                right: x + 2,
                bottom: r.bottom,
            })
        });
        Some(render::TabDragView {
            from: d.from,
            indicator,
        })
    }

    fn select_tab(&mut self, t: usize) -> Option<String> {
        if t >= self.config.tabs.len() || t == self.config.active_tab {
            return None;
        }
        self.cancel_drag();
        self.config.active_tab = t;
        self.refresh_labels();
        self.sync_runtime(false);
        self.persist()
    }

    fn new_tab(&mut self, name: &str) -> Option<String> {
        // Al pasar de una a dos pestañas, la primera hereda el récord y el historial del perfil:
        // hasta ahora toda la actividad era suya.
        if self.config.tabs.len() == 1 {
            let first = self.config.tabs[0].id;
            let m = &mut self.active.memory;
            if m.tab(first).is_none() && (m.max_kps > 0 || !m.history.is_empty()) {
                m.tabs.push(crate::preset::TabMemory {
                    id: first,
                    max_kps: m.max_kps,
                    max_kps_at: m.max_kps_at,
                    history: m.history.clone(),
                });
            }
        }
        let t = self
            .config
            .add_tab(name)
            .ok_or(())
            .map_err(|_| trf(T::TabLimit, &[&crate::tabs::MAX_TABS]));
        match t {
            Ok(t) => {
                self.config.active_tab = t;
                self.keys_changed()
            }
            Err(e) => Some(e),
        }
    }

    fn rename_tab(&mut self, t: usize, name: &str) -> Option<String> {
        if !self.config.rename_tab(t, name) {
            return None;
        }
        self.keys_changed()
    }

    fn delete_tab(&mut self, t: usize, what: crate::tabs::RemoveTab) -> Option<String> {
        self.cancel_drag();
        if !self.config.remove_tab(t, what) {
            return None;
        }
        self.keys_changed()
    }

    /// «Abrir otra instancia»: inicia otro proceso de KPS Counter con el selector de perfiles,
    /// sin tocar esta instancia. Los perfiles abiertos aquí aparecen allí como «en uso».
    fn open_new_instance(&mut self) -> Option<String> {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => return Some(trf(T::ErrNewInstance, &[&e])),
        };
        // Guardar antes: la otra instancia muestra en el selector los datos actuales.
        self.save_now();
        match std::process::Command::new(exe)
            .arg("--presets-dir")
            .arg(&self.presets_dir)
            .spawn()
        {
            Ok(_) => None,
            Err(e) => Some(trf(T::ErrNewInstance, &[&e])),
        }
    }

    /// Cambia el idioma de la interfaz y lo guarda en la configuración global.
    fn set_language(&mut self, lang: crate::i18n::Lang) -> Option<String> {
        crate::i18n::set_lang(lang);
        let saved = crate::settings::update(&self.settings_path, |s| s.language = lang);
        self.bind_prompt = wide_no_nul(tr(T::BindPrompt));
        self.refresh_labels();
        self.refresh_hint();
        self.tray.set_preset(self.hwnd, &self.active.name);
        invalidate(self.hwnd);
        saved
            .err()
            .map(|e| trf(T::ErrSaveFailed, &[&self.settings_path.display(), &e]))
    }

    /// Aplica el idioma guardado por otra instancia (se consulta al abrir el menú).
    fn reload_language(&mut self) {
        let lang = crate::settings::load(&self.settings_path).language;
        if lang != crate::i18n::lang() {
            crate::i18n::set_lang(lang);
            self.bind_prompt = wide_no_nul(tr(T::BindPrompt));
            self.refresh_labels();
            self.refresh_hint();
            self.tray.set_preset(self.hwnd, &self.active.name);
            invalidate(self.hwnd);
        }
    }

    /// Cancela el arrastre en curso sin cambiar nada. Devuelve si había uno.
    fn cancel_drag(&mut self) -> bool {
        let had = self.drag.take().is_some() | self.tab_drag.take().is_some();
        if had {
            invalidate(self.hwnd);
        }
        had
    }

    fn cancel_drag_by_click(&mut self) -> bool {
        let had = self.cancel_drag();
        self.swallow_rbutton_up = had;
        had
    }

    fn set_edit(&mut self, on: bool) {
        self.cancel_drag();
        if self.edit == on {
            return;
        }
        self.edit = on;
        if on && !self.is_visible() {
            self.set_visible(true);
        }
        // En modo organizar se desactiva temporalmente «ignorar clics».
        self.apply_window_style();
    }

    /// Estado visual del arrastre activo para el renderizador (sin el texto, que se toma
    /// prestado al construir la vista).
    fn drag_view(&self) -> Option<DragView<'static>> {
        let drag = self.drag.as_ref().filter(|d| d.active)?;
        let (area, gap, cells) = self.geometry();
        let cell = render::to_rect(*cells.get(drag.from)?);
        // Copia al 80 % alrededor del punto agarrado (que sigue bajo el cursor): deja ver la
        // barra de inserción y las entradas vecinas.
        let (gx, gy) = drag.grab;
        let (cx, cy) = drag.cursor;
        let shrink = |a: i32, origin: i32| origin + (a - origin) * 4 / 5;
        let ghost = RECT {
            left: shrink(cell.left, gx) + cx - gx,
            top: shrink(cell.top, gy) + cy - gy,
            right: shrink(cell.right, gx) + cx - gx,
            bottom: shrink(cell.bottom, gy) + cy - gy,
        };
        let (_, lines, vertical) = &drag.base;
        let (indicator, indicator_frame) = match (drag.target, &drag.result) {
            (Some(t), Some(_)) => {
                let (r, frame) =
                    layout::indicator(area, gap, lines, &drag.base_cols, *vertical, t, gap.max(3));
                (Some(render::to_rect(r)), frame)
            }
            _ => (None, false),
        };
        let tab_target = drag
            .tab_target
            .and_then(|t| self.tab_rects().get(t).copied())
            .map(render::to_rect);
        Some(DragView {
            from: drag.from,
            ghost,
            indicator,
            indicator_frame,
            label: &[],
            valid: drag.target.is_some() || tab_target.is_some(),
            tab_target,
        })
    }

    /// Cambio de distribución sin cambiar las entradas (orientación, líneas).
    fn layout_changed(&mut self) -> Option<String> {
        self.config.normalize();
        self.ensure_room();
        invalidate(self.hwnd);
        self.persist()
    }

    /// Si la distribución deja las celdas por debajo del tamaño legible, agranda la ventana lo
    /// justo (sin salir del área de trabajo del monitor). Solo se llama al confirmar un cambio de
    /// distribución o de entradas, nunca durante un arrastre, y nunca reduce la ventana.
    fn ensure_room(&mut self) {
        if self.config.keys.is_empty() || self.drag.is_some() {
            return;
        }
        // SAFETY: consultas y cambio de tamaño de la ventana propia con estructuras locales.
        unsafe {
            if !self.is_visible() || IsIconic(self.hwnd) != 0 || IsZoomed(self.hwnd) != 0 {
                return;
            }
            let dpi = GetDpiForWindow(self.hwnd).max(96);
            let (min_w, min_h) = (scale(MIN_CELL_W, dpi), scale(MIN_CELL_H, dpi));
            let cfg = &self.config;
            let (lines, cols, tab_count) =
                (&self.view_lines, &self.view_cols, self.tab_names.len());
            let cell = |cw: i32, ch: i32| {
                let (area, gap) = render::keys_area(cw, ch, cfg.compact, tab_count);
                layout::cells(area, gap, lines, cols, cfg.vertical)
                    .first()
                    .map_or((i32::MAX, i32::MAX), |c| (c.width(), c.height()))
            };
            let mut client: RECT = zeroed();
            let mut window: RECT = zeroed();
            GetClientRect(self.hwnd, &mut client);
            GetWindowRect(self.hwnd, &mut window);
            let (cw0, ch0) = (client.right, client.bottom);
            let extra_w = (window.right - window.left) - cw0;
            let extra_h = (window.bottom - window.top) - ch0;
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            let monitor = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return;
            }
            let work = info.rcWork;
            let max_cw = (work.right - work.left) - extra_w;
            let max_ch = (work.bottom - work.top) - extra_h;
            let (mut cw, mut ch) = (cw0, ch0);
            for _ in 0..1000 {
                let (w, h) = cell(cw, ch);
                if h < min_h && ch < max_ch {
                    ch = (ch + 8).min(max_ch);
                } else if w < min_w && cw < max_cw {
                    cw = (cw + 8).min(max_cw);
                } else {
                    break;
                }
            }
            if (cw, ch) == (cw0, ch0) {
                return;
            }
            let (w, h) = (cw + extra_w, ch + extra_h);
            let x = window.left.min(work.right - w).max(work.left);
            let y = window.top.min(work.bottom - h).max(work.top);
            SetWindowPos(
                self.hwnd,
                null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.remember_geometry();
    }

    fn is_visible(&self) -> bool {
        // SAFETY: consulta sobre la ventana propia.
        unsafe { IsWindowVisible(self.hwnd) != 0 }
    }

    fn set_visible(&mut self, visible: bool) {
        // SW_SHOWNOACTIVATE: al mostrarla con el atajo no se roba el foco al juego.
        // SAFETY: ventana propia.
        unsafe { ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        // Oculta: el temporizador de 1 ms se detiene (no hay nada que dibujar).
        self.sync_runtime(true);
    }

    /// Recalcula la vista de la pestaña activa (entradas, líneas, nombres) y las etiquetas en el
    /// idioma actual. Se llama tras cualquier cambio de entradas, pestañas o idioma.
    fn refresh_labels(&mut self) {
        let (keys, lines) = self.config.view(self.config.active_tab);
        self.view_cols = self.config.view_cols(self.config.active_tab);
        self.view_keys = keys;
        self.view_lines = lines;
        self.tab_names = if self.config.tabs.len() >= 2 {
            self.config
                .tabs
                .iter()
                .map(|t| wide_no_nul(&t.name))
                .collect()
        } else {
            Vec::new()
        };
        self.labels = self.view_keys.iter().map(|&k| win::key_label(k)).collect();
        self.descriptions = self
            .view_keys
            .iter()
            .map(|&k| win::input_description(k))
            .collect();
        self.labels_wide = self.labels.iter().map(|l| wide_no_nul(l)).collect();
        invalidate(self.hwnd);
    }

    fn refresh_hint(&mut self) {
        self.hotkey_label = win::hotkey_label(self.config.hotkey);
        let hint = if self.hotkey_ok {
            trf(T::HintHide, &[&self.hotkey_label])
        } else {
            trf(T::HintUnavailable, &[&self.hotkey_label])
        };
        self.hint = wide_no_nul(&hint);
        invalidate(self.hwnd);
    }

    fn build_menu(&mut self) -> PopupMenu {
        let summary = self.memory_summary();
        let counts = win::mouse_button_counts();
        let mouse_info = match counts.as_slice() {
            [] => tr(T::MouseNone).to_owned(),
            [n] => trf(T::MouseOne, &[n]),
            list => trf(
                T::MouseMany,
                &[
                    &list.len(),
                    &list
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                ],
            ),
        };
        let all_descriptions: Vec<String> = self
            .config
            .keys
            .iter()
            .map(|&k| win::input_description(k))
            .collect();
        let precision_info = self.precision_info();
        menu::build(&MenuState {
            config: &self.config,
            labels: &all_descriptions,
            edit: self.edit,
            mouse_info: &mouse_info,
            visible: self.is_visible(),
            binding: self.binding.is_some(),
            capture_ok: self.capture.is_some(),
            hotkey: &self.hotkey_label,
            hotkey_ok: self.hotkey_ok,
            preset_name: &self.active.name,
            memory_summary: &summary,
            autostart: &crate::startup::state(),
            precision_info: &precision_info,
            settings: crate::settings::load(&self.settings_path),
        })
    }

    /// Frecuencias medidas del modo «KPS con decimales» para el menú. Distingue la frecuencia de
    /// cálculo (objetivo 1000 Hz) de los fotogramas realmente dibujados y del refresco del monitor.
    fn precision_info(&mut self) -> Vec<String> {
        if !self.config.kps_display.decimals_enabled {
            return Vec::new();
        }
        let Some(p) = &self.precision else {
            return vec![tr(T::PrecisionPaused).to_owned()];
        };
        let ticks = p.ticker.stats.ticks.load(Ordering::Relaxed);
        let now = Instant::now();
        if let Some((t0, ticks0, paints0)) = self.meter {
            let secs = now.duration_since(t0).as_secs_f64();
            if secs >= 0.25 {
                self.measured = Some((
                    (ticks - ticks0) as f64 / secs,
                    (self.paints - paints0) as f64 / secs,
                ));
                self.meter = Some((now, ticks, self.paints));
            }
        }
        let mut lines = Vec::new();
        match self.measured {
            Some((hz, fps)) => {
                lines.push(trf(T::PrecisionCalc, &[&format!("{hz:.0}")]));
                lines.push(trf(T::PrecisionDraw, &[&format!("{fps:.0}")]));
            }
            None => lines.push(tr(T::PrecisionMeasuring).to_owned()),
        }
        let refresh = monitor_refresh(self.hwnd);
        lines.push(trf(
            T::PrecisionMonitor,
            &[
                &refresh.map_or(tr(T::RefreshUnknown).to_owned(), |r| format!("{r} Hz")),
                &tr(if p.ticker.high_resolution {
                    T::Yes
                } else {
                    T::No
                }),
            ],
        ));
        lines
    }

    /// Aplica las preferencias que tienen efecto en tiempo de ejecución (sin reiniciar): modo de
    /// autoguardado y KPS con decimales. Cada función es independiente de las demás.
    /// `write`: al activar el autoguardado por pulsación, escribir ya el estado actual.
    fn sync_runtime(&mut self, write: bool) {
        // --- Autoguardado por pulsación ---
        let per_press = self.config.autosave.mode == AutosaveMode::PerPress;
        if per_press && !self.press_live {
            self.press_live = true;
            let ctx = self.press_context();
            self.saver.set_context(Some(ctx), write);
        } else if !per_press && self.press_live {
            self.press_live = false;
            self.saver.set_context(None, false);
        }
        self.shared
            .press_autosave
            .store(per_press, Ordering::Release);

        // --- Autoguardado por intervalo ---
        let wanted = (self.config.autosave.mode == AutosaveMode::Interval)
            .then_some(self.config.autosave.interval_ms);
        if self.autosave_ticker.as_ref().map(|(_, ms)| *ms) != wanted {
            self.autosave_ticker = None; // detiene el anterior
            if let Some(ms) = wanted {
                let (target, pending) = (self.hwnd as isize, self.autosave_pending.clone());
                self.autosave_ticker = Ticker::start(
                    "kps-autosave",
                    Duration::from_millis(u64::from(ms)),
                    move || {
                        // Un solo aviso pendiente a la vez: la cola de la interfaz nunca se satura.
                        // SAFETY: PostMessageW es seguro entre hilos.
                        post_once(&pending, || unsafe {
                            PostMessageW(target as HWND, WM_APP_AUTOSAVE, 0, 0) != 0
                        });
                    },
                )
                .map(|t| (t, ms));
                if self.autosave_ticker.is_none() {
                    self.pending_notices
                        .push(tr(T::ErrAutosaveTimer).to_owned());
                }
            }
        }

        // --- KPS con decimales a 1000 Hz (solo con la ventana visible) ---
        let kd = self.config.kps_display;
        let wanted = kd.decimals_enabled && self.is_visible();
        // Ámbito del cálculo: la pestaña activa (estadísticas independientes) o toda la instancia.
        let scope = self
            .tab_scope()
            .then(|| (self.active_tab_id(), self.view_keys.clone()));
        let current = self
            .precision
            .as_ref()
            .map(|p| (p.decimals, p.scope.clone()));
        if !wanted {
            self.precision = None;
        } else if current != Some((kd.decimals, scope.clone())) {
            self.precision = None;
            let value = Arc::new(AtomicU64::new(0f64.to_bits()));
            let pending = Arc::new(AtomicBool::new(false));
            let (shared, v, pend) = (self.shared.clone(), value.clone(), pending.clone());
            let (target, decimals) = (self.hwnd as isize, kd.decimals);
            let mut fraction = FractionalKps::default();
            let mut shown = String::new();
            let tab = scope.clone();
            let ticker = Ticker::start("kps-precision", PRECISION_PERIOD, move || {
                // Cálculo con las marcas temporales reales de las pulsaciones (bajo el mutex).
                let now = Instant::now();
                let s = match &tab {
                    Some((id, keys)) => shared.view_tab(keys, *id, now).0,
                    None => shared.snapshot(now),
                };
                let f = fraction.update(&s, now);
                v.store(f.to_bits(), Ordering::Release);
                let text = format_kps(f, decimals);
                if text != shown {
                    shown = text;
                    // SAFETY: PostMessageW es seguro entre hilos.
                    post_once(&pend, || unsafe {
                        PostMessageW(target as HWND, WM_APP_TICK, 0, 0) != 0
                    });
                }
            });
            match ticker {
                Some(ticker) => {
                    self.meter = Some((Instant::now(), 0, self.paints));
                    self.measured = None;
                    self.precision = Some(Precision {
                        ticker,
                        value,
                        pending,
                        decimals,
                        scope,
                    });
                }
                None => self
                    .pending_notices
                    .push(tr(T::ErrPrecisionTimer).to_owned()),
            }
        }
        invalidate(self.hwnd);
    }

    /// Tras cambiar una preferencia nueva: aplicarla y guardarla (sin tocar las estadísticas).
    fn option_changed(&mut self) -> Option<String> {
        self.sync_runtime(true);
        let saved = self.persist();
        saved.or_else(|| self.take_pending_notice())
    }

    fn take_pending_notice(&mut self) -> Option<String> {
        (!self.pending_notices.is_empty()).then(|| {
            let text = self.pending_notices.join("\n\n");
            self.pending_notices.clear();
            text
        })
    }

    /// Datos para el hilo de guardado en el modo por pulsación (lo mismo que usa `preset_json`).
    fn press_context(&mut self) -> PressContext {
        let session = self.shared.session_state();
        let mut run = self.active.committed.clone();
        run.absorb(&session.ledger);
        self.note_record(run.max_kps);
        self.active.saved = (run.total, run.max_kps);
        let a = &self.active;
        PressContext {
            path: a.path.clone(),
            name: a.name.clone(),
            created_at: a.created_at,
            config: self.config.clone(),
            memory: a.memory.clone(),
            committed: a.committed.clone(),
            session_start: a.session_start,
            record: a.record,
            session,
        }
    }

    /// Líneas informativas de la memoria histórica para el menú «Estadísticas».
    fn memory_summary(&self) -> Vec<String> {
        let a = &self.active;
        let run = self.run_ledger();
        let now = preset::now_unix();
        let total = a.memory.total_presses + run.total;
        let (max, max_at) = if run.max_kps > a.memory.max_kps {
            (run.max_kps, Some(a.record.1))
        } else {
            (a.memory.max_kps, a.memory.max_kps_at)
        };
        let record = match max_at {
            Some(t) if max > 0 => format!("{max} KPS ({})", win::format_local(t)),
            _ => format!("{max} KPS"),
        };
        // Pestaña activa (con dos o más pestañas): su propio total y récord.
        let tab_line = (self.config.tabs.len() >= 2).then(|| {
            let t = self.config.active_tab;
            let id = self.active_tab_id();
            let keys = &self.config.keys[self.config.tab_key_range(t)];
            let tab_total: u64 = keys.iter().map(|&k| a.memory.get(k) + run.get(k)).sum();
            let tab_max = a
                .memory
                .tab(id)
                .map_or(0, |m| m.max_kps)
                .max(run.tab_max(id));
            trf(
                T::SummaryTab,
                &[
                    &self.config.tabs[t].name,
                    &selector::group_thousands(tab_total),
                    &tab_max,
                ],
            )
        });
        let seconds = a.memory.active_seconds + (now - a.session_start).max(0) as u64;
        let first = a.memory.first_used_at.unwrap_or(a.session_start);
        let mut by_device = (0u64, 0u64);
        for (key, n) in a.memory.per_key.iter().chain(run.per_key.iter()) {
            match key.device() {
                Device::Keyboard => by_device.0 += n,
                Device::Mouse => by_device.1 += n,
            }
        }
        let mut lines: Vec<String> = tab_line.into_iter().collect();
        lines.extend([
            trf(
                T::SummaryDevices,
                &[
                    &selector::group_thousands(by_device.0),
                    &selector::group_thousands(by_device.1),
                ],
            ),
            trf(
                T::SummaryHistory,
                &[&selector::group_thousands(total), &record],
            ),
            trf(
                T::SummarySessions,
                &[
                    &(a.memory.sessions + 1),
                    &(seconds / 3600),
                    &format!("{:02}", seconds % 3600 / 60),
                ],
            ),
            trf(
                T::SummaryFirstUse,
                &[
                    &win::format_local(first),
                    &selector::group_thousands(run.total),
                ],
            ),
        ]);
        lines
    }

    /// Texto JSON del preset: preferencias + memoria con la sesión en curso incorporada.
    fn preset_json(&mut self) -> String {
        let now = preset::now_unix();
        let run = self.run_ledger();
        self.note_record(run.max_kps);
        let a = &mut self.active;
        let session = SessionRecord {
            started_at: a.session_start,
            ended_at: now.max(a.session_start),
            presses: run.total,
            max_kps: run.max_kps,
        };
        let record_at = (a.record.0 == run.max_kps).then_some(a.record.1);
        let memory = a.memory.with_session_tabs(
            &run,
            &session,
            record_at,
            &self.config.tab_presses(&run.per_key),
        );
        a.saved = (run.total, run.max_kps);
        let preset = Preset {
            name: a.name.clone(),
            created_at: a.created_at,
            config: self.config.clone(),
            memory,
        };
        preset::to_json(&preset, now)
    }

    /// Encola el guardado del preset (no bloquea). Devuelve un aviso si un guardado anterior
    /// falló (cada error distinto se muestra una sola vez).
    fn persist(&mut self) -> Option<String> {
        self.quiet_start = false;
        if self.press_live {
            // Modo por pulsación: todas las escrituras de este preset las compone el hilo de
            // guardado, en orden, a partir del contexto (así nunca se mezclan dos fuentes).
            let ctx = self.press_context();
            self.saver.set_context(Some(ctx), true);
        } else {
            let text = self.preset_json();
            self.saver.save(self.active.path.clone(), text);
        }
        self.saver_error()
    }

    fn saver_error(&mut self) -> Option<String> {
        let error = self.saver.take_error()?;
        if self.last_error.as_ref() == Some(&error) {
            return None;
        }
        self.last_error = Some(error.clone());
        Some(error)
    }

    /// Guarda y espera a que el archivo esté escrito (al cerrar o cambiar de preset).
    fn save_now(&mut self) {
        // Inicio automático sin ninguna pulsación ni cambio: el archivo queda intacto.
        if self.quiet_start && self.run_ledger().total == 0 {
            self.saver.flush();
            return;
        }
        let _ = self.persist();
        self.saver.flush();
    }

    /// Guardado periódico: solo si hubo pulsaciones nuevas desde el último guardado.
    fn periodic_save(&mut self) -> Option<String> {
        let run = self.run_ledger();
        if (run.total, run.max_kps) == self.active.saved {
            return self.saver_error();
        }
        self.persist()
    }

    /// Cierra la sesión del preset actual (guardándola) y abre otro.
    fn load_preset(&mut self, selection: Selection, instance: SingleInstance) -> Option<String> {
        // El modo por pulsación se desactiva antes de cambiar de preset: ninguna pulsación en
        // vuelo puede escribirse en el archivo de otro preset. El último guardado del preset
        // anterior es un guardado normal y completo.
        if self.press_live {
            self.shared.press_autosave.store(false, Ordering::Release);
            self.press_live = false;
            self.saver.set_context(None, false);
        }
        // Retirar la sesión antes del último guardado: todo lo pulsado hasta aquí pertenece al
        // preset anterior y la sesión del nuevo empieza vacía.
        let taken = self.shared.take_session();
        self.active.committed.absorb(&taken);
        self.save_now();

        let Selection { path, loaded } = selection;
        let Preset {
            name,
            created_at,
            config,
            memory,
        } = loaded.preset;
        let now = preset::now_unix();
        // Al sustituir `active` se libera el bloqueo de instancia del preset anterior.
        self.active = Active {
            path,
            name,
            created_at,
            memory,
            committed: Ledger::default(),
            session_start: now,
            record: (0, now),
            saved: (u64::MAX, 0),
            _instance: instance,
        };
        self.config = config;
        if let Some(capture) = &self.capture {
            capture.send(Command::CancelBind);
        }
        self.binding = None;
        self.drag = None;
        self.edit = false;
        let title = window_title(&self.active.name);
        // SAFETY: ventana propia; cadena terminada en NUL.
        unsafe { SetWindowTextW(self.hwnd, title.as_ptr()) };
        self.tray.set_preset(self.hwnd, &self.active.name);
        self.apply_window_style();
        if let Some((x, y, w, h)) = saved_geometry(&self.config) {
            // SAFETY: ventana propia.
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
        }
        self.register_hotkey();
        self.quiet_start = false;
        let notice = self.keys_changed();
        // Preferencias de autoguardado y visualización del preset recién cargado.
        self.sync_runtime(true);
        notice.or_else(|| self.take_pending_notice())
    }

    /// Borra la memoria histórica del preset actual (tras confirmarlo el usuario). Antes guarda
    /// una copia con fecha del archivo.
    fn clear_memory(&mut self) -> Option<String> {
        self.save_now();
        if self.active.path.exists() {
            if let Err(e) = preset::dated_copy(&self.active.path, "cleared") {
                return Some(trf(T::ErrClearBackup, &[&e]));
            }
        }
        let _ = self.shared.take_session();
        let now = preset::now_unix();
        let a = &mut self.active;
        a.memory = Memory::default();
        a.committed = Ledger::default();
        a.session_start = now;
        a.record = (0, now);
        invalidate(self.hwnd);
        self.persist()
    }

    fn apply_window_style(&self) {
        let cfg = &self.config;
        // SAFETY: modificación de estilos de la ventana propia seguida de SWP_FRAMECHANGED, que es
        // lo que exige la documentación para que Windows aplique el cambio.
        unsafe {
            // Sin bordes: WS_SYSMENU y WS_MINIMIZEBOX no dibujan nada sin barra de título, pero
            // mantienen el menú de la ventana en la barra de tareas y permiten que su botón
            // minimice/oculte la ventana como con bordes.
            let mut style = if cfg.borderless {
                WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX
            } else {
                WS_OVERLAPPEDWINDOW & !WS_MAXIMIZEBOX
            };
            if self.is_visible() {
                style |= WS_VISIBLE;
            }
            let mut ex = WS_EX_LAYERED;
            if cfg.click_through && !self.edit {
                ex |= WS_EX_TRANSPARENT;
            }
            SetWindowLongPtrW(self.hwnd, GWL_STYLE, style as isize);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex as isize);
            let alpha = (u32::from(cfg.opacity) * 255 / 100) as u8;
            let mut flags = LWA_ALPHA;
            if cfg.transparent_background {
                flags |= LWA_COLORKEY;
            }
            SetLayeredWindowAttributes(self.hwnd, render::COLOR_KEY, alpha, flags);
            let z = if cfg.always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            SetWindowPos(
                self.hwnd,
                z,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        // Tras cambiar el estilo, se vuelve a asignar el icono incrustado (ventana y barra de tareas).
        self.tray.set_window_icons(self.hwnd);
        invalidate(self.hwnd);
    }

    fn register_hotkey(&mut self) -> bool {
        let hk = self.config.hotkey;
        // SAFETY: atajo asociado a la ventana propia; Unregister de un id no registrado no falla.
        self.hotkey_ok = unsafe {
            UnregisterHotKey(self.hwnd, HOTKEY_ID);
            RegisterHotKey(
                self.hwnd,
                HOTKEY_ID,
                hk.mods | MOD_NOREPEAT,
                u32::from(hk.vk),
            ) != 0
        };
        self.refresh_hint();
        self.hotkey_ok
    }

    fn remember_geometry(&mut self) {
        // SAFETY: consultas sobre la ventana propia; puntero a un RECT local.
        unsafe {
            if !self.is_visible() || IsIconic(self.hwnd) != 0 {
                return;
            }
            let mut r: RECT = zeroed();
            if GetWindowRect(self.hwnd, &mut r) != 0 {
                self.config.window = Some(WindowGeometry {
                    x: r.left,
                    y: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                })
                .filter(WindowGeometry::is_plausible);
            }
        }
    }

    fn keys_changed(&mut self) -> Option<String> {
        self.config.normalize();
        self.ensure_room();
        self.refresh_labels();
        if let Some(capture) = &self.capture {
            capture.send(Command::SetInputs(
                self.config.keys.clone(),
                self.config.key_tab_ids(),
            ));
        }
        // La vista o el ámbito del KPS con decimales pueden haber cambiado (otra pestaña).
        self.sync_runtime(false);
        self.persist()
    }

    fn begin_bind(&mut self, target: BindTarget) -> Option<String> {
        let Some(capture) = &self.capture else {
            return Some(tr(T::ErrCaptureInactive).to_owned());
        };
        let kind = if target == BindTarget::Hotkey {
            BindKind::Hotkey
        } else {
            BindKind::Key
        };
        capture.send(Command::BeginBind(kind));
        self.cancel_drag();
        self.binding = Some(target);
        if !self.is_visible() {
            self.set_visible(true);
        }
        invalidate(self.hwnd);
        None
    }

    fn finish_bind(&mut self, result: Option<BindResult>) -> Option<String> {
        let target = self.binding.take()?;
        invalidate(self.hwnd);
        let r = result?; // cancelado con Esc
        let label = win::key_label(r.key);
        match target {
            BindTarget::AddKey => self.add_input(r.key, &label),
            BindTarget::AddKeyAt(line, col) => self.add_input_at(r.key, &label, line, col),
            BindTarget::ReplaceKey(i) => {
                if i >= self.config.keys.len() {
                    return None;
                }
                if self
                    .config
                    .keys
                    .iter()
                    .enumerate()
                    .any(|(j, &k)| j != i && k == r.key)
                {
                    return Some(trf(T::AlreadyInList, &[&label]));
                }
                self.config.keys[i] = r.key;
                self.keys_changed()
            }
            BindTarget::Hotkey => {
                let hotkey = crate::config::Hotkey {
                    vk: r.vk,
                    mods: r.mods,
                };
                if !hotkey.is_valid() {
                    return Some(tr(T::HotkeyInvalid).to_owned());
                }
                let previous = self.config.hotkey;
                self.config.hotkey = hotkey;
                if !self.register_hotkey() {
                    let label = win::hotkey_label(hotkey);
                    self.config.hotkey = previous;
                    self.register_hotkey();
                    return Some(trf(T::HotkeyTaken, &[&label]));
                }
                self.persist()
            }
        }
    }

    /// Añade una entrada (tecla, botón o rueda) al final de la última línea.
    fn add_input(&mut self, key: KeyId, label: &str) -> Option<String> {
        // Una entrada solo puede estar una vez en toda la instancia (en cualquier pestaña).
        if let Some(t) = self.config.tab_of(key) {
            let tab = self.config.tabs[t].name.clone();
            return Some(trf(T::AlreadyInTab, &[&label, &tab]));
        }
        if !self.config.add_input(key) {
            return Some(trf(T::MaxEntries, &[&MAX_KEYS]));
        }
        self.keys_changed()
    }

    /// Añade una entrada en la celda elegida (línea, columna) de la pestaña visible; si entre
    /// tanto se ocupó, al final. Ninguna otra entrada cambia de sitio.
    fn add_input_at(&mut self, key: KeyId, label: &str, line: usize, col: usize) -> Option<String> {
        if let Some(t) = self.config.tab_of(key) {
            let tab = self.config.tabs[t].name.clone();
            return Some(trf(T::AlreadyInTab, &[&label, &tab]));
        }
        if !self.config.add_input_at(key, line, col) {
            return Some(trf(T::MaxEntries, &[&MAX_KEYS]));
        }
        self.keys_changed()
    }

    fn color(&self, cmd: u32) -> u32 {
        match cmd {
            CMD_BG_COLOR => self.config.background_color,
            CMD_TEXT_COLOR => self.config.text_color,
            _ => self.config.accent_color,
        }
    }

    fn set_color(&mut self, cmd: u32, rgb: u32) -> Option<String> {
        match cmd {
            CMD_BG_COLOR => self.config.background_color = rgb,
            CMD_TEXT_COLOR => self.config.text_color = rgb,
            _ => self.config.accent_color = rgb,
        }
        invalidate(self.hwnd);
        self.persist()
    }

    /// Ejecuta un comando del menú. Devuelve un aviso para el usuario, si lo hay.
    fn command(&mut self, cmd: u32) -> Option<String> {
        // Cualquier comando (menú, atajo, bandeja) termina un arrastre pendiente sin aplicarlo.
        self.cancel_drag();
        let cfg = &mut self.config;
        match cmd {
            CMD_TOGGLE_VISIBLE => {
                // Minimizada en la barra de tareas: el icono de la bandeja y el atajo la restauran.
                // SAFETY: ventana propia.
                if unsafe { IsIconic(self.hwnd) } != 0 {
                    unsafe { ShowWindow(self.hwnd, SW_RESTORE) };
                    return self.take_pending_notice();
                }
                let visible = !self.is_visible();
                self.set_visible(visible);
                // Avisos aplazados durante el inicio automático: se muestran al abrir la ventana.
                return if visible {
                    self.take_pending_notice()
                } else {
                    None
                };
            }
            CMD_AUTOSTART => return self.toggle_autostart(),
            CMD_ALWAYS_HIDE => {
                return crate::settings::update(&self.settings_path, |s| {
                    s.always_hide = !s.always_hide
                })
                .err()
                .map(|e| trf(T::ErrSaveFailed, &[&self.settings_path.display(), &e]));
            }
            c if (CMD_MINIMIZE_BASE..CMD_MINIMIZE_BASE + 3).contains(&c) => {
                let action = crate::settings::MinimizeAction::ALL[(c - CMD_MINIMIZE_BASE) as usize];
                return crate::settings::update(&self.settings_path, |s| s.minimize = action)
                    .err()
                    .map(|e| trf(T::ErrSaveFailed, &[&self.settings_path.display(), &e]));
            }
            c if (CMD_CLOSE_BASE..CMD_CLOSE_BASE + 3).contains(&c) => {
                let action = crate::settings::CloseAction::ALL[(c - CMD_CLOSE_BASE) as usize];
                return crate::settings::update(&self.settings_path, |s| s.close = action)
                    .err()
                    .map(|e| trf(T::ErrSaveFailed, &[&self.settings_path.display(), &e]));
            }
            CMD_AUTOSAVE_OFF => {
                cfg.autosave.mode = AutosaveMode::Off;
                return self.option_changed();
            }
            CMD_KPS_DECIMALS => {
                cfg.kps_display.decimals_enabled = !cfg.kps_display.decimals_enabled;
                return self.option_changed();
            }
            c if (CMD_KPS_DECIMALS_BASE + u32::from(crate::config::MIN_KPS_DECIMALS)
                ..=CMD_KPS_DECIMALS_BASE + u32::from(crate::config::MAX_KPS_DECIMALS))
                .contains(&c) =>
            {
                cfg.kps_display.decimals = (c - CMD_KPS_DECIMALS_BASE) as u8;
                return self.option_changed();
            }
            c if (CMD_ADD_MOUSE_BASE + 1..=CMD_ADD_MOUSE_BASE + 5).contains(&c) => {
                let key = KeyId::mouse_button((c - CMD_ADD_MOUSE_BASE) as u8)?;
                return self.add_input(key, &win::input_description(key));
            }
            c if (CMD_ADD_WHEEL_BASE + 1..=CMD_ADD_WHEEL_BASE + 4).contains(&c) => {
                let direction = Wheel::ALL[(c - CMD_ADD_WHEEL_BASE - 1) as usize];
                let key = KeyId::wheel(direction);
                return self.add_input(key, &win::input_description(key));
            }
            CMD_EDIT_LAYOUT => {
                let on = !self.edit;
                self.set_edit(on);
                return None;
            }
            CMD_LAYOUT_ROWS | CMD_LAYOUT_COLUMNS => {
                cfg.vertical = cmd == CMD_LAYOUT_COLUMNS;
                return self.layout_changed();
            }
            // Las opciones de distribución afectan a la pestaña visible.
            CMD_LAYOUT_ONE_LINE | CMD_LAYOUT_ONE_PER_LINE => {
                let t = cfg.active_tab;
                let (keys, _) = cfg.view(t);
                let lines = if cmd == CMD_LAYOUT_ONE_LINE {
                    vec![keys.len()]
                } else {
                    vec![1; keys.len()]
                };
                // Órdenes explícitas de redistribuir: las entradas quedan seguidas, sin huecos.
                cfg.set_view(t, &keys, &lines, &layout::sequential_cols(&lines));
                return self.layout_changed();
            }
            c if (CMD_CELL_NEW_LINE_BASE..CMD_CELL_NEW_LINE_BASE + MAX_KEYS as u32)
                .contains(&c) =>
            {
                // Índice en la lista completa → posición dentro de la pestaña visible.
                let t = cfg.active_tab;
                let from = ((c - CMD_CELL_NEW_LINE_BASE) as usize)
                    .checked_sub(cfg.tab_key_range(t).start)?;
                let (view_keys, view_lines) = cfg.view(t);
                let view_cols = cfg.view_cols(t);
                let (line, _) = layout::position(&view_lines, from)?;
                // La entrada baja a una línea nueva conservando su columna.
                let col = *view_cols.get(from)?;
                let (keys, lines, cols) = layout::apply(
                    &view_keys,
                    &view_lines,
                    &view_cols,
                    from,
                    Target::NewLine { at: line + 1, col },
                )?;
                cfg.set_view(t, &keys, &lines, &cols);
                return self.keys_changed();
            }
            CMD_STATS_INDEPENDENT | CMD_STATS_SHARED => {
                cfg.stats_scope = if cmd == CMD_STATS_SHARED {
                    crate::config::StatsScope::Shared
                } else {
                    crate::config::StatsScope::Independent
                };
                self.sync_runtime(false);
                invalidate(self.hwnd);
                return self.persist();
            }
            c if (CMD_TAB_SELECT_BASE..CMD_TAB_SELECT_BASE + crate::tabs::MAX_TABS as u32)
                .contains(&c) =>
            {
                return self.select_tab((c - CMD_TAB_SELECT_BASE) as usize);
            }
            c if (CMD_TAB_LEFT_BASE..CMD_TAB_LEFT_BASE + crate::tabs::MAX_TABS as u32)
                .contains(&c) =>
            {
                let t = (c - CMD_TAB_LEFT_BASE) as usize;
                if t > 0 && cfg.move_tab(t, t - 1) {
                    return self.keys_changed();
                }
                return None;
            }
            c if (CMD_TAB_RIGHT_BASE..CMD_TAB_RIGHT_BASE + crate::tabs::MAX_TABS as u32)
                .contains(&c) =>
            {
                let t = (c - CMD_TAB_RIGHT_BASE) as usize;
                if cfg.move_tab(t, t + 1) {
                    return self.keys_changed();
                }
                return None;
            }
            c if (CMD_MOVE_TO_TAB_BASE
                ..CMD_MOVE_TO_TAB_BASE + (MAX_KEYS * crate::tabs::MAX_TABS) as u32)
                .contains(&c) =>
            {
                let n = (c - CMD_MOVE_TO_TAB_BASE) as usize;
                let (flat, dst) = (n / crate::tabs::MAX_TABS, n % crate::tabs::MAX_TABS);
                let key = *cfg.keys.get(flat)?;
                if cfg.move_key_to_tab(key, dst) {
                    return self.keys_changed();
                }
                return None;
            }
            c if (CMD_LANG_BASE..CMD_LANG_BASE + crate::i18n::Lang::ALL.len() as u32)
                .contains(&c) =>
            {
                return self.set_language(crate::i18n::Lang::ALL[(c - CMD_LANG_BASE) as usize]);
            }
            CMD_ADD_KEY => return self.begin_bind(BindTarget::AddKey),
            CMD_ADD_HERE => {
                let (line, col) = self.menu_cell.take()?;
                return self.begin_bind(BindTarget::AddKeyAt(line, col));
            }
            CMD_HOTKEY => return self.begin_bind(BindTarget::Hotkey),
            CMD_CANCEL_BIND => {
                if let Some(capture) = &self.capture {
                    capture.send(Command::CancelBind);
                }
                self.binding = None;
                invalidate(self.hwnd);
                return None;
            }
            CMD_RESET_KEYS => {
                cfg.reset_inputs();
                return self.keys_changed();
            }
            CMD_RESET_STATS => {
                // La sesión vuelve a cero, pero sus pulsaciones siguen en el histórico.
                let taken = self.shared.take_session();
                self.active.committed.absorb(&taken);
                invalidate(self.hwnd);
                return self.persist();
            }
            CMD_SHOW_HISTORY => cfg.show_session_stats = false,
            CMD_SHOW_SESSION => cfg.show_session_stats = true,
            CMD_RESET_CONFIG => {
                let window = cfg.window;
                *cfg = Config {
                    window,
                    ..Config::default()
                };
                self.apply_window_style();
                self.register_hotkey();
                self.sync_runtime(true);
                return self.keys_changed();
            }
            CMD_COMPACT => cfg.compact = !cfg.compact,
            CMD_BORDERLESS => cfg.borderless = !cfg.borderless,
            CMD_TOPMOST => cfg.always_on_top = !cfg.always_on_top,
            CMD_TRANSPARENT => cfg.transparent_background = !cfg.transparent_background,
            CMD_CLICK_THROUGH => cfg.click_through = !cfg.click_through,
            c if (CMD_OPACITY_BASE..CMD_OPACITY_BASE + OPACITY_STEPS.len() as u32).contains(&c) => {
                cfg.opacity = OPACITY_STEPS[(c - CMD_OPACITY_BASE) as usize];
            }
            c if (CMD_KEY_CHANGE_BASE..CMD_KEY_CHANGE_BASE + MAX_KEYS as u32).contains(&c) => {
                return self.begin_bind(BindTarget::ReplaceKey((c - CMD_KEY_CHANGE_BASE) as usize));
            }
            c if (CMD_KEY_REMOVE_BASE..CMD_KEY_REMOVE_BASE + MAX_KEYS as u32).contains(&c) => {
                let i = (c - CMD_KEY_REMOVE_BASE) as usize;
                if cfg.remove_input(i) {
                    return self.keys_changed();
                }
                return None;
            }
            _ => return None,
        }
        // Cambios de apariencia.
        let enabling_click_through = cmd == CMD_CLICK_THROUGH && self.config.click_through;
        self.apply_window_style();
        let saved = self.persist();
        if enabling_click_through && saved.is_none() {
            return Some(trf(T::ClickThroughNotice, &[&self.hotkey_label]));
        }
        saved
    }

    /// «Iniciar con Windows en modo oculto (Latest Config)»: lo decide siempre el usuario.
    fn toggle_autostart(&mut self) -> Option<String> {
        use crate::startup::{self, State};
        let state = startup::state();
        let result = if state.is_on() {
            startup::disable().map(|()| tr(T::AutostartDisabled).to_owned())
        } else {
            let was_disabled = state == State::DisabledByWindows;
            startup::enable().map(|()| {
                let mut text = tr(T::AutostartEnabled).to_owned();
                if was_disabled {
                    text.push_str("\n\n");
                    text.push_str(tr(T::AutostartReenabled));
                }
                text
            })
        };
        Some(result.unwrap_or_else(|e| trf(T::ErrAutostart, &[&e])))
    }

    fn on_destroy(&mut self) {
        // Primero se detienen los temporizadores propios (ya no se pide nada a la ventana).
        self.precision = None;
        self.autosave_ticker = None;
        self.remember_geometry();
        self.save_now();
        self.tray.remove(self.hwnd);
        // SAFETY: recursos asociados a la ventana propia.
        unsafe {
            UnregisterHotKey(self.hwnd, HOTKEY_ID);
            KillTimer(self.hwnd, TIMER_DECAY);
            KillTimer(self.hwnd, TIMER_FRAME);
            KillTimer(self.hwnd, TIMER_SAVE);
        }
        self.renderer.release();
    }
}
