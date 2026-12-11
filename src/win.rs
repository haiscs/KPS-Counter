//! Utilidades de integración con Windows.

use crate::config::{Hotkey, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};
use crate::keys::KeyId;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND,
};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyNameTextW, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD,
    KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_CHAR,
    MAPVK_VK_TO_VSC_EX, MAPVK_VSC_TO_VK_EX,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MESSAGEBOX_STYLE};

pub const APP_NAME: &str = "KPS Counter";

/// Cadena UTF-16 terminada en NUL.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Cadena UTF-16 sin terminador (para `DrawTextW` con longitud explícita).
pub fn wide_no_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

// `owner` es un handle opaco que valida el sistema (puede ser nulo); Rust nunca lo desreferencia.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn message_box(owner: HWND, text: &str, style: MESSAGEBOX_STYLE) {
    ask(owner, text, style);
}

thread_local! {
    /// Textos de los botones del próximo cuadro de mensaje de este hilo (ver [`ask`]).
    static BUTTON_LABELS: std::cell::RefCell<Vec<(i32, Vec<u16>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Gancho CBT del hilo: al activarse el cuadro de mensaje pone el texto de sus botones en el
/// idioma de la aplicación (`MessageBoxW` los muestra en el idioma de Windows) y se desactiva.
unsafe extern "system" fn localize_buttons(code: i32, wparam: usize, lparam: isize) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, SetDlgItemTextW, HCBT_ACTIVATE,
    };
    if code == HCBT_ACTIVATE as i32 {
        let labels = BUTTON_LABELS.with(|l| std::mem::take(&mut *l.borrow_mut()));
        for (id, text) in labels {
            // SAFETY: `wparam` es la ventana que se activa (el cuadro de mensaje); cadena con NUL.
            unsafe { SetDlgItemTextW(wparam as HWND, id, text.as_ptr()) };
        }
    }
    // SAFETY: se pasa el mensaje al siguiente gancho, como exige la API.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// Cuadro de mensaje modal con los botones traducidos al idioma de la interfaz. Devuelve el
/// botón pulsado (`IDOK`, `IDYES`...), como `MessageBoxW`.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn ask(owner: HWND, text: &str, style: MESSAGEBOX_STYLE) -> i32 {
    ask_with(owner, text, style, None)
}

/// Como [`ask`], con textos propios para los botones Sí / No.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
fn ask_with(owner: HWND, text: &str, style: MESSAGEBOX_STYLE, yes_no: Option<[&str; 2]>) -> i32 {
    use crate::i18n::{tr, T};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowsHookExW, UnhookWindowsHookEx, IDCANCEL, IDNO, IDOK, IDYES, MB_OKCANCEL,
        MB_TYPEMASK, MB_YESNO, MB_YESNOCANCEL, WH_CBT,
    };
    let labels: &[(i32, T)] = match style & MB_TYPEMASK {
        MB_OKCANCEL => &[(IDOK, T::Ok), (IDCANCEL, T::Cancel)],
        MB_YESNO => &[(IDYES, T::BtnYes), (IDNO, T::BtnNo)],
        MB_YESNOCANCEL => &[(IDYES, T::BtnYes), (IDNO, T::BtnNo), (IDCANCEL, T::Cancel)],
        _ => &[(IDOK, T::Ok)],
    };
    BUTTON_LABELS.with(|l| {
        *l.borrow_mut() = labels
            .iter()
            .map(|&(id, t)| {
                let custom = yes_no.and_then(|[yes, no]| match id {
                    IDYES => Some(yes),
                    IDNO => Some(no),
                    _ => None,
                });
                (id, wide(custom.unwrap_or(tr(t))))
            })
            .collect();
    });
    let text = wide(text);
    let title = wide(APP_NAME);
    // SAFETY: gancho local de este hilo, retirado justo después del cuadro modal; cadenas con NUL
    // que viven durante la llamada.
    unsafe {
        let hook = SetWindowsHookExW(
            WH_CBT,
            Some(localize_buttons),
            std::ptr::null_mut(),
            GetCurrentThreadId(),
        );
        let answer = MessageBoxW(owner, text.as_ptr(), title.as_ptr(), style);
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
        BUTTON_LABELS.with(|l| l.borrow_mut().clear());
        answer
    }
}

/// Diálogo de elección con dos opciones (enlaces de comando), *Cancelar* y la casilla «Recordar
/// mi elección» (`TaskDialogIndirect` de Common Controls 6, que el manifiesto activa). Devuelve
/// la opción elegida (0 o 1) y si se marcó la casilla; `None` = cancelado.
///
/// `TaskDialogIndirect` se busca en tiempo de ejecución: los ejecutables de prueba (sin el
/// manifiesto) cargan Common Controls 5, que no la tiene, y una importación estática impediría
/// que arrancasen. Si no está disponible, se usa un cuadro de mensaje con las dos opciones como
/// botones (sin la casilla).
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn choose(
    owner: HWND,
    instruction: &str,
    content: &str,
    options: [&str; 2],
    remember: &str,
) -> Option<(usize, bool)> {
    use windows_sys::Win32::Foundation::BOOL;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::UI::Controls::{
        TASKDIALOGCONFIG, TASKDIALOG_BUTTON, TDCBF_CANCEL_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION,
        TDF_POSITION_RELATIVE_TO_WINDOW, TDF_USE_COMMAND_LINKS,
    };
    type TaskDialogIndirectFn =
        unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> i32;
    const FIRST: i32 = 1000;

    let title = wide(APP_NAME);
    let instruction_w = wide(instruction);
    let content_w = wide(content);
    let texts: Vec<Vec<u16>> = options.iter().map(|o| wide(o)).collect();
    let remember_w = wide(remember);
    let buttons: Vec<TASKDIALOG_BUTTON> = texts
        .iter()
        .enumerate()
        .map(|(i, t)| TASKDIALOG_BUTTON {
            nButtonID: FIRST + i as i32,
            pszButtonText: t.as_ptr(),
        })
        .collect();
    // SAFETY: biblioteca del sistema; el puntero de función se convierte a su firma documentada.
    // La estructura apunta a cadenas y botones locales que viven durante la llamada modal.
    unsafe {
        let module = LoadLibraryW(wide("comctl32.dll").as_ptr());
        let proc = if module.is_null() {
            None
        } else {
            GetProcAddress(module, c"TaskDialogIndirect".as_ptr().cast())
        };
        if let Some(proc) = proc {
            let task_dialog: TaskDialogIndirectFn = std::mem::transmute(proc);
            let mut config: TASKDIALOGCONFIG = std::mem::zeroed();
            config.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
            config.hwndParent = owner;
            config.dwFlags = TDF_USE_COMMAND_LINKS
                | TDF_ALLOW_DIALOG_CANCELLATION
                | TDF_POSITION_RELATIVE_TO_WINDOW;
            config.dwCommonButtons = TDCBF_CANCEL_BUTTON;
            config.pszWindowTitle = title.as_ptr();
            config.pszMainInstruction = instruction_w.as_ptr();
            config.pszContent = content_w.as_ptr();
            config.cButtons = buttons.len() as u32;
            config.pButtons = buttons.as_ptr();
            config.nDefaultButton = FIRST;
            config.pszVerificationText = remember_w.as_ptr();
            let (mut pressed, mut checked) = (0i32, 0 as BOOL);
            if task_dialog(&config, &mut pressed, null_mut(), &mut checked) >= 0 {
                let index = pressed - FIRST;
                return (0..2)
                    .contains(&index)
                    .then_some((index as usize, checked != 0));
            }
        }
    }
    // Respaldo: Sí / No con los textos de las opciones.
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDNO, IDYES, MB_ICONQUESTION, MB_YESNOCANCEL,
    };
    let text = format!("{instruction}\n\n{content}");
    match ask_with(
        owner,
        &text,
        MB_YESNOCANCEL | MB_ICONQUESTION,
        Some([options[0], options[1]]),
    ) {
        IDYES => Some((0, false)),
        IDNO => Some((1, false)),
        _ => None,
    }
}
/// Activa el escalado por monitor (Per-Monitor v2) para que la ventana se vea nítida.
pub fn enable_dpi_awareness() {
    // SAFETY: llamada sin punteros; falla sin efectos si ya se estableció (p. ej. por manifiesto).
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Identidad propia del proceso en la barra de tareas (AppUserModelID).
///
/// Sin ella, Windows asocia la ventana a cualquier acceso directo que apunte al mismo `.exe`
/// (escritorio, menú Inicio) y muestra el icono que tiene en caché para ese acceso directo; si esa
/// caché quedó obsoleta (p. ej. tras sustituir el `.exe` por una versión nueva), el botón aparece
/// con la hoja en blanco aunque el icono incrustado sea correcto. Con un identificador explícito la
/// barra de tareas usa el icono de la propia ventana. Debe llamarse antes de crear ventanas.
pub fn set_app_user_model_id() {
    use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    let id = wide("HaiScS.KPSCounter");
    // SAFETY: cadena UTF-16 con NUL válida durante la llamada; si falla, se mantiene el
    // comportamiento por defecto de Windows.
    unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
}

/// Bloqueo de un perfil entre procesos: un objeto mutex del núcleo con nombre
/// (`Local\KPSCounter-<id>`, por sesión de usuario).
///
/// - Exclusión sin carreras: `CreateMutexW` crea el objeto o informa de que ya existe en una sola
///   operación atómica del núcleo, así que de dos aperturas simultáneas solo una lo obtiene.
/// - Nunca queda un bloqueo obsoleto: el objeto existe mientras algún proceso tenga un handle
///   abierto; si el proceso termina (aunque sea de forma inesperada) Windows cierra sus handles
///   y el perfil queda libre al instante. No hay archivos de bloqueo que limpiar.
/// - El bloqueo se mantiene durante toda la vida de la instancia, así que dos instancias nunca
///   escriben en los mismos archivos de un perfil.
/// - Si no se puede garantizar la exclusión (Windows no crea el bloqueo por un motivo distinto
///   de que otra instancia lo tenga), el perfil no se abre: dos instancias escribiendo en los
///   mismos archivos podrían perder estadísticas, y la integridad de los datos va primero.
pub struct SingleInstance(HANDLE);

const ERROR_ACCESS_DENIED_: u32 = 5;

/// Motivo por el que no se obtuvo el bloqueo de un perfil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockError {
    /// Otra instancia tiene el perfil abierto.
    InUse,
    /// Windows no pudo crear el bloqueo (código de error): no se puede garantizar que ninguna
    /// otra instancia lo use.
    Unavailable(u32),
}

impl SingleInstance {
    fn name(id: &str) -> Vec<u16> {
        wide(&format!("Local\\KPSCounter-{id}"))
    }

    /// Toma el bloqueo. Falla si otra instancia ya lo tiene o si no se puede garantizar.
    pub fn acquire(id: &str) -> Result<SingleInstance, LockError> {
        let name = Self::name(id);
        // SAFETY: nombre válido terminado en NUL; sin atributos de seguridad.
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        // SAFETY: lectura del último error del hilo actual, inmediatamente tras la llamada.
        let error = unsafe { GetLastError() };
        if handle.is_null() {
            // «Acceso denegado»: el mutex existe pero lo creó otra instancia con otros permisos
            // (p. ej. ejecutada como administrador): el perfil está en uso. Cualquier otro error
            // (p. ej. un objeto de otro tipo con el mismo nombre) impide garantizar la exclusión.
            return Err(if error == ERROR_ACCESS_DENIED_ {
                LockError::InUse
            } else {
                LockError::Unavailable(error)
            });
        }
        if error == ERROR_ALREADY_EXISTS {
            // SAFETY: handle válido devuelto por CreateMutexW.
            unsafe { CloseHandle(handle) };
            return Err(LockError::InUse);
        }
        Ok(SingleInstance(handle))
    }

    /// ¿Está el bloqueo tomado por alguna instancia? Solo consulta (no lo toma). Para mostrar
    /// perfiles «en uso»; la decisión definitiva es siempre [`SingleInstance::acquire`].
    pub fn is_taken(id: &str) -> bool {
        use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
        let name = Self::name(id);
        // SAFETY: nombre válido terminado en NUL; el handle obtenido se cierra enseguida.
        unsafe {
            let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
            if h.is_null() {
                return GetLastError() == ERROR_ACCESS_DENIED_;
            }
            CloseHandle(h);
            true
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: handle propio, se cierra una sola vez.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Virtual-Key izquierdo/derecho correspondiente a una tecla física o botón del ratón (0 si no
/// existe, p. ej. la rueda).
pub fn vk_for_key(key: KeyId) -> u16 {
    if !key.is_keyboard() {
        return key
            .mouse_button_number()
            .map_or(0, crate::mouse::vk_for_button);
    }
    // SAFETY: función pura de consulta de la distribución de teclado.
    unsafe { MapVirtualKeyW(key.code() as u32, MAPVK_VSC_TO_VK_EX) as u16 }
}

/// Scan code extendido (`0xE0SS`) de un Virtual-Key.
pub fn scan_for_vk(vk: u16) -> u16 {
    // SAFETY: función pura de consulta de la distribución de teclado.
    unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) as u16 }
}

/// Estado físico actual de una tecla según el sistema.
pub fn is_vk_down(vk: u16) -> bool {
    // SAFETY: consulta sin punteros.
    (unsafe { GetAsyncKeyState(vk as i32) } as u16) & 0x8000 != 0
}

/// Modificadores de `RegisterHotKey` pulsados en este momento.
pub fn current_modifiers() -> u32 {
    let mut mods = 0;
    if is_vk_down(0x11) {
        mods |= MOD_CONTROL;
    }
    if is_vk_down(0x10) {
        mods |= MOD_SHIFT;
    }
    if is_vk_down(0x12) {
        mods |= MOD_ALT;
    }
    if is_vk_down(0x5B) || is_vk_down(0x5C) {
        mods |= MOD_WIN;
    }
    mods
}

/// Nombre corto y legible de una tecla, según la distribución de teclado activa.
pub fn key_label(key: KeyId) -> String {
    if let Some(label) = key.mouse_label() {
        return label;
    }
    let es = crate::i18n::lang() == crate::i18n::Lang::Es;
    let l = |en: &'static str, sp: &'static str| if es { sp } else { en };
    let numpad = |s: &str| format!("Num {s}");
    // Teclado numérico (sin prefijo E0): su VK cambia con Bloq Num, así que se nombra por posición.
    if !key.is_extended() && key.code() <= 0xFF {
        match key.scan() {
            0x47 => return numpad("7"),
            0x48 => return numpad("8"),
            0x49 => return numpad("9"),
            0x4A => return numpad("-"),
            0x4B => return numpad("4"),
            0x4C => return numpad("5"),
            0x4D => return numpad("6"),
            0x4E => return numpad("+"),
            0x4F => return numpad("1"),
            0x50 => return numpad("2"),
            0x51 => return numpad("3"),
            0x52 => return numpad("0"),
            0x53 => return numpad("."),
            0x37 => return numpad("*"),
            _ => {}
        }
    }
    if key.code() == 0xE035 {
        return numpad("/");
    }
    if key.code() == 0xE01C {
        return numpad(l("Enter", "Intro"));
    }
    if key.code() == 0xE11D {
        return l("Pause", "Pausa").to_owned();
    }
    let vk = vk_for_key(key);
    let fixed = match vk {
        0x08 => l("Backspace", "Retroceso"),
        0x09 => "Tab",
        0x0D => l("Enter", "Intro"),
        0x13 => l("Pause", "Pausa"),
        0x14 => l("Caps Lock", "Bloq Mayús"),
        0x1B => "Esc",
        0x20 => l("Space", "Espacio"),
        0x21 => l("PgUp", "RePág"),
        0x22 => l("PgDn", "AvPág"),
        0x23 => l("End", "Fin"),
        0x24 => l("Home", "Inicio"),
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x2C => l("PrtSc", "ImprPant"),
        0x2D => "Insert",
        0x2E => l("Del", "Supr"),
        0x5B => "LWin",
        0x5C => "RWin",
        0x5D => l("Menu", "Menú"),
        0x90 => l("Num Lock", "Bloq Num"),
        0x91 => l("Scroll Lock", "Bloq Despl"),
        0xA0 => "LShift",
        0xA1 => "RShift",
        0xA2 => "LCtrl",
        0xA3 => "RCtrl",
        0xA4 => "LAlt",
        0xA5 => "AltGr",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_owned();
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => return char::from(vk as u8).to_string(),
        0x70..=0x87 => return format!("F{}", vk - 0x6F),
        _ => {}
    }
    // Teclas OEM (símbolos, Ñ, Ç...): carácter que producen en la distribución activa.
    if vk != 0 {
        // SAFETY: función pura de consulta.
        let ch = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_CHAR) } & 0x7FFF_FFFF;
        if let Some(c) = char::from_u32(ch).filter(|c| !c.is_control() && !c.is_whitespace()) {
            return c.to_uppercase().collect();
        }
    }
    let mut buf = [0u16; 64];
    let lparam = ((key.scan() as i32) << 16) | if key.is_extended() { 1 << 24 } else { 0 };
    // SAFETY: búfer local de 64 elementos y su longitud real.
    let len = unsafe { GetKeyNameTextW(lparam, buf.as_mut_ptr(), buf.len() as i32) };
    if len > 0 {
        return String::from_utf16_lossy(&buf[..len as usize]);
    }
    format!("{key}")
}

/// Nombre con el dispositivo, para menús y listas: «KEY: Z», «MOUSE: MB4 (lateral 1)».
pub fn input_description(key: KeyId) -> String {
    key.mouse_description()
        .unwrap_or_else(|| format!("KEY: {}", key_label(key)))
}

/// Botones que declara cada ratón conectado (`dwNumberOfButtons`), para informar al usuario.
pub fn mouse_button_counts() -> Vec<u32> {
    use windows_sys::Win32::UI::Input::{
        GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICEINFO,
        RID_DEVICE_INFO, RIM_TYPEMOUSE,
    };
    let entry = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0u32;
    // SAFETY: primera llamada con búfer nulo para obtener el número de dispositivos; la segunda
    // recibe un búfer de ese tamaño. RID_DEVICE_INFO es POD y se pasa su tamaño real; solo se lee
    // la variante `mouse` cuando dwType lo confirma.
    unsafe {
        if GetRawInputDeviceList(std::ptr::null_mut(), &mut count, entry) != 0 || count == 0 {
            return Vec::new();
        }
        let mut list = vec![std::mem::zeroed::<RAWINPUTDEVICELIST>(); count as usize];
        let n = GetRawInputDeviceList(list.as_mut_ptr(), &mut count, entry);
        if n == u32::MAX {
            return Vec::new();
        }
        list.truncate(n as usize);
        let mut out = Vec::new();
        for dev in list.iter().filter(|d| d.dwType == RIM_TYPEMOUSE) {
            let mut info: RID_DEVICE_INFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<RID_DEVICE_INFO>() as u32;
            let mut size = info.cbSize;
            let r = GetRawInputDeviceInfoW(
                dev.hDevice,
                RIDI_DEVICEINFO,
                (&mut info as *mut RID_DEVICE_INFO).cast(),
                &mut size,
            );
            if r != u32::MAX && r != 0 && info.dwType == RIM_TYPEMOUSE {
                out.push(info.Anonymous.mouse.dwNumberOfButtons);
            }
        }
        out
    }
}

/// Inyecta eventos de ratón sintéticos (solo pruebas): botones 1–5 y rueda en muescas con
/// signo (`Some(±n)`). Devuelve cuántos eventos aceptó el sistema.
pub fn send_mouse(events: &[MouseInput]) -> u32 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT_MOUSE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
    };
    let inputs: Vec<INPUT> = events
        .iter()
        .map(|&ev| {
            let (flags, data) = match ev {
                MouseInput::Button(n, down) => match (n, down) {
                    (1, true) => (MOUSEEVENTF_LEFTDOWN, 0),
                    (1, false) => (MOUSEEVENTF_LEFTUP, 0),
                    (2, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
                    (2, false) => (MOUSEEVENTF_RIGHTUP, 0),
                    (3, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
                    (3, false) => (MOUSEEVENTF_MIDDLEUP, 0),
                    (n, true) => (MOUSEEVENTF_XDOWN, if n == 4 { 1 } else { 2 }),
                    (n, false) => (MOUSEEVENTF_XUP, if n == 4 { 1 } else { 2 }),
                },
                MouseInput::Wheel(delta) => (MOUSEEVENTF_WHEEL, delta),
                MouseInput::HWheel(delta) => (MOUSEEVENTF_HWHEEL, delta),
            };
            INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: data as u32,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        })
        .collect();
    // SAFETY: `inputs` es un array válido de estructuras INPUT y se pasa su tamaño real.
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    }
}

/// Movimiento relativo del ratón sintético (pruebas de rendimiento y de que el movimiento no
/// cuenta). Devuelve si el sistema lo aceptó.
pub fn move_mouse(dx: i32, dy: i32) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT,
    };
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: una estructura INPUT válida y su tamaño real.
    unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) == 1 }
}

/// Evento de ratón para [`send_mouse`].
#[derive(Clone, Copy, Debug)]
pub enum MouseInput {
    /// Botón 1–5 y si se pulsa (`true`) o se suelta.
    Button(u8, bool),
    /// Rueda vertical en unidades de `WHEEL_DELTA` (positivo = arriba).
    Wheel(i32),
    /// Rueda horizontal (positivo = derecha).
    HWheel(i32),
}

/// Texto de un atajo, p. ej. «Ctrl+Shift+K».
pub fn hotkey_label(hotkey: Hotkey) -> String {
    let mut out = String::new();
    for (flag, name) in [
        (MOD_CONTROL, "Ctrl+"),
        (MOD_SHIFT, "Shift+"),
        (MOD_ALT, "Alt+"),
        (MOD_WIN, "Win+"),
    ] {
        if hotkey.mods & flag != 0 {
            out.push_str(name);
        }
    }
    match KeyId::from_code(scan_for_vk(hotkey.vk)) {
        Some(key) => out.push_str(&key_label(key)),
        None => out.push_str(&format!("VK 0x{:02X}", hotkey.vk)),
    }
    out
}

/// Fecha y hora local legibles («01/12/2026 18:20») a partir de segundos Unix (UTC).
pub fn format_local(secs: i64) -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
    let (y, m, d, h, mi, s) = crate::preset::utc_parts(secs);
    let utc = SYSTEMTIME {
        wYear: y.clamp(1601, 30827) as u16,
        wMonth: m as u16,
        wDayOfWeek: 0,
        wDay: d as u16,
        wHour: h as u16,
        wMinute: mi as u16,
        wSecond: s as u16,
        wMilliseconds: 0,
    };
    let mut local = utc;
    // SAFETY: estructuras locales válidas; zona horaria actual del sistema (puntero nulo).
    let ok = unsafe { SystemTimeToTzSpecificLocalTime(null(), &utc, &mut local) } != 0;
    let t = if ok { local } else { utc };
    format!(
        "{:02}/{:02}/{:04} {:02}:{:02}",
        t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute
    )
}

/// Inyecta eventos de teclado sintéticos por scan code (pruebas y medición de rendimiento).
/// Devuelve cuántos eventos aceptó el sistema.
pub fn send_keys(events: &[(KeyId, bool)]) -> u32 {
    let inputs: Vec<INPUT> = events
        .iter()
        .map(|&(key, down)| {
            let mut flags = KEYEVENTF_SCANCODE;
            if key.is_extended() {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            if !down {
                flags |= KEYEVENTF_KEYUP;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: key.scan() as u16,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        })
        .collect();
    // SAFETY: `inputs` es un array válido de estructuras INPUT y se pasa su tamaño real.
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    }
}
