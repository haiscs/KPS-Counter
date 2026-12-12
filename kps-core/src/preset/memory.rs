//! Memoria histórica de un perfil: totales, récords, sesiones y pestañas.

use crate::keys::KeyId;
use crate::stats::Ledger;

/// Sesiones que se conservan en el historial detallado (los totales no tienen límite). Evita que
/// el archivo crezca sin fin: 1000 sesiones ≈ 100 KB.
pub const MAX_HISTORY: usize = 1000;

/// Una sesión de uso (desde que se abre el preset hasta que se cierra o se cambia).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRecord {
    pub started_at: i64,
    pub ended_at: i64,
    pub presses: u64,
    pub max_kps: u32,
}

/// Resultado guardado de una prueba de tapping. Los valores con decimales se guardan en
/// milésimas (y la desviación en microsegundos) para que la memoria siga siendo comparable
/// exactamente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapRecord {
    pub at: i64,
    pub seconds: u32,
    pub presses: u64,
    pub max_kps: u32,
    pub avg_kps_milli: u64,
    pub bpm_milli: u64,
    /// Desviación típica del tiempo entre pulsaciones, en µs (`None` con menos de 3 pulsaciones).
    pub sd_micros: Option<u64>,
}

impl TapRecord {
    pub fn from_result(r: &crate::tapping::TapResult, at: i64) -> TapRecord {
        let milli = |x: f64| (x.max(0.0) * 1000.0).round() as u64;
        TapRecord {
            at,
            seconds: r.seconds,
            presses: r.presses,
            max_kps: r.max_kps,
            avg_kps_milli: milli(r.avg_kps),
            bpm_milli: milli(r.bpm),
            sd_micros: r.interval_sd_ms.map(milli),
        }
    }
    pub fn avg_kps(&self) -> f64 {
        self.avg_kps_milli as f64 / 1000.0
    }
    pub fn bpm(&self) -> f64 {
        self.bpm_milli as f64 / 1000.0
    }
    pub fn sd_ms(&self) -> Option<f64> {
        self.sd_micros.map(|v| v as f64 / 1000.0)
    }
}

/// Estadísticas históricas persistentes de un preset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub total_presses: u64,
    pub max_kps: u32,
    pub max_kps_at: Option<i64>,
    /// Pulsaciones por tecla física. Incluye teclas que ya no están configuradas.
    pub per_key: Vec<(KeyId, u64)>,
    pub sessions: u64,
    /// Tiempo total de uso, en segundos.
    pub active_seconds: u64,
    pub first_used_at: Option<i64>,
    pub last_used_at: Option<i64>,
    /// Últimas [`MAX_HISTORY`] sesiones, de la más antigua a la más reciente.
    pub history: Vec<SessionRecord>,
    /// Récord e historial propios de cada pestaña (por id estable). Se conservan aunque la
    /// pestaña se elimine, como `per_key` conserva entradas que ya no están configuradas.
    pub tabs: Vec<TabMemory>,
    /// Últimas [`MAX_HISTORY`] pruebas de tapping, de la más antigua a la más reciente.
    pub taps: Vec<TapRecord>,
}

/// Memoria propia de una pestaña. Su total histórico no se guarda aparte: es la suma de
/// `per_key` de sus entradas (así una entrada movida de pestaña lleva consigo su recuento).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabMemory {
    pub id: u32,
    pub max_kps: u32,
    pub max_kps_at: Option<i64>,
    /// Sesiones con actividad en esta pestaña (pulsaciones y máximo de la pestaña).
    pub history: Vec<SessionRecord>,
}

impl Memory {
    /// Añade el resultado de una prueba de tapping (conserva las [`MAX_HISTORY`] últimas).
    pub fn add_tap(&mut self, record: TapRecord) {
        self.taps.push(record);
        if self.taps.len() > MAX_HISTORY {
            self.taps.drain(..self.taps.len() - MAX_HISTORY);
        }
    }

    pub fn get(&self, key: KeyId) -> u64 {
        self.per_key
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(0, |&(_, n)| n)
    }

    pub fn tab(&self, id: u32) -> Option<&TabMemory> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn ledger(&self) -> Ledger {
        Ledger {
            total: self.total_presses,
            max_kps: self.max_kps,
            per_key: self.per_key.clone(),
            tab_max: self.tabs.iter().map(|t| (t.id, t.max_kps)).collect(),
        }
    }

    /// Memoria resultante de añadir la sesión en curso, sin modificar `self` (que sigue siendo
    /// la memoria tal como se cargó). Así un guardado periódico nunca cuenta nada dos veces.
    /// `record_at`: instante en que la sesión alcanzó su máximo de KPS.
    pub fn with_session(
        &self,
        run: &Ledger,
        session: &SessionRecord,
        record_at: Option<i64>,
    ) -> Memory {
        self.with_session_tabs(run, session, record_at, &[])
    }

    /// Como [`Memory::with_session`], añadiendo a cada pestaña su parte de la sesión:
    /// `tab_presses` = (id de pestaña, pulsaciones de la sesión en sus entradas). El récord de
    /// cada pestaña sale de `run.tab_max`.
    pub fn with_session_tabs(
        &self,
        run: &Ledger,
        session: &SessionRecord,
        record_at: Option<i64>,
        tab_presses: &[(u32, u64)],
    ) -> Memory {
        let mut m = self.clone();
        let mut ids: Vec<u32> = tab_presses.iter().map(|&(t, _)| t).collect();
        for &(t, _) in &run.tab_max {
            if !ids.contains(&t) {
                ids.push(t);
            }
        }
        for id in ids {
            let presses = tab_presses
                .iter()
                .find(|&&(t, _)| t == id)
                .map_or(0, |&(_, n)| n);
            let max = run.tab_max(id);
            if presses == 0 && max == 0 {
                continue;
            }
            let pos = match m.tabs.iter().position(|t| t.id == id) {
                Some(p) => p,
                None => {
                    m.tabs.push(TabMemory {
                        id,
                        ..TabMemory::default()
                    });
                    m.tabs.len() - 1
                }
            };
            let tab = &mut m.tabs[pos];
            if max > tab.max_kps {
                tab.max_kps = max;
                tab.max_kps_at = Some(session.ended_at);
            }
            tab.history.push(SessionRecord {
                presses,
                max_kps: max,
                ..session.clone()
            });
            if tab.history.len() > MAX_HISTORY {
                let excess = tab.history.len() - MAX_HISTORY;
                tab.history.drain(..excess);
            }
        }
        m.total_presses += run.total;
        for &(key, n) in &run.per_key {
            match m.per_key.iter_mut().find(|(k, _)| *k == key) {
                Some(entry) => entry.1 += n,
                None => m.per_key.push((key, n)),
            }
        }
        if run.max_kps > m.max_kps {
            m.max_kps = run.max_kps;
            m.max_kps_at = Some(record_at.unwrap_or(session.ended_at));
        }
        m.sessions += 1;
        m.active_seconds += (session.ended_at - session.started_at).max(0) as u64;
        m.first_used_at.get_or_insert(session.started_at);
        m.last_used_at = Some(session.ended_at);
        m.history.push(session.clone());
        if m.history.len() > MAX_HISTORY {
            let excess = m.history.len() - MAX_HISTORY;
            m.history.drain(..excess);
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::test_util::*;

    #[test]
    fn tab_memory_takes_its_share_of_each_session_once() {
        let base = Memory::default();
        let run = Ledger {
            total: 10,
            max_kps: 8,
            per_key: vec![(KeyId::Z, 7), (KeyId::X, 3)],
            tab_max: vec![(1, 6), (2, 3)],
        };
        let session = SessionRecord {
            started_at: 100,
            ended_at: 160,
            presses: 10,
            max_kps: 8,
        };
        let a = base.with_session_tabs(&run, &session, None, &[(1, 7), (2, 3)]);
        let b = base.with_session_tabs(&run, &session, None, &[(1, 7), (2, 3)]);
        assert_eq!(a, b, "guardar dos veces no cuenta nada dos veces");
        assert_eq!(a.total_presses, 10);
        assert_eq!(
            (a.tab(1).unwrap().max_kps, a.tab(2).unwrap().max_kps),
            (6, 3)
        );
        assert_eq!(a.tab(1).unwrap().history[0].presses, 7);
        assert_eq!(a.tab(2).unwrap().history[0].presses, 3);
        assert_eq!(a.ledger().tab_max(1), 6);
    }

    #[test]
    fn session_merge_does_not_double_count() {
        let base = sample().memory;
        let run = Ledger {
            total: 100,
            max_kps: 30,
            per_key: vec![(KeyId::Z, 60), (KeyId::X, 40)],
            tab_max: Vec::new(),
        };
        let session = SessionRecord {
            started_at: 100,
            ended_at: 160,
            presses: 100,
            max_kps: 30,
        };
        // Dos guardados periódicos seguidos producen el mismo resultado (base inmutable).
        let a = base.with_session(&run, &session, Some(150));
        let b = base.with_session(&run, &session, Some(150));
        assert_eq!(a, b);
        assert_eq!(a.total_presses, 1600);
        assert_eq!((a.get(KeyId::Z), a.get(KeyId::X)), (760, 740));
        assert_eq!((a.max_kps, a.max_kps_at), (30, Some(150)));
        assert_eq!(a.sessions, 4);
        assert_eq!(a.active_seconds, 5460);
        assert_eq!(a.history.len(), 2);
        assert_eq!(a.last_used_at, Some(160));
        // Un récord menor no cambia el máximo histórico.
        let low = Ledger { max_kps: 5, ..run };
        assert_eq!(base.with_session(&low, &session, None).max_kps, 23);
    }

    #[test]
    fn history_is_bounded() {
        let mut m = Memory::default();
        let run = Ledger::default();
        for i in 0..(MAX_HISTORY as i64 + 25) {
            let s = SessionRecord {
                started_at: i,
                ended_at: i + 1,
                presses: 0,
                max_kps: 0,
            };
            m = m.with_session(&run, &s, None);
        }
        assert_eq!(m.history.len(), MAX_HISTORY);
        assert_eq!(m.history[0].started_at, 25);
        assert_eq!(m.sessions, MAX_HISTORY as u64 + 25);
    }
}
