//! Contabilidad de una ejecución de un perfil frente a su memoria histórica.
//!
//! La usan tanto la interfaz (guardados normales) como el hilo de guardado (autoguardado por
//! pulsación): las dos componen el archivo con el mismo código, así que nunca pueden contar algo
//! de forma distinta.

use super::{Memory, SessionRecord};
use crate::config::Config;
use crate::stats::Ledger;

/// Lo que esta ejecución de un perfil añade a su memoria histórica.
///
/// `memory` es la memoria tal como se cargó y no cambia durante la ejecución (salvo al
/// borrarla). Cada guardado escribe `memory + committed + sesión en curso`, así que:
/// - Guardar varias veces nunca cuenta nada dos veces.
/// - Retirar la sesión ([`ProfileRun::commit`], al reiniciar las estadísticas o cambiar de
///   perfil) solo mueve números de un sitio a otro dentro de la ejecución: el siguiente guardado
///   escribe exactamente lo mismo. Un cierre inesperado justo antes o justo después de retirarla
///   deja en el archivo el estado del último guardado completo, sin duplicar nada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileRun {
    pub memory: Memory,
    /// Pulsaciones de esta ejecución ya retiradas de la sesión: siguen contando para el
    /// histórico.
    pub committed: Ledger,
    pub session_start: i64,
    /// Máximo de KPS de esta ejecución y cuándo se alcanzó.
    pub record: (u32, i64),
}

impl ProfileRun {
    pub fn new(memory: Memory, now: i64) -> ProfileRun {
        ProfileRun {
            memory,
            committed: Ledger::default(),
            session_start: now,
            record: (0, now),
        }
    }

    /// Ids de pestaña con datos guardados o de esta ejecución (récord, historial o máximo de
    /// sesión), existan aún o no: una pestaña nueva no debe reutilizarlos.
    pub fn known_tab_ids(&self, session: &Ledger) -> Vec<u32> {
        let mut ids: Vec<u32> = self.memory.tabs.iter().map(|t| t.id).collect();
        for &(id, _) in self.committed.tab_max.iter().chain(&session.tab_max) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    /// Totales de esta ejecución: lo ya retirado + la sesión en curso.
    pub fn run_ledger(&self, session: &Ledger) -> Ledger {
        let mut run = self.committed.clone();
        run.absorb(session);
        run
    }

    /// Anota cuándo se alcanzó el máximo de KPS de esta ejecución (fecha del récord).
    pub fn note_record(&mut self, run_max: u32, now: i64) {
        if run_max > self.record.0 {
            self.record = (run_max, now);
        }
    }

    /// Retira a `committed` la sesión ya extraída con [`crate::stats::SessionStats::take`].
    pub fn commit(&mut self, taken: &Ledger) {
        self.committed.absorb(taken);
    }

    /// Memoria histórica con esta ejecución incorporada, sin modificar nada.
    pub fn memory_with(&self, config: &Config, session: &Ledger, now: i64) -> Memory {
        let run = self.run_ledger(session);
        let record = SessionRecord {
            started_at: self.session_start,
            ended_at: now.max(self.session_start),
            presses: run.total,
            max_kps: run.max_kps,
        };
        let record_at = if run.max_kps > self.record.0 {
            Some(now) // récord alcanzado después de la última anotación
        } else {
            (self.record.0 == run.max_kps).then_some(self.record.1)
        };
        self.memory
            .with_session_tabs(&run, &record, record_at, &config.tab_presses(&run.per_key))
    }

    /// Empieza de cero (memoria histórica borrada).
    pub fn clear(&mut self, now: i64) {
        *self = ProfileRun::new(Memory::default(), now);
    }
}
