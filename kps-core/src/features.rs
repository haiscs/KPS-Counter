//! Funciones de la versión 2.0.0 guardadas en cada perfil.
//!
//! Todas están en `configuration.features` del preset. Si falta el bloque (perfiles 1.x) o un
//! campo es inválido se usan los valores predeterminados, que dejan todas las funciones
//! desactivadas: un perfil antiguo se ve y se comporta igual que antes.
//!
//! Sin Windows: aquí están los datos, su validación, su lectura/escritura JSON y los cálculos
//! (formato de la duración de pulsación, reparto de manos, colores del mapa de calor y temas).

use crate::config::{Config, Hotkey};
use crate::keys::KeyId;
use crate::tapping::{Consistency, TapSettings};
use serde_json::{json, Map, Value};

/// Segundos que abarca la gráfica de KPS en vivo.
pub const MIN_GRAPH_SECONDS: u32 = 10;
pub const MAX_GRAPH_SECONDS: u32 = 30;
pub const DEFAULT_GRAPH_SECONDS: u32 = 20;
/// Refresco de las transiciones del mapa de calor (fotogramas por segundo).
pub const MIN_HEAT_FPS: u8 = 7;
pub const MAX_HEAT_FPS: u8 = 15;
pub const DEFAULT_HEAT_FPS: u8 = 10;
/// Niveles admitidos en la escala del mapa de calor.
pub const MIN_HEAT_LEVELS: usize = 2;
pub const MAX_HEAT_LEVELS: usize = 8;
/// KPS máximo de un nivel (un valor mayor no tiene sentido y evita números absurdos).
pub const MAX_HEAT_KPS: u32 = 1000;
/// Longitud máxima de una ruta o nombre de ejecutable guardado.
const MAX_TEXT: usize = 1024;

/// Gráfica pequeña con el KPS total de los últimos segundos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveGraph {
    pub enabled: bool,
    pub seconds: u32,
}

impl Default for LiveGraph {
    fn default() -> Self {
        LiveGraph {
            enabled: false,
            seconds: DEFAULT_GRAPH_SECONDS,
        }
    }
}

/// Mano asignada a una entrada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hand {
    Left,
    Right,
}

impl Hand {
    pub fn code(self) -> &'static str {
        match self {
            Hand::Left => "left",
            Hand::Right => "right",
        }
    }
    pub fn parse(code: &str) -> Option<Hand> {
        match code {
            "left" => Some(Hand::Left),
            "right" => Some(Hand::Right),
            _ => None,
        }
    }
}

/// Balance entre manos: qué mano usa cada entrada. Las entradas sin marca usan el reparto
/// «Default» ([`default_hand`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hands {
    pub show: bool,
    pub marks: Vec<(KeyId, Hand)>,
}

impl Hands {
    /// Marca elegida por el usuario (`None` = «Default»).
    pub fn mark(&self, key: KeyId) -> Option<Hand> {
        self.marks.iter().find(|(k, _)| *k == key).map(|&(_, h)| h)
    }

    /// Cambia la marca de una entrada (`None` vuelve a «Default»).
    pub fn set(&mut self, key: KeyId, hand: Option<Hand>) {
        self.marks.retain(|(k, _)| *k != key);
        if let Some(h) = hand {
            self.marks.push((key, h));
        }
    }

    /// Mano efectiva de `key` en `config`.
    pub fn hand_of(&self, config: &Config, key: KeyId) -> Hand {
        self.mark(key).unwrap_or_else(|| default_hand(config, key))
    }

    /// Porcentaje (0–100) de pulsaciones de la mano izquierda, a partir de los totales por
    /// entrada. `None` si no hay pulsaciones.
    pub fn left_percent(&self, config: &Config, totals: &[(KeyId, u64)]) -> Option<f64> {
        let (mut left, mut all) = (0u64, 0u64);
        for &(key, n) in totals {
            if !config.keys.contains(&key) {
                continue;
            }
            all += n;
            if self.hand_of(config, key) == Hand::Left {
                left += n;
            }
        }
        (all > 0).then_some(left as f64 * 100.0 / all as f64)
    }
}

/// Reparto recomendado («Default»): en cada línea de la distribución, la mitad izquierda de las
/// columnas es la mano izquierda y la otra mitad la derecha (con un número impar de columnas, la
/// del centro va a la derecha). Las entradas del ratón van siempre a la mano derecha.
pub fn default_hand(config: &Config, key: KeyId) -> Hand {
    if !key.is_keyboard() {
        return Hand::Right;
    }
    let mut start = 0;
    for &n in &config.lines {
        let line = &config.keys[start..(start + n).min(config.keys.len())];
        if let Some(i) = line.iter().position(|&k| k == key) {
            let col = |idx: usize| config.column_of(line[idx]).unwrap_or(idx);
            let width = (0..line.len()).map(col).max().map_or(1, |m| m + 1);
            return if col(i) * 2 < width - width % 2 {
                Hand::Left
            } else {
                Hand::Right
            };
        }
        start += n;
    }
    Hand::Right
}

/// Un nivel de la escala del mapa de calor: a partir de `kps` el color es `color` (entre dos
/// niveles se interpola).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeatLevel {
    pub kps: u32,
    pub color: u32,
}

/// Mapa de calor según el KPS en vivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heatmap {
    /// Colorea el número de cada entrada según su KPS.
    pub per_key: bool,
    /// Colorea la cifra grande según el KPS total.
    pub universal: bool,
    pub fps: u8,
    /// Ordenados por `kps`, sin repetidos; entre [`MIN_HEAT_LEVELS`] y [`MAX_HEAT_LEVELS`].
    pub levels: Vec<HeatLevel>,
}

impl Default for Heatmap {
    fn default() -> Self {
        Heatmap {
            per_key: false,
            universal: false,
            fps: DEFAULT_HEAT_FPS,
            levels: default_heat_levels(),
        }
    }
}

/// Escala predeterminada (editable): blanco → amarillo → naranja → rojo.
pub fn default_heat_levels() -> Vec<HeatLevel> {
    vec![
        HeatLevel {
            kps: 0,
            color: 0xF2F4F8,
        },
        HeatLevel {
            kps: 8,
            color: 0xFFD166,
        },
        HeatLevel {
            kps: 16,
            color: 0xFF7B3D,
        },
        HeatLevel {
            kps: 24,
            color: 0xE8175D,
        },
    ]
}

impl Heatmap {
    pub fn enabled(&self) -> bool {
        self.per_key || self.universal
    }

    /// Ordena los niveles, quita repetidos y acota el número y los valores.
    pub fn normalize(&mut self) {
        self.fps = self.fps.clamp(MIN_HEAT_FPS, MAX_HEAT_FPS);
        for l in &mut self.levels {
            l.kps = l.kps.min(MAX_HEAT_KPS);
            l.color &= 0xFF_FFFF;
        }
        self.levels.sort_by_key(|l| l.kps);
        self.levels.dedup_by_key(|l| l.kps);
        self.levels.truncate(MAX_HEAT_LEVELS);
        if self.levels.len() < MIN_HEAT_LEVELS {
            self.levels = default_heat_levels();
        }
    }

    /// Color para un KPS (con decimales: la transición es suave también en el tiempo).
    pub fn color_at(&self, kps: f64) -> u32 {
        heat_color(&self.levels, kps)
    }
}

/// Interpolación lineal por canal entre los dos niveles que rodean a `kps`.
pub fn heat_color(levels: &[HeatLevel], kps: f64) -> u32 {
    let Some(first) = levels.first() else {
        return 0xFFFFFF;
    };
    if !kps.is_finite() || kps <= f64::from(first.kps) {
        return first.color;
    }
    for w in levels.windows(2) {
        let (a, b) = (w[0], w[1]);
        if kps <= f64::from(b.kps) {
            let span = f64::from(b.kps - a.kps).max(1e-9);
            let t = ((kps - f64::from(a.kps)) / span).clamp(0.0, 1.0);
            return mix(a.color, b.color, t);
        }
    }
    levels.last().map_or(first.color, |l| l.color)
}

/// Mezcla dos colores 0xRRGGBB (`t` = 0 → `a`, 1 → `b`).
pub fn mix(a: u32, b: u32, t: f64) -> u32 {
    let ch = |shift: u32| {
        let (x, y) = (
            f64::from((a >> shift) & 0xFF),
            f64::from((b >> shift) & 0xFF),
        );
        ((x + (y - x) * t).round().clamp(0.0, 255.0) as u32) << shift
    };
    ch(16) | ch(8) | ch(0)
}

/// Valor que se acerca al objetivo de forma suave (para que los colores pasen por los tonos
/// intermedios aunque el KPS salte de golpe). `dt` y `tau` en segundos.
pub fn ease(current: f64, target: f64, dt: f64, tau: f64) -> f64 {
    if !current.is_finite() || tau <= 0.0 {
        return target;
    }
    let k = 1.0 - (-dt.max(0.0) / tau).exp();
    let next = current + (target - current) * k;
    if (next - target).abs() < 0.01 {
        target
    } else {
        next
    }
}

/// Aviso al superar el récord de KPS.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordAlert {
    pub flash: bool,
    pub sound: bool,
    /// Archivo `.wav` u `.ogg` elegido por el usuario (vacío = ninguno).
    pub sound_path: String,
}

impl RecordAlert {
    pub fn enabled(&self) -> bool {
        self.flash || (self.sound && !self.sound_path.is_empty())
    }
}

/// Imágenes del perfil (los archivos están en la carpeta de recursos del preset).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Images {
    /// Usar la imagen o vídeo de fondo (la propia del perfil o, si no tiene, la universal).
    pub background: bool,
    /// Usar las imágenes por entrada.
    pub cells: bool,
}

/// Funciones 2.0.0 de un perfil.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Features {
    pub tapping: TapSettings,
    pub live_graph: LiveGraph,
    /// Duración de la última pulsación de cada entrada, en su celda.
    pub hold_time: bool,
    pub hands: Hands,
    pub heatmap: Heatmap,
    pub record_alert: RecordAlert,
    /// Atajo global opcional para reiniciar la sesión.
    pub reset_hotkey: Option<Hotkey>,
    /// Ejecutable (solo el nombre, p. ej. `osu!.exe`) que activa este perfil automáticamente.
    pub auto_exe: String,
    pub images: Images,
}

// Los valores con decimales (factor BPM) nunca son NaN tras `normalize`.
impl Eq for Features {}

impl Features {
    pub fn normalize(&mut self) {
        self.tapping.normalize();
        self.live_graph.seconds = self
            .live_graph
            .seconds
            .clamp(MIN_GRAPH_SECONDS, MAX_GRAPH_SECONDS);
        self.heatmap.normalize();
        self.hands.marks.dedup_by_key(|(k, _)| *k);
        if self.reset_hotkey.is_some_and(|h| !h.is_valid()) {
            self.reset_hotkey = None;
        }
        self.auto_exe = clean_exe(&self.auto_exe);
        if self.record_alert.sound_path.len() > MAX_TEXT {
            self.record_alert.sound_path.clear();
        }
    }
}

/// Nombre de ejecutable guardado: solo el nombre del archivo, sin espacios alrededor.
pub fn clean_exe(text: &str) -> String {
    let t = text.trim().trim_matches('"');
    let name = t.rsplit(['\\', '/']).next().unwrap_or(t).trim();
    if name.len() > 260 {
        String::new()
    } else {
        name.to_owned()
    }
}

/// `true` si el ejecutable en primer plano (`exe`, ruta o nombre) es el asociado `wanted`.
pub fn exe_matches(wanted: &str, exe: &str) -> bool {
    !wanted.is_empty() && clean_exe(exe).eq_ignore_ascii_case(wanted)
}

// ---------------------------------------------------------------------------------------------
// Duración de la pulsación
// ---------------------------------------------------------------------------------------------

/// Hasta 999 ms en milisegundos («250ms»); desde 1000 ms en segundos con 2 decimales como
/// máximo, sin ceros sobrantes («1.05s», «2.5s», «3s»).
pub fn format_hold(ms: u64) -> String {
    if ms < 1000 {
        return format!("{ms}ms");
    }
    let hundredths = (ms + 5) / 10; // redondeo a centésimas
    let (s, frac) = (hundredths / 100, hundredths % 100);
    match frac {
        0 => format!("{s}s"),
        f if f % 10 == 0 => format!("{s}.{}s", f / 10),
        f => format!("{s}.{f:02}s"),
    }
}

// ---------------------------------------------------------------------------------------------
// Temas de color
// ---------------------------------------------------------------------------------------------

/// Tema predefinido: fondo, texto, acento y escala del mapa de calor. Al aplicarlo se copian los
/// colores al perfil, donde siguen siendo editables.
pub struct Theme {
    pub id: &'static str,
    pub background: u32,
    pub text: u32,
    pub accent: u32,
    pub heat: [u32; 4],
}

pub const THEMES: [Theme; 6] = [
    Theme {
        id: "default",
        background: 0x16181D,
        text: 0xF2F4F8,
        accent: 0xFF66AA,
        heat: [0xF2F4F8, 0xFFD166, 0xFF7B3D, 0xE8175D],
    },
    Theme {
        id: "midnight",
        background: 0x0B1020,
        text: 0xDCE6FF,
        accent: 0x4C8DFF,
        heat: [0xDCE6FF, 0x7FD1FF, 0x4C8DFF, 0xB15CFF],
    },
    Theme {
        id: "forest",
        background: 0x10201A,
        text: 0xE6F4EA,
        accent: 0x3DDC84,
        heat: [0xE6F4EA, 0xB8F28C, 0xF2D04B, 0xF2763B],
    },
    Theme {
        id: "sunset",
        background: 0x2A1420,
        text: 0xFFEDE1,
        accent: 0xFF8A3D,
        heat: [0xFFEDE1, 0xFFC46B, 0xFF8A3D, 0xFF3D6E],
    },
    Theme {
        id: "mono",
        background: 0x111111,
        text: 0xEEEEEE,
        accent: 0xBBBBBB,
        heat: [0x777777, 0xAAAAAA, 0xDDDDDD, 0xFFFFFF],
    },
    Theme {
        id: "light",
        background: 0xF4F5F7,
        text: 0x1E2128,
        accent: 0xE0457B,
        heat: [0x1E2128, 0x2F7DE1, 0xE08A1E, 0xD62839],
    },
];

/// Aplica un tema a la configuración (colores y escala del mapa de calor, conservando los
/// umbrales de KPS que ya tenga).
pub fn apply_theme(config: &mut Config, theme: &Theme) {
    config.background_color = theme.background;
    config.text_color = theme.text;
    config.accent_color = theme.accent;
    let levels = &mut config.features.heatmap.levels;
    let defaults = default_heat_levels();
    for (i, &color) in theme.heat.iter().enumerate() {
        if let Some(l) = levels.get_mut(i) {
            l.color = color;
        } else if levels.len() < MAX_HEAT_LEVELS {
            let after = levels.last().map_or(0, |l| l.kps + 1);
            levels.push(HeatLevel {
                kps: defaults[i].kps.max(after),
                color,
            });
        }
    }
    config.features.heatmap.normalize();
}

// ---------------------------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------------------------

fn color_text(c: u32) -> String {
    crate::color::to_hex(c)
}

/// `configuration.features` del preset.
pub fn to_json(f: &Features) -> Value {
    let t = &f.tapping;
    json!({
        "tapping": {
            "seconds": t.seconds,
            "bpm_factor": t.bpm_factor,
            "bpm_decimals": t.bpm_decimals,
            "consistency": t.consistency.code(),
        },
        "live_graph": { "enabled": f.live_graph.enabled, "seconds": f.live_graph.seconds },
        "hold_time": f.hold_time,
        "hands": {
            "show": f.hands.show,
            "marks": f.hands.marks.iter().map(|(k, h)| json!({
                "input": k.id_string(),
                "hand": h.code(),
            })).collect::<Vec<_>>(),
        },
        "heatmap": {
            "per_key": f.heatmap.per_key,
            "universal": f.heatmap.universal,
            "fps": f.heatmap.fps,
            "levels": f.heatmap.levels.iter().map(|l| json!({
                "kps": l.kps,
                "color": color_text(l.color),
            })).collect::<Vec<_>>(),
        },
        "record_alert": {
            "flash": f.record_alert.flash,
            "sound": f.record_alert.sound,
            "sound_file": f.record_alert.sound_path,
        },
        "reset_hotkey": f.reset_hotkey.map_or(Value::Null, |h| json!({ "vk": h.vk, "mods": h.mods })),
        "auto_switch_exe": f.auto_exe,
        "images": { "background": f.images.background, "cells": f.images.cells },
    })
}

fn get_bool(m: &Map<String, Value>, k: &str, d: bool, bad: &mut Vec<String>) -> bool {
    match m.get(k) {
        None => d,
        Some(v) => v.as_bool().unwrap_or_else(|| {
            bad.push(k.to_owned());
            d
        }),
    }
}

fn get_u64(m: &Map<String, Value>, k: &str, bad: &mut Vec<String>) -> Option<u64> {
    let v = m.get(k)?;
    let n = v.as_u64();
    if n.is_none() {
        bad.push(k.to_owned());
    }
    n
}

fn get_text(m: &Map<String, Value>, k: &str, bad: &mut Vec<String>) -> String {
    match m.get(k) {
        None => String::new(),
        Some(Value::String(s)) if s.len() <= MAX_TEXT => s.clone(),
        Some(_) => {
            bad.push(k.to_owned());
            String::new()
        }
    }
}

fn object<'a>(
    m: &'a Map<String, Value>,
    k: &str,
    bad: &mut Vec<String>,
) -> Option<&'a Map<String, Value>> {
    match m.get(k) {
        None => None,
        Some(Value::Object(o)) => Some(o),
        Some(_) => {
            bad.push(k.to_owned());
            None
        }
    }
}

/// Lee `configuration.features`. Devuelve también los nombres de los campos inválidos (que se
/// sustituyen por su valor predeterminado). `parse_key` lee el id de una entrada.
pub fn from_json(
    v: Option<&Value>,
    parse_key: impl Fn(&Value) -> Option<KeyId>,
) -> (Features, Vec<String>) {
    let mut f = Features::default();
    let mut bad = Vec::new();
    let root = match v {
        None | Some(Value::Null) => return (f, bad),
        Some(Value::Object(o)) => o,
        Some(_) => return (f, vec!["features".into()]),
    };
    if let Some(t) = object(root, "tapping", &mut bad) {
        if let Some(n) = get_u64(t, "seconds", &mut bad) {
            f.tapping.seconds = u32::try_from(n).unwrap_or(u32::MAX);
        }
        if let Some(x) = t.get("bpm_factor") {
            match x.as_f64() {
                Some(x) => f.tapping.bpm_factor = x,
                None => bad.push("tapping.bpm_factor".into()),
            }
        }
        if let Some(n) = get_u64(t, "bpm_decimals", &mut bad) {
            f.tapping.bpm_decimals = u8::try_from(n).unwrap_or(u8::MAX);
        }
        if let Some(c) = t.get("consistency") {
            match c.as_str().and_then(Consistency::parse) {
                Some(c) => f.tapping.consistency = c,
                None => bad.push("tapping.consistency".into()),
            }
        }
    }
    if let Some(g) = object(root, "live_graph", &mut bad) {
        f.live_graph.enabled = get_bool(g, "enabled", false, &mut bad);
        if let Some(n) = get_u64(g, "seconds", &mut bad) {
            f.live_graph.seconds = u32::try_from(n).unwrap_or(u32::MAX);
        }
    }
    f.hold_time = get_bool(root, "hold_time", false, &mut bad);
    if let Some(h) = object(root, "hands", &mut bad) {
        f.hands.show = get_bool(h, "show", false, &mut bad);
        if let Some(items) = h.get("marks").and_then(Value::as_array) {
            for item in items.iter().take(crate::preset::MAX_LIST_ITEMS) {
                let key = item.get("input").and_then(&parse_key);
                let hand = item
                    .get("hand")
                    .and_then(Value::as_str)
                    .and_then(Hand::parse);
                match key.zip(hand) {
                    Some((k, h)) if f.hands.mark(k).is_none() => f.hands.marks.push((k, h)),
                    Some(_) => {}
                    None => bad.push("hands.marks".into()),
                }
            }
        }
    }
    if let Some(h) = object(root, "heatmap", &mut bad) {
        f.heatmap.per_key = get_bool(h, "per_key", false, &mut bad);
        f.heatmap.universal = get_bool(h, "universal", false, &mut bad);
        if let Some(n) = get_u64(h, "fps", &mut bad) {
            f.heatmap.fps = u8::try_from(n).unwrap_or(u8::MAX);
        }
        if let Some(items) = h.get("levels").and_then(Value::as_array) {
            let levels: Vec<HeatLevel> = items
                .iter()
                .take(crate::preset::MAX_LIST_ITEMS)
                .filter_map(|l| {
                    let kps = u32::try_from(l.get("kps")?.as_u64()?).ok()?;
                    let color = crate::color::parse_hex(l.get("color")?.as_str()?)?;
                    Some(HeatLevel { kps, color })
                })
                .collect();
            if levels.len() != items.len() {
                bad.push("heatmap.levels".into());
            }
            if levels.len() >= MIN_HEAT_LEVELS {
                f.heatmap.levels = levels;
            }
        }
    }
    if let Some(a) = object(root, "record_alert", &mut bad) {
        f.record_alert.flash = get_bool(a, "flash", false, &mut bad);
        f.record_alert.sound = get_bool(a, "sound", false, &mut bad);
        f.record_alert.sound_path = get_text(a, "sound_file", &mut bad);
    }
    match root.get("reset_hotkey") {
        None | Some(Value::Null) => {}
        Some(v) => {
            let hk = (|| {
                let vk = u16::try_from(v.get("vk")?.as_u64()?).ok()?;
                let mods = u32::try_from(v.get("mods")?.as_u64()?).ok()?;
                Some(Hotkey { vk, mods }).filter(|h| h.is_valid())
            })();
            if hk.is_none() {
                bad.push("reset_hotkey".into());
            }
            f.reset_hotkey = hk;
        }
    }
    f.auto_exe = get_text(root, "auto_switch_exe", &mut bad);
    if let Some(i) = object(root, "images", &mut bad) {
        f.images.background = get_bool(i, "background", false, &mut bad);
        f.images.cells = get_bool(i, "cells", false, &mut bad);
    }
    f.normalize();
    (f, bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_time_uses_ms_then_seconds_with_two_decimals() {
        assert_eq!(format_hold(0), "0ms");
        assert_eq!(format_hold(250), "250ms");
        assert_eq!(format_hold(999), "999ms");
        assert_eq!(format_hold(1000), "1s");
        assert_eq!(format_hold(1050), "1.05s");
        assert_eq!(format_hold(1500), "1.5s");
        assert_eq!(format_hold(2004), "2s");
        assert_eq!(format_hold(2996), "3s");
        assert_eq!(format_hold(61_234), "61.23s");
    }

    #[test]
    fn heat_colors_interpolate_between_levels() {
        let levels = vec![
            HeatLevel {
                kps: 0,
                color: 0x000000,
            },
            HeatLevel {
                kps: 10,
                color: 0xFF0000,
            },
            HeatLevel {
                kps: 20,
                color: 0xFFFFFF,
            },
        ];
        assert_eq!(heat_color(&levels, -1.0), 0x000000);
        assert_eq!(heat_color(&levels, 0.0), 0x000000);
        assert_eq!(heat_color(&levels, 5.0), 0x800000);
        assert_eq!(heat_color(&levels, 10.0), 0xFF0000);
        assert_eq!(heat_color(&levels, 15.0), 0xFF8080);
        assert_eq!(heat_color(&levels, 40.0), 0xFFFFFF);
        assert_eq!(heat_color(&levels, f64::NAN), 0x000000);
    }

    #[test]
    fn easing_passes_through_intermediate_values() {
        let mut v = 0.0;
        let mut seen = Vec::new();
        for _ in 0..10 {
            v = ease(v, 40.0, 0.1, 0.15);
            seen.push(v);
        }
        assert!(seen[0] > 0.0 && seen[0] < 40.0, "{seen:?}");
        assert!(seen.windows(2).all(|w| w[1] >= w[0]));
        assert_eq!(ease(39.995, 40.0, 0.1, 0.15), 40.0);
        assert_eq!(ease(f64::NAN, 3.0, 0.1, 0.15), 3.0);
    }

    #[test]
    fn heatmap_levels_are_sorted_deduplicated_and_bounded() {
        let mut h = Heatmap {
            levels: vec![
                HeatLevel {
                    kps: 30,
                    color: 0x1,
                },
                HeatLevel { kps: 0, color: 0x2 },
                HeatLevel {
                    kps: 30,
                    color: 0x3,
                },
                HeatLevel {
                    kps: 5000,
                    color: 0xFF00_0000,
                },
            ],
            fps: 99,
            ..Heatmap::default()
        };
        h.normalize();
        assert_eq!(h.fps, MAX_HEAT_FPS);
        assert_eq!(
            h.levels.iter().map(|l| l.kps).collect::<Vec<_>>(),
            [0, 30, MAX_HEAT_KPS]
        );
        assert_eq!(h.levels[2].color, 0);
        h.levels.truncate(1);
        h.normalize();
        assert_eq!(
            h.levels,
            default_heat_levels(),
            "con menos de 2 niveles vuelve a los predeterminados"
        );
    }

    fn config_with(keys: &[KeyId], lines: &[usize]) -> Config {
        let mut c = Config {
            keys: keys.to_vec(),
            lines: lines.to_vec(),
            columns: Vec::new(),
            ..Config::default()
        };
        let mut start = 0;
        for &n in lines {
            for (i, &k) in keys[start..start + n].iter().enumerate() {
                c.columns.push((k, i));
            }
            start += n;
        }
        c.tabs[0].lines = lines.len();
        c
    }

    #[test]
    fn default_hands_split_each_line_in_halves() {
        let k = |c: u16| KeyId::from_code(c).unwrap();
        let keys: Vec<KeyId> = (0x10..0x14).map(k).collect(); // Q W E R
        let c = config_with(&keys, &[4]);
        let hands: Vec<Hand> = keys.iter().map(|&x| default_hand(&c, x)).collect();
        assert_eq!(hands, [Hand::Left, Hand::Left, Hand::Right, Hand::Right]);
        let c = config_with(&keys[..3], &[3]);
        let hands: Vec<Hand> = keys[..3].iter().map(|&x| default_hand(&c, x)).collect();
        assert_eq!(
            hands,
            [Hand::Left, Hand::Right, Hand::Right],
            "la central, a la derecha"
        );
        assert_eq!(
            default_hand(&c, KeyId::mouse_button(1).unwrap()),
            Hand::Right
        );
    }

    #[test]
    fn hand_balance_uses_marks_and_defaults() {
        let c = config_with(&[KeyId::Z, KeyId::X], &[2]);
        let mut hands = Hands::default();
        let totals = [
            (KeyId::Z, 30),
            (KeyId::X, 10),
            (KeyId::mouse_button(1).unwrap(), 999),
        ];
        assert_eq!(
            hands.left_percent(&c, &totals),
            Some(75.0),
            "las entradas que no están no cuentan"
        );
        hands.set(KeyId::Z, Some(Hand::Right));
        assert_eq!(hands.left_percent(&c, &totals), Some(0.0));
        hands.set(KeyId::X, Some(Hand::Left));
        assert_eq!(hands.left_percent(&c, &totals), Some(25.0));
        hands.set(KeyId::Z, None);
        assert_eq!(hands.mark(KeyId::Z), None);
        assert_eq!(hands.left_percent(&c, &[]), None);
    }

    #[test]
    fn executable_names_match_without_path_or_case() {
        assert_eq!(clean_exe(r#" "C:\Games\osu!\osu!.exe" "#), "osu!.exe");
        assert!(exe_matches("osu!.exe", r"C:\Games\osu!\OSU!.EXE"));
        assert!(!exe_matches("osu!.exe", "osu.exe"));
        assert!(!exe_matches("", "osu!.exe"));
    }

    #[test]
    fn features_roundtrip_and_old_profiles_get_defaults() {
        let (f, bad) = from_json(None, crate::preset::parse_key_value);
        assert_eq!(f, Features::default());
        assert!(bad.is_empty());
        let mut f = Features::default();
        f.tapping.seconds = 30;
        f.tapping.bpm_factor = 7.5;
        f.tapping.bpm_decimals = 3;
        f.tapping.consistency = Consistency::UnstableRate;
        f.live_graph = LiveGraph {
            enabled: true,
            seconds: 12,
        };
        f.hold_time = true;
        f.hands.show = true;
        f.hands.set(KeyId::Z, Some(Hand::Left));
        f.heatmap.per_key = true;
        f.heatmap.levels[1].color = 0x123456;
        f.record_alert = RecordAlert {
            flash: true,
            sound: true,
            sound_path: "C:\\a b\\r.wav".into(),
        };
        f.reset_hotkey = Some(Hotkey {
            vk: 0x52,
            mods: crate::config::MOD_CONTROL,
        });
        f.auto_exe = "osu!.exe".into();
        f.images = Images {
            background: true,
            cells: true,
        };
        let text = serde_json::to_string(&to_json(&f)).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let (back, bad) = from_json(Some(&v), crate::preset::parse_key_value);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(back, f);
    }

    #[test]
    fn invalid_feature_fields_fall_back_one_by_one() {
        let v: Value = serde_json::from_str(
            r##"{"tapping":{"seconds":0,"bpm_factor":"x","bpm_decimals":9},
                "live_graph":{"enabled":true,"seconds":99},
                "hold_time":"yes",
                "heatmap":{"levels":[{"kps":1,"color":"#zz"}]},
                "reset_hotkey":{"vk":65,"mods":0},
                "auto_switch_exe":"C:\\x\\game.exe"}"##,
        )
        .unwrap();
        let (f, bad) = from_json(Some(&v), crate::preset::parse_key_value);
        assert_eq!(f.tapping.seconds, crate::tapping::MIN_SECONDS);
        assert_eq!(f.tapping.bpm_factor, crate::tapping::DEFAULT_BPM_FACTOR);
        assert_eq!(f.tapping.bpm_decimals, crate::tapping::MAX_BPM_DECIMALS);
        assert!(f.live_graph.enabled);
        assert_eq!(f.live_graph.seconds, MAX_GRAPH_SECONDS);
        assert!(!f.hold_time);
        assert_eq!(f.heatmap.levels, default_heat_levels());
        assert_eq!(
            f.reset_hotkey, None,
            "una letra sin modificadores se la quitaría al juego"
        );
        assert_eq!(f.auto_exe, "game.exe");
        for k in [
            "tapping.bpm_factor",
            "hold_time",
            "heatmap.levels",
            "reset_hotkey",
        ] {
            assert!(bad.iter().any(|b| b == k), "{k} en {bad:?}");
        }
    }

    #[test]
    fn themes_copy_colors_and_keep_heat_thresholds() {
        let mut c = Config::default();
        c.features.heatmap.levels[1].kps = 11;
        apply_theme(&mut c, &THEMES[1]);
        assert_eq!(c.background_color, THEMES[1].background);
        assert_eq!(c.features.heatmap.levels[1].kps, 11);
        assert_eq!(c.features.heatmap.levels[1].color, THEMES[1].heat[1]);
        let ids: Vec<&str> = THEMES.iter().map(|t| t.id).collect();
        let mut unique = ids.clone();
        unique.dedup();
        assert_eq!(ids, unique);
    }
}
