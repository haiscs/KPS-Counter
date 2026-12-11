//! Colores 0xRRGGBB editables a la vez en RGB y en HEX.
//!
//! Los campos de la ventana de ajustes muestran cada color como tres canales (0–255) y como texto
//! hexadecimal (`#RRGGBB`); al cambiar uno se actualiza el otro. Aquí está la conversión, sin
//! Windows, para poder probarla.

/// Formato HEX que muestra la interfaz: `#RRGGBB` en mayúsculas.
pub fn to_hex(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0xFF_FFFF)
}

/// Lee un color HEX: `#RRGGBB`, `RRGGBB` o la forma corta `#RGB` (cada dígito se duplica).
/// Admite mayúsculas y minúsculas y espacios alrededor; cualquier otra cosa es `None`.
pub fn parse_hex(text: &str) -> Option<u32> {
    let t = text.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    if !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match t.len() {
        6 => u32::from_str_radix(t, 16).ok(),
        3 => {
            let v = u32::from_str_radix(t, 16).ok()?;
            let (r, g, b) = ((v >> 8) & 0xF, (v >> 4) & 0xF, v & 0xF);
            Some(join((r * 17) as u8, (g * 17) as u8, (b * 17) as u8))
        }
        _ => None,
    }
}

/// Lee un canal (0–255, solo dígitos). Vacío o fuera de rango es `None`.
pub fn parse_channel(text: &str) -> Option<u8> {
    let t = text.trim();
    if t.is_empty() || t.len() > 3 || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<u16>().ok().and_then(|v| u8::try_from(v).ok())
}

/// (R, G, B) de un color 0xRRGGBB.
pub fn split(rgb: u32) -> (u8, u8, u8) {
    ((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// Color 0xRRGGBB a partir de sus canales.
pub fn join(r: u8, g: u8, b: u8) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

/// Color a partir del texto de los tres campos R, G y B (`None` si alguno no es válido).
pub fn from_channels(r: &str, g: &str, b: &str) -> Option<u32> {
    Some(join(
        parse_channel(r)?,
        parse_channel(g)?,
        parse_channel(b)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip_and_forms() {
        assert_eq!(to_hex(0xFF66AA), "#FF66AA");
        assert_eq!(to_hex(0x0000_0A0B), "#000A0B");
        assert_eq!(to_hex(0xFF_123456), "#123456", "solo 24 bits");
        assert_eq!(parse_hex("#ff66aa"), Some(0xFF66AA));
        assert_eq!(parse_hex("  16181D "), Some(0x16181D));
        assert_eq!(parse_hex("#F6A"), Some(0xFF66AA));
        for bad in [
            "", "#", "#12345", "#1234567", "#GG0000", "12 34 56", "+12345",
        ] {
            assert_eq!(parse_hex(bad), None, "{bad:?}");
        }
        for rgb in [0, 0xFFFFFF, 0x16181D, 0xF2F4F8, 0xFF66AA] {
            assert_eq!(parse_hex(&to_hex(rgb)), Some(rgb));
        }
    }

    #[test]
    fn channels() {
        assert_eq!(split(0xFF66AA), (0xFF, 0x66, 0xAA));
        assert_eq!(join(0xFF, 0x66, 0xAA), 0xFF66AA);
        assert_eq!(parse_channel("0"), Some(0));
        assert_eq!(parse_channel(" 255 "), Some(255));
        assert_eq!(parse_channel("007"), Some(7));
        for bad in ["", "256", "-1", "1.5", "abc", "1000"] {
            assert_eq!(parse_channel(bad), None, "{bad:?}");
        }
        assert_eq!(from_channels("255", "102", "170"), Some(0xFF66AA));
        assert_eq!(from_channels("255", "", "170"), None);
    }
}
