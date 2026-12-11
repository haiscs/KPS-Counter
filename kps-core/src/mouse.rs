//! Decodificación de eventos de ratón Raw Input (`RAWMOUSE`).
//!
//! Independiente de la plataforma: recibe los campos `usButtonFlags` y `usButtonData` y se prueba
//! con datos sintéticos.
//!
//! **Botones.** La pila estándar del ratón de Windows (`mouhid` → `mouclass` → Raw Input) solo
//! transporta cinco botones: `RI_MOUSE_BUTTON_1..5_DOWN/UP`. Aunque un ratón declare más botones
//! en su descriptor HID (el `dwNumberOfButtons` de `GetRawInputDeviceInfo` puede ser 16), los
//! botones 6 y siguientes no llegan por esta vía, y la colección HID del ratón está abierta en
//! exclusiva por Windows, así que tampoco puede leerse como HID genérico. Los botones extra solo
//! son visibles cuando el software del fabricante los asigna a una tecla (y entonces se capturan
//! como esa tecla) o los expone en otra colección HID propia del fabricante, cuyo formato no es
//! estándar. Ver el README.
//!
//! **Rueda.** Cada evento trae un desplazamiento con signo en unidades de `WHEEL_DELTA` (120 =
//! una muesca). Las ruedas de alta resolución envían fracciones (p. ej. 8 eventos de 15), así
//! que contar eventos inflaría el total: se acumula el desplazamiento y se cuenta una entrada por
//! cada muesca completa. Un cambio de sentido descarta el resto acumulado.

use crate::keys::{KeyEvent, KeyId, Wheel};

pub const RI_MOUSE_WHEEL: u16 = 0x0400;
pub const RI_MOUSE_HWHEEL: u16 = 0x0800;
/// Bits de botones 1–5 (pulsado/soltado alternados) de `usButtonFlags`.
pub const RI_MOUSE_BUTTONS_MASK: u16 = 0x03FF;
/// Una muesca de la rueda.
pub const WHEEL_DELTA: i32 = 120;
/// Botones que Windows notifica por Raw Input.
pub const RAW_INPUT_BUTTONS: u8 = 5;

/// Transiciones de los botones 1–5 de un evento, en orden: para cada botón, primero la pulsación
/// y luego la liberación (un mismo evento puede traer ambas). Sin asignaciones.
pub fn button_events(flags: u16) -> impl Iterator<Item = KeyEvent> {
    (0..RAW_INPUT_BUTTONS).flat_map(move |i| {
        let key = KeyId::mouse_button(i + 1);
        let down = flags & (1 << (2 * i)) != 0;
        let up = flags & (1 << (2 * i + 1)) != 0;
        [(down, true), (up, false)]
            .into_iter()
            .filter(|&(present, _)| present)
            .filter_map(move |(_, is_down)| key.map(|key| KeyEvent { key, down: is_down }))
    })
}

/// Virtual-Key de un botón (para consultar su estado físico con `GetAsyncKeyState`, que
/// informa del botón físico aunque el usuario haya intercambiado los botones).
pub const fn vk_for_button(n: u8) -> u16 {
    match n {
        1 => 0x01, // VK_LBUTTON
        2 => 0x02, // VK_RBUTTON
        3 => 0x04, // VK_MBUTTON
        4 => 0x05, // VK_XBUTTON1
        5 => 0x06, // VK_XBUTTON2
        _ => 0,
    }
}

/// Convierte el desplazamiento de la rueda en muescas completas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WheelAccumulator {
    vertical: i32,
    horizontal: i32,
}

impl WheelAccumulator {
    /// Procesa un evento. Devuelve el sentido y el número de muescas completas (0 si el
    /// desplazamiento acumulado aún no llega a una muesca o el evento no es de rueda).
    pub fn feed(&mut self, flags: u16, data: u16) -> Option<(Wheel, u32)> {
        let delta = i32::from(data as i16);
        let (acc, positive, negative) = if flags & RI_MOUSE_WHEEL != 0 {
            (&mut self.vertical, Wheel::Up, Wheel::Down)
        } else if flags & RI_MOUSE_HWHEEL != 0 {
            (&mut self.horizontal, Wheel::Right, Wheel::Left)
        } else {
            return None;
        };
        if delta == 0 {
            return None;
        }
        if (*acc > 0 && delta < 0) || (*acc < 0 && delta > 0) {
            *acc = 0; // cambio de sentido
        }
        *acc += delta;
        let notches = acc.unsigned_abs() / WHEEL_DELTA as u32;
        if notches == 0 {
            return None;
        }
        let direction = if *acc > 0 { positive } else { negative };
        *acc -= acc.signum() * (notches as i32) * WHEEL_DELTA;
        Some((direction, notches))
    }

    pub fn reset(&mut self) {
        *self = WheelAccumulator::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mb(n: u8) -> KeyId {
        KeyId::mouse_button(n).unwrap()
    }

    fn events(flags: u16) -> Vec<(KeyId, bool)> {
        button_events(flags).map(|e| (e.key, e.down)).collect()
    }

    #[test]
    fn decodes_each_button_down_and_up() {
        assert_eq!(events(0x0001), [(mb(1), true)]);
        assert_eq!(events(0x0002), [(mb(1), false)]);
        assert_eq!(events(0x0004), [(mb(2), true)]);
        assert_eq!(events(0x0010), [(mb(3), true)]);
        assert_eq!(events(0x0040), [(mb(4), true)]);
        assert_eq!(events(0x0080), [(mb(4), false)]);
        assert_eq!(events(0x0100), [(mb(5), true)]);
        assert_eq!(events(0x0200), [(mb(5), false)]);
        assert!(events(0).is_empty(), "movimiento sin botones");
        assert!(events(RI_MOUSE_WHEEL).is_empty());
    }

    #[test]
    fn several_transitions_in_one_event() {
        // MB1 pulsado y MB4 soltado a la vez; MB2 pulsado y soltado en el mismo evento.
        assert_eq!(events(0x0001 | 0x0080), [(mb(1), true), (mb(4), false)]);
        assert_eq!(events(0x0004 | 0x0008), [(mb(2), true), (mb(2), false)]);
    }

    #[test]
    fn standard_wheel_counts_one_per_notch() {
        let mut w = WheelAccumulator::default();
        assert_eq!(w.feed(RI_MOUSE_WHEEL, 120), Some((Wheel::Up, 1)));
        assert_eq!(
            w.feed(RI_MOUSE_WHEEL, (-120i16) as u16),
            Some((Wheel::Down, 1))
        );
        assert_eq!(w.feed(RI_MOUSE_HWHEEL, 120), Some((Wheel::Right, 1)));
        assert_eq!(
            w.feed(RI_MOUSE_HWHEEL, (-120i16) as u16),
            Some((Wheel::Left, 1))
        );
        // Un evento con dos muescas (desplazamiento rápido) cuenta dos.
        assert_eq!(w.feed(RI_MOUSE_WHEEL, 240), Some((Wheel::Up, 2)));
        assert_eq!(w.feed(RI_MOUSE_WHEEL, 0), None);
        assert_eq!(
            w.feed(0, 120),
            None,
            "sin indicador de rueda no es un evento de rueda"
        );
    }

    #[test]
    fn high_resolution_wheel_is_not_overcounted() {
        let mut w = WheelAccumulator::default();
        // Una muesca enviada como 8 eventos de 15 unidades: una sola entrada.
        let counted: u32 = (0..8)
            .filter_map(|_| w.feed(RI_MOUSE_WHEEL, 15))
            .map(|(dir, n)| {
                assert_eq!(dir, Wheel::Up);
                n
            })
            .sum();
        assert_eq!(counted, 1);
        // Media muesca y cambio de sentido: el resto se descarta.
        assert_eq!(w.feed(RI_MOUSE_WHEEL, 60), None);
        assert_eq!(w.feed(RI_MOUSE_WHEEL, (-60i16) as u16), None);
        assert_eq!(
            w.feed(RI_MOUSE_WHEEL, (-60i16) as u16),
            Some((Wheel::Down, 1))
        );
        // Ejes independientes.
        assert_eq!(w.feed(RI_MOUSE_HWHEEL, 100), None);
        assert_eq!(w.feed(RI_MOUSE_WHEEL, 120), Some((Wheel::Up, 1)));
        assert_eq!(w.feed(RI_MOUSE_HWHEEL, 20), Some((Wheel::Right, 1)));
        w.reset();
        assert_eq!(w, WheelAccumulator::default());
    }

    #[test]
    fn button_vks() {
        assert_eq!(vk_for_button(1), 0x01);
        assert_eq!(vk_for_button(3), 0x04);
        assert_eq!(vk_for_button(5), 0x06);
        assert_eq!(vk_for_button(6), 0);
    }
}
