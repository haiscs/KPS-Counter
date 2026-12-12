//! Configuración persistente.
//!
//! Formato de texto `clave = valor` (estilo INI) analizado a mano: evita depender de serde/toml
//! y es fácil de editar. El análisis es tolerante: un valor inválido se sustituye por el valor
//! predeterminado de ese campo, sin descartar el resto del archivo.
//!
//! Solo se guardan los scan codes de las teclas elegidas para el contador, nunca texto escrito.

use crate::engine::MAX_KEYS;
use crate::keys::KeyId;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Modificadores de `RegisterHotKey`.
pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;

pub const MIN_OPACITY: u8 = 20;
pub const MAX_OPACITY: u8 = 100;

/// Atajo global para ocultar/mostrar la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub vk: u16,
    pub mods: u32,
}

impl Hotkey {
    /// Ctrl+Shift+K.
    pub const DEFAULT: Hotkey = Hotkey {
        vk: 0x4B,
        mods: MOD_CONTROL | MOD_SHIFT,
    };

    /// Un atajo sin modificadores solo se acepta con F1–F24: con cualquier otra tecla,
    /// `RegisterHotKey` la «robaría» al juego.
    pub fn is_valid(self) -> bool {
        let vk_ok = (1..=0xFE).contains(&self.vk) && !is_modifier_vk(self.vk);
        let mods_ok = self.mods & !(MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_WIN) == 0;
        let safe = self.mods != 0 || (0x70..=0x87).contains(&self.vk);
        vk_ok && mods_ok && safe
    }
}

/// VK de Shift, Ctrl, Alt y Windows (genéricos e izquierdo/derecho).
pub fn is_modifier_vk(vk: u16) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

/// Posición y tamaño de la ventana (coordenadas de pantalla, píxeles físicos).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl WindowGeometry {
    pub fn is_plausible(&self) -> bool {
        (80..=16384).contains(&self.width)
            && (40..=16384).contains(&self.height)
            && (-32768..=32768).contains(&self.x)
            && (-32768..=32768).contains(&self.y)
    }
}

/// Intervalo máximo de autoguardado: 59 min 59 s 999 ms.
pub const MAX_AUTOSAVE_INTERVAL_MS: u32 = 3_599_999;
/// Intervalo mínimo de autoguardado (un intervalo de 0 ms no tiene sentido).
pub const MIN_AUTOSAVE_INTERVAL_MS: u32 = 1;
/// Decimales admitidos en la visualización del KPS.
pub const MIN_KPS_DECIMALS: u8 = 1;
pub const MAX_KPS_DECIMALS: u8 = 3;

/// Modalidad de autoguardado de las estadísticas del preset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AutosaveMode {
    /// Solo los guardados que ya existían (al abrir, al cambiar algo, cada 30 s si hubo
    /// pulsaciones, al cambiar de preset y al cerrar).
    #[default]
    Off,
    /// Cada `interval_ms` milisegundos (si hubo cambios desde el último guardado).
    Interval,
    /// Una solicitud de guardado por cada pulsación contabilizada, en orden.
    PerPress,
}

impl AutosaveMode {
    pub fn as_str(self) -> &'static str {
        match self {
            AutosaveMode::Off => "off",
            AutosaveMode::Interval => "interval",
            AutosaveMode::PerPress => "per_press",
        }
    }

    pub fn parse(s: &str) -> Option<AutosaveMode> {
        match s {
            "off" => Some(AutosaveMode::Off),
            "interval" => Some(AutosaveMode::Interval),
            "per_press" => Some(AutosaveMode::PerPress),
            _ => None,
        }
    }
}

/// Unidad con la que el usuario expresa el intervalo (solo afecta a cómo se muestra: el valor
/// se guarda siempre en milisegundos).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IntervalUnit {
    Ms,
    #[default]
    S,
    Min,
}

impl IntervalUnit {
    pub const ALL: [IntervalUnit; 3] = [IntervalUnit::Ms, IntervalUnit::S, IntervalUnit::Min];

    pub fn as_str(self) -> &'static str {
        match self {
            IntervalUnit::Ms => "ms",
            IntervalUnit::S => "s",
            IntervalUnit::Min => "min",
        }
    }

    pub fn parse(s: &str) -> Option<IntervalUnit> {
        IntervalUnit::ALL.into_iter().find(|u| u.as_str() == s)
    }

    pub fn millis(self) -> u64 {
        match self {
            IntervalUnit::Ms => 1,
            IntervalUnit::S => 1_000,
            IntervalUnit::Min => 60_000,
        }
    }
}

/// Convierte un valor introducido por el usuario a milisegundos y lo valida
/// ([`MIN_AUTOSAVE_INTERVAL_MS`]..=[`MAX_AUTOSAVE_INTERVAL_MS`]).
pub fn interval_to_ms(value: u64, unit: IntervalUnit) -> Result<u32, String> {
    let ms = value.saturating_mul(unit.millis());
    if ms < u64::from(MIN_AUTOSAVE_INTERVAL_MS) {
        return Err(crate::i18n::tr(crate::i18n::T::IntervalZero).to_owned());
    }
    if ms > u64::from(MAX_AUTOSAVE_INTERVAL_MS) {
        return Err(crate::i18n::trf(
            crate::i18n::T::IntervalMax,
            &[&MAX_AUTOSAVE_INTERVAL_MS],
        ));
    }
    Ok(ms as u32)
}

/// Texto legible de un intervalo («250 ms», «1 min 30 s», «59 min 59 s 999 ms»).
pub fn format_interval(ms: u32) -> String {
    let (min, s, rest) = (ms / 60_000, ms / 1000 % 60, ms % 1000);
    let mut parts = Vec::new();
    if min > 0 {
        parts.push(format!("{min} min"));
    }
    if s > 0 {
        parts.push(format!("{s} s"));
    }
    if rest > 0 || parts.is_empty() {
        parts.push(format!("{rest} ms"));
    }
    parts.join(" ")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Autosave {
    pub mode: AutosaveMode,
    /// Intervalo en milisegundos (unidad interna única), usado en el modo `Interval`.
    pub interval_ms: u32,
    /// Unidad preferida para mostrar y editar el intervalo.
    pub unit: IntervalUnit,
}

impl Default for Autosave {
    fn default() -> Self {
        Autosave {
            mode: AutosaveMode::Off,
            interval_ms: 1_000,
            unit: IntervalUnit::S,
        }
    }
}

impl Autosave {
    pub fn interval_is_valid(ms: u32) -> bool {
        (MIN_AUTOSAVE_INTERVAL_MS..=MAX_AUTOSAVE_INTERVAL_MS).contains(&ms)
    }
}

/// Visualización del KPS con decimales (estimación fraccionaria, ver
/// [`crate::engine::fractional_kps`]) actualizada a 1000 Hz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KpsDisplay {
    pub decimals_enabled: bool,
    pub decimals: u8,
}

impl Default for KpsDisplay {
    fn default() -> Self {
        KpsDisplay {
            decimals_enabled: false,
            decimals: 2,
        }
    }
}

/// Una pestaña: un tramo consecutivo de `lines` líneas de la distribución (ver [`crate::tabs`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabDef {
    /// Identidad estable (no cambia al renombrar ni al reordenar): enlaza la pestaña con su
    /// récord e historial en la memoria del preset.
    pub id: u32,
    /// Nombre elegido por el usuario (nunca se traduce).
    pub name: String,
    /// Número de líneas de la distribución que pertenecen a esta pestaña (0 = vacía).
    pub lines: usize,
}

/// Ámbito de las estadísticas mostradas en la cabecera.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StatsScope {
    /// Cada pestaña tiene su propio KPS, récord, total e historial (predeterminado).
    #[default]
    Independent,
    /// La cabecera muestra la actividad de toda la instancia (todas las pestañas juntas);
    /// cada entrada conserva su propio recuento.
    Shared,
}

impl StatsScope {
    pub fn as_str(self) -> &'static str {
        match self {
            StatsScope::Independent => "independent",
            StatsScope::Shared => "shared",
        }
    }

    pub fn parse(s: &str) -> Option<StatsScope> {
        match s {
            "independent" => Some(StatsScope::Independent),
            "shared" => Some(StatsScope::Shared),
            _ => None,
        }
    }
}

/// Nombre predeterminado de una pestaña nueva, en el idioma activo («Tab 2», «Pestaña 2»).
pub fn default_tab_name(n: usize) -> String {
    crate::i18n::trf(crate::i18n::T::TabDefaultName, &[&n])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Entradas monitorizadas (teclas, botones y rueda del ratón) de **todas** las pestañas, en
    /// orden de visualización (pestaña por pestaña). Una entrada aparece como mucho una vez.
    pub keys: Vec<KeyId>,
    /// Distribución visual: número de entradas de cada línea, en orden (ver [`crate::layout`]).
    /// Siempre coherente con `keys` y `tabs` tras [`Config::normalize`].
    pub lines: Vec<usize>,
    /// Columna de cada entrada dentro de su línea: permite huecos entre
    /// entradas. Va asociada a la entrada (no a su índice), así que sobrevive a cualquier
    /// reorganización; las entradas sin columna van justo después de la anterior de su línea.
    /// Siempre coherente con `keys` y `lines` tras [`Config::set_blocks`] (ver
    /// [`crate::layout::fit`]). En cuartos de casilla ([`crate::layout::UNIT`]).
    pub columns: Vec<(KeyId, usize)>,
    /// Tamaño de las entradas estiradas (las demás miden una casilla). Va asociado a la entrada,
    /// como la columna; siempre sin solapes tras [`Config::set_blocks`].
    pub spans: Vec<(KeyId, crate::layout::Span)>,
    /// Paso al organizar arrastrando: casilla entera, 1/2 o 1/4.
    pub spacing: crate::layout::Spacing,
    /// Pestañas, en orden; cada una agrupa un tramo consecutivo de `lines`. Al menos una.
    pub tabs: Vec<TabDef>,
    /// Pestaña visible.
    pub active_tab: usize,
    pub stats_scope: StatsScope,
    /// `false`: las líneas son filas (horizontal); `true`: son columnas (vertical).
    pub vertical: bool,
    pub compact: bool,
    pub borderless: bool,
    pub always_on_top: bool,
    pub transparent_background: bool,
    pub click_through: bool,
    /// Opacidad de la ventana en %, entre [`MIN_OPACITY`] y [`MAX_OPACITY`].
    pub opacity: u8,
    /// Colores en formato 0xRRGGBB.
    pub background_color: u32,
    pub text_color: u32,
    pub accent_color: u32,
    pub hotkey: Hotkey,
    pub window: Option<WindowGeometry>,
    /// `false`: la cabecera y las teclas muestran la memoria histórica del preset;
    /// `true`: muestran solo la sesión actual.
    pub show_session_stats: bool,
    /// Autoguardado de las estadísticas (desactivado por defecto).
    pub autosave: Autosave,
    /// KPS con decimales a 1000 Hz (desactivado por defecto).
    pub kps_display: KpsDisplay,
    /// Funciones de la 2.0.0 (todas desactivadas por defecto; ver [`crate::features`]).
    pub features: crate::features::Features,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            keys: Self::default_keys(),
            lines: vec![2],
            columns: Self::default_keys()
                .into_iter()
                .zip((0..).step_by(crate::layout::UNIT))
                .collect(),
            spans: Vec::new(),
            spacing: crate::layout::Spacing::Full,
            tabs: vec![TabDef {
                id: 1,
                name: default_tab_name(1),
                lines: 1,
            }],
            active_tab: 0,
            stats_scope: StatsScope::Independent,
            vertical: false,
            compact: false,
            borderless: false,
            always_on_top: true,
            transparent_background: false,
            click_through: false,
            opacity: 100,
            background_color: 0x16181D,
            text_color: 0xF2F4F8,
            accent_color: 0xFF66AA,
            hotkey: Hotkey::DEFAULT,
            window: None,
            show_session_stats: false,
            autosave: Autosave::default(),
            kps_display: KpsDisplay::default(),
            features: crate::features::Features::default(),
        }
    }
}

impl Config {
    /// Z y X, las teclas habituales de osu!.
    pub fn default_keys() -> Vec<KeyId> {
        vec![KeyId::Z, KeyId::X]
    }

    /// `%APPDATA%\KPS-Counter\config.ini`.
    pub fn default_path() -> Option<PathBuf> {
        let appdata = std::env::var_os("APPDATA")?;
        Some(
            PathBuf::from(appdata)
                .join("KPS-Counter")
                .join("config.ini"),
        )
    }

    /// Restablece las entradas predeterminadas: una sola pestaña (la primera, con su nombre e
    /// id) con Z y X en una fila.
    pub fn reset_inputs(&mut self) {
        self.keys = Self::default_keys();
        self.lines = vec![self.keys.len()];
        self.columns = self
            .keys
            .iter()
            .copied()
            .zip((0..).step_by(crate::layout::UNIT))
            .collect();
        self.spans.clear();
        self.tabs.truncate(1);
        if self.tabs.is_empty() {
            self.tabs = Config::default().tabs;
        }
        self.tabs[0].lines = 1;
        self.active_tab = 0;
    }

    /// Elimina entradas duplicadas (en toda la instancia, entre todas las pestañas), limita la
    /// lista, hace coherentes la distribución y las pestañas y acota los valores numéricos.
    pub fn normalize(&mut self) {
        self.normalize_tabs();
        self.opacity = self.opacity.clamp(MIN_OPACITY, MAX_OPACITY);
        self.background_color &= 0xFF_FFFF;
        self.text_color &= 0xFF_FFFF;
        self.accent_color &= 0xFF_FFFF;
        if !self.hotkey.is_valid() {
            self.hotkey = Hotkey::DEFAULT;
        }
        if self.window.is_some_and(|w| !w.is_plausible()) {
            self.window = None;
        }
        if !Autosave::interval_is_valid(self.autosave.interval_ms) {
            self.autosave.interval_ms = Autosave::default().interval_ms;
        }
        self.kps_display.decimals = self
            .kps_display
            .decimals
            .clamp(MIN_KPS_DECIMALS, MAX_KPS_DECIMALS);
        self.features.normalize();
    }

    pub fn serialize(&self) -> String {
        let mut out = String::with_capacity(512);
        out.push_str("# KPS Counter: configuración\n");
        out.push_str("# Solo se guardan las teclas elegidas para el contador (scan codes).\n");
        out.push_str("version = 1\n");
        let keys: Vec<String> = self.keys.iter().map(|k| k.to_string()).collect();
        let _ = writeln!(out, "keys = {}", keys.join(", "));
        let lines: Vec<String> = self.lines.iter().map(usize::to_string).collect();
        let _ = writeln!(out, "lines = {}", lines.join(", "));
        let _ = writeln!(out, "vertical = {}", self.vertical);
        let _ = writeln!(out, "compact = {}", self.compact);
        let _ = writeln!(out, "borderless = {}", self.borderless);
        let _ = writeln!(out, "always_on_top = {}", self.always_on_top);
        let _ = writeln!(
            out,
            "transparent_background = {}",
            self.transparent_background
        );
        let _ = writeln!(out, "click_through = {}", self.click_through);
        let _ = writeln!(out, "opacity = {}", self.opacity);
        let _ = writeln!(out, "background_color = #{:06X}", self.background_color);
        let _ = writeln!(out, "text_color = #{:06X}", self.text_color);
        let _ = writeln!(out, "accent_color = #{:06X}", self.accent_color);
        let _ = writeln!(out, "hotkey_vk = 0x{:02X}", self.hotkey.vk);
        let _ = writeln!(out, "hotkey_mods = 0x{:X}", self.hotkey.mods);
        let _ = writeln!(out, "show_session_stats = {}", self.show_session_stats);
        let _ = writeln!(out, "autosave_mode = {}", self.autosave.mode.as_str());
        let _ = writeln!(out, "autosave_interval_ms = {}", self.autosave.interval_ms);
        let _ = writeln!(out, "autosave_unit = {}", self.autosave.unit.as_str());
        let _ = writeln!(
            out,
            "kps_decimals_enabled = {}",
            self.kps_display.decimals_enabled
        );
        let _ = writeln!(out, "kps_decimals = {}", self.kps_display.decimals);
        if let Some(w) = self.window {
            let _ = writeln!(out, "window = {}, {}, {}, {}", w.x, w.y, w.width, w.height);
        }
        out
    }

    /// Analiza el texto. Devuelve la configuración y la lista de avisos (líneas inválidas).
    pub fn parse(text: &str) -> (Config, Vec<String>) {
        let mut cfg = Config::default();
        let mut warnings = Vec::new();
        let mut hotkey = Hotkey::DEFAULT;
        let mut lines: Option<Vec<usize>> = None;
        for (n, raw_line) in text.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                warnings.push(format!("línea {}: falta «=»", n + 1));
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            let ok = match key.as_str() {
                "version" => true,
                "keys" => parse_keys(value)
                    .map(|k| {
                        cfg.lines = vec![k.len()];
                        cfg.keys = k;
                    })
                    .is_some(),
                "lines" => set(&mut lines, parse_lines(value).map(Some)),
                "vertical" => set(&mut cfg.vertical, parse_bool(value)),
                "compact" => set(&mut cfg.compact, parse_bool(value)),
                "borderless" => set(&mut cfg.borderless, parse_bool(value)),
                "always_on_top" => set(&mut cfg.always_on_top, parse_bool(value)),
                "transparent_background" => set(&mut cfg.transparent_background, parse_bool(value)),
                "click_through" => set(&mut cfg.click_through, parse_bool(value)),
                "show_session_stats" => set(&mut cfg.show_session_stats, parse_bool(value)),
                "opacity" => set(
                    &mut cfg.opacity,
                    value
                        .parse::<u8>()
                        .ok()
                        .filter(|v| (MIN_OPACITY..=MAX_OPACITY).contains(v)),
                ),
                "background_color" => set(&mut cfg.background_color, parse_color(value)),
                "text_color" => set(&mut cfg.text_color, parse_color(value)),
                "accent_color" => set(&mut cfg.accent_color, parse_color(value)),
                "hotkey_vk" => set(
                    &mut hotkey.vk,
                    parse_u32(value).and_then(|v| u16::try_from(v).ok()),
                ),
                "hotkey_mods" => set(&mut hotkey.mods, parse_u32(value)),
                "window" => set(&mut cfg.window, parse_geometry(value).map(Some)),
                "autosave_mode" => set(&mut cfg.autosave.mode, AutosaveMode::parse(value)),
                "autosave_interval_ms" => set(
                    &mut cfg.autosave.interval_ms,
                    value
                        .parse::<u32>()
                        .ok()
                        .filter(|&v| Autosave::interval_is_valid(v)),
                ),
                "autosave_unit" => set(&mut cfg.autosave.unit, IntervalUnit::parse(value)),
                "kps_decimals_enabled" => {
                    set(&mut cfg.kps_display.decimals_enabled, parse_bool(value))
                }
                "kps_decimals" => set(
                    &mut cfg.kps_display.decimals,
                    value
                        .parse::<u8>()
                        .ok()
                        .filter(|v| (MIN_KPS_DECIMALS..=MAX_KPS_DECIMALS).contains(v)),
                ),
                _ => {
                    warnings.push(format!("línea {}: clave desconocida «{key}»", n + 1));
                    continue;
                }
            };
            if !ok {
                warnings.push(format!("línea {}: valor inválido para «{key}»", n + 1));
            }
        }
        if hotkey.is_valid() {
            cfg.hotkey = hotkey;
        } else {
            warnings.push("atajo de teclado inválido; se usa Ctrl+Shift+K".to_owned());
        }
        if let Some(lines) = lines {
            cfg.lines = lines;
        }
        cfg.normalize();
        (cfg, warnings)
    }

    /// Carga la configuración. Si el archivo no existe se usan los valores predeterminados.
    /// El segundo valor es un aviso para el usuario si el archivo no pudo leerse completo.
    pub fn load(path: &Path) -> (Config, Option<String>) {
        match crate::preset::read_limited(path, crate::settings::MAX_SMALL_FILE_BYTES) {
            Ok(text) => {
                let (cfg, warnings) = Config::parse(&text);
                let warning = (!warnings.is_empty()).then(|| {
                    format!(
                        "Se ignoraron valores inválidos en {}:\n{}",
                        path.display(),
                        warnings.join("\n")
                    )
                });
                (cfg, warning)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (Config::default(), None),
            Err(e) => (
                Config::default(),
                Some(format!(
                    "No se pudo leer {}: {e}\nSe usará la configuración predeterminada.",
                    path.display()
                )),
            ),
        }
    }

    /// Guarda de forma atómica: escribe un archivo temporal y lo renombra sobre el definitivo,
    /// de modo que un cierre inesperado nunca deja un archivo a medias.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("ini.tmp");
        fs::write(&tmp, self.serialize())?;
        fs::rename(&tmp, path)
    }
}

fn set<T>(slot: &mut T, value: Option<T>) -> bool {
    match value {
        Some(v) => {
            *slot = v;
            true
        }
        None => false,
    }
}

fn parse_bool(s: &str) -> Option<bool> {
    match s.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" | "si" | "sí" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_u32(s: &str) -> Option<u32> {
    let s = s.trim();
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => s.parse().ok(),
    }
}

fn parse_color(s: &str) -> Option<u32> {
    let hex = s.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

fn parse_keys(s: &str) -> Option<Vec<KeyId>> {
    if s.is_empty() {
        return Some(Vec::new());
    }
    s.split(',')
        .map(|item| {
            parse_u32(item)
                .and_then(|v| u16::try_from(v).ok())
                .and_then(KeyId::from_code)
        })
        .collect()
}

fn parse_lines(s: &str) -> Option<Vec<usize>> {
    if s.is_empty() {
        return Some(Vec::new());
    }
    s.split(',')
        .map(|item| item.trim().parse::<usize>().ok().filter(|&n| n <= MAX_KEYS))
        .collect()
}

fn parse_geometry(s: &str) -> Option<WindowGeometry> {
    let mut parts = s.split(',').map(|p| p.trim().parse::<i32>());
    let mut next = || parts.next().and_then(Result::ok);
    let g = WindowGeometry {
        x: next()?,
        y: next()?,
        width: next()?,
        height: next()?,
    };
    (next().is_none() && g.is_plausible()).then_some(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn custom() -> Config {
        let mut c = Config {
            keys: vec![
                KeyId::from_code(0xE01C).unwrap(),
                KeyId::Z,
                KeyId::from_code(0x36).unwrap(),
                KeyId::mouse_button(4).unwrap(),
            ],
            lines: vec![1, 3],
            columns: Vec::new(),
            spans: Vec::new(),
            spacing: crate::layout::Spacing::Full,
            tabs: vec![TabDef {
                id: 1,
                name: default_tab_name(1),
                lines: 2,
            }],
            active_tab: 0,
            stats_scope: StatsScope::Independent,
            vertical: true,
            compact: true,
            borderless: true,
            always_on_top: false,
            transparent_background: true,
            click_through: true,
            opacity: 55,
            background_color: 0x010203,
            text_color: 0xABCDEF,
            accent_color: 0x00FF00,
            hotkey: Hotkey { vk: 0x77, mods: 0 },
            window: Some(WindowGeometry {
                x: -1200,
                y: 40,
                width: 300,
                height: 150,
            }),
            show_session_stats: true,
            autosave: Autosave {
                mode: AutosaveMode::Interval,
                interval_ms: MAX_AUTOSAVE_INTERVAL_MS,
                unit: IntervalUnit::Min,
            },
            kps_display: KpsDisplay {
                decimals_enabled: true,
                decimals: 3,
            },
            features: Default::default(),
        };
        c.normalize(); // columnas de cada entrada, como tras cargar
        c
    }

    #[test]
    fn new_options_are_off_by_default() {
        let d = Config::default();
        assert_eq!(d.autosave.mode, AutosaveMode::Off);
        assert!(!d.kps_display.decimals_enabled);
        assert_eq!(d.kps_display.decimals, 2);
    }

    #[test]
    fn interval_conversion_and_limits() {
        assert_eq!(interval_to_ms(250, IntervalUnit::Ms), Ok(250));
        assert_eq!(interval_to_ms(45, IntervalUnit::S), Ok(45_000));
        assert_eq!(interval_to_ms(59, IntervalUnit::Min), Ok(3_540_000));
        assert_eq!(interval_to_ms(3_599_999, IntervalUnit::Ms), Ok(3_599_999));
        assert!(interval_to_ms(3_600_000, IntervalUnit::Ms).is_err());
        assert!(interval_to_ms(3_600, IntervalUnit::S).is_err());
        assert!(interval_to_ms(60, IntervalUnit::Min).is_err());
        assert!(interval_to_ms(0, IntervalUnit::S).is_err());
        assert!(interval_to_ms(u64::MAX, IntervalUnit::Min).is_err());
        assert_eq!(format_interval(3_599_999), "59 min 59 s 999 ms");
        assert_eq!(format_interval(90_000), "1 min 30 s");
        assert_eq!(format_interval(1), "1 ms");
        // Valores fuera de rango en el archivo: se usa el predeterminado.
        let (cfg, w) = Config::parse("autosave_interval_ms = 3600000\nkps_decimals = 9\n");
        assert_eq!(w.len(), 2, "{w:?}");
        assert_eq!(cfg.autosave.interval_ms, 1_000);
        assert_eq!(cfg.kps_display.decimals, 2);
    }

    #[test]
    fn roundtrip_default_and_custom() {
        for cfg in [Config::default(), custom()] {
            let (parsed, warnings) = Config::parse(&cfg.serialize());
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(parsed, cfg);
        }
    }

    #[test]
    fn default_keys_are_z_and_x() {
        assert_eq!(Config::default().keys, vec![KeyId::Z, KeyId::X]);
    }

    #[test]
    fn invalid_values_fall_back_individually() {
        let text = "keys = 0x2C, zz\ncompact = maybe\nopacity = 5\nbackground_color = red\n\
                    accent_color = #123456\nhotkey_vk = 0x5A\nhotkey_mods = 0\nwindow = 1,2\n\
                    unknown = 1\nsin igual\n";
        let (cfg, warnings) = Config::parse(text);
        let d = Config::default();
        assert_eq!(cfg.keys, d.keys);
        assert_eq!(cfg.compact, d.compact);
        assert_eq!(cfg.opacity, d.opacity);
        assert_eq!(cfg.background_color, d.background_color);
        assert_eq!(cfg.accent_color, 0x123456);
        assert_eq!(
            cfg.hotkey,
            Hotkey::DEFAULT,
            "Z sin modificadores no es un atajo seguro"
        );
        assert_eq!(cfg.window, None);
        assert_eq!(warnings.len(), 8, "{warnings:?}");
    }

    #[test]
    fn empty_key_list_is_allowed() {
        let (cfg, warnings) = Config::parse("keys =\n");
        assert!(warnings.is_empty());
        assert!(cfg.keys.is_empty());
    }

    #[test]
    fn normalize_dedupes_and_clamps() {
        let mut cfg = Config {
            keys: vec![KeyId::Z, KeyId::X, KeyId::Z],
            ..Config::default()
        };
        cfg.keys
            .extend((1..=30u8).map(|s| KeyId::from_parts(s, true, false)));
        cfg.opacity = 0;
        cfg.normalize();
        assert_eq!(cfg.keys.len(), MAX_KEYS);
        assert_eq!(&cfg.keys[..2], &[KeyId::Z, KeyId::X]);
        assert_eq!(cfg.opacity, MIN_OPACITY);
    }

    #[test]
    fn add_and_remove_inputs_keep_the_layout_coherent() {
        let mb4 = KeyId::mouse_button(4).unwrap();
        let c = KeyId::from_code(0x2E).unwrap();
        let mut cfg = Config::default();
        assert!(cfg.add_input(mb4));
        assert!(!cfg.add_input(mb4), "sin duplicados");
        assert_eq!((cfg.keys.len(), cfg.lines.clone()), (3, vec![3]));
        cfg.lines = vec![1, 2]; // [Z] [X MB4]
        assert!(cfg.add_input(c));
        assert_eq!(
            cfg.lines,
            vec![1, 3],
            "se añade al final de la última línea"
        );
        assert!(cfg.remove_input(0));
        assert_eq!(
            (cfg.keys.clone(), cfg.lines.clone()),
            (vec![KeyId::X, mb4, c], vec![3])
        );
        assert!(!cfg.remove_input(9));
        cfg.reset_inputs();
        assert_eq!(
            (cfg.keys.clone(), cfg.lines.clone()),
            (vec![KeyId::Z, KeyId::X], vec![2])
        );
        let mut empty = Config {
            keys: Vec::new(),
            lines: Vec::new(),
            ..Config::default()
        };
        assert!(empty.add_input(mb4));
        assert_eq!(empty.lines, vec![1]);
    }

    #[test]
    fn normalize_repairs_inconsistent_layouts() {
        let mut cfg = Config {
            keys: vec![
                KeyId::Z,
                KeyId::X,
                KeyId::Z,
                KeyId::mouse_button(1).unwrap(),
            ],
            lines: vec![0, 1, 9],
            ..Config::default()
        };
        cfg.normalize();
        assert_eq!(
            cfg.keys,
            vec![KeyId::Z, KeyId::X, KeyId::mouse_button(1).unwrap()]
        );
        assert_eq!(cfg.lines, vec![1, 2]);
        let (parsed, warnings) = Config::parse("keys = 0x2C, 0xF104, 0xF201\nlines = 2, x\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(parsed.keys.len(), 3);
        assert_eq!(parsed.lines, vec![3], "líneas inválidas: una sola fila");
    }

    #[test]
    fn hotkey_validation() {
        assert!(Hotkey::DEFAULT.is_valid());
        assert!(Hotkey { vk: 0x7B, mods: 0 }.is_valid()); // F12
        assert!(!Hotkey { vk: 0x5A, mods: 0 }.is_valid()); // Z
        assert!(!Hotkey {
            vk: 0x10,
            mods: MOD_CONTROL
        }
        .is_valid()); // Shift no es tecla final
        assert!(!Hotkey {
            vk: 0x4B,
            mods: 0x4000
        }
        .is_valid());
    }

    #[test]
    fn save_and_load_from_disk() {
        let dir = std::env::temp_dir().join(format!("kps-counter-test-{}", std::process::id()));
        let path = dir.join("sub").join("config.ini");
        let _ = fs::remove_dir_all(&dir);

        let (missing, warning) = Config::load(&path);
        assert_eq!(missing, Config::default());
        assert!(warning.is_none());

        let cfg = custom();
        cfg.save(&path).unwrap();
        let (loaded, warning) = Config::load(&path);
        assert!(warning.is_none());
        assert_eq!(loaded, cfg);
        assert!(!path.with_extension("ini.tmp").exists());

        // Sobrescritura de un archivo existente.
        Config::default().save(&path).unwrap();
        assert_eq!(Config::load(&path).0, Config::default());

        fs::write(&path, "opacity = 999\n").unwrap();
        let (loaded, warning) = Config::load(&path);
        assert_eq!(loaded.opacity, 100);
        assert!(warning.is_some());
        fs::remove_dir_all(&dir).unwrap();
    }
}
