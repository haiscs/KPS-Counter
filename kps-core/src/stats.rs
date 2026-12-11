//! Estadísticas de la sesión en curso.
//!
//! [`SessionStats`] envuelve el motor KPS y añade una contabilidad por tecla física ([`Ledger`])
//! que sobrevive a los cambios de la lista de teclas: al reconfigurar, los totales del motor se
//! traspasan al libro antes de reiniciarlo, de modo que ninguna pulsación de la sesión se pierde.
//!
//! [`SessionStats::take`] extrae los totales de la sesión y la reinicia en una sola operación
//! (bajo el mismo mutex que usa el hilo de captura), para traspasarlos a la memoria histórica sin
//! perder ni duplicar pulsaciones.

use crate::engine::{KpsEngine, Snapshot, MAX_KEYS};
use crate::keys::KeyId;
use std::time::Instant;

/// Totales de pulsaciones indexados por tecla física.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    pub total: u64,
    pub max_kps: u32,
    pub per_key: Vec<(KeyId, u64)>,
    /// Máximo de KPS de cada pestaña (id estable de la pestaña, máximo).
    pub tab_max: Vec<(u32, u32)>,
}

impl Ledger {
    /// Máximo de KPS de una pestaña (0 si no hay datos).
    pub fn tab_max(&self, tab: u32) -> u32 {
        self.tab_max
            .iter()
            .find(|(t, _)| *t == tab)
            .map_or(0, |&(_, m)| m)
    }

    pub fn raise_tab_max(&mut self, tab: u32, max: u32) {
        if max == 0 {
            return;
        }
        match self.tab_max.iter_mut().find(|(t, _)| *t == tab) {
            Some(entry) => entry.1 = entry.1.max(max),
            None => self.tab_max.push((tab, max)),
        }
    }

    pub fn get(&self, key: KeyId) -> u64 {
        self.per_key
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(0, |&(_, n)| n)
    }

    pub fn add_key(&mut self, key: KeyId, presses: u64) {
        if presses == 0 {
            return;
        }
        match self.per_key.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 += presses,
            None => self.per_key.push((key, presses)),
        }
    }

    /// Suma otro libro a este (el máximo se combina con `max`).
    pub fn absorb(&mut self, other: &Ledger) {
        self.total += other.total;
        self.max_kps = self.max_kps.max(other.max_kps);
        for &(key, n) in &other.per_key {
            self.add_key(key, n);
        }
        for &(tab, m) in &other.tab_max {
            self.raise_tab_max(tab, m);
        }
    }
}

/// Estado de la sesión en el instante de una pulsación (autoguardado por pulsación).
///
/// `generation` aumenta cada vez que la sesión se retira con [`SessionStats::take`] (reiniciar la
/// sesión, cambiar de preset, borrar la memoria) y `seq` con cada pulsación registrada; juntos
/// ordenan los estados de forma total, de modo que nunca se escribe uno antiguo sobre otro más
/// reciente.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PressRecord {
    pub generation: u64,
    pub seq: u64,
    /// Totales de la sesión en curso (solo contadores agregados, nunca texto).
    pub ledger: Ledger,
}

#[derive(Debug)]
pub struct SessionStats {
    engine: KpsEngine,
    generation: u64,
    seq: u64,
    keys: Vec<KeyId>,
    /// Pestaña (id estable) de cada entrada de `keys`.
    tabs: Vec<u32>,
    /// Ids de pestaña en el orden de los grupos del motor (grupo `g` = `groups[g]`).
    groups: Vec<u32>,
    /// Totales de configuraciones de teclas anteriores dentro de la misma sesión.
    carried: Ledger,
    /// Bit `i` = la entrada `i` de `keys` está pulsada (lo actualiza el hilo de captura bajo el
    /// mismo mutex, así que siempre es coherente con el orden de `keys`).
    held: u32,
}

impl SessionStats {
    /// Todas las entradas en una sola pestaña (id 1).
    pub fn new(keys: &[KeyId]) -> Self {
        Self::with_tabs(keys, &vec![1; keys.len()])
    }

    /// `tabs[i]`: pestaña de `keys[i]`.
    pub fn with_tabs(keys: &[KeyId], tabs: &[u32]) -> Self {
        let keys: Vec<KeyId> = keys.iter().copied().take(MAX_KEYS).collect();
        let mut s = SessionStats {
            engine: KpsEngine::new(keys.len()),
            generation: 0,
            seq: 0,
            tabs: Vec::new(),
            groups: Vec::new(),
            keys,
            carried: Ledger::default(),
            held: 0,
        };
        s.apply_tabs(tabs);
        s
    }

    /// Asigna las pestañas al motor conservando los máximos de pestaña ya alcanzados.
    fn apply_tabs(&mut self, tabs: &[u32]) {
        self.fold_tab_maxima();
        self.tabs = (0..self.keys.len())
            .map(|i| tabs.get(i).copied().unwrap_or(1))
            .collect();
        self.groups.clear();
        for &t in &self.tabs {
            if !self.groups.contains(&t) {
                self.groups.push(t);
            }
        }
        let groups: Vec<u8> = self
            .tabs
            .iter()
            .map(|t| self.groups.iter().position(|g| g == t).unwrap_or(0) as u8)
            .collect();
        self.engine.set_groups(&groups);
    }

    /// Pasa los máximos de pestaña del motor a `carried` (antes de reasignar o reiniciar).
    fn fold_tab_maxima(&mut self) {
        let maxima = self.engine.group_maxima();
        for (g, &tab) in self.groups.iter().enumerate() {
            self.carried.raise_tab_max(tab, maxima[g]);
        }
    }

    /// Estadísticas de la pestaña `tab` con sus entradas en el orden `order` (el de la interfaz):
    /// KPS, máximo, total y marcas de tiempo son solo los de esa pestaña. Cada pulsación se
    /// registró una sola vez; esto solo la atribuye a su pestaña.
    pub fn snapshot_tab(&mut self, order: &[KeyId], tab: u32, now: Instant) -> (Snapshot, u32) {
        let (mut s, held) = self.snapshot_for(order, now);
        let group = self.groups.iter().position(|&t| t == tab);
        let g = match group {
            Some(g) => self.engine.group_snapshot(g as u8, now),
            None => Default::default(),
        };
        s.kps = g.kps;
        s.max_kps = g.max_kps.max(self.carried.tab_max(tab));
        s.total = s.per_key_total[..s.key_count].iter().sum();
        s.oldest = g.oldest;
        s.newest = g.newest;
        s.before_oldest = g.before_oldest;
        (s, held)
    }

    pub fn set_held(&mut self, held: u32) {
        self.held = held;
    }

    /// Instantánea ordenada según `order` (el orden de la interfaz). Si la interfaz ya cambió el
    /// orden y el hilo de captura todavía no lo ha aplicado, los valores se reasignan por
    /// identidad de entrada: nunca se muestra el número de una entrada bajo el nombre de otra.
    /// Devuelve también la máscara de entradas pulsadas en ese mismo orden.
    pub fn snapshot_for(&mut self, order: &[KeyId], now: Instant) -> (Snapshot, u32) {
        let s = self.snapshot(now);
        if order == self.keys.as_slice() {
            return (s, self.held);
        }
        let mut out = Snapshot {
            key_count: order.len().min(MAX_KEYS),
            per_key_kps: [0; MAX_KEYS],
            per_key_total: [0; MAX_KEYS],
            ..s
        };
        let mut held = 0;
        for (i, key) in order.iter().enumerate().take(MAX_KEYS) {
            match self.keys.iter().position(|k| k == key) {
                Some(j) => {
                    out.per_key_kps[i] = s.per_key_kps[j];
                    out.per_key_total[i] = s.per_key_total[j];
                    if self.held & (1 << j) != 0 {
                        held |= 1 << i;
                    }
                }
                None => out.per_key_total[i] = self.carried.get(*key),
            }
        }
        (out, held)
    }

    pub fn keys(&self) -> &[KeyId] {
        &self.keys
    }

    /// Ruta crítica: delega en el motor (O(1), sin asignaciones).
    pub fn register(&mut self, slot: usize, at: Instant) {
        self.engine.register(slot, at);
        self.seq += 1;
    }

    /// Estado actual para el autoguardado por pulsación (copia los totales: solo se llama con ese
    /// modo activo).
    pub fn press_record(&self) -> PressRecord {
        PressRecord {
            generation: self.generation,
            seq: self.seq,
            ledger: self.ledger(),
        }
    }

    /// Cambia la lista de teclas conservando los totales de la sesión.
    ///
    /// Si la lista nueva es la misma con otro orden (reorganizar la interfaz), el motor solo se
    /// reordena: el KPS en curso, el máximo y la ventana deslizante no cambian. Si cambia el
    /// conjunto de teclas, los totales pasan a `carried` y la ventana empieza de nuevo.
    pub fn reconfigure(&mut self, keys: &[KeyId]) {
        let tabs: Vec<u32> = keys
            .iter()
            .map(|k| {
                self.keys
                    .iter()
                    .position(|x| x == k)
                    .map_or(1, |i| self.tabs[i])
            })
            .collect();
        self.reconfigure_tabs(keys, &tabs);
    }

    /// Como [`SessionStats::reconfigure`], con la pestaña de cada entrada (`tabs[i]` para
    /// `keys[i]`). Mover entradas entre pestañas sin cambiar el conjunto conserva la ventana.
    pub fn reconfigure_tabs(&mut self, keys: &[KeyId], tabs: &[u32]) {
        let keys: Vec<KeyId> = keys.iter().copied().take(MAX_KEYS).collect();
        self.held = 0; // el hilo de captura la vuelve a publicar enseguida
                       // Reasignar pestañas puede cambiar los máximos por pestaña sin ninguna pulsación: el
                       // estado nuevo debe ser posterior a todos los anteriores para el autoguardado.
        self.seq += 1;
        if keys.len() == self.keys.len() {
            let new_slot: Option<Vec<usize>> = self
                .keys
                .iter()
                .map(|k| keys.iter().position(|x| x == k))
                .collect();
            if let Some(new_slot) = new_slot {
                if self.engine.permute(&new_slot) {
                    self.keys = keys;
                    self.apply_tabs(tabs);
                    return;
                }
            }
        }
        self.fold_tab_maxima();
        let current = self.engine_ledger();
        self.carried.absorb(&current);
        self.keys = keys;
        self.engine.reconfigure(self.keys.len());
        self.groups.clear(); // los máximos ya están en `carried`
        self.apply_tabs(tabs);
    }

    fn engine_ledger(&self) -> Ledger {
        let (total, max_kps, per_key) = self.engine.totals();
        let maxima = self.engine.group_maxima();
        let mut ledger = Ledger {
            total,
            max_kps,
            per_key: self
                .keys
                .iter()
                .zip(per_key)
                .filter(|(_, &n)| n > 0)
                .map(|(&k, &n)| (k, n))
                .collect(),
            tab_max: Vec::new(),
        };
        for (g, &tab) in self.groups.iter().enumerate() {
            ledger.raise_tab_max(tab, maxima[g]);
        }
        ledger
    }

    /// Totales de toda la sesión (todas las configuraciones de teclas).
    pub fn ledger(&self) -> Ledger {
        let mut ledger = self.carried.clone();
        ledger.absorb(&self.engine_ledger());
        ledger
    }

    /// Extrae los totales de la sesión y la reinicia atómicamente.
    pub fn take(&mut self) -> Ledger {
        let ledger = self.ledger();
        self.carried = Ledger::default();
        self.engine.reset();
        let tabs = self.tabs.clone();
        self.groups.clear(); // máximos ya incluidos en `ledger`
        self.apply_tabs(&tabs);
        self.generation += 1;
        ledger
    }

    /// Instantánea de la sesión: KPS de la ventana actual y totales de toda la sesión.
    pub fn snapshot(&mut self, now: Instant) -> Snapshot {
        let mut s = self.engine.snapshot(now);
        s.total += self.carried.total;
        s.max_kps = s.max_kps.max(self.carried.max_kps);
        for (i, &key) in self.keys.iter().enumerate() {
            s.per_key_total[i] += self.carried.get(key);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const C: KeyId = KeyId::from_parts(0x2E, false, false);

    #[test]
    fn key_changes_do_not_lose_session_presses() {
        let t = Instant::now();
        let mut s = SessionStats::new(&[KeyId::Z, KeyId::X]);
        s.register(0, t);
        s.register(1, t);
        s.register(0, t + Duration::from_millis(10));
        // Se sustituye X por C y se reordena: los totales siguen asociados a cada tecla.
        s.reconfigure(&[C, KeyId::Z]);
        s.register(0, t + Duration::from_millis(20));
        let snap = s.snapshot(t + Duration::from_millis(20));
        assert_eq!(snap.total, 4);
        assert_eq!(snap.per_key_total[..2], [1, 2]);
        assert_eq!(
            snap.kps, 1,
            "la ventana de KPS empieza de nuevo tras reconfigurar"
        );
        let ledger = s.ledger();
        assert_eq!(
            (ledger.get(KeyId::Z), ledger.get(KeyId::X), ledger.get(C)),
            (2, 1, 1)
        );
        assert_eq!(ledger.max_kps, 3);
    }

    #[test]
    fn reordering_keeps_the_live_window() {
        let t = Instant::now();
        let mb4 = KeyId::mouse_button(4).unwrap();
        let mut s = SessionStats::new(&[KeyId::Z, KeyId::X, mb4]);
        s.register(0, t);
        s.register(2, t);
        s.register(2, t + Duration::from_millis(5));
        // Arrastrar MB4 a la primera posición: mismo conjunto, otro orden.
        s.reconfigure(&[mb4, KeyId::Z, KeyId::X]);
        let snap = s.snapshot(t + Duration::from_millis(10));
        assert_eq!((snap.kps, snap.max_kps, snap.total), (3, 3, 3));
        assert_eq!(snap.per_key_kps[..3], [2, 1, 0]);
        assert_eq!(snap.per_key_total[..3], [2, 1, 0]);
        assert_eq!(s.keys(), &[mb4, KeyId::Z, KeyId::X]);
        s.register(0, t + Duration::from_millis(20));
        let ledger = s.ledger();
        assert_eq!(
            (ledger.get(mb4), ledger.get(KeyId::Z), ledger.total),
            (3, 1, 4)
        );
    }

    #[test]
    fn snapshot_for_a_newer_order_never_mixes_entries() {
        let t = Instant::now();
        let mb4 = KeyId::mouse_button(4).unwrap();
        let mut s = SessionStats::new(&[KeyId::Z, KeyId::X, mb4]);
        s.register(0, t);
        s.register(2, t);
        s.register(2, t);
        s.set_held(0b100); // MB4 pulsado
                           // Mismo orden: sin cambios.
        let (same, held) = s.snapshot_for(&[KeyId::Z, KeyId::X, mb4], t);
        assert_eq!(
            (same.per_key_total[..3].to_vec(), held),
            (vec![1, 0, 2], 0b100)
        );
        // La interfaz ya muestra otro orden (y una entrada nueva, C) que la captura no aplicó.
        let (snap, held) = s.snapshot_for(&[mb4, C, KeyId::Z], t);
        assert_eq!(snap.key_count, 3);
        assert_eq!(snap.per_key_total[..3], [2, 0, 1]);
        assert_eq!(snap.per_key_kps[..3], [2, 0, 1]);
        assert_eq!(held, 0b001);
        assert_eq!(
            (snap.kps, snap.total),
            (3, 3),
            "los totales globales no cambian"
        );
    }

    #[test]
    fn tabs_keep_their_own_stats_and_moved_entries_carry_their_counts() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mb1 = KeyId::mouse_button(1).unwrap();
        // Pestaña 1: Z y X; pestaña 2: MB1.
        let mut s = SessionStats::with_tabs(&[KeyId::Z, KeyId::X, mb1], &[1, 1, 2]);
        for i in 0..6 {
            s.register(0, ms(i * 10)); // Z ×6
        }
        s.register(1, ms(70)); // X
        s.register(2, ms(80)); // MB1 ×2
        s.register(2, ms(90));
        let (a, _) = s.snapshot_tab(&[KeyId::Z, KeyId::X], 1, ms(100));
        let (b, _) = s.snapshot_tab(&[mb1], 2, ms(100));
        assert_eq!((a.kps, a.max_kps, a.total), (7, 7, 7));
        assert_eq!((b.kps, b.max_kps, b.total), (2, 2, 2));
        let all = s.snapshot(ms(100));
        assert_eq!(
            all.total, 9,
            "una pulsación cuenta una sola vez en la instancia"
        );
        // Mover X a la pestaña 2 (mismo conjunto de entradas): su recuento la acompaña y los
        // récords alcanzados por cada pestaña se conservan.
        s.reconfigure_tabs(&[KeyId::Z, KeyId::X, mb1], &[1, 2, 2]);
        let (a, _) = s.snapshot_tab(&[KeyId::Z], 1, ms(110));
        let (b, _) = s.snapshot_tab(&[KeyId::X, mb1], 2, ms(110));
        assert_eq!((a.kps, a.total, a.max_kps), (6, 6, 7));
        assert_eq!((b.kps, b.total, b.max_kps), (3, 3, 3));
        // Añadir una entrada (reinicia la ventana): totales y récords de pestaña se conservan.
        s.reconfigure_tabs(&[KeyId::Z, KeyId::X, mb1, C], &[1, 2, 2, 1]);
        let (a, _) = s.snapshot_tab(&[KeyId::Z, C], 1, ms(120));
        assert_eq!((a.kps, a.total, a.max_kps), (0, 6, 7));
        // Retirar la sesión devuelve los récords de pestaña y la deja vacía.
        let taken = s.take();
        assert_eq!((taken.total, taken.tab_max(1), taken.tab_max(2)), (9, 7, 3));
        let (a, _) = s.snapshot_tab(&[KeyId::Z, C], 1, ms(130));
        assert_eq!((a.total, a.max_kps), (0, 0));
        // Una pestaña vacía no tiene actividad.
        let (e, _) = s.snapshot_tab(&[], 9, ms(130));
        assert_eq!((e.kps, e.total, e.max_kps), (0, 0, 0));
    }

    #[test]
    fn take_moves_everything_out_exactly_once() {
        let t = Instant::now();
        let mut s = SessionStats::new(&[KeyId::Z]);
        s.register(0, t);
        s.reconfigure(&[KeyId::Z, KeyId::X]);
        s.register(1, t);
        let taken = s.take();
        assert_eq!(taken.total, 2);
        assert_eq!(s.ledger(), Ledger::default());
        assert_eq!(s.snapshot(t).total, 0);
        s.register(0, t + Duration::from_secs(2));
        assert_eq!(s.take().total, 1);
    }

    #[test]
    fn ledger_absorb() {
        let mut a = Ledger {
            total: 3,
            max_kps: 5,
            per_key: vec![(KeyId::Z, 3)],
            tab_max: Vec::new(),
        };
        a.absorb(&Ledger {
            total: 4,
            max_kps: 2,
            per_key: vec![(KeyId::Z, 1), (KeyId::X, 3)],
            tab_max: Vec::new(),
        });
        assert_eq!(a.total, 7);
        assert_eq!(a.max_kps, 5);
        assert_eq!((a.get(KeyId::Z), a.get(KeyId::X)), (4, 3));
    }

    /// Todo cambio de teclas o pestañas produce un estado posterior para el autoguardado, aunque
    /// no haya pulsaciones (el registro anterior ya no describe la sesión).
    #[test]
    fn every_reconfiguration_yields_a_newer_record() {
        let t = Instant::now();
        let mut s = SessionStats::new(&[KeyId::Z, KeyId::X]);
        s.register(0, t);
        let mut last = s.press_record();
        let changes: [(&[KeyId], &[u32]); 4] = [
            (&[KeyId::Z, KeyId::X], &[2, 1]), // mover entre pestañas
            (&[KeyId::X, KeyId::Z], &[1, 2]), // reordenar
            (&[KeyId::X, KeyId::Z], &[1, 2]), // sin cambios visibles
            (&[KeyId::Z], &[1]),              // quitar una entrada
        ];
        for (keys, tabs) in changes {
            s.reconfigure_tabs(keys, tabs);
            let now = s.press_record();
            assert!((now.generation, now.seq) > (last.generation, last.seq));
            assert_eq!(now.ledger, s.ledger());
            last = now;
        }
        assert_eq!(s.ledger().total, 1, "reconfigurar no cuenta pulsaciones");
    }
}
