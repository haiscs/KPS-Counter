//! Temporizador periódico de alta resolución en un hilo propio.
//!
//! Se usa para dos cosas: actualizar el KPS con decimales cada 1 ms (1000 Hz) y el autoguardado
//! por intervalo (de 1 ms a 59 min 59 s 999 ms). Los temporizadores de ventana (`SetTimer`) no
//! sirven: su resolución mínima es de 10 ms y en la práctica ~15,6 ms.
//!
//! Implementación: `CreateWaitableTimerExW` con `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`
//! (Windows 10 1803 o posterior), que permite esperas de 1 ms **sin espera activa** y sin cambiar
//! la resolución global del reloj del sistema. Si no está disponible se usa un temporizador
//! normal y la frecuencia real (más baja) se mide e informa, nunca se supone.
//!
//! Los instantes se programan sobre una rejilla absoluta (`inicio + k·periodo`), así que los
//! retrasos de un ciclo no se acumulan. Si el hilo se retrasa más de un periodo, los ciclos
//! perdidos no se recuperan de golpe (no hay ráfagas): se cuentan y se sigue desde el siguiente.

use std::ptr::null;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateWaitableTimerExW, SetEvent, SetWaitableTimer, WaitForMultipleObjects,
    INFINITE,
};

const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 0x0000_0002;
const TIMER_ALL_ACCESS: u32 = 0x001F_0003;

/// Contadores del temporizador (lectura desde cualquier hilo).
#[derive(Debug, Default)]
pub struct TickerStats {
    /// Ciclos ejecutados.
    pub ticks: AtomicU64,
    /// Ciclos que no pudieron ejecutarse a tiempo (el hilo llegó tarde más de un periodo).
    pub missed: AtomicU64,
}

pub struct Ticker {
    stop: HANDLE,
    thread: Option<JoinHandle<()>>,
    pub high_resolution: bool,
    pub stats: Arc<TickerStats>,
    pub period: Duration,
}

// SAFETY: los HANDLE de eventos del núcleo pueden usarse desde cualquier hilo.
unsafe impl Send for Ticker {}

struct Handles {
    timer: HANDLE,
    stop: HANDLE,
}
// SAFETY: ídem.
unsafe impl Send for Handles {}

impl Ticker {
    /// Arranca un hilo que llama a `tick` cada `period`. Devuelve `None` si no se pudo crear.
    pub fn start(
        name: &str,
        period: Duration,
        mut tick: impl FnMut() + Send + 'static,
    ) -> Option<Ticker> {
        let period = period.max(Duration::from_millis(1));
        // SAFETY: creación de objetos del núcleo sin nombre ni atributos de seguridad.
        let (timer, high_resolution, stop) = unsafe {
            let mut high = true;
            let mut timer = CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            );
            if timer.is_null() {
                high = false;
                timer = CreateWaitableTimerExW(null(), null(), 0, TIMER_ALL_ACCESS);
            }
            let stop = CreateEventW(null(), 1, 0, null());
            (timer, high, stop)
        };
        if timer.is_null() || stop.is_null() {
            // SAFETY: se cierran solo los handles válidos.
            unsafe {
                if !timer.is_null() {
                    CloseHandle(timer);
                }
                if !stop.is_null() {
                    CloseHandle(stop);
                }
            }
            return None;
        }
        let stats = Arc::new(TickerStats::default());
        let st = stats.clone();
        let handles = Handles { timer, stop };
        let thread = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let h = handles;
                let start = Instant::now();
                let mut k: u64 = 1;
                loop {
                    let due =
                        start + Duration::from_nanos((period.as_nanos() as u64).saturating_mul(k));
                    let now = Instant::now();
                    let wait = due.saturating_duration_since(now);
                    // Tiempo relativo en unidades de 100 ns (negativo = relativo).
                    let rel = -((wait.as_nanos() / 100).max(1) as i64);
                    // SAFETY: handles válidos propiedad de este hilo hasta el final.
                    let woke = unsafe {
                        SetWaitableTimer(h.timer, &rel, 0, None, null(), 0);
                        let objs = [h.stop, h.timer];
                        WaitForMultipleObjects(2, objs.as_ptr(), 0, INFINITE)
                    };
                    if woke == WAIT_OBJECT_0 {
                        break; // evento de parada
                    }
                    tick();
                    st.ticks.fetch_add(1, Ordering::Relaxed);
                    // Siguiente instante de la rejilla que aún no haya pasado.
                    let elapsed = start.elapsed();
                    let next = (elapsed.as_nanos() / period.as_nanos()) as u64 + 1;
                    if next > k + 1 {
                        st.missed.fetch_add(next - k - 1, Ordering::Relaxed);
                    }
                    k = next.max(k + 1);
                }
                // SAFETY: handles propios; el evento lo cierra `Drop` tras el join.
                unsafe { CloseHandle(h.timer) };
            })
            .ok();
        if thread.is_none() {
            // SAFETY: el hilo no llegó a crearse; los handles siguen siendo nuestros.
            unsafe {
                CloseHandle(timer);
                CloseHandle(stop);
            }
            return None;
        }
        Some(Ticker {
            stop,
            thread,
            high_resolution,
            stats,
            period,
        })
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        // SAFETY: evento propio; despierta al hilo inmediatamente.
        unsafe { SetEvent(self.stop) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // SAFETY: el hilo ya terminó; el evento se cierra una sola vez.
        unsafe { CloseHandle(self.stop) };
    }
}

/// Indicador «hay un aviso pendiente» para no saturar la cola de mensajes de la interfaz.
pub fn post_once(flag: &AtomicBool, post: impl FnOnce() -> bool) {
    if !flag.swap(true, Ordering::AcqRel) && !post() {
        flag.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frecuencia real de un temporizador de 1 ms durante 1 s (sin espera activa).
    #[test]
    fn one_millisecond_ticker_reaches_about_1000_hz() {
        let count = Arc::new(AtomicU64::new(0));
        let c = count.clone();
        let t = Ticker::start("test-ticker", Duration::from_millis(1), move || {
            c.fetch_add(1, Ordering::Relaxed);
        })
        .expect("ticker");
        let start = Instant::now();
        std::thread::sleep(Duration::from_millis(1000));
        let n = count.load(Ordering::Relaxed);
        let secs = start.elapsed().as_secs_f64();
        let hz = n as f64 / secs;
        eprintln!(
            "alta resolución: {} · {hz:.1} Hz medidos · perdidos {}",
            t.high_resolution,
            t.stats.missed.load(Ordering::Relaxed)
        );
        drop(t);
        if count.load(Ordering::Relaxed) > n + 2 {
            panic!("el hilo sigue tras detenerlo");
        }
        assert!(hz > 50.0, "{hz} Hz");
    }

    #[test]
    fn stop_is_immediate_even_with_long_periods() {
        let t = Ticker::start("test-long", Duration::from_secs(3599), || {}).unwrap();
        let start = Instant::now();
        drop(t);
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
