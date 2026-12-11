//! Identificación de entradas (teclas físicas, botones y rueda del ratón) y decodificación de
//! eventos de teclado Raw Input.
//!
//! Independiente de la plataforma: no llama a Win32 para poder probarse con datos sintéticos.
//!
//! Todas las entradas monitorizables comparten el mismo identificador ([`KeyId`]) para que el
//! filtro, el motor KPS, las estadísticas y la memoria de los presets las traten igual: no hay un
//! segundo contador para el ratón.

use std::fmt;

/// Tamaño de la tabla de búsqueda indexada por [`KeyId::index`].
pub const KEY_TABLE_SIZE: usize = 0x360;

/// Número de botón de ratón más alto representable. Windows solo notifica los botones 1–5 a
/// través de la pila estándar del ratón (ver `mouse`), pero el identificador no se limita a 5.
pub const MAX_MOUSE_BUTTON: u8 = 32;

const MOUSE_BUTTON_PREFIX: u16 = 0xF100;
const MOUSE_WHEEL_PREFIX: u16 = 0xF200;

/// Dispositivo que genera una entrada.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Device {
    Keyboard,
    Mouse,
}

/// Sentido de un movimiento de la rueda del ratón.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wheel {
    Up = 1,
    Down = 2,
    Left = 3,
    Right = 4,
}

impl Wheel {
    pub const ALL: [Wheel; 4] = [Wheel::Up, Wheel::Down, Wheel::Left, Wheel::Right];

    const fn from_code(n: u8) -> Option<Wheel> {
        match n {
            1 => Some(Wheel::Up),
            2 => Some(Wheel::Down),
            3 => Some(Wheel::Left),
            4 => Some(Wheel::Right),
            _ => None,
        }
    }

    /// Nombre estable usado en los archivos JSON.
    pub const fn id_name(self) -> &'static str {
        match self {
            Wheel::Up => "SCROLL_UP",
            Wheel::Down => "SCROLL_DOWN",
            Wheel::Left => "SCROLL_LEFT",
            Wheel::Right => "SCROLL_RIGHT",
        }
    }
}

/// Bits de `RAWKEYBOARD::Flags` (winuser.h).
pub const RI_KEY_BREAK: u16 = 0x01;
pub const RI_KEY_E0: u16 = 0x02;
pub const RI_KEY_E1: u16 = 0x04;

/// `MakeCode` que el controlador envía cuando su búfer se desborda.
const KEYBOARD_OVERRUN_MAKE_CODE: u16 = 0xFF;
/// `VKey` que Windows asigna a partes de secuencias de escape y a Shift «falsos».
const VK_INVALID: u16 = 0xFF;

/// Tecla física identificada por su scan code y prefijo.
///
/// Mismo formato que acepta `MapVirtualKeyW(MAPVK_VSC_TO_VK_EX)`: `0x00SS`, `0xE0SS` (teclas
/// extendidas) o `0xE1SS` (Pausa). Se usa la posición física en lugar del Virtual-Key porque es
/// independiente de la distribución de teclado y distingue teclas que comparten VK
/// (Shift izquierdo/derecho, Intro principal/numérico, flechas/teclado numérico...).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct KeyId(u16);

impl KeyId {
    pub const Z: KeyId = KeyId(0x2C);
    pub const X: KeyId = KeyId(0x2D);
    pub const ESCAPE: KeyId = KeyId(0x01);

    pub const fn from_parts(scan: u8, e0: bool, e1: bool) -> KeyId {
        let prefix = if e1 {
            0xE100
        } else if e0 {
            0xE000
        } else {
            0
        };
        KeyId(prefix | scan as u16)
    }

    /// Botón `n` del ratón (1 = izquierdo, 2 = derecho, 3 = central, 4 y 5 = laterales).
    pub const fn mouse_button(n: u8) -> Option<KeyId> {
        if n == 0 || n > MAX_MOUSE_BUTTON {
            return None;
        }
        Some(KeyId(MOUSE_BUTTON_PREFIX | n as u16))
    }

    pub const fn wheel(direction: Wheel) -> KeyId {
        KeyId(MOUSE_WHEEL_PREFIX | direction as u16)
    }

    /// Valida un código leído de la configuración.
    pub const fn from_code(code: u16) -> Option<KeyId> {
        let low = (code & 0xFF) as u8;
        if low == 0 {
            return None;
        }
        match code & 0xFF00 {
            0 | 0xE000 | 0xE100 => Some(KeyId(code)),
            MOUSE_BUTTON_PREFIX => KeyId::mouse_button(low),
            MOUSE_WHEEL_PREFIX => match Wheel::from_code(low) {
                Some(w) => Some(KeyId::wheel(w)),
                None => None,
            },
            _ => None,
        }
    }

    pub const fn device(self) -> Device {
        match self.0 & 0xFF00 {
            MOUSE_BUTTON_PREFIX | MOUSE_WHEEL_PREFIX => Device::Mouse,
            _ => Device::Keyboard,
        }
    }

    pub const fn is_keyboard(self) -> bool {
        matches!(self.device(), Device::Keyboard)
    }

    /// Número de botón si es un botón del ratón.
    pub const fn mouse_button_number(self) -> Option<u8> {
        if self.0 & 0xFF00 == MOUSE_BUTTON_PREFIX {
            Some((self.0 & 0xFF) as u8)
        } else {
            None
        }
    }

    /// Sentido si es un movimiento de la rueda.
    pub const fn wheel_direction(self) -> Option<Wheel> {
        if self.0 & 0xFF00 == MOUSE_WHEEL_PREFIX {
            Wheel::from_code((self.0 & 0xFF) as u8)
        } else {
            None
        }
    }

    /// Los movimientos de rueda son eventos discretos: no tienen estado pulsado/suelto.
    pub const fn is_wheel(self) -> bool {
        self.0 & 0xFF00 == MOUSE_WHEEL_PREFIX
    }

    /// Identificador textual estable para los archivos JSON: `key:0x002C`, `mouse:MB4`,
    /// `mouse:SCROLL_UP`.
    pub fn id_string(self) -> String {
        if let Some(n) = self.mouse_button_number() {
            return format!("mouse:MB{n}");
        }
        if let Some(w) = self.wheel_direction() {
            return format!("mouse:{}", w.id_name());
        }
        format!("key:0x{:04X}", self.0)
    }

    /// Inverso de [`KeyId::id_string`]. También acepta el formato de la versión 1 del esquema
    /// (`0x002C`, solo teclado). Sin distinguir mayúsculas y minúsculas.
    pub fn parse_id(s: &str) -> Option<KeyId> {
        let s = s.trim();
        let lower = s.to_ascii_lowercase();
        let hex = |h: &str| u16::from_str_radix(h, 16).ok();
        if let Some(rest) = lower.strip_prefix("key:") {
            let code = hex(rest.strip_prefix("0x")?)?;
            return KeyId::from_code(code).filter(|k| k.is_keyboard());
        }
        if let Some(rest) = lower.strip_prefix("mouse:") {
            if let Some(n) = rest.strip_prefix("mb") {
                return KeyId::mouse_button(n.parse().ok()?);
            }
            return Wheel::ALL
                .into_iter()
                .find(|w| w.id_name().eq_ignore_ascii_case(rest))
                .map(KeyId::wheel);
        }
        let code = hex(lower.strip_prefix("0x")?)?;
        KeyId::from_code(code).filter(|k| k.is_keyboard())
    }

    /// Nombre independiente de la distribución de teclado (los nombres de las teclas dependen
    /// de Windows; ver `win::key_label`).
    pub fn mouse_label(self) -> Option<String> {
        if let Some(n) = self.mouse_button_number() {
            return Some(format!("MB{n}"));
        }
        self.wheel_direction().map(|w| {
            match w {
                Wheel::Up => "Scroll ↑",
                Wheel::Down => "Scroll ↓",
                Wheel::Left => "Scroll ←",
                Wheel::Right => "Scroll →",
            }
            .to_owned()
        })
    }

    /// Descripción del botón o movimiento, para los menús («MOUSE: MB4 (lateral 1)»).
    pub fn mouse_description(self) -> Option<String> {
        if let Some(n) = self.mouse_button_number() {
            use crate::i18n::{tr, T};
            let role = match n {
                1 => tr(T::MouseRoleLeft),
                2 => tr(T::MouseRoleRight),
                3 => tr(T::MouseRoleMiddle),
                4 => tr(T::MouseRoleSide1),
                5 => tr(T::MouseRoleSide2),
                _ => "",
            };
            if role.is_empty() {
                return Some(format!("MOUSE: MB{n}"));
            }
            return Some(format!("MOUSE: MB{n} ({role})"));
        }
        self.wheel_direction().map(|w| {
            match w {
                Wheel::Up => "MOUSE: SCROLL UP",
                Wheel::Down => "MOUSE: SCROLL DOWN",
                Wheel::Left => "MOUSE: SCROLL LEFT",
                Wheel::Right => "MOUSE: SCROLL RIGHT",
            }
            .to_owned()
        })
    }

    pub const fn code(self) -> u16 {
        self.0
    }

    pub const fn scan(self) -> u8 {
        (self.0 & 0xFF) as u8
    }

    pub const fn is_extended(self) -> bool {
        self.0 & 0xFF00 == 0xE000
    }

    /// Índice denso (< [`KEY_TABLE_SIZE`]) para tablas de búsqueda O(1).
    pub const fn index(self) -> usize {
        let low = (self.0 & 0xFF) as usize;
        match self.0 & 0xFF00 {
            0xE000 => 0x100 | low,
            0xE100 => 0x200 | low,
            MOUSE_BUTTON_PREFIX => 0x300 + low,
            MOUSE_WHEEL_PREFIX => 0x340 + low,
            _ => low,
        }
    }
}

impl fmt::Display for KeyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{:04X}", self.0)
    }
}

/// Evento de teclado ya decodificado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyEvent {
    pub key: KeyId,
    pub down: bool,
}

/// Convierte los campos de `RAWKEYBOARD` en un [`KeyEvent`].
///
/// Devuelve `None` para eventos que no corresponden a una tecla real: desbordamiento del
/// controlador, segunda mitad de la secuencia de Pausa y los Shift «falsos» (`E0 2A`/`E0 36`) que
/// Windows intercala al pulsar teclas de navegación con Bloq Num activo.
///
/// `scan_from_vk` se usa cuando `make_code` es 0 (entrada inyectada por software sin scan code);
/// debe devolver el scan code extendido (`MapVirtualKeyW(vk, MAPVK_VK_TO_VSC_EX)`).
pub fn decode_raw(
    make_code: u16,
    flags: u16,
    vkey: u16,
    scan_from_vk: impl FnOnce(u16) -> u16,
) -> Option<KeyEvent> {
    if vkey == VK_INVALID || make_code == KEYBOARD_OVERRUN_MAKE_CODE {
        return None;
    }
    let down = flags & RI_KEY_BREAK == 0;
    let (scan, e0, e1) = if make_code != 0 {
        (make_code, flags & RI_KEY_E0 != 0, flags & RI_KEY_E1 != 0)
    } else {
        let ext = scan_from_vk(vkey);
        (ext & 0xFF, ext & 0xFF00 == 0xE000, ext & 0xFF00 == 0xE100)
    };
    if scan == 0 || scan > 0xFE {
        return None;
    }
    if e0 && (scan == 0x2A || scan == 0x36) {
        return None;
    }
    Some(KeyEvent {
        key: KeyId::from_parts(scan as u8, e0, e1),
        down,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_vk(_: u16) -> u16 {
        panic!("no debería consultarse el VK")
    }

    #[test]
    fn decodes_press_and_release() {
        let down = decode_raw(0x2C, 0, 0x5A, no_vk).unwrap();
        assert_eq!(
            down,
            KeyEvent {
                key: KeyId::Z,
                down: true
            }
        );
        let up = decode_raw(0x2C, RI_KEY_BREAK, 0x5A, no_vk).unwrap();
        assert_eq!(
            up,
            KeyEvent {
                key: KeyId::Z,
                down: false
            }
        );
    }

    #[test]
    fn distinguishes_extended_keys() {
        let enter = decode_raw(0x1C, 0, 0x0D, no_vk).unwrap();
        let numpad_enter = decode_raw(0x1C, RI_KEY_E0, 0x0D, no_vk).unwrap();
        assert_ne!(enter.key, numpad_enter.key);
        assert!(numpad_enter.key.is_extended());
        assert_eq!(numpad_enter.key.code(), 0xE01C);
        let lshift = decode_raw(0x2A, 0, 0x10, no_vk).unwrap();
        let rshift = decode_raw(0x36, 0, 0x10, no_vk).unwrap();
        assert_ne!(lshift.key, rshift.key);
    }

    #[test]
    fn ignores_fake_shift_overrun_and_escape_sequences() {
        assert_eq!(decode_raw(0x2A, RI_KEY_E0, 0x10, no_vk), None);
        assert_eq!(
            decode_raw(0x36, RI_KEY_E0 | RI_KEY_BREAK, 0x10, no_vk),
            None
        );
        assert_eq!(decode_raw(0xFF, 0, 0x41, no_vk), None);
        assert_eq!(decode_raw(0x45, 0, 0xFF, no_vk), None);
    }

    #[test]
    fn pause_uses_e1_prefix() {
        let pause = decode_raw(0x1D, RI_KEY_E1, 0x13, no_vk).unwrap();
        assert_eq!(pause.key.code(), 0xE11D);
    }

    #[test]
    fn injected_events_without_scan_code_use_vk_mapping() {
        let ev = decode_raw(0, 0, 0x5A, |vk| {
            assert_eq!(vk, 0x5A);
            0x2C
        })
        .unwrap();
        assert_eq!(ev.key, KeyId::Z);
        let ext = decode_raw(0, RI_KEY_BREAK, 0x25, |_| 0xE04B).unwrap();
        assert_eq!(ext.key.code(), 0xE04B);
        assert!(!ext.down);
        assert_eq!(decode_raw(0, 0, 0x07, |_| 0), None);
    }

    #[test]
    fn from_code_validation() {
        assert_eq!(KeyId::from_code(0x2C), Some(KeyId::Z));
        assert!(KeyId::from_code(0xE01C).is_some());
        assert!(KeyId::from_code(0xE11D).is_some());
        assert_eq!(KeyId::from_code(0), None);
        assert_eq!(KeyId::from_code(0xE000), None);
        assert_eq!(KeyId::from_code(0x122C), None);
    }

    #[test]
    fn indices_are_dense_and_unique() {
        let mut seen = vec![false; KEY_TABLE_SIZE];
        let mut all: Vec<KeyId> = Vec::new();
        for prefix in [0u16, 0xE000, 0xE100] {
            for scan in 1..=0xFEu16 {
                all.push(KeyId::from_code(prefix | scan).unwrap());
            }
        }
        all.extend((1..=MAX_MOUSE_BUTTON).map(|n| KeyId::mouse_button(n).unwrap()));
        all.extend(Wheel::ALL.map(KeyId::wheel));
        for key in all {
            let idx = key.index();
            assert!(idx < KEY_TABLE_SIZE);
            assert!(!seen[idx], "índice duplicado {idx:#x}");
            seen[idx] = true;
        }
    }

    #[test]
    fn mouse_inputs_are_distinct_from_keys() {
        let mb3 = KeyId::mouse_button(3).unwrap();
        assert_eq!(mb3.device(), Device::Mouse);
        assert_eq!(KeyId::Z.device(), Device::Keyboard);
        assert_eq!(mb3.mouse_button_number(), Some(3));
        assert!(
            !mb3.is_wheel(),
            "MB3 (rueda pulsada) no es un movimiento de rueda"
        );
        let up = KeyId::wheel(Wheel::Up);
        assert!(up.is_wheel());
        assert_eq!(up.wheel_direction(), Some(Wheel::Up));
        assert_ne!(up, mb3);
        assert_eq!(KeyId::mouse_button(0), None);
        assert_eq!(KeyId::mouse_button(MAX_MOUSE_BUTTON + 1), None);
        assert!(KeyId::mouse_button(MAX_MOUSE_BUTTON).is_some());
        // Los códigos de ratón se validan igual que los de teclado.
        assert_eq!(KeyId::from_code(mb3.code()), Some(mb3));
        assert_eq!(KeyId::from_code(0xF100), None);
        assert_eq!(KeyId::from_code(0xF205), None);
        assert_eq!(KeyId::from_code(0xF300 | 1), None);
    }

    #[test]
    fn id_strings_roundtrip() {
        let mut all = vec![
            KeyId::Z,
            KeyId::from_code(0xE01C).unwrap(),
            KeyId::from_code(0xE11D).unwrap(),
        ];
        all.extend((1..=MAX_MOUSE_BUTTON).map(|n| KeyId::mouse_button(n).unwrap()));
        all.extend(Wheel::ALL.map(KeyId::wheel));
        for key in all {
            assert_eq!(
                KeyId::parse_id(&key.id_string()),
                Some(key),
                "{}",
                key.id_string()
            );
        }
        assert_eq!(KeyId::Z.id_string(), "key:0x002C");
        assert_eq!(KeyId::mouse_button(4).unwrap().id_string(), "mouse:MB4");
        assert_eq!(KeyId::wheel(Wheel::Down).id_string(), "mouse:SCROLL_DOWN");
        // Formato de la versión 1 y variaciones de mayúsculas.
        assert_eq!(KeyId::parse_id("0x002C"), Some(KeyId::Z));
        assert_eq!(KeyId::parse_id(" MOUSE:mb5 "), KeyId::mouse_button(5));
        assert_eq!(
            KeyId::parse_id("mouse:scroll_left"),
            Some(KeyId::wheel(Wheel::Left))
        );
        // Un código de ratón no puede colarse como tecla ni al revés.
        assert_eq!(KeyId::parse_id("key:0xF104"), None);
        assert_eq!(KeyId::parse_id("0xF104"), None);
        for bad in [
            "",
            "Z",
            "key:2C",
            "mouse:MB0",
            "mouse:MB99",
            "mouse:wheel",
            "pad:A",
        ] {
            assert_eq!(KeyId::parse_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn mouse_labels() {
        let mb4 = KeyId::mouse_button(4).unwrap();
        assert_eq!(mb4.mouse_label().as_deref(), Some("MB4"));
        assert_eq!(
            mb4.mouse_description().as_deref(),
            Some("MOUSE: MB4 (side 1)")
        );
        assert_eq!(
            KeyId::wheel(Wheel::Up).mouse_description().as_deref(),
            Some("MOUSE: SCROLL UP")
        );
        assert_eq!(KeyId::Z.mouse_label(), None);
    }
}
