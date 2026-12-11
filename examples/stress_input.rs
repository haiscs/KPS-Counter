//! Generador de carga para medir el consumo de KPS Counter.
//!
//! Inyecta pulsaciones de F24 (tecla que no usa ninguna aplicación) a la frecuencia indicada.
//! Para que la aplicación las cuente, ábrela con un preset que monitorice F24 (`key:0x0076`).
//!
//! Con el tercer argumento `mouse` inyecta en su lugar movimientos del ratón de ±1 píxel (el
//! cursor no se desplaza en total) para medir el coste de tener el ratón registrado: los
//! movimientos no cuentan, pero cada uno despierta el hilo de captura.
//!
//! Uso: `cargo run --release --example stress_input -- <eventos/s> <segundos> [mouse]`

#[cfg(windows)]
fn main() {
    use kps_counter::keys::KeyId;
    use std::time::{Duration, Instant};

    let mut args = std::env::args().skip(1);
    let rate: u64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(30);
    let seconds: u64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(30);
    let mouse = args.next().is_some_and(|a| a == "mouse");
    let f24 = KeyId::from_parts(0x76, false, false);
    let interval = Duration::from_nanos(1_000_000_000 / rate.max(1));

    let start = Instant::now();
    let mut attempts = 0u64;
    let mut accepted = 0u64;
    while start.elapsed() < Duration::from_secs(seconds) {
        let due = start + interval * attempts as u32;
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        // Solo cuenta si el sistema aceptó el evento (SendInput puede rechazar entrada, p. ej.
        // si una ventana con privilegios elevados tiene el foco).
        let ok = if mouse {
            kps_counter::win::move_mouse(if attempts % 2 == 0 { 1 } else { -1 }, 0)
        } else {
            kps_counter::win::send_keys(&[(f24, true), (f24, false)]) == 2
        };
        if ok {
            accepted += 1;
        }
        attempts += 1;
    }
    let what = if mouse { "movimientos" } else { "pulsaciones" };
    println!(
        "{accepted} {what} aceptadas de {attempts} en {:.2} s",
        start.elapsed().as_secs_f64()
    );
}

#[cfg(not(windows))]
fn main() {}
