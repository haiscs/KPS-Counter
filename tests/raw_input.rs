//! Prueba de extremo a extremo con Raw Input real.
//!
//! Inyecta pulsaciones con `SendInput` y comprueba que el hilo de captura las recibe y las
//! contabiliza correctamente. Usa F23 y F24 (teclas que no existen en los teclados normales ni
//! usa ninguna aplicación), por lo que no escribe nada en la ventana activa.
//!
//! Requiere un escritorio interactivo (no funciona como servicio ni en la mayoría de runners de
//! CI), por eso está marcada `#[ignore]`. Ejecutar con:
//! `cargo test --release --target x86_64-pc-windows-msvc -- --include-ignored`

#![cfg(windows)]

use kps_counter::capture::{Callbacks, Capture, Command, Shared};
use kps_counter::engine::Snapshot;
use kps_counter::keys::KeyId;
use kps_counter::win;
use std::sync::Arc;
use std::time::{Duration, Instant};

const F24: KeyId = KeyId::from_parts(0x76, false, false);
const F23: KeyId = KeyId::from_parts(0x6E, false, false);
const F22: KeyId = KeyId::from_parts(0x6D, false, false);

fn snapshot(shared: &Shared) -> Snapshot {
    shared.snapshot(Instant::now())
}

/// Espera (sondeo solo en la prueba) a que se cumpla la condición o se agote el tiempo.
fn wait_for(shared: &Shared, mut cond: impl FnMut(&Snapshot) -> bool) -> Snapshot {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let s = snapshot(shared);
        if cond(&s) || Instant::now() > deadline {
            return s;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn send(events: &[(KeyId, bool)]) {
    let sent = win::send_keys(events);
    assert_eq!(
        sent as usize,
        events.len(),
        "SendInput bloqueado (¿UIPI o escritorio no interactivo?)"
    );
}

/// Deja que el sistema entregue los eventos pendientes antes de comprobar que *no* cambió nada.
fn settle() {
    std::thread::sleep(Duration::from_millis(150));
}

#[test]
#[ignore = "requiere escritorio interactivo; inyecta F22–F24 con SendInput"]
fn raw_input_end_to_end() {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let shared = Arc::new(Shared::new(&[F24, F23]));
    let capture =
        Capture::start(shared.clone(), vec![F24, F23], Callbacks::noop()).expect("captura");
    assert!(shared.active.load(std::sync::atomic::Ordering::Acquire));

    // 1. Pulsación y liberación simples.
    send(&[(F24, true), (F24, false)]);
    let s = wait_for(&shared, |s| s.total >= 1);
    assert_eq!((s.total, s.per_key_total[0]), (1, 1), "pulsación simple");

    // 2. Auto-repetición: varias pulsaciones sin liberación cuentan una sola vez.
    send(&[(F24, true), (F24, true), (F24, true), (F24, true)]);
    settle();
    assert_eq!(
        snapshot(&shared).total,
        2,
        "la auto-repetición no debe contar"
    );
    send(&[(F24, false), (F24, true), (F24, false)]);
    let s = wait_for(&shared, |s| s.total >= 3);
    assert_eq!(s.total, 3, "pulsar, soltar y volver a pulsar");

    // 3. Teclas simultáneas.
    send(&[(F24, true), (F23, true), (F24, false), (F23, false)]);
    let s = wait_for(&shared, |s| s.total >= 5);
    assert_eq!(s.total, 5);
    assert_eq!(s.per_key_total[..2], [4, 1]);

    // 4. Tecla no monitorizada.
    send(&[(F22, true), (F22, false)]);
    settle();
    assert_eq!(snapshot(&shared).total, 5, "F22 no está monitorizada");

    // 5. Ráfaga intensa: 500 pulsaciones alternando F24/F23 en una sola llamada.
    let burst: Vec<(KeyId, bool)> = (0..500)
        .flat_map(|i| {
            let k = if i % 2 == 0 { F24 } else { F23 };
            [(k, true), (k, false)]
        })
        .collect();
    send(&burst);
    let s = wait_for(&shared, |s| s.total >= 505);
    assert_eq!(s.total, 505, "no se debe perder ningún evento de la ráfaga");
    assert_eq!(s.per_key_total[..2], [254, 251]);
    assert!(
        s.max_kps >= 500,
        "la ráfaga entera cae dentro de 1 s (max = {})",
        s.max_kps
    );
    assert_eq!(s.kps, s.per_key_kps[0] + s.per_key_kps[1]);

    // 6. La ventana deslizante se vacía tras 1 s sin pulsaciones.
    std::thread::sleep(Duration::from_millis(1100));
    let s = snapshot(&shared);
    assert_eq!((s.kps, s.total), (0, 505));

    // 7. Reconfiguración en caliente: solo F22 monitorizada. Desde la versión 1.1 los totales de
    // la sesión se conservan al cambiar las teclas (para no perder memoria histórica).
    capture.send(Command::SetKeys(vec![F22]));
    settle();
    send(&[(F24, true), (F24, false), (F22, true), (F22, false)]);
    let s = wait_for(&shared, |s| s.total >= 506);
    assert_eq!((s.total, s.key_count, s.per_key_total[0]), (506, 1, 1));
    let ledger = shared.session_ledger();
    assert_eq!(
        (ledger.get(F24), ledger.get(F23), ledger.get(F22)),
        (254, 251, 1)
    );

    // 8. Retirar la sesión (traspaso al histórico) es atómico: nada se pierde ni se duplica.
    let taken = shared.take_session();
    assert_eq!(taken.total, 506);
    send(&[(F22, true), (F22, false)]);
    let s = wait_for(&shared, |s| s.total >= 1);
    assert_eq!(s.total, 1);

    drop(capture);
    assert!(!shared.active.load(std::sync::atomic::Ordering::Acquire));
}

/// Ritmo sostenido muy superior al humano (1000 KPS durante 10 s): no se debe perder ningún
/// evento aceptado por el sistema.
#[test]
#[ignore = "requiere escritorio interactivo; inyecta F23/F24 con SendInput durante 10 s"]
fn raw_input_sustained_1000_kps_loses_nothing() {
    // Se ejecuta en serie con la otra prueba: el registro de Raw Input es por proceso.
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let shared = Arc::new(Shared::new(&[F24, F23]));
    let capture =
        Capture::start(shared.clone(), vec![F24, F23], Callbacks::noop()).expect("captura");
    let start = Instant::now();
    let interval = Duration::from_millis(1);
    let mut accepted_presses = 0u64;
    let mut rejected = 0u64;
    for i in 0..10_000u32 {
        if let Some(wait) = (start + interval * i).checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        let key = if i % 2 == 0 { F24 } else { F23 };
        let down = win::send_keys(&[(key, true)]);
        let up = win::send_keys(&[(key, false)]);
        if down == 1 && up == 1 {
            accepted_presses += 1;
        } else {
            rejected += 1;
        }
    }
    let s = wait_for(&shared, |s| s.total >= accepted_presses);
    std::thread::sleep(Duration::from_millis(200));
    let s2 = snapshot(&shared);
    println!(
        "aceptadas={accepted_presses} rechazadas={rejected} contadas={} max_kps={} duración={:.2}s",
        s2.total,
        s2.max_kps,
        start.elapsed().as_secs_f64()
    );
    assert_eq!(s.total, accepted_presses);
    assert_eq!(
        s2.total, accepted_presses,
        "no debe haber pulsaciones de más"
    );
    drop(capture);
}

// ---------------------------------------------------------------------------------------------
// Ratón
// ---------------------------------------------------------------------------------------------

mod target_window {
    //! Ventana propia de la prueba bajo el cursor: recibe los clics inyectados sin que lleguen a
    //! ninguna otra aplicación. No se activa y descarta todos los mensajes de ratón.
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_MOUSEFIRST..=WM_MOUSELAST | WM_APPCOMMAND | WM_CONTEXTMENU => 0,
            _ => DefWindowProcW(h, m, w, l),
        }
    }

    pub struct Target {
        pub hwnd: HWND,
        saved_cursor: POINT,
    }

    impl Target {
        pub fn new() -> Target {
            let class: Vec<u16> = "KPSTestMouseTarget\0".encode_utf16().collect();
            // SAFETY: estructuras completas; cadenas terminadas en NUL; ventana de este hilo.
            unsafe {
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(proc),
                    hInstance: GetModuleHandleW(null()),
                    lpszClassName: class.as_ptr(),
                    ..std::mem::zeroed()
                };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    class.as_ptr(),
                    class.as_ptr(),
                    WS_POPUP | WS_VISIBLE,
                    40,
                    40,
                    160,
                    160,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
                assert!(!hwnd.is_null());
                let mut saved_cursor = POINT { x: 0, y: 0 };
                GetCursorPos(&mut saved_cursor);
                SetCursorPos(120, 120);
                let target = Target { hwnd, saved_cursor };
                target.pump(100);
                target
            }
        }

        /// Procesa los mensajes de la ventana durante `ms` (una ventana que no los procesa
        /// acabaría marcada como «no responde»).
        pub fn pump(&self, ms: u64) {
            let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
            loop {
                // SAFETY: MSG es POD; mensajes de este hilo.
                unsafe {
                    let mut msg: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                if std::time::Instant::now() >= end {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }

        pub fn cursor_over_target(&self) -> bool {
            // SAFETY: consultas con punteros locales.
            unsafe {
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                WindowFromPoint(p) == self.hwnd
            }
        }
    }

    impl Drop for Target {
        fn drop(&mut self) {
            // SAFETY: ventana propia; restaura la posición original del cursor.
            unsafe {
                DestroyWindow(self.hwnd);
                SetCursorPos(self.saved_cursor.x, self.saved_cursor.y);
            }
        }
    }
}

fn mb(n: u8) -> KeyId {
    KeyId::mouse_button(n).unwrap()
}

fn send_mouse(events: &[win::MouseInput]) {
    let sent = win::send_mouse(events);
    assert_eq!(sent as usize, events.len(), "SendInput bloqueado");
}

#[test]
#[ignore = "requiere escritorio interactivo; mueve el cursor e inyecta clics y rueda sobre una ventana propia de la prueba"]
fn raw_input_mouse_buttons_and_wheel() {
    use kps_counter::keys::Wheel;
    use std::sync::atomic::Ordering::{Acquire, Relaxed};
    use win::MouseInput::{Button, HWheel, Wheel as WheelEv};

    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let target = target_window::Target::new();
    assert!(
        target.cursor_over_target(),
        "el cursor debe estar sobre la ventana de prueba"
    );

    let keys = vec![
        mb(1),
        mb(2),
        mb(3),
        mb(4),
        mb(5),
        KeyId::wheel(Wheel::Up),
        KeyId::wheel(Wheel::Down),
        KeyId::wheel(Wheel::Left),
        KeyId::wheel(Wheel::Right),
        F24,
    ];
    let shared = Arc::new(Shared::new(&keys));
    // La ventana de prueba es de este proceso: para contar sus clics se desactiva el filtro de
    // ventanas propias (se comprueba aparte en el paso 6).
    shared.ignore_own_windows.store(false, Relaxed);
    let capture = Capture::start(shared.clone(), keys.clone(), Callbacks::noop()).expect("captura");
    assert!(
        shared.mouse_active.load(Acquire),
        "con entradas de ratón se registra el ratón"
    );
    let wait = |n: u64| {
        target.pump(30);
        let s = wait_for(&shared, |s| s.total >= n);
        target.pump(30);
        s
    };

    // 1. Cada botón, de forma independiente.
    for n in 1..=5u8 {
        send_mouse(&[Button(n, true), Button(n, false)]);
    }
    let s = wait(5);
    assert_eq!(s.total, 5, "MB1–MB5");
    assert_eq!(s.per_key_total[..5], [1, 1, 1, 1, 1]);

    // 2. Botones simultáneos (MB4 y MB5 a la vez) y botón mantenido sin repetición.
    send_mouse(&[
        Button(4, true),
        Button(5, true),
        Button(4, false),
        Button(5, false),
    ]);
    let s = wait(7);
    assert_eq!((s.total, s.per_key_total[3], s.per_key_total[4]), (7, 2, 2));
    send_mouse(&[Button(4, true)]);
    target.pump(100);
    assert_eq!(snapshot(&shared).total, 8);
    assert_eq!(
        shared.held_mask.load(Acquire),
        1 << 3,
        "MB4 queda marcado como pulsado"
    );
    send_mouse(&[Button(4, false)]);
    target.pump(100);
    assert_eq!(shared.held_mask.load(Acquire), 0);
    assert_eq!(snapshot(&shared).total, 8, "soltar no cuenta");

    // 3. Rueda: una muesca por evento estándar; dos muescas en un evento cuentan dos.
    send_mouse(&[WheelEv(120), WheelEv(-240), HWheel(120), HWheel(-120)]);
    let s = wait(13);
    assert_eq!(s.total, 13);
    assert_eq!(
        s.per_key_total[5..9],
        [1, 2, 1, 1],
        "arriba, abajo, izquierda, derecha"
    );

    // 4. Rueda de alta resolución: 8 eventos de 15 unidades = una muesca = una entrada.
    send_mouse(&[WheelEv(15); 8]);
    let s = wait(14);
    target.pump(100);
    assert_eq!(snapshot(&shared).total, 14);
    assert_eq!(s.per_key_total[5], 2);

    // 5. Los movimientos del cursor no cuentan nada (ni MB3 = rueda pulsada cuenta como rueda).
    for i in 0..200 {
        win::move_mouse(if i % 2 == 0 { 1 } else { -1 }, 0);
    }
    target.pump(150);
    assert_eq!(
        snapshot(&shared).total,
        14,
        "mover el ratón no es una entrada"
    );

    // 6. Clics sobre una ventana de KPS Counter (este proceso) no se cuentan; la liberación de
    // un botón pulsado antes sí se procesa (no queda «atascado»).
    send_mouse(&[Button(5, true)]);
    let s = wait(15);
    assert_eq!(s.total, 15);
    shared.ignore_own_windows.store(true, Relaxed);
    send_mouse(&[
        Button(5, false),
        Button(4, true),
        Button(4, false),
        WheelEv(120),
    ]);
    target.pump(200);
    assert_eq!(
        snapshot(&shared).total,
        15,
        "clics y rueda sobre ventanas propias no cuentan"
    );
    assert_eq!(shared.held_mask.load(Acquire), 0, "MB5 se liberó");

    // 7. El teclado sigue funcionando junto al ratón.
    send(&[(F24, true), (F24, false)]);
    let s = wait(16);
    assert_eq!((s.total, s.per_key_total[9]), (16, 1));

    // 8. Sin entradas de ratón, el ratón deja de registrarse (sin coste por movimiento).
    capture.send(Command::SetKeys(vec![F24]));
    target.pump(150);
    assert!(!shared.mouse_active.load(Acquire));
    shared.ignore_own_windows.store(false, Relaxed);
    send_mouse(&[Button(4, true), Button(4, false)]);
    target.pump(150);
    assert_eq!(snapshot(&shared).total, 16);
    // Y vuelve a registrarse al añadirlas.
    capture.send(Command::SetKeys(vec![F24, mb(4)]));
    target.pump(150);
    assert!(shared.mouse_active.load(Acquire));
    send_mouse(&[Button(4, true), Button(4, false)]);
    let s = wait(17);
    assert_eq!(s.total, 17);
    assert_eq!(
        shared.session_ledger().get(mb(4)),
        4,
        "MB4 acumula toda la sesión"
    );

    drop(capture);
    assert!(!shared.mouse_active.load(Acquire));
    drop(target);
}

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
