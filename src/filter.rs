//! Filtrado de pulsaciones.
//!
//! Convierte el flujo de eventos de teclado en pulsaciones válidas:
//! - Solo se tienen en cuenta las teclas configuradas (el resto se descarta sin almacenarse).
//! - Una tecla cuenta en la transición «suelta → pulsada». Los eventos repetidos de pulsación que
//!   genera la auto-repetición de Windows mientras se mantiene la tecla se ignoran.
//! - Al soltarse, la tecla vuelve a habilitarse para el conteo.
//! - Si se pierde el evento de liberación (escritorio seguro de UAC, ventana con privilegios
//!   elevados en primer plano, bloqueo de sesión, desconexión del teclado...), la tecla quedaría
//!   «atascada» y sus pulsaciones siguientes se ignorarían. [`PressFilter::reconcile`] lo corrige
//!   consultando el estado físico real de la tecla.

use crate::engine::MAX_KEYS;
use crate::keys::{KeyEvent, KeyId, KEY_TABLE_SIZE};
use std::time::{Duration, Instant};

const NO_SLOT: u8 = u8::MAX;

/// Resultado de procesar un evento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Tecla no monitorizada o liberación de una tecla que no estaba pulsada.
    Ignored,
    /// Pulsación válida de la tecla en el índice dado: debe contabilizarse.
    Press(usize),
    /// Auto-repetición de una tecla ya pulsada: no cuenta.
    Repeat(usize),
    /// Liberación: la tecla vuelve a poder contabilizarse.
    Release(usize),
}

#[derive(Clone, Debug)]
pub struct PressFilter {
    /// `KeyId::index()` → índice de tecla, o `NO_SLOT`. Búsqueda O(1) sin hash ni asignaciones.
    table: [u8; KEY_TABLE_SIZE],
    keys: Vec<KeyId>,
    /// Bit `i` activo = la tecla `i` está pulsada.
    held: u32,
    /// Último evento (pulsación, repetición o liberación) de cada tecla.
    last_event: [Option<Instant>; MAX_KEYS],
}

impl PressFilter {
    /// Crea el filtro. Las teclas duplicadas se descartan y la lista se limita a [`MAX_KEYS`].
    pub fn new(keys: &[KeyId]) -> Self {
        let mut table = [NO_SLOT; KEY_TABLE_SIZE];
        let mut list = Vec::with_capacity(MAX_KEYS);
        for &key in keys {
            if list.len() == MAX_KEYS {
                break;
            }
            if table[key.index()] == NO_SLOT {
                table[key.index()] = list.len() as u8;
                list.push(key);
            }
        }
        PressFilter {
            table,
            keys: list,
            held: 0,
            last_event: [None; MAX_KEYS],
        }
    }

    pub fn keys(&self) -> &[KeyId] {
        &self.keys
    }

    pub fn slot_of(&self, key: KeyId) -> Option<usize> {
        match self.table[key.index()] {
            NO_SLOT => None,
            slot => Some(slot as usize),
        }
    }

    pub fn held_mask(&self) -> u32 {
        self.held
    }

    /// Marca como pulsadas las teclas que ya lo están físicamente al configurar el filtro, para
    /// que su auto-repetición no se cuente como una pulsación nueva.
    pub fn seed_held(&mut self, mut is_down: impl FnMut(usize, KeyId) -> bool) {
        for (slot, &key) in self.keys.iter().enumerate() {
            if !key.is_wheel() && is_down(slot, key) {
                self.held |= 1 << slot;
            }
        }
    }

    /// Procesa un evento. Ruta crítica: sin asignaciones ni bucles.
    pub fn on_key(&mut self, event: KeyEvent, at: Instant) -> Outcome {
        let slot = match self.slot_of(event.key) {
            Some(slot) => slot,
            None => return Outcome::Ignored,
        };
        let bit = 1u32 << slot;
        self.last_event[slot] = Some(at);
        if event.key.is_wheel() {
            // Rueda: evento discreto, sin estado pulsado/suelto. Cada muesca es una entrada.
            return if event.down {
                Outcome::Press(slot)
            } else {
                Outcome::Ignored
            };
        }
        if event.down {
            if self.held & bit != 0 {
                Outcome::Repeat(slot)
            } else {
                self.held |= bit;
                Outcome::Press(slot)
            }
        } else if self.held & bit != 0 {
            self.held &= !bit;
            Outcome::Release(slot)
        } else {
            Outcome::Ignored
        }
    }

    /// Libera las teclas marcadas como pulsadas que físicamente ya no lo están.
    ///
    /// `is_down` devuelve el estado físico de la tecla (`None` si no puede determinarse).
    /// Solo se revisan las teclas sin eventos durante al menos `min_quiet`: mientras una tecla
    /// se mantiene, la auto-repetición genera eventos continuamente, así que una tecla realmente
    /// mantenida nunca se libera por error (lo que provocaría un doble conteo).
    ///
    /// Devuelve la máscara de teclas liberadas. Nunca contabiliza pulsaciones.
    pub fn reconcile(
        &mut self,
        now: Instant,
        min_quiet: Duration,
        mut is_down: impl FnMut(usize, KeyId) -> Option<bool>,
    ) -> u32 {
        let mut released = 0;
        let mut pending = self.held;
        while pending != 0 {
            let slot = pending.trailing_zeros() as usize;
            pending &= pending - 1;
            let quiet = self.last_event[slot]
                .map_or(true, |t| now.saturating_duration_since(t) >= min_quiet);
            if quiet && is_down(slot, self.keys[slot]) == Some(false) {
                self.held &= !(1 << slot);
                released |= 1 << slot;
            }
        }
        released
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: KeyId = KeyId::from_parts(0x2E, false, false);

    fn down(key: KeyId) -> KeyEvent {
        KeyEvent { key, down: true }
    }
    fn up(key: KeyId) -> KeyEvent {
        KeyEvent { key, down: false }
    }
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn autorepeat_counts_once() {
        let t = Instant::now();
        let mut f = PressFilter::new(&[KeyId::Z, KeyId::X]);
        assert_eq!(f.on_key(down(KeyId::Z), t), Outcome::Press(0));
        for i in 1..50 {
            assert_eq!(f.on_key(down(KeyId::Z), t + ms(i * 33)), Outcome::Repeat(0));
        }
        assert_eq!(f.on_key(up(KeyId::Z), t + ms(2000)), Outcome::Release(0));
    }

    #[test]
    fn press_release_press_counts_twice() {
        let t = Instant::now();
        let mut f = PressFilter::new(&[KeyId::Z]);
        assert_eq!(f.on_key(down(KeyId::Z), t), Outcome::Press(0));
        assert_eq!(f.on_key(up(KeyId::Z), t + ms(10)), Outcome::Release(0));
        assert_eq!(f.on_key(down(KeyId::Z), t + ms(20)), Outcome::Press(0));
        assert_eq!(f.held_mask(), 1);
    }

    #[test]
    fn simultaneous_keys_are_independent() {
        let t = Instant::now();
        let mut f = PressFilter::new(&[KeyId::Z, KeyId::X]);
        assert_eq!(f.on_key(down(KeyId::Z), t), Outcome::Press(0));
        assert_eq!(f.on_key(down(KeyId::X), t), Outcome::Press(1));
        assert_eq!(f.held_mask(), 0b11);
        assert_eq!(f.on_key(down(KeyId::Z), t + ms(40)), Outcome::Repeat(0));
        assert_eq!(f.on_key(up(KeyId::X), t + ms(50)), Outcome::Release(1));
        assert_eq!(f.on_key(down(KeyId::X), t + ms(60)), Outcome::Press(1));
        assert_eq!(f.on_key(up(KeyId::Z), t + ms(70)), Outcome::Release(0));
    }

    #[test]
    fn unmonitored_keys_and_orphan_releases_are_ignored() {
        let t = Instant::now();
        let mut f = PressFilter::new(&[KeyId::Z]);
        assert_eq!(f.on_key(down(C), t), Outcome::Ignored);
        assert_eq!(f.on_key(up(C), t), Outcome::Ignored);
        assert_eq!(f.on_key(up(KeyId::Z), t), Outcome::Ignored);
        assert_eq!(f.held_mask(), 0);
    }

    #[test]
    fn dedupes_and_limits_keys() {
        let many: Vec<KeyId> = (1..=40u8)
            .map(|s| KeyId::from_parts(s, false, false))
            .collect();
        let f = PressFilter::new(&many);
        assert_eq!(f.keys().len(), MAX_KEYS);
        let f = PressFilter::new(&[KeyId::Z, KeyId::X, KeyId::Z]);
        assert_eq!(f.keys(), &[KeyId::Z, KeyId::X]);
        assert_eq!(f.slot_of(KeyId::X), Some(1));
        assert_eq!(f.slot_of(C), None);
    }

    #[test]
    fn reconcile_recovers_stuck_key_after_focus_loss() {
        let t = Instant::now();
        let mut f = PressFilter::new(&[KeyId::Z, KeyId::X]);
        assert_eq!(f.on_key(down(KeyId::Z), t), Outcome::Press(0));
        // Se pierde la liberación (p. ej. el foco pasa a una ventana elevada).
        assert_eq!(f.on_key(down(KeyId::Z), t + ms(500)), Outcome::Repeat(0));
        let released = f.reconcile(t + ms(800), ms(150), |_, _| Some(false));
        assert_eq!(released, 1);
        assert_eq!(f.held_mask(), 0);
        // Al volver, la siguiente pulsación cuenta normalmente.
        assert_eq!(f.on_key(down(KeyId::Z), t + ms(900)), Outcome::Press(0));
    }

    #[test]
    fn reconcile_never_releases_a_key_that_is_still_repeating() {
        let t = Instant::now();
        let mut f = PressFilter::new(&[KeyId::Z]);
        f.on_key(down(KeyId::Z), t);
        f.on_key(down(KeyId::Z), t + ms(1000));
        // Aunque el estado físico informe «suelta», hubo un evento hace < 150 ms.
        assert_eq!(f.reconcile(t + ms(1050), ms(150), |_, _| Some(false)), 0);
        // Tecla físicamente pulsada o estado desconocido: tampoco se libera.
        assert_eq!(f.reconcile(t + ms(5000), ms(150), |_, _| Some(true)), 0);
        assert_eq!(f.reconcile(t + ms(5000), ms(150), |_, _| None), 0);
        assert_eq!(f.held_mask(), 1);
    }

    #[test]
    fn mouse_buttons_behave_like_keys_and_wheel_is_discrete() {
        use crate::keys::Wheel;
        let t = Instant::now();
        let mb4 = KeyId::mouse_button(4).unwrap();
        let scroll = KeyId::wheel(Wheel::Up);
        let mut f = PressFilter::new(&[KeyId::Z, mb4, scroll]);
        assert_eq!(f.on_key(down(mb4), t), Outcome::Press(1));
        assert_eq!(f.on_key(down(KeyId::Z), t), Outcome::Press(0));
        assert_eq!(
            f.on_key(down(mb4), t),
            Outcome::Repeat(1),
            "sin liberación no cuenta otra vez"
        );
        assert_eq!(f.on_key(up(mb4), t), Outcome::Release(1));
        // La rueda cuenta cada evento y nunca queda «pulsada».
        for _ in 0..3 {
            assert_eq!(f.on_key(down(scroll), t), Outcome::Press(2));
        }
        assert_eq!(f.held_mask(), 0b001);
        assert_eq!(f.on_key(up(scroll), t), Outcome::Ignored);
        // Botón no monitorizado.
        let mb5 = KeyId::mouse_button(5).unwrap();
        assert_eq!(f.on_key(down(mb5), t), Outcome::Ignored);
    }

    #[test]
    fn seed_held_prevents_counting_a_key_held_during_reconfiguration() {
        let t = Instant::now();
        let mut f = PressFilter::new(&[KeyId::Z, KeyId::X]);
        f.seed_held(|_, key| key == KeyId::X);
        assert_eq!(f.on_key(down(KeyId::X), t), Outcome::Repeat(1));
        assert_eq!(f.on_key(up(KeyId::X), t), Outcome::Release(1));
        assert_eq!(f.on_key(down(KeyId::X), t), Outcome::Press(1));
    }
}
