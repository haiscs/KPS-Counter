//! Prueba de tapping: cuenta atrás, duración fija desde la primera pulsación y resultado.
//!
//! - La prueba empieza con una cuenta atrás; durante ella no se cuenta nada.
//! - Tras la cuenta atrás espera la **primera pulsación**: el tiempo empieza a correr con ella.
//! - Cuentan todas las entradas del perfil (el llamador entrega cada pulsación aceptada).
//! - Al terminar se calcula: KPS medio y máximo (ventana exacta de 1 s), BPM aproximado
//!   (KPS × factor, 15 para streams de 1/4) y la consistencia (desviación típica del tiempo entre
//!   pulsaciones, en ms, y el *unstable rate* estilo osu!, que es esa desviación × 10).
//!
//! Sin Windows: las marcas de tiempo llegan como parámetro (`Instant`), igual que en el motor.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Duración admitida de la prueba, en segundos (ni 0 ni más de 300).
pub const MIN_SECONDS: u32 = 1;
pub const MAX_SECONDS: u32 = 300;
pub const DEFAULT_SECONDS: u32 = 10;
/// Cuenta atrás antes de la prueba.
pub const COUNTDOWN_SECONDS: u32 = 3;
/// Factor KPS → BPM predeterminado: streams de 1/4 (4 pulsaciones por pulso: 60 / 4).
pub const DEFAULT_BPM_FACTOR: f64 = 15.0;
/// Decimales admitidos en el BPM.
pub const MAX_BPM_DECIMALS: u8 = 3;
/// Divisiones habituales y su factor (60 / pulsaciones por pulso).
pub const BPM_SNAPS: [(&str, f64); 5] = [
    ("1/2", 30.0),
    ("1/3", 20.0),
    ("1/4", 15.0),
    ("1/6", 10.0),
    ("1/8", 7.5),
];

/// Qué medida de consistencia se muestra.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Consistency {
    /// Desviación típica del tiempo entre pulsaciones, en milisegundos.
    Ms,
    /// *Unstable rate* estilo osu! (desviación típica × 10).
    UnstableRate,
    /// Las dos.
    #[default]
    Both,
}

impl Consistency {
    pub const ALL: [Consistency; 3] = [Self::Ms, Self::UnstableRate, Self::Both];
    pub fn code(self) -> &'static str {
        match self {
            Self::Ms => "ms",
            Self::UnstableRate => "ur",
            Self::Both => "both",
        }
    }
    pub fn parse(code: &str) -> Option<Consistency> {
        Self::ALL.into_iter().find(|c| c.code() == code)
    }
}

/// Preferencias de la prueba (se guardan en el perfil).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapSettings {
    pub seconds: u32,
    pub bpm_factor: f64,
    pub bpm_decimals: u8,
    pub consistency: Consistency,
}

impl Default for TapSettings {
    fn default() -> Self {
        TapSettings {
            seconds: DEFAULT_SECONDS,
            bpm_factor: DEFAULT_BPM_FACTOR,
            bpm_decimals: 2,
            consistency: Consistency::default(),
        }
    }
}

impl TapSettings {
    /// Acota los valores a lo admitido (un archivo editado a mano no rompe nada).
    pub fn normalize(&mut self) {
        self.seconds = self.seconds.clamp(MIN_SECONDS, MAX_SECONDS);
        if !(self.bpm_factor.is_finite() && self.bpm_factor > 0.0 && self.bpm_factor <= 1000.0) {
            self.bpm_factor = DEFAULT_BPM_FACTOR;
        }
        self.bpm_decimals = self.bpm_decimals.min(MAX_BPM_DECIMALS);
    }
}

/// Por qué no se acepta una duración escrita por el usuario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DurationError {
    Empty,
    NotANumber,
    OutOfRange,
}

/// Lee la duración (segundos enteros, 1–300).
pub fn parse_seconds(text: &str) -> Result<u32, DurationError> {
    let t = text.trim();
    if t.is_empty() {
        return Err(DurationError::Empty);
    }
    if !t.bytes().all(|b| b.is_ascii_digit()) {
        return Err(DurationError::NotANumber);
    }
    match t.parse::<u32>() {
        Ok(v) if (MIN_SECONDS..=MAX_SECONDS).contains(&v) => Ok(v),
        _ => Err(DurationError::OutOfRange),
    }
}

/// Resultado de una prueba terminada.
#[derive(Clone, Debug, PartialEq)]
pub struct TapResult {
    pub seconds: u32,
    pub presses: u64,
    pub avg_kps: f64,
    pub max_kps: u32,
    pub bpm: f64,
    /// Desviación típica del tiempo entre pulsaciones (ms); `None` con menos de 3 pulsaciones.
    pub interval_sd_ms: Option<f64>,
}

impl TapResult {
    /// *Unstable rate* estilo osu!: desviación típica (ms) × 10.
    pub fn unstable_rate(&self) -> Option<f64> {
        self.interval_sd_ms.map(|sd| sd * 10.0)
    }
}

/// BPM con los decimales elegidos («222.220» con 3).
pub fn format_bpm(bpm: f64, decimals: u8) -> String {
    format!("{:.*}", usize::from(decimals.min(MAX_BPM_DECIMALS)), bpm)
}

/// Desviación típica (poblacional) de los intervalos entre marcas consecutivas, en ms.
pub fn interval_sd_ms(times: &[Instant]) -> Option<f64> {
    if times.len() < 3 {
        return None;
    }
    let intervals: Vec<f64> = times
        .windows(2)
        .map(|w| w[1].saturating_duration_since(w[0]).as_secs_f64() * 1000.0)
        .collect();
    let n = intervals.len() as f64;
    let mean = intervals.iter().sum::<f64>() / n;
    let var = intervals.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
    Some(var.sqrt())
}

/// Fase de la prueba.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    /// Cuenta atrás hasta `until`; las pulsaciones no cuentan.
    Countdown {
        until: Instant,
    },
    /// Esperando la primera pulsación.
    Waiting,
    /// En curso: termina en `end`.
    Running {
        start: Instant,
        end: Instant,
    },
    Done(TapResult),
}

#[derive(Clone, Debug)]
pub struct TapTest {
    settings: TapSettings,
    phase: Phase,
    presses: Vec<Instant>,
    /// Pulsaciones del último segundo (para el KPS máximo exacto).
    window: VecDeque<Instant>,
    max_kps: u32,
}

impl TapTest {
    /// Empieza la cuenta atrás.
    pub fn start(mut settings: TapSettings, now: Instant) -> TapTest {
        settings.normalize();
        TapTest {
            settings,
            phase: Phase::Countdown {
                until: now + Duration::from_secs(u64::from(COUNTDOWN_SECONDS)),
            },
            presses: Vec::new(),
            window: VecDeque::new(),
            max_kps: 0,
        }
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn settings(&self) -> TapSettings {
        self.settings
    }

    pub fn presses(&self) -> u64 {
        self.presses.len() as u64
    }

    pub fn result(&self) -> Option<&TapResult> {
        match &self.phase {
            Phase::Done(r) => Some(r),
            _ => None,
        }
    }

    /// Segundos que quedan de cuenta atrás (redondeados hacia arriba: 3, 2, 1).
    pub fn countdown_left(&self, now: Instant) -> Option<u32> {
        match self.phase {
            Phase::Countdown { until } if now < until => {
                let ms = until.duration_since(now).as_millis();
                Some(ms.div_ceil(1000) as u32)
            }
            _ => None,
        }
    }

    /// Tiempo que queda de prueba (solo en curso).
    pub fn time_left(&self, now: Instant) -> Option<Duration> {
        match self.phase {
            Phase::Running { end, .. } => Some(end.saturating_duration_since(now)),
            _ => None,
        }
    }

    /// Avanza el tiempo: termina la cuenta atrás o la prueba. Devuelve `true` si cambió de fase.
    pub fn tick(&mut self, now: Instant) -> bool {
        match self.phase {
            Phase::Countdown { until } if now >= until => {
                self.phase = Phase::Waiting;
                true
            }
            Phase::Running { end, .. } if now >= end => {
                self.finish();
                true
            }
            _ => false,
        }
    }

    /// Una pulsación aceptada. Devuelve `true` si contó.
    pub fn press(&mut self, at: Instant) -> bool {
        self.tick(at);
        match self.phase {
            Phase::Countdown { .. } | Phase::Done(_) => false,
            Phase::Waiting => {
                let end = at + Duration::from_secs(u64::from(self.settings.seconds));
                self.phase = Phase::Running { start: at, end };
                self.record(at);
                true
            }
            Phase::Running { end, .. } => {
                if at >= end {
                    self.finish();
                    return false;
                }
                self.record(at);
                true
            }
        }
    }

    fn record(&mut self, at: Instant) {
        self.presses.push(at);
        while let Some(&oldest) = self.window.front() {
            if at.saturating_duration_since(oldest) >= Duration::from_secs(1) {
                self.window.pop_front();
            } else {
                break;
            }
        }
        self.window.push_back(at);
        self.max_kps = self.max_kps.max(self.window.len() as u32);
    }

    fn finish(&mut self) {
        let s = self.settings;
        let presses = self.presses.len() as u64;
        let avg_kps = presses as f64 / f64::from(s.seconds);
        self.phase = Phase::Done(TapResult {
            seconds: s.seconds,
            presses,
            avg_kps,
            max_kps: self.max_kps,
            bpm: avg_kps * s.bpm_factor,
            interval_sd_ms: interval_sd_ms(&self.presses),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(t0: Instant, v: u64) -> Instant {
        t0 + Duration::from_millis(v)
    }

    #[test]
    fn duration_limits() {
        assert_eq!(parse_seconds("1"), Ok(1));
        assert_eq!(parse_seconds(" 300 "), Ok(300));
        assert_eq!(parse_seconds("0"), Err(DurationError::OutOfRange));
        assert_eq!(parse_seconds("301"), Err(DurationError::OutOfRange));
        assert_eq!(parse_seconds("99999999999"), Err(DurationError::OutOfRange));
        assert_eq!(parse_seconds(""), Err(DurationError::Empty));
        assert_eq!(parse_seconds("-5"), Err(DurationError::NotANumber));
        assert_eq!(parse_seconds("1.5"), Err(DurationError::NotANumber));
        let mut s = TapSettings {
            seconds: 0,
            bpm_factor: f64::NAN,
            bpm_decimals: 9,
            ..TapSettings::default()
        };
        s.normalize();
        assert_eq!((s.seconds, s.bpm_factor, s.bpm_decimals), (1, 15.0, 3));
        s.seconds = 500;
        s.normalize();
        assert_eq!(s.seconds, 300);
    }

    #[test]
    fn countdown_then_first_press_starts_the_clock() {
        let t0 = Instant::now();
        let settings = TapSettings {
            seconds: 2,
            ..TapSettings::default()
        };
        let mut t = TapTest::start(settings, t0);
        assert_eq!(t.countdown_left(t0), Some(3));
        assert_eq!(t.countdown_left(ms(t0, 2100)), Some(1));
        assert!(!t.press(ms(t0, 1000)), "durante la cuenta atrás no cuenta");
        assert!(t.tick(ms(t0, 3000)));
        assert_eq!(t.phase(), &Phase::Waiting);
        // Nadie pulsa durante un rato: la prueba no ha empezado.
        assert!(!t.tick(ms(t0, 9000)));
        assert!(t.press(ms(t0, 10_000)));
        assert_eq!(
            t.time_left(ms(t0, 10_500)),
            Some(Duration::from_millis(1500))
        );
        // 8 pulsaciones por segundo, regulares (cada 125 ms), durante 2 s.
        for i in 1..16 {
            assert!(t.press(ms(t0, 10_000 + 125 * i)));
        }
        assert!(!t.press(ms(t0, 12_000)), "fuera de tiempo");
        let r = t.result().expect("terminada").clone();
        assert_eq!(r.presses, 16);
        assert_eq!(r.avg_kps, 8.0);
        assert_eq!(r.max_kps, 8);
        assert_eq!(r.bpm, 120.0);
        assert!(r.interval_sd_ms.unwrap() < 1e-6, "ritmo perfecto");
        assert_eq!(r.unstable_rate().map(|u| u < 1e-5), Some(true));
        assert!(!t.press(ms(t0, 13_000)), "terminada: ya no cuenta");
    }

    #[test]
    fn tick_finishes_without_more_presses() {
        let t0 = Instant::now();
        let mut t = TapTest::start(
            TapSettings {
                seconds: 1,
                ..TapSettings::default()
            },
            t0,
        );
        t.tick(ms(t0, 3000));
        t.press(ms(t0, 3000));
        t.press(ms(t0, 3500));
        assert!(t.result().is_none());
        assert!(t.tick(ms(t0, 4000)));
        let r = t.result().unwrap();
        assert_eq!((r.presses, r.max_kps), (2, 2));
        assert_eq!(r.interval_sd_ms, None, "menos de 3 pulsaciones");
    }

    #[test]
    fn consistency_and_bpm_format() {
        let t0 = Instant::now();
        // Intervalos de 100 y 140 ms alternos: media 120, desviación 20 ms → UR 200.
        let times: Vec<Instant> = [0, 100, 240, 340, 480].iter().map(|&v| ms(t0, v)).collect();
        let sd = interval_sd_ms(&times).unwrap();
        assert!((sd - 20.0).abs() < 1e-9, "{sd}");
        assert_eq!(format_bpm(222.22, 3), "222.220");
        assert_eq!(format_bpm(222.22, 0), "222");
        assert_eq!(format_bpm(1.0, 9), "1.000", "como mucho 3 decimales");
        for (_, f) in BPM_SNAPS {
            assert!(f > 0.0);
        }
        for c in Consistency::ALL {
            assert_eq!(Consistency::parse(c.code()), Some(c));
        }
    }

    #[test]
    fn max_kps_uses_an_exact_one_second_window() {
        let t0 = Instant::now();
        let mut t = TapTest::start(
            TapSettings {
                seconds: 5,
                ..TapSettings::default()
            },
            t0,
        );
        t.tick(ms(t0, 3000));
        // Ráfaga de 10 en 900 ms y luego pulsaciones sueltas.
        for i in 0..10 {
            t.press(ms(t0, 3000 + 100 * i));
        }
        t.press(ms(t0, 4500));
        t.press(ms(t0, 6000));
        t.tick(ms(t0, 8000));
        let r = t.result().unwrap();
        assert_eq!(r.max_kps, 10);
        assert_eq!(r.presses, 12);
        assert!((r.avg_kps - 2.4).abs() < 1e-9);
    }
}
