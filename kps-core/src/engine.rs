//! Motor de cálculo KPS.
//!
//! Ventana deslizante exacta: el KPS en el instante `t` es el número de pulsaciones cuya marca
//! temporal está en el intervalo semiabierto `(t − 1 s, t]`. Cada pulsación se guarda una sola
//! vez en una cola FIFO (el orden cronológico está garantizado porque solo el hilo de captura
//! registra pulsaciones, con `Instant::now()`, que es monótono) y se descarta al salir de la
//! ventana. Los contadores por tecla se actualizan de forma incremental, así que registrar y
//! consultar cuestan O(1) amortizado sin recorrer la ventana.
//!
//! El máximo de la sesión es exacto: el número de pulsaciones dentro de una ventana de 1 s solo
//! puede aumentar en el instante de una pulsación nueva, así que basta con evaluarlo justo después
//! de registrar cada una. No depende de la frecuencia de refresco de la interfaz.
//!
//! Pestañas (grupos de teclas): cada grupo lleva sus propios contadores y, además, la primera y
//! la última de sus pulsaciones dentro de la ventana. Cada pulsación guarda la distancia hasta la
//! siguiente pulsación de su mismo grupo, de modo que al desalojar la más antigua de un grupo la
//! siguiente se encuentra en O(1). Así, el KPS, el máximo y las marcas de tiempo de cada pestaña
//! (las que necesita la estimación con decimales) se consultan sin recorrer la ventana.
//!
//! `Instant` usa `QueryPerformanceCounter` en Windows (resolución < 1 µs).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Número máximo de entradas (teclas, botones y rueda) monitorizadas simultáneamente. El estado
/// «pulsada» de cada una se guarda en un bit de un `u32`.
pub const MAX_KEYS: usize = 32;

/// Duración de la ventana deslizante.
pub const WINDOW: Duration = Duration::from_secs(1);

/// Capacidad reservada de antemano: 4096 pulsaciones dentro de un segundo es muy superior a lo
/// físicamente posible, así que la cola nunca necesita crecer (ninguna asignación en la ruta
/// crítica). Si se superase (p. ej. entrada sintética), la cola crece y el conteo sigue exacto.
const INITIAL_CAPACITY: usize = 4096;

#[derive(Clone, Copy, Debug)]
struct Press {
    at: Instant,
    slot: u8,
    /// Posiciones hasta la siguiente pulsación del mismo grupo dentro de la cola (0 = ninguna
    /// todavía). Es relativa, así que no cambia al desalojar pulsaciones del principio.
    next_in_group: u32,
}

/// Estado de las estadísticas en un instante dado. Es `Copy` y vive en la pila.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Pulsaciones (todas las teclas) en el último segundo.
    pub kps: u32,
    /// Máximo de pulsaciones dentro de cualquier ventana de 1 s de la sesión.
    pub max_kps: u32,
    /// Pulsaciones acumuladas de la sesión.
    pub total: u64,
    /// Número de teclas configuradas (índices válidos de los arrays siguientes).
    pub key_count: usize,
    pub per_key_kps: [u32; MAX_KEYS],
    pub per_key_total: [u64; MAX_KEYS],
    /// Próximo instante en que el KPS bajará (la pulsación más antigua sale de la ventana).
    /// Permite a la interfaz repintar exactamente cuando cambia el valor en lugar de sondear.
    pub next_change: Option<Instant>,
    /// Marca temporal de la pulsación más antigua y de la más reciente dentro de la ventana.
    pub oldest: Option<Instant>,
    pub newest: Option<Instant>,
    /// Marca temporal de la última pulsación que salió de la ventana (la inmediatamente anterior
    /// a `oldest`), si la hubo en esta sesión.
    pub before_oldest: Option<Instant>,
}

/// KPS con decimales: estimación fraccionaria bien definida a partir de las marcas temporales
/// reales de las pulsaciones. **No modifica ningún conteo**: es solo un valor de presentación.
///
/// Sea `n` el número de pulsaciones de la ventana `(t − 1 s, t]` (el KPS entero exacto),
/// `t₁ … tₙ` sus marcas temporales, `t₀` la última pulsación que ya salió de la ventana y
/// `ĝ = (tₙ − t₁) / (n − 1)` el intervalo medio entre pulsaciones dentro de la ventana. Se cuentan
/// los *intervalos* entre pulsaciones que caben en la ventana:
///
/// ```text
/// KPS = (n − 1) + cabeza + cola
/// cabeza = fracción del intervalo real (t₀, t₁) que queda dentro de la ventana
///        = (t₁ − (t − 1 s)) / (t₁ − t₀), acotada a [0, 1]; 0 si no hay t₀
/// cola   = fracción del intervalo en curso desde tₙ, estimado con ĝ
///        = min(1, (t − tₙ) / ĝ); 1 si n = 1 o si ĝ = 0 (pulsaciones simultáneas)
/// ```
///
/// Propiedades (comprobadas en las pruebas):
/// - Con un ritmo constante de `r` pulsaciones por segundo el valor es exactamente `r` y no
///   oscila entre pulsaciones (p. ej. 15,30 con una pulsación cada 65,36 ms), mientras que el
///   conteo entero oscila entre 15 y 16.
/// - Nunca se separa más de una pulsación del conteo exacto: `n − 1 ≤ KPS ≤ n + 1`.
/// - Sin pulsaciones recientes desciende de forma continua y llega a 0 cuando la ventana se vacía.
pub fn fractional_kps(s: &Snapshot, now: Instant) -> f64 {
    let n = s.kps;
    let (Some(first), Some(last)) = (s.oldest, s.newest) else {
        return 0.0;
    };
    if n == 0 {
        return 0.0;
    }
    let secs = |d: Duration| d.as_secs_f64();
    let window_start = now.checked_sub(WINDOW);
    let head = match (s.before_oldest, window_start) {
        (Some(prev), Some(start)) if first > prev => {
            let inside = secs(first.saturating_duration_since(start));
            (inside / secs(first - prev)).clamp(0.0, 1.0)
        }
        // Sin pulsación anterior (o el reloj arrancó hace menos de 1 s): no hay intervalo previo.
        _ => 0.0,
    };
    let tail = if n == 1 {
        1.0
    } else {
        let gap = secs(last.saturating_duration_since(first)) / f64::from(n - 1);
        if gap <= 0.0 {
            1.0
        } else {
            (secs(now.saturating_duration_since(last)) / gap).min(1.0)
        }
    };
    f64::from(n - 1) + head + tail
}

/// [`fractional_kps`] con una regla adicional: **sin pulsaciones nuevas el valor nunca sube**.
///
/// La fórmula puede subir unas centésimas al detenerse tras una aceleración (la cola crece con el
/// intervalo medio reciente mientras la cabeza decrece con un intervalo anterior más largo).
/// Mostrar un KPS que aumenta sin pulsar sería engañoso, así que entre dos pulsaciones se muestra
/// el mínimo de la fórmula desde la última pulsación. Con ritmo constante la fórmula ya es
/// constante entre pulsaciones, así que esta regla no altera el valor exacto.
#[derive(Clone, Copy, Debug, Default)]
pub struct FractionalKps {
    /// Identidad de la última pulsación vista (total de la sesión y su marca temporal).
    last: Option<(u64, Option<Instant>)>,
    value: f64,
}

impl FractionalKps {
    pub fn update(&mut self, s: &Snapshot, now: Instant) -> f64 {
        let raw = fractional_kps(s, now);
        let id = (s.total, s.newest);
        self.value = match self.last {
            Some(prev) if prev == id && s.kps > 0 => raw.min(self.value),
            _ => raw,
        };
        self.last = Some(id);
        self.value
    }
}

/// Formatea un KPS con `decimals` cifras decimales y punto decimal («15.30»), sin redondeos que
/// superen el valor representable.
pub fn format_kps(value: f64, decimals: u8) -> String {
    format!("{:.*}", usize::from(decimals), value.max(0.0))
}

/// Estadísticas de un grupo de teclas (una pestaña) en un instante dado.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupSnapshot {
    /// Pulsaciones del grupo en el último segundo.
    pub kps: u32,
    /// Máximo de pulsaciones del grupo dentro de una ventana de 1 s desde el último
    /// [`KpsEngine::set_groups`].
    pub max_kps: u32,
    pub oldest: Option<Instant>,
    pub newest: Option<Instant>,
    pub before_oldest: Option<Instant>,
}

#[derive(Debug)]
pub struct KpsEngine {
    window: Duration,
    presses: VecDeque<Press>,
    key_count: usize,
    per_key_window: [u32; MAX_KEYS],
    per_key_total: [u64; MAX_KEYS],
    total: u64,
    max_kps: u32,
    /// Última pulsación desalojada de la ventana (para la estimación fraccionaria).
    last_evicted: Option<Instant>,
    /// Grupo (pestaña) de cada tecla y contadores incrementales por grupo: la misma pulsación
    /// se registra una sola vez y actualiza a la vez el total y su grupo, en O(1).
    group_of: [u8; MAX_KEYS],
    group_window: [u32; MAX_KEYS],
    group_max: [u32; MAX_KEYS],
    group_last_evicted: [Option<Instant>; MAX_KEYS],
    /// Número de secuencia (absoluto) de la primera y la última pulsación de cada grupo que
    /// siguen en la ventana. Solo son válidos si `group_window[g] > 0`.
    group_oldest: [u64; MAX_KEYS],
    group_newest: [u64; MAX_KEYS],
    /// Número de secuencia de `presses[0]`: la pulsación con secuencia `s` está en la posición
    /// `s - front_seq` (acceso O(1) a la cola).
    front_seq: u64,
}

impl KpsEngine {
    pub fn new(key_count: usize) -> Self {
        Self::with_window(key_count, WINDOW)
    }

    pub fn with_window(key_count: usize, window: Duration) -> Self {
        KpsEngine {
            window,
            presses: VecDeque::with_capacity(INITIAL_CAPACITY),
            key_count: key_count.min(MAX_KEYS),
            per_key_window: [0; MAX_KEYS],
            per_key_total: [0; MAX_KEYS],
            total: 0,
            max_kps: 0,
            last_evicted: None,
            group_of: [0; MAX_KEYS],
            group_window: [0; MAX_KEYS],
            group_max: [0; MAX_KEYS],
            group_last_evicted: [None; MAX_KEYS],
            group_oldest: [0; MAX_KEYS],
            group_newest: [0; MAX_KEYS],
            front_seq: 0,
        }
    }

    pub fn key_count(&self) -> usize {
        self.key_count
    }

    /// Reinicia las estadísticas de la sesión (conserva la memoria reservada y los grupos).
    pub fn reset(&mut self) {
        self.presses.clear();
        self.per_key_window = [0; MAX_KEYS];
        self.per_key_total = [0; MAX_KEYS];
        self.total = 0;
        self.max_kps = 0;
        self.last_evicted = None;
        self.group_window = [0; MAX_KEYS];
        self.group_max = [0; MAX_KEYS];
        self.group_last_evicted = [None; MAX_KEYS];
        self.front_seq = 0;
    }

    /// Asigna cada tecla a un grupo (`groups[slot]`, índices < [`MAX_KEYS`]; las teclas sin
    /// entrada van al grupo 0). La ventana de cada grupo se recalcula exactamente a partir de las
    /// pulsaciones que siguen en ella; los máximos de grupo empiezan desde ese valor (quien
    /// necesite conservar los anteriores debe leerlos antes con [`KpsEngine::group_maxima`]).
    pub fn set_groups(&mut self, groups: &[u8]) {
        self.group_of = [0; MAX_KEYS];
        for (slot, &g) in groups.iter().enumerate().take(MAX_KEYS) {
            self.group_of[slot] = g.min(MAX_KEYS as u8 - 1);
        }
        self.group_window = [0; MAX_KEYS];
        // Se rehacen los enlaces entre pulsaciones del mismo grupo (O(n), solo al cambiar las
        // pestañas; la ruta crítica nunca recorre la cola).
        for i in 0..self.presses.len() {
            let g = self.group_of[self.presses[i].slot as usize] as usize;
            let seq = self.front_seq + i as u64;
            self.presses[i].next_in_group = 0;
            self.link(g, seq);
        }
        self.group_max = self.group_window;
        self.group_last_evicted = [None; MAX_KEYS];
    }

    /// Añade la pulsación con secuencia `seq` (ya en la cola) al final del grupo `g`.
    fn link(&mut self, g: usize, seq: u64) {
        if self.group_window[g] == 0 {
            self.group_oldest[g] = seq;
        } else {
            let prev = self.group_newest[g];
            let gap = seq - prev;
            debug_assert!(gap <= u64::from(u32::MAX));
            self.presses[(prev - self.front_seq) as usize].next_in_group = gap as u32;
        }
        self.group_newest[g] = seq;
        self.group_window[g] += 1;
    }

    /// Marca de tiempo de la pulsación con secuencia `seq` (debe seguir en la ventana).
    fn at_seq(&self, seq: u64) -> Instant {
        self.presses[(seq - self.front_seq) as usize].at
    }

    /// Máximo de cada grupo desde el último [`KpsEngine::set_groups`].
    pub fn group_maxima(&self) -> [u32; MAX_KEYS] {
        self.group_max
    }

    /// Estadísticas del grupo `g` en `now`, en O(1) (sin recorrer la ventana).
    pub fn group_snapshot(&mut self, g: u8, now: Instant) -> GroupSnapshot {
        self.evict(now);
        let g = g as usize % MAX_KEYS;
        let any = self.group_window[g] > 0;
        GroupSnapshot {
            kps: self.group_window[g],
            max_kps: self.group_max[g],
            oldest: any.then(|| self.at_seq(self.group_oldest[g])),
            newest: any.then(|| self.at_seq(self.group_newest[g])),
            before_oldest: self.group_last_evicted[g],
        }
    }

    /// Cambia el número de teclas; las estadísticas se reinician porque los índices cambian.
    pub fn reconfigure(&mut self, key_count: usize) {
        self.reset();
        self.key_count = key_count.min(MAX_KEYS);
    }

    /// Reordena las teclas sin perder nada: `new_slot[i]` es la nueva posición de la tecla que
    /// estaba en la posición `i`. La ventana deslizante, los totales y el máximo se conservan (al
    /// reorganizar la interfaz el KPS en curso no debe saltar a 0). Devuelve `false` (sin cambiar
    /// nada) si `new_slot` no es una permutación de `0..key_count`.
    pub fn permute(&mut self, new_slot: &[usize]) -> bool {
        let n = self.key_count;
        if new_slot.len() != n {
            return false;
        }
        let mut seen = [false; MAX_KEYS];
        for &s in new_slot {
            if s >= n || seen[s] {
                return false;
            }
            seen[s] = true;
        }
        let (mut window, mut total, mut group) = ([0; MAX_KEYS], [0; MAX_KEYS], [0; MAX_KEYS]);
        for (old, &new) in new_slot.iter().enumerate() {
            window[new] = self.per_key_window[old];
            total[new] = self.per_key_total[old];
            group[new] = self.group_of[old];
        }
        self.per_key_window = window;
        self.per_key_total = total;
        self.group_of = group;
        for p in &mut self.presses {
            p.slot = new_slot[p.slot as usize] as u8;
        }
        true
    }

    /// Registra una pulsación válida. `at` no debe ser anterior a la pulsación previa.
    pub fn register(&mut self, slot: usize, at: Instant) {
        if slot >= self.key_count {
            debug_assert!(false, "slot {slot} fuera de rango");
            return;
        }
        self.evict(at);
        self.presses.push_back(Press {
            at,
            slot: slot as u8,
            next_in_group: 0,
        });
        let seq = self.front_seq + self.presses.len() as u64 - 1;
        self.per_key_window[slot] += 1;
        self.per_key_total[slot] += 1;
        self.total += 1;
        // Tras desalojar con `at`, la cola contiene exactamente las pulsaciones de (at−1s, at].
        let in_window = self.presses.len() as u32;
        if in_window > self.max_kps {
            self.max_kps = in_window;
        }
        let g = self.group_of[slot] as usize;
        self.link(g, seq);
        if self.group_window[g] > self.group_max[g] {
            self.group_max[g] = self.group_window[g];
        }
    }

    /// Calcula las estadísticas en `now`, descartando antes las pulsaciones caducadas.
    pub fn snapshot(&mut self, now: Instant) -> Snapshot {
        self.evict(now);
        let mut per_key_kps = [0; MAX_KEYS];
        per_key_kps[..self.key_count].copy_from_slice(&self.per_key_window[..self.key_count]);
        let mut per_key_total = [0; MAX_KEYS];
        per_key_total[..self.key_count].copy_from_slice(&self.per_key_total[..self.key_count]);
        Snapshot {
            kps: self.presses.len() as u32,
            max_kps: self.max_kps,
            total: self.total,
            key_count: self.key_count,
            per_key_kps,
            per_key_total,
            next_change: self.presses.front().map(|p| p.at + self.window),
            oldest: self.presses.front().map(|p| p.at),
            newest: self.presses.back().map(|p| p.at),
            before_oldest: self.last_evicted,
        }
    }

    /// Totales acumulados sin consultar la ventana: (total, máximo, pulsaciones por tecla).
    pub fn totals(&self) -> (u64, u32, &[u64]) {
        (
            self.total,
            self.max_kps,
            &self.per_key_total[..self.key_count],
        )
    }

    fn evict(&mut self, now: Instant) {
        while let Some(front) = self.presses.front() {
            if now.saturating_duration_since(front.at) < self.window {
                break;
            }
            self.per_key_window[front.slot as usize] -= 1;
            let g = self.group_of[front.slot as usize] as usize;
            self.group_window[g] -= 1;
            if self.group_window[g] > 0 {
                // La siguiente del mismo grupo pasa a ser la más antigua (enlace directo).
                debug_assert!(front.next_in_group > 0);
                self.group_oldest[g] = self.front_seq + u64::from(front.next_in_group);
            }
            self.group_last_evicted[g] = Some(front.at);
            self.last_evicted = Some(front.at);
            self.presses.pop_front();
            self.front_seq += 1;
        }
    }

    #[cfg(test)]
    fn capacity(&self) -> usize {
        self.presses.capacity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn window_is_exactly_one_second() {
        let t0 = Instant::now();
        let mut e = KpsEngine::new(1);
        e.register(0, t0);
        assert_eq!(e.snapshot(t0).kps, 1);
        assert_eq!(e.snapshot(t0 + Duration::from_micros(999_999)).kps, 1);
        let s = e.snapshot(t0 + ms(1000));
        assert_eq!(
            s.kps, 0,
            "una pulsación de hace exactamente 1 s ya no cuenta"
        );
        assert_eq!(s.total, 1);
        assert_eq!(s.max_kps, 1);
        assert_eq!(s.next_change, None);
    }

    #[test]
    fn next_change_points_to_oldest_expiry() {
        let t0 = Instant::now();
        let mut e = KpsEngine::new(1);
        e.register(0, t0);
        e.register(0, t0 + ms(300));
        assert_eq!(e.snapshot(t0 + ms(500)).next_change, Some(t0 + ms(1000)));
        let s = e.snapshot(t0 + ms(1000));
        assert_eq!(s.kps, 1);
        assert_eq!(s.next_change, Some(t0 + ms(1300)));
    }

    #[test]
    fn counts_per_key_and_simultaneous_presses() {
        let t0 = Instant::now();
        let mut e = KpsEngine::new(2);
        e.register(0, t0);
        e.register(1, t0); // mismo instante: dos teclas a la vez
        e.register(0, t0 + ms(100));
        let s = e.snapshot(t0 + ms(100));
        assert_eq!(s.kps, 3);
        assert_eq!(s.per_key_kps[..2], [2, 1]);
        assert_eq!(s.per_key_total[..2], [2, 1]);
        assert_eq!(s.max_kps, 3);
        let s = e.snapshot(t0 + ms(1050));
        assert_eq!(s.per_key_kps[..2], [1, 0]);
        assert_eq!(s.kps, 1);
        assert_eq!(s.total, 3);
    }

    /// Generador congruencial lineal: secuencia pseudoaleatoria reproducible sin dependencias.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0 >> 33
        }
    }

    #[test]
    fn matches_brute_force_on_random_sequences() {
        let t0 = Instant::now();
        let mut rng = Lcg(42);
        let mut e = KpsEngine::new(3);
        let mut times = Vec::new();
        let mut slots = Vec::new();
        let mut t = t0;
        for _ in 0..4000 {
            // Huecos entre 0 y 60 ms, con ráfagas de pulsaciones simultáneas (hueco 0).
            t += Duration::from_micros(rng.next() % 60_000);
            let slot = (rng.next() % 3) as usize;
            e.register(slot, t);
            times.push(t);
            slots.push(slot);
        }
        let in_window = |now: Instant, slot: Option<usize>| {
            times
                .iter()
                .zip(&slots)
                .filter(|(&p, _)| p <= now && now.duration_since(p) < WINDOW)
                .filter(|(_, &s)| slot.map_or(true, |x| x == s))
                .count() as u32
        };
        let brute_max = times.iter().map(|&p| in_window(p, None)).max().unwrap();
        let s = e.snapshot(t);
        assert_eq!(s.max_kps, brute_max);
        assert_eq!(s.total, 4000);

        // Consultas en instantes arbitrarios posteriores (la cola solo avanza).
        let mut q = t;
        for _ in 0..50 {
            q += Duration::from_micros(rng.next() % 40_000);
            let s = e.snapshot(q);
            assert_eq!(s.kps, in_window(q, None));
            for (slot, &kps) in s.per_key_kps[..3].iter().enumerate() {
                assert_eq!(kps, in_window(q, Some(slot)));
            }
        }
    }

    #[test]
    fn intense_burst_is_exact_and_does_not_reallocate() {
        let t0 = Instant::now();
        let mut e = KpsEngine::new(2);
        let cap = e.capacity();
        // 1 000 000 pulsaciones cada 500 µs (2000 KPS sostenidos durante 500 s).
        for i in 0..1_000_000u64 {
            e.register((i % 2) as usize, t0 + Duration::from_micros(i * 500));
        }
        let end = t0 + Duration::from_micros(999_999 * 500);
        let s = e.snapshot(end);
        assert_eq!(s.kps, 2000);
        assert_eq!(s.max_kps, 2000);
        assert_eq!(s.total, 1_000_000);
        assert_eq!(s.per_key_kps[..2], [1000, 1000]);
        assert_eq!(
            e.capacity(),
            cap,
            "la cola no debe crecer en la ruta crítica"
        );
    }

    #[test]
    fn long_session_is_stable() {
        // 12 horas simuladas: bloques de 30 s a ~16 KPS seguidos de 5 s de pausa.
        let t0 = Instant::now();
        let mut e = KpsEngine::new(2);
        let cap = e.capacity();
        let mut t = t0;
        let mut total = 0u64;
        while t.duration_since(t0) < Duration::from_secs(12 * 3600) {
            for i in 0..480u64 {
                e.register((i % 2) as usize, t);
                total += 1;
                t += ms(62) + Duration::from_micros(i % 7 * 100);
            }
            t += ms(5000);
            assert_eq!(e.snapshot(t).kps, 0);
        }
        let s = e.snapshot(t);
        assert_eq!(s.total, total);
        assert_eq!(s.per_key_total[0] + s.per_key_total[1], total);
        assert!(s.max_kps == 16 || s.max_kps == 17, "max = {}", s.max_kps);
        assert_eq!(e.capacity(), cap);
    }

    #[test]
    fn reset_and_reconfigure() {
        let t0 = Instant::now();
        let mut e = KpsEngine::new(2);
        e.register(0, t0);
        e.register(1, t0);
        e.reset();
        assert_eq!(
            e.snapshot(t0),
            Snapshot {
                key_count: 2,
                ..Snapshot::default()
            }
        );
        e.reconfigure(5);
        assert_eq!(e.key_count(), 5);
        e.register(4, t0);
        assert_eq!(e.snapshot(t0).per_key_kps[4], 1);
        e.reconfigure(100);
        assert_eq!(e.key_count(), MAX_KEYS);
    }

    #[test]
    fn groups_count_each_press_once_and_match_brute_force() {
        let t0 = Instant::now();
        let mut rng = Lcg(9);
        let mut e = KpsEngine::new(4);
        // Teclas 0 y 1 en el grupo 0 (pestaña A); 2 y 3 en el grupo 1 (pestaña B).
        e.set_groups(&[0, 0, 1, 1]);
        let mut events: Vec<(Instant, usize)> = Vec::new();
        let mut t = t0;
        for _ in 0..3000 {
            t += Duration::from_micros(rng.next() % 50_000);
            let slot = (rng.next() % 4) as usize;
            e.register(slot, t);
            events.push((t, slot));
        }
        let count = |now: Instant, group: usize| {
            events
                .iter()
                .filter(|&&(p, s)| p <= now && now.duration_since(p) < WINDOW && s / 2 == group)
                .count() as u32
        };
        let max_of = |group: usize| events.iter().map(|&(p, _)| count(p, group)).max().unwrap();
        let ga = e.group_snapshot(0, t);
        let gb = e.group_snapshot(1, t);
        assert_eq!((ga.kps, gb.kps), (count(t, 0), count(t, 1)));
        assert_eq!((ga.max_kps, gb.max_kps), (max_of(0), max_of(1)));
        let s = e.snapshot(t);
        assert_eq!(s.kps, ga.kps + gb.kps, "cada pulsación cuenta una sola vez");
        assert_eq!(s.total, 3000);
        assert!(s.max_kps >= ga.max_kps.max(gb.max_kps));
        // Marcas de tiempo del grupo para el KPS con decimales.
        let in_b: Vec<Instant> = events
            .iter()
            .filter(|&&(p, s)| s >= 2 && t.duration_since(p) < WINDOW)
            .map(|&(p, _)| p)
            .collect();
        assert_eq!(
            (gb.oldest, gb.newest),
            (in_b.first().copied(), in_b.last().copied())
        );
        // Mover la tecla 1 al grupo B: la ventana de cada grupo se recalcula exactamente.
        e.set_groups(&[0, 1, 1, 1]);
        let a2 = e.group_snapshot(0, t);
        let b2 = e.group_snapshot(1, t);
        assert_eq!(a2.kps + b2.kps, s.kps);
        assert_eq!(a2.kps, e.snapshot(t).per_key_kps[0]);
        // La ventana se vacía con el tiempo.
        let later = t + Duration::from_secs(2);
        assert_eq!(e.group_snapshot(1, later).kps, 0);
    }

    /// Las marcas de tiempo de cada grupo (primera y última pulsación en la ventana) se mantienen
    /// de forma incremental: coinciden siempre con un cálculo por fuerza bruta, también tras
    /// cambiar las pestañas, reordenar las teclas, reiniciar o vaciarse la ventana.
    #[test]
    fn group_timestamps_are_incremental_and_match_brute_force() {
        const KEYS: usize = 6;
        let t0 = Instant::now();
        let mut rng = Lcg(2024);
        let mut e = KpsEngine::new(KEYS);
        // Pulsaciones como (instante, tecla física); `slot_of[k]` = posición actual de la tecla k
        // y `group_of_key[k]` = su grupo actual.
        let mut events: Vec<(Instant, usize)> = Vec::new();
        let mut slot_of: Vec<usize> = (0..KEYS).collect();
        let mut group_of_key = [0u8, 0, 1, 1, 2, 2];
        let apply_groups = |e: &mut KpsEngine, slot_of: &[usize], group_of_key: &[u8; KEYS]| {
            let mut by_slot = [0u8; KEYS];
            for k in 0..KEYS {
                by_slot[slot_of[k]] = group_of_key[k];
            }
            e.set_groups(&by_slot);
        };
        apply_groups(&mut e, &slot_of, &group_of_key);
        let mut t = t0;
        for step in 0..6000 {
            // Huecos de 0 a 30 ms y, de vez en cuando, una pausa larga que vacía la ventana.
            t += if rng.next() % 500 == 0 {
                Duration::from_millis(1500)
            } else {
                Duration::from_micros(rng.next() % 30_000)
            };
            let key = (rng.next() % KEYS as u64) as usize;
            e.register(slot_of[key], t);
            events.push((t, key));
            match step % 997 {
                300 => {
                    // Otra distribución de pestañas.
                    group_of_key = [(rng.next() % 3) as u8; KEYS];
                    group_of_key[key] = ((rng.next() + 1) % 3) as u8;
                    apply_groups(&mut e, &slot_of, &group_of_key);
                }
                600 => {
                    // Reordenar (arrastrar entradas): rotación de las posiciones.
                    let new_slot: Vec<usize> = (0..KEYS).map(|s| (s + 1) % KEYS).collect();
                    assert!(e.permute(&new_slot));
                    for s in &mut slot_of {
                        *s = new_slot[*s];
                    }
                }
                900 => {
                    e.reset();
                    events.clear();
                }
                _ => {}
            }
            if step % 7 != 0 {
                continue;
            }
            let now = t + Duration::from_micros(rng.next() % 2000);
            for g in 0..3u8 {
                let in_g: Vec<Instant> = events
                    .iter()
                    .filter(|&&(p, k)| group_of_key[k] == g && now.duration_since(p) < WINDOW)
                    .map(|&(p, _)| p)
                    .collect();
                let s = e.group_snapshot(g, now);
                assert_eq!(s.kps, in_g.len() as u32, "paso {step}, grupo {g}");
                assert_eq!(
                    (s.oldest, s.newest),
                    (in_g.first().copied(), in_g.last().copied()),
                    "paso {step}, grupo {g}"
                );
            }
        }
    }

    #[test]
    fn permute_keeps_window_totals_and_max() {
        let t0 = Instant::now();
        let mut e = KpsEngine::new(3);
        e.register(0, t0);
        e.register(1, t0);
        e.register(1, t0 + ms(10));
        e.register(2, t0 + ms(20));
        let before = e.snapshot(t0 + ms(30));
        // Orden nuevo: la tecla 0 pasa a la posición 2, la 1 a la 0 y la 2 a la 1.
        assert!(e.permute(&[2, 0, 1]));
        let after = e.snapshot(t0 + ms(30));
        assert_eq!((after.kps, after.max_kps, after.total), (4, 4, 4));
        assert_eq!(after.per_key_kps[..3], [2, 1, 1]);
        assert_eq!(after.per_key_total[..3], [2, 1, 1]);
        assert_eq!(before.per_key_kps[..3], [1, 2, 1]);
        // Las pulsaciones caducan con su nueva posición.
        let s = e.snapshot(t0 + ms(1005));
        assert_eq!(s.per_key_kps[..3], [1, 1, 0]);
        // Permutaciones inválidas: no cambian nada.
        assert!(!e.permute(&[0, 0, 1]));
        assert!(!e.permute(&[0, 1]));
        assert!(!e.permute(&[0, 1, 3]));
        assert_eq!(e.snapshot(t0 + ms(1005)).per_key_total[..3], [2, 1, 1]);
    }

    #[test]
    fn fractional_kps_is_exact_for_a_steady_rate() {
        // 15,3 pulsaciones por segundo durante 5 s (empieza a contar con la ventana llena).
        let t0 = Instant::now();
        let period = Duration::from_secs_f64(1.0 / 15.3);
        let mut e = KpsEngine::new(1);
        let mut t = t0;
        let mut ints = std::collections::BTreeSet::new();
        let mut smooth = FractionalKps::default();
        for i in 0..77u32 {
            t = t0 + period * i;
            e.register(0, t);
            if i < 20 {
                continue;
            }
            // Justo tras la pulsación y en varios puntos hasta la siguiente: siempre 15,30.
            for step in 0..10u32 {
                let now = t + period * step / 10;
                let s = e.snapshot(now);
                ints.insert(s.kps);
                let f = smooth.update(&s, now);
                assert!(
                    (f - fractional_kps(&s, now)).abs() < 1e-9,
                    "la regla no altera el ritmo constante"
                );
                assert!((f - 15.3).abs() < 1e-6, "f = {f} (n = {})", s.kps);
                assert_eq!(format_kps(f, 2), "15.30");
            }
        }
        assert!(
            ints.len() >= 2,
            "el conteo entero oscila ({ints:?}) mientras el decimal no"
        );
        let _ = t;
    }

    #[test]
    fn fractional_kps_stays_within_one_press_and_decays_to_zero() {
        let t0 = Instant::now();
        let mut rng = Lcg(7);
        let mut e = KpsEngine::new(2);
        let mut t = t0;
        for _ in 0..3000 {
            t += Duration::from_micros(rng.next() % 120_000);
            e.register((rng.next() % 2) as usize, t);
            let now = t + Duration::from_micros(rng.next() % 30_000);
            let s = e.snapshot(now);
            let f = fractional_kps(&s, now);
            let n = f64::from(s.kps);
            assert!(
                f >= n - 1.0 - 1e-9 && f <= n + 1.0 + 1e-9,
                "f = {f}, n = {n}"
            );
        }
        // Sin pulsaciones: con `FractionalKps` nunca sube y termina en 0 al vaciarse la ventana.
        let mut smooth = FractionalKps::default();
        let mut prev = smooth.update(&e.snapshot(t), t);
        for ms_after in (1..=1100).step_by(1) {
            let now = t + ms(ms_after);
            let s = e.snapshot(now);
            let f = smooth.update(&s, now);
            assert!(f <= prev + 1e-9, "sube sin pulsaciones: {prev} → {f}");
            let n = f64::from(s.kps);
            assert!(f >= n - 1.0 - 1e-9 && f <= n + 1.0 + 1e-9);
            prev = f;
        }
        assert_eq!(prev, 0.0);
        // Aceleración y parada (el caso en que la fórmula sola subiría): nunca sube al parar.
        let mut acc = KpsEngine::new(1);
        let mut sm = FractionalKps::default();
        let mut ta = t0;
        for gap in [500u64, 400, 300, 40, 40, 40, 40, 40] {
            ta += ms(gap);
            acc.register(0, ta);
        }
        let mut prev = sm.update(&acc.snapshot(ta), ta);
        for step in 1..=1500u64 {
            let now = ta + ms(step);
            let f = sm.update(&acc.snapshot(now), now);
            assert!(f <= prev + 1e-9, "{prev} → {f} a los {step} ms");
            prev = f;
        }
        assert_eq!(fractional_kps(&e.snapshot(t + ms(1001)), t + ms(1001)), 0.0);
        // Una pulsación aislada: 1,00 (igual que el conteo exacto).
        let mut one = KpsEngine::new(1);
        one.register(0, t0);
        assert_eq!(fractional_kps(&one.snapshot(t0), t0), 1.0);
        // Dos pulsaciones simultáneas (dos teclas a la vez): 2,00.
        let mut two = KpsEngine::new(2);
        two.register(0, t0);
        two.register(1, t0);
        assert_eq!(fractional_kps(&two.snapshot(t0), t0), 2.0);
        // Sesión vacía.
        assert_eq!(fractional_kps(&KpsEngine::new(1).snapshot(t0), t0), 0.0);
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn out_of_range_slot_is_ignored() {
        let t0 = Instant::now();
        let mut e = KpsEngine::new(1);
        e.register(3, t0);
        assert_eq!(e.snapshot(t0).total, 0);
    }
}
