//! Captura global de teclado y ratón mediante Raw Input.
//!
//! Un hilo dedicado crea una ventana «solo mensajes» (invisible, sin entrada en la barra de
//! tareas) y se registra con `RIDEV_INPUTSINK`, de modo que recibe `WM_INPUT` aunque otra
//! aplicación (el juego) tenga el foco. El hilo duerme en `GetMessageW` (sin espera activa) y se
//! despierta solo con eventos de entrada o comandos de la interfaz.
//!
//! Ratón: el registro del ratón solo se activa mientras alguna entrada monitorizada sea del
//! ratón. Raw Input no permite filtrar por tipo de evento y un ratón de juego envía hasta
//! 1000–8000 movimientos por segundo, así que un preset solo de teclado no paga ese coste. Los
//! movimientos se descartan tras leer la cabecera y los indicadores de botones. Raw Input solo
//! entrega una copia de los eventos: el cursor y los clics del juego no se modifican ni retrasan.
//!
//! Los clics y la rueda sobre las ventanas del propio KPS Counter (la superposición, sus menús y
//! diálogos) no se cuentan: son interacción con el contador (p. ej. arrastrar una entrada), no
//! actividad del juego.
//!
//! Por qué Raw Input y no `SetWindowsHookEx(WH_KEYBOARD_LL)`:
//! - Un hook de bajo nivel se ejecuta *en la cadena de entrada de todo el sistema*: si el hilo se
//!   retrasa, retrasa el teclado de todas las aplicaciones (y Windows lo desactiva en silencio si
//!   supera `LowLevelHooksTimeout`). Raw Input solo recibe una copia del evento.
//! - No modifica, bloquea ni inyecta nada en el juego; es el mecanismo oficial para leer la
//!   entrada en segundo plano y no se suele marcar como sospechoso por los sistemas antitrampas.
//!
//! Prioridad del hilo: `THREAD_PRIORITY_HIGHEST`. Pasa casi todo el tiempo bloqueado, pero cuando
//! llega un evento debe ejecutarse enseguida aunque el juego sature la CPU, ya que la marca
//! temporal (`Instant::now()`, basada en QueryPerformanceCounter) se toma al procesar el mensaje.

use crate::engine::{Snapshot, MAX_KEYS};
use crate::filter::{Outcome, PressFilter};
use crate::keys::{decode_raw, KeyEvent, KeyId};
use crate::mouse::{self, WheelAccumulator};
use crate::stats::{Ledger, SessionStats};
use crate::win;
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetWindowThreadProcessId, KillTimer, PostMessageW, PostQuitMessage, RegisterClassExW, SetTimer,
    WindowFromPoint, HWND_MESSAGE, MSG, WM_APP, WM_DESTROY, WM_INPUT, WM_INPUT_DEVICE_CHANGE,
    WM_TIMER, WNDCLASSEXW,
};

const WM_APP_COMMAND: u32 = WM_APP + 0x40;
const RECONCILE_TIMER: usize = 1;
/// Cada cuánto se comprueba si una tecla marcada como pulsada sigue pulsada (solo mientras haya
/// alguna tecla pulsada; con todas sueltas el temporizador está detenido).
const RECONCILE_INTERVAL_MS: u32 = 250;
/// Tiempo sin eventos de una tecla antes de contrastarla con el estado físico (ver `filter`).
const RECONCILE_QUIET: Duration = Duration::from_millis(150);
const GIDC_REMOVAL: usize = 2;
const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
const HID_USAGE_GENERIC_MOUSE: u16 = 0x02;
const HID_USAGE_GENERIC_KEYBOARD: u16 = 0x06;

/// Estado compartido entre el hilo de captura (escritor) y la interfaz (lector).
pub struct Shared {
    /// El mutex solo se mantiene durante operaciones O(1) (registrar una pulsación o copiar una
    /// instantánea), así que la contención es despreciable. En Windows `std::sync::Mutex` usa
    /// SRWLOCK: sin asignaciones y sin llamadas al núcleo si no hay contención.
    stats: Mutex<SessionStats>,
    /// Bit `i` activo = la tecla `i` está pulsada (para resaltarla en la interfaz).
    pub held_mask: AtomicU32,
    /// `true` mientras el registro de Raw Input esté activo.
    pub active: AtomicBool,
    /// `true` mientras el ratón esté registrado (algún botón o la rueda está monitorizado).
    pub mouse_active: AtomicBool,
    /// No contar clics ni rueda sobre ventanas de este proceso (activado por defecto; las pruebas
    /// lo desactivan para inyectar eventos sobre una ventana propia).
    pub ignore_own_windows: AtomicBool,
    /// Autoguardado por pulsación activo: cada pulsación contabilizada se entrega a
    /// [`Callbacks::on_press`] (desactivado por defecto).
    pub press_autosave: AtomicBool,
    /// Duración de las pulsaciones y prueba de tapping en curso (2.0.0).
    extras: Mutex<Extras>,
}

/// Datos de las funciones 2.0.0 que necesitan la marca de tiempo exacta de cada evento.
#[derive(Default)]
struct Extras {
    /// Instante en que se pulsó cada entrada que sigue pulsada.
    down: Vec<(KeyId, Instant)>,
    /// Duración de la última pulsación terminada de cada entrada (ms).
    last_hold: Vec<(KeyId, u64)>,
    /// Prueba de tapping en curso (recibe todas las pulsaciones del perfil).
    tap: Option<crate::tapping::TapTest>,
}

impl Shared {
    pub fn new(keys: &[KeyId]) -> Self {
        Self::with_tabs(keys, &vec![1; keys.len()])
    }

    /// `tabs[i]`: pestaña (id estable) de `keys[i]`.
    pub fn with_tabs(keys: &[KeyId], tabs: &[u32]) -> Self {
        Shared {
            stats: Mutex::new(SessionStats::with_tabs(keys, tabs)),
            held_mask: AtomicU32::new(0),
            active: AtomicBool::new(false),
            mouse_active: AtomicBool::new(false),
            ignore_own_windows: AtomicBool::new(true),
            press_autosave: AtomicBool::new(false),
            extras: Mutex::new(Extras::default()),
        }
    }

    fn extras(&self) -> MutexGuard<'_, Extras> {
        self.extras.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Duración (ms) de la última pulsación de cada entrada de `order` (`None` = todavía ninguna;
    /// la rueda no tiene duración).
    pub fn holds(&self, order: &[KeyId]) -> Vec<Option<u64>> {
        let e = self.extras();
        order
            .iter()
            .map(|k| e.last_hold.iter().find(|(x, _)| x == k).map(|&(_, ms)| ms))
            .collect()
    }

    /// Empieza una prueba de tapping (sustituye a la que hubiese).
    pub fn start_tap(&self, settings: crate::tapping::TapSettings, now: Instant) {
        self.extras().tap = Some(crate::tapping::TapTest::start(settings, now));
    }

    /// Termina la prueba en curso (o retira su resultado).
    pub fn stop_tap(&self) -> Option<crate::tapping::TapTest> {
        self.extras().tap.take()
    }

    /// Acceso a la prueba en curso (`None` si no hay ninguna).
    pub fn with_tap<R>(&self, f: impl FnOnce(&mut crate::tapping::TapTest) -> R) -> Option<R> {
        self.extras().tap.as_mut().map(f)
    }

    /// Registra el principio o el final de una pulsación (hilo de captura).
    fn note_event(&self, key: KeyId, down: bool, count: u32, at: Instant) {
        let mut e = self.extras();
        if down {
            if !key.is_wheel() {
                e.down.retain(|(k, _)| *k != key);
                e.down.push((key, at));
            }
            if let Some(tap) = e.tap.as_mut() {
                for _ in 0..count {
                    tap.press(at);
                }
            }
        } else if let Some(i) = e.down.iter().position(|(k, _)| *k == key) {
            let (_, start) = e.down.swap_remove(i);
            let ms = at.saturating_duration_since(start).as_millis() as u64;
            e.last_hold.retain(|(k, _)| *k != key);
            e.last_hold.push((key, ms));
        }
    }

    /// Estado de la sesión (generación, número de pulsaciones y totales) leído atómicamente.
    pub fn session_state(&self) -> crate::stats::PressRecord {
        self.stats().press_record()
    }

    fn stats(&self) -> MutexGuard<'_, SessionStats> {
        // Un pánico con el mutex tomado no deja el motor en un estado inválido para lectura.
        self.stats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Estadísticas de la sesión en curso.
    pub fn snapshot(&self, now: Instant) -> Snapshot {
        self.stats().snapshot(now)
    }

    /// Estadísticas de la sesión en el orden `order` de la interfaz, con la máscara de entradas
    /// pulsadas en ese mismo orden (ver [`SessionStats::snapshot_for`]).
    pub fn view(&self, order: &[KeyId], now: Instant) -> (Snapshot, u32) {
        self.stats().snapshot_for(order, now)
    }

    /// Como [`Shared::view`], con KPS, máximo, total y marcas de tiempo solo de la pestaña `tab`
    /// (estadísticas independientes por pestaña).
    pub fn view_tab(&self, order: &[KeyId], tab: u32, now: Instant) -> (Snapshot, u32) {
        self.stats().snapshot_tab(order, tab, now)
    }

    /// Totales de la sesión por tecla física (para guardarlos en la memoria del preset).
    pub fn session_ledger(&self) -> Ledger {
        self.stats().ledger()
    }

    /// Extrae los totales de la sesión y la reinicia en una sola operación atómica.
    pub fn take_session(&self) -> Ledger {
        self.stats().take()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindKind {
    /// Siguiente tecla pulsada (cualquiera, incluidos modificadores).
    Key,
    /// Siguiente combinación con una tecla no modificadora.
    Hotkey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BindResult {
    pub key: KeyId,
    pub vk: u16,
    pub mods: u32,
}

pub enum Command {
    /// Entradas monitorizadas (cada una conserva la pestaña que tenía; las nuevas, la 1).
    SetKeys(Vec<KeyId>),
    /// Entradas monitorizadas y la pestaña (id estable) de cada una.
    SetInputs(Vec<KeyId>, Vec<u32>),
    BeginBind(BindKind),
    CancelBind,
    Shutdown,
}

pub struct Callbacks {
    /// Las estadísticas o el estado de las teclas cambiaron.
    pub on_update: Box<dyn Fn() + Send>,
    /// Resultado de una asignación (`None` = cancelada con Esc).
    pub on_bind: Box<dyn Fn(Option<BindResult>) + Send>,
    /// Una pulsación contabilizada, con el estado de la sesión justo después de registrarla.
    /// Solo se llama con [`Shared::press_autosave`] activo, desde el hilo de captura y con el
    /// mutex de las estadísticas tomado (así el orden de las solicitudes es el de las
    /// pulsaciones). Debe ser instantánea: nunca escribir en disco aquí.
    pub on_press: Box<dyn Fn(crate::stats::PressRecord) + Send>,
}

impl Callbacks {
    pub fn noop() -> Self {
        Callbacks {
            on_update: Box::new(|| {}),
            on_bind: Box::new(|_| {}),
            on_press: Box::new(|_| {}),
        }
    }
}

/// Manejador del hilo de captura. Al destruirse detiene el hilo y espera a que termine.
pub struct Capture {
    hwnd: isize,
    tx: mpsc::Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    pub fn start(
        shared: Arc<Shared>,
        keys: Vec<KeyId>,
        callbacks: Callbacks,
    ) -> Result<Capture, String> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("kps-capture".into())
            .spawn(move || thread_main(shared, keys, callbacks, rx, ready_tx))
            .map_err(|e| format!("no se pudo crear el hilo de captura: {e}"))?;
        match ready_rx.recv() {
            Ok(Ok(hwnd)) => Ok(Capture {
                hwnd,
                tx,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err("el hilo de captura terminó inesperadamente".into())
            }
        }
    }

    pub fn send(&self, command: Command) {
        if self.tx.send(command).is_ok() {
            // SAFETY: `hwnd` es la ventana del hilo de captura, que vive hasta que este procesa
            // `Shutdown`; si ya no existe, PostMessageW falla sin efectos.
            unsafe { PostMessageW(self.hwnd as HWND, WM_APP_COMMAND, 0, 0) };
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct State {
    hwnd: HWND,
    shared: Arc<Shared>,
    callbacks: Callbacks,
    rx: mpsc::Receiver<Command>,
    filter: PressFilter,
    /// VK de cada tecla monitorizada, para consultar su estado físico al reconciliar.
    vks: [u16; MAX_KEYS],
    bind: Option<BindKind>,
    timer_running: bool,
    mouse_registered: bool,
    wheel: WheelAccumulator,
    pid: u32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|cell| {
        cell.try_borrow_mut()
            .ok()
            .and_then(|mut s| s.as_mut().map(f))
    })
}

/// Marca la captura como inactiva al salir del hilo, incluso si sale por un pánico.
struct ActiveGuard(Arc<Shared>);
impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.active.store(false, Ordering::Release);
        self.0.mouse_active.store(false, Ordering::Release);
        self.0.held_mask.store(0, Ordering::Release);
    }
}

fn thread_main(
    shared: Arc<Shared>,
    keys: Vec<KeyId>,
    callbacks: Callbacks,
    rx: mpsc::Receiver<Command>,
    ready: mpsc::SyncSender<Result<isize, String>>,
) {
    // SAFETY: pseudo-handle del hilo actual.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    let hwnd = match create_sink_window() {
        Ok(hwnd) => hwnd,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    if let Err(e) = register_raw_input(hwnd) {
        // SAFETY: ventana creada por este hilo.
        unsafe { DestroyWindow(hwnd) };
        let _ = ready.send(Err(e));
        return;
    }
    let _guard = ActiveGuard(shared.clone());
    let mut state = State {
        hwnd,
        shared: shared.clone(),
        callbacks,
        rx,
        filter: PressFilter::new(&[]),
        vks: [0; MAX_KEYS],
        bind: None,
        timer_running: false,
        mouse_registered: false,
        wheel: WheelAccumulator::default(),
        // SAFETY: consulta sin parámetros.
        pid: unsafe { GetCurrentProcessId() },
    };
    // Las pestañas de cada entrada ya están en `shared` (Shared::with_tabs).
    state.set_keys(&keys, None);
    STATE.with(|cell| *cell.borrow_mut() = Some(state));
    shared.active.store(true, Ordering::Release);
    let _ = ready.send(Ok(hwnd as isize));

    // SAFETY: MSG es POD; GetMessageW bloquea el hilo hasta que llega un mensaje.
    unsafe {
        let mut msg: MSG = zeroed();
        loop {
            let r = GetMessageW(&mut msg, null_mut(), 0, 0);
            if r == 0 || r == -1 {
                break;
            }
            DispatchMessageW(&msg);
        }
    }
    STATE.with(|cell| cell.borrow_mut().take());
}

fn create_sink_window() -> Result<HWND, String> {
    let class = win::wide("KPSCounterRawInputSink");
    // SAFETY: estructuras inicializadas por completo; cadenas terminadas en NUL que viven durante
    // las llamadas (la clase se copia en el registro de Windows).
    unsafe {
        let hinstance = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(sink_proc),
            hInstance: hinstance,
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        if RegisterClassExW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(format!("RegisterClassExW falló (error {})", GetLastError()));
        }
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return Err(format!("CreateWindowExW falló (error {})", GetLastError()));
        }
        Ok(hwnd)
    }
}

fn raw_device(usage: u16, flags: u32, target: HWND) -> RAWINPUTDEVICE {
    RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC,
        usUsage: usage,
        dwFlags: flags,
        hwndTarget: target,
    }
}

/// Registra (o retira con `RIDEV_REMOVE`) un tipo de dispositivo. Cada registro es
/// independiente: registrar o retirar el ratón no afecta al teclado.
fn set_registration(usage: u16, hwnd: Option<HWND>) -> Result<(), String> {
    // INPUTSINK: recibir entrada aunque la ventana no tenga el foco.
    // DEVNOTIFY: aviso al desconectar un dispositivo (para liberar sus teclas o botones).
    let device = match hwnd {
        Some(hwnd) => raw_device(usage, RIDEV_INPUTSINK | RIDEV_DEVNOTIFY, hwnd),
        None => raw_device(usage, RIDEV_REMOVE, null_mut()),
    };
    // SAFETY: puntero a una estructura válida y su tamaño real.
    let ok = unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) };
    if ok == 0 {
        // SAFETY: lectura del último error del hilo.
        return Err(format!(
            "RegisterRawInputDevices falló (error {})",
            unsafe { GetLastError() }
        ));
    }
    Ok(())
}

fn register_raw_input(hwnd: HWND) -> Result<(), String> {
    set_registration(HID_USAGE_GENERIC_KEYBOARD, Some(hwnd))
}

fn unregister_raw_input(mouse: bool) {
    let _ = set_registration(HID_USAGE_GENERIC_KEYBOARD, None);
    if mouse {
        let _ = set_registration(HID_USAGE_GENERIC_MOUSE, None);
    }
}

/// Lee un `WM_INPUT` en un búfer de pila (sin asignaciones).
fn read_input(lparam: LPARAM) -> Option<RAWINPUT> {
    // SAFETY: `RAWINPUT` es POD y tiene tamaño suficiente para un evento de teclado o de ratón
    // (los únicos tipos registrados); se pasa su tamaño real y GetRawInputData no escribe más
    // allá. El llamador solo lee la variante del union que indica `header.dwType`.
    unsafe {
        let mut raw: RAWINPUT = zeroed();
        let mut size = size_of::<RAWINPUT>() as u32;
        let read = GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            (&mut raw as *mut RAWINPUT).cast(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        );
        if read == u32::MAX || read == 0 {
            return None;
        }
        Some(raw)
    }
}

/// ¿Está el cursor sobre una ventana de este proceso?
fn cursor_over_own_window(pid: u32) -> bool {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: puntero a un POINT local; WindowFromPoint y GetWindowThreadProcessId son consultas
    // que aceptan cualquier handle (incluido nulo) y escriben en una variable local.
    unsafe {
        if GetCursorPos(&mut p) == 0 {
            return false;
        }
        let hwnd = WindowFromPoint(p);
        if hwnd.is_null() {
            return false;
        }
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, &mut owner);
        owner == pid
    }
}

unsafe extern "system" fn sink_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_INPUT => {
            with_state(|s| s.on_raw_input(lparam));
            // Obligatorio: DefWindowProc libera los recursos del evento.
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_INPUT_DEVICE_CHANGE => {
            if wparam == GIDC_REMOVAL {
                with_state(|s| s.reconcile(Duration::ZERO));
            }
            0
        }
        WM_TIMER if wparam == RECONCILE_TIMER => {
            with_state(|s| s.reconcile(RECONCILE_QUIET));
            0
        }
        WM_APP_COMMAND => {
            if let Some(mouse) =
                with_state(|s| s.drain_commands().then_some(s.mouse_registered)).flatten()
            {
                unregister_raw_input(mouse);
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

impl State {
    /// Ruta crítica: se ejecuta por cada evento de teclado del sistema. Las teclas no
    /// monitorizadas se descartan tras una búsqueda en tabla; no se almacena nada de ellas.
    fn on_raw_input(&mut self, lparam: LPARAM) {
        let now = Instant::now();
        let Some(raw) = read_input(lparam) else {
            return;
        };
        match raw.header.dwType {
            RIM_TYPEKEYBOARD => {
                // SAFETY: la cabecera confirma que el union contiene un evento de teclado.
                let kb = unsafe { raw.data.keyboard };
                let Some(event) = decode_raw(kb.MakeCode, kb.Flags, kb.VKey, win::scan_for_vk)
                else {
                    return;
                };
                if event.down {
                    if let Some(kind) = self.bind {
                        self.handle_bind(kind, event);
                        return;
                    }
                }
                self.apply(event, 1, now);
            }
            RIM_TYPEMOUSE => {
                // SAFETY: la cabecera confirma que el union contiene un evento de ratón; los
                // campos del union interno son enteros (cualquier patrón de bits es válido).
                let (flags, data) = unsafe {
                    let b = raw.data.mouse.Anonymous.Anonymous;
                    (b.usButtonFlags, b.usButtonData)
                };
                // Ruta más frecuente: movimiento sin botones ni rueda.
                if flags
                    & (mouse::RI_MOUSE_BUTTONS_MASK
                        | mouse::RI_MOUSE_WHEEL
                        | mouse::RI_MOUSE_HWHEEL)
                    == 0
                {
                    return;
                }
                self.on_mouse(flags, data, now);
            }
            _ => {}
        }
    }

    fn on_mouse(&mut self, flags: u16, data: u16, now: Instant) {
        // Las pulsaciones y la rueda sobre las ventanas de KPS Counter no se cuentan (sí las
        // liberaciones, para no dejar un botón marcado como pulsado). La consulta solo se hace
        // si el evento afecta a alguna entrada monitorizada.
        let mut own: Option<bool> = None;
        let mut own_window = |pid: u32, ignore: bool| {
            *own.get_or_insert_with(|| ignore && cursor_over_own_window(pid))
        };
        let ignore = self.shared.ignore_own_windows.load(Ordering::Relaxed);
        for event in mouse::button_events(flags) {
            if event.down
                && self.filter.slot_of(event.key).is_some()
                && own_window(self.pid, ignore)
            {
                continue;
            }
            self.apply(event, 1, now);
        }
        if let Some((direction, notches)) = self.wheel.feed(flags, data) {
            let key = KeyId::wheel(direction);
            if self.filter.slot_of(key).is_some() && !own_window(self.pid, ignore) {
                self.apply(KeyEvent { key, down: true }, notches, now);
            }
        }
    }

    /// Aplica un evento ya decodificado. `count` > 1 solo para varias muescas de rueda en un
    /// mismo evento.
    fn apply(&mut self, event: KeyEvent, count: u32, now: Instant) {
        match self.filter.on_key(event, now) {
            Outcome::Press(slot) => {
                if let Some(&key) = self.filter.keys().get(slot) {
                    self.shared.note_event(key, true, count, now);
                }
                {
                    let per_press = self.shared.press_autosave.load(Ordering::Acquire);
                    let mut stats = self.shared.stats();
                    for _ in 0..count {
                        stats.register(slot, now);
                        if per_press {
                            // Una solicitud por pulsación (cada muesca de rueda cuenta como una).
                            (self.callbacks.on_press)(stats.press_record());
                        }
                    }
                }
                self.publish();
            }
            Outcome::Release(slot) => {
                if let Some(&key) = self.filter.keys().get(slot) {
                    self.shared.note_event(key, false, 1, now);
                }
                self.publish();
            }
            Outcome::Repeat(_) | Outcome::Ignored => {}
        }
    }

    /// Asignación de tecla solicitada por el usuario desde el menú: se entrega a la interfaz
    /// únicamente la siguiente tecla pulsada y el modo se desactiva.
    fn handle_bind(&mut self, kind: BindKind, event: KeyEvent) {
        if event.key == KeyId::ESCAPE {
            self.bind = None;
            (self.callbacks.on_bind)(None);
            return;
        }
        let vk = win::vk_for_key(event.key);
        let mods = match kind {
            BindKind::Key => 0,
            BindKind::Hotkey => {
                if crate::config::is_modifier_vk(vk) {
                    return; // esperar a la tecla principal de la combinación
                }
                win::current_modifiers()
            }
        };
        self.bind = None;
        (self.callbacks.on_bind)(Some(BindResult {
            key: event.key,
            vk,
            mods,
        }));
    }

    /// Publica el estado de las teclas, avisa a la interfaz y arranca o detiene el temporizador
    /// de reconciliación (activo solo mientras haya teclas pulsadas).
    fn publish(&mut self) {
        let held = self.filter.held_mask();
        self.shared.stats().set_held(held);
        self.shared.held_mask.store(held, Ordering::Release);
        (self.callbacks.on_update)();
        if held != 0 && !self.timer_running {
            // SAFETY: ventana propia de este hilo.
            unsafe { SetTimer(self.hwnd, RECONCILE_TIMER, RECONCILE_INTERVAL_MS, None) };
            self.timer_running = true;
        } else if held == 0 && self.timer_running {
            // SAFETY: ventana propia de este hilo.
            unsafe { KillTimer(self.hwnd, RECONCILE_TIMER) };
            self.timer_running = false;
        }
    }

    fn reconcile(&mut self, min_quiet: Duration) {
        let vks = &self.vks;
        let released = self.filter.reconcile(Instant::now(), min_quiet, |slot, _| {
            let vk = vks[slot];
            (vk != 0).then(|| win::is_vk_down(vk))
        });
        if released != 0 || self.filter.held_mask() == 0 {
            self.publish();
        }
    }

    fn set_keys(&mut self, keys: &[KeyId], tabs: Option<&[u32]>) {
        self.filter = PressFilter::new(keys);
        self.vks = [0; MAX_KEYS];
        for (slot, &key) in self.filter.keys().iter().enumerate() {
            self.vks[slot] = win::vk_for_key(key);
        }
        let vks = &self.vks;
        self.filter
            .seed_held(|slot, _| vks[slot] != 0 && win::is_vk_down(vks[slot]));
        match tabs {
            Some(tabs) => {
                // Pestaña de cada entrada aceptada por el filtro (por identidad).
                let tabs: Vec<u32> = self
                    .filter
                    .keys()
                    .iter()
                    .map(|k| {
                        keys.iter()
                            .position(|x| x == k)
                            .and_then(|i| tabs.get(i).copied())
                            .unwrap_or(1)
                    })
                    .collect();
                self.shared
                    .stats()
                    .reconfigure_tabs(self.filter.keys(), &tabs);
            }
            None => self.shared.stats().reconfigure(self.filter.keys()),
        }
        self.update_mouse_registration();
        self.publish();
    }

    /// Registra el ratón solo mientras haga falta (ver documentación del módulo).
    fn update_mouse_registration(&mut self) {
        let wanted = self.filter.keys().iter().any(|k| !k.is_keyboard());
        if wanted != self.mouse_registered {
            let hwnd = wanted.then_some(self.hwnd);
            if set_registration(HID_USAGE_GENERIC_MOUSE, hwnd).is_ok() {
                self.mouse_registered = wanted;
                self.wheel.reset();
            }
        }
        self.shared
            .mouse_active
            .store(self.mouse_registered, Ordering::Release);
    }

    /// Procesa los comandos pendientes. Devuelve `true` si hay que terminar.
    fn drain_commands(&mut self) -> bool {
        while let Ok(command) = self.rx.try_recv() {
            match command {
                Command::SetKeys(keys) => self.set_keys(&keys, None),
                Command::SetInputs(keys, tabs) => self.set_keys(&keys, Some(&tabs)),
                Command::BeginBind(kind) => self.bind = Some(kind),
                Command::CancelBind => self.bind = None,
                Command::Shutdown => return true,
            }
        }
        false
    }
}
