//! Presets: archivos JSON con preferencias (*configuration*) y memoria histórica (*memory*).
//!
//! Cada preset vive en `presets/config/<nombre>.json` y es independiente: su memoria solo se
//! modifica mientras ese preset está abierto.
//!
//! Integridad de los datos:
//! - `schema_version` en cada archivo. Un archivo de una versión más reciente nunca se abre ni se
//!   sobrescribe (se evita perder campos que esta versión no conoce).
//! - Validación campo a campo: un valor inválido se sustituye por su valor predeterminado y se
//!   avisa al usuario, sin descartar el resto del archivo (ni, sobre todo, la memoria).
//! - Escritura atómica: se escribe `<archivo>.tmp`, se fuerza a disco (`sync_all`), se copia la
//!   versión anterior a `<archivo>.bak` y se renombra el temporal sobre el definitivo
//!   (`MoveFileEx` con reemplazo, atómico en NTFS).
//! - Recuperación: si el archivo principal falta o está dañado se usa `.tmp` (si es válido) o
//!   `.bak`. Al abrir un preset recuperado, el archivo dañado se conserva renombrado
//!   (`.damaged-<fecha>`) en lugar de sobrescribirse.
//! - Migración: el antiguo `config.ini` se importa como preset sin modificarlo.
//!   Los presets del esquema 1 (solo teclado, en una fila) se leen sin pérdidas; al
//!   abrirlos por primera vez se guarda una copia del archivo original (`.schema1-<fecha>`)
//!   antes de reescribirlo con el esquema 2.
//!
//! Esquema 2: cada entrada monitorizada se guarda con su identificador
//! (`key:0x002C`, `mouse:MB4`, `mouse:SCROLL_UP`), su dispositivo, un nombre legible
//! (informativo) y su posición en la distribución (`line`, `position`). La memoria por entrada usa
//! los mismos identificadores.
//!
//! Esquema 3 (actual): pestañas. `configuration.tabs` (id estable y nombre),
//! `configuration.active_tab`, `configuration.stats_scope` y, en cada entrada, `tab` (la línea es
//! relativa a su pestaña); `memory.tabs` guarda el récord y el historial de cada pestaña. Un preset
//! anterior se lee con todas sus entradas en una única pestaña, con la misma distribución; al
//! abrirlo por primera vez se guarda una copia exacta del original (`.schema2-<fecha>`).

use crate::config::{
    Autosave, AutosaveMode, Config, Hotkey, IntervalUnit, StatsScope, TabDef, WindowGeometry,
    MAX_KPS_DECIMALS, MAX_OPACITY, MIN_KPS_DECIMALS, MIN_OPACITY,
};
use crate::i18n::{tr, trf, T};
use crate::keys::{Device, KeyId};
use crate::stats::{Ledger, PressRecord};
use serde_json::{json, Map, Value};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

/// Versión actual del esquema JSON.
pub const SCHEMA_VERSION: u64 = 3;

/// Nombre legible de una entrada para el campo informativo `label` (el programa lo establece al
/// arrancar con el nombre de Windows; sin él se usa un nombre neutro).
static LABELER: OnceLock<fn(KeyId) -> String> = OnceLock::new();

pub fn set_labeler(labeler: fn(KeyId) -> String) {
    let _ = LABELER.set(labeler);
}

fn label(key: KeyId) -> String {
    match LABELER.get() {
        Some(f) => f(key),
        None => key
            .mouse_label()
            .unwrap_or_else(|| format!("scan {:#06X}", key.code())),
    }
}

fn device_name(key: KeyId) -> &'static str {
    match key.device() {
        Device::Keyboard => "keyboard",
        Device::Mouse => "mouse",
    }
}
/// Sesiones que se conservan en el historial detallado (los totales no tienen límite). Evita que
/// el archivo crezca sin fin: 1000 sesiones ≈ 100 KB.
pub const MAX_HISTORY: usize = 1000;

// ---------------------------------------------------------------------------------------------
// Fechas (UTC, ISO-8601) sin dependencias
// ---------------------------------------------------------------------------------------------

/// Segundos desde la época Unix.
pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Algoritmo `days_from_civil` de Howard Hinnant (calendario gregoriano proléptico).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// (año, mes, día, hora, minuto, segundo) en UTC.
pub fn utc_parts(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400) as u32;
    (y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// `2026-12-01T18:20:45Z`.
pub fn format_utc(secs: i64) -> String {
    let (y, m, d, h, mi, s) = utc_parts(secs);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

pub fn parse_utc(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }
    let num = |from: usize, to: usize| -> Option<u32> {
        let part = s.get(from..to)?;
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let (y, m, d) = (i64::from(num(0, 4)?), num(5, 7)?, num(8, 10)?);
    let (h, mi, sec) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&m) || d == 0 || h > 23 || mi > 59 || sec > 59 {
        return None;
    }
    let days = days_from_civil(y, m, d);
    if civil_from_days(days) != (y, m, d) {
        return None; // p. ej. 31 de abril
    }
    Some(days * 86_400 + i64::from(h * 3600 + mi * 60 + sec))
}

// ---------------------------------------------------------------------------------------------
// Modelo
// ---------------------------------------------------------------------------------------------

/// Una sesión de uso (desde que se abre el preset hasta que se cierra o se cambia).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRecord {
    pub started_at: i64,
    pub ended_at: i64,
    pub presses: u64,
    pub max_kps: u32,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: String,
    pub created_at: i64,
    pub config: Config,
    pub memory: Memory,
}

impl Preset {
    /// Preset nuevo: teclas Z y X, preferencias predeterminadas y memoria vacía.
    pub fn new(name: &str, now: i64) -> Preset {
        Preset {
            name: name.trim().to_owned(),
            created_at: now,
            config: Config::default(),
            memory: Memory::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    Missing,
    Damaged(String),
    /// Creado por una versión más reciente del programa.
    Newer(u64),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Missing => f.write_str(tr(T::ErrFileMissing)),
            LoadError::Damaged(why) => f.write_str(&trf(T::ErrDamaged, &[why])),
            LoadError::Newer(v) => f.write_str(&trf(T::ErrNewerSchema, &[v, &SCHEMA_VERSION])),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Serialización
// ---------------------------------------------------------------------------------------------

fn time_value(t: Option<i64>) -> Value {
    t.map_or(Value::Null, |t| Value::String(format_utc(t)))
}

fn color(c: u32) -> String {
    format!("#{:06X}", c & 0xFF_FFFF)
}

fn session_json(s: &SessionRecord) -> Value {
    json!({
        "started_at": format_utc(s.started_at),
        "ended_at": format_utc(s.ended_at),
        "presses": s.presses,
        "max_kps": s.max_kps,
    })
}

fn parse_session(item: &Value) -> Option<SessionRecord> {
    let time = |k: &str| item.get(k).and_then(Value::as_str).and_then(parse_utc);
    Some(SessionRecord {
        started_at: time("started_at")?,
        ended_at: time("ended_at")?,
        presses: item.get("presses")?.as_u64()?,
        max_kps: u32::try_from(item.get("max_kps")?.as_u64()?).ok()?,
    })
}

/// Texto JSON del preset. `saved_at` permite elegir la copia más reciente al recuperar.
pub fn to_json(preset: &Preset, saved_at: i64) -> String {
    let c = &preset.config;
    let m = &preset.memory;
    let window = c.window.map_or(
        Value::Null,
        |w| json!({ "x": w.x, "y": w.y, "width": w.width, "height": w.height }),
    );
    let mut inputs = Vec::with_capacity(c.keys.len());
    for (t, block) in c.blocks().iter().enumerate() {
        let tab = c.tabs.get(t).map_or(1, |tab| tab.id);
        for (line, items) in block.iter().enumerate() {
            for (index, &key) in items.iter().enumerate() {
                // «position» es la columna de la entrada (con huecos). En una
                // distribución sin huecos coincide con el índice, como en versiones anteriores.
                let position = c.column_of(key).unwrap_or(index);
                inputs.push(json!({
                    "id": key.id_string(),
                    "device": device_name(key),
                    "label": label(key),
                    "tab": tab,
                    "line": line,
                    "position": position,
                }));
            }
        }
    }
    let tabs: Vec<Value> = c
        .tabs
        .iter()
        .map(|t| json!({ "id": t.id, "name": t.name }))
        .collect();
    let active_tab = c.tabs.get(c.active_tab).map_or(1, |t| t.id);
    let doc = json!({
        "schema_version": SCHEMA_VERSION,
        "app": "KPS Counter",
        "name": preset.name,
        "created_at": format_utc(preset.created_at),
        "saved_at": format_utc(saved_at),
        "configuration": {
            "tabs": tabs,
            "active_tab": active_tab,
            "stats_scope": c.stats_scope.as_str(),
            "inputs": inputs,
            "layout": { "orientation": if c.vertical { "columns" } else { "rows" } },
            "compact": c.compact,
            "borderless": c.borderless,
            "always_on_top": c.always_on_top,
            "transparent_background": c.transparent_background,
            "click_through": c.click_through,
            "opacity": c.opacity,
            "background_color": color(c.background_color),
            "text_color": color(c.text_color),
            "accent_color": color(c.accent_color),
            "hotkey": { "vk": c.hotkey.vk, "mods": c.hotkey.mods },
            "window": window,
            "show_session_stats": c.show_session_stats,
            "autosave": {
                "mode": c.autosave.mode.as_str(),
                "interval_ms": c.autosave.interval_ms,
                "unit": c.autosave.unit.as_str(),
            },
            "kps_display": {
                "decimals_enabled": c.kps_display.decimals_enabled,
                "decimals": c.kps_display.decimals,
            },
        },
        "memory": {
            "total_presses": m.total_presses,
            "max_kps": m.max_kps,
            "max_kps_at": time_value(m.max_kps_at),
            "per_key": m.per_key.iter().map(|&(k, n)| json!({
                "input": k.id_string(),
                "device": device_name(k),
                "presses": n,
            })).collect::<Vec<_>>(),
            "sessions": m.sessions,
            "active_seconds": m.active_seconds,
            "first_used_at": time_value(m.first_used_at),
            "last_used_at": time_value(m.last_used_at),
            "history": m.history.iter().map(session_json).collect::<Vec<_>>(),
            "tabs": m.tabs.iter().map(|t| json!({
                "id": t.id,
                "max_kps": t.max_kps,
                "max_kps_at": time_value(t.max_kps_at),
                "history": t.history.iter().map(session_json).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        },
    });
    let mut text = serde_json::to_string_pretty(&doc).unwrap_or_default();
    text.push('\n');
    text
}

// ---------------------------------------------------------------------------------------------
// Lectura y validación
// ---------------------------------------------------------------------------------------------

/// Lector tolerante de una sección: un campo ausente toma su valor predeterminado (compatibilidad
/// con archivos de versiones anteriores del mismo esquema); un campo con tipo o valor inválido
/// también, pero genera un aviso.
struct Section<'a> {
    name: &'static str,
    obj: Option<&'a Map<String, Value>>,
    warnings: &'a mut Vec<String>,
}

impl<'a> Section<'a> {
    fn new(
        root: &'a Map<String, Value>,
        name: &'static str,
        warnings: &'a mut Vec<String>,
    ) -> Self {
        let obj = match root.get(name) {
            Some(Value::Object(o)) => Some(o),
            None => None,
            Some(_) => {
                warnings.push(trf(T::WarnNotObject, &[&name]));
                None
            }
        };
        Section {
            name,
            obj,
            warnings,
        }
    }

    fn get(&self, key: &str) -> Option<&'a Value> {
        self.obj.and_then(|o| o.get(key))
    }

    fn invalid(&mut self, key: &str) {
        self.warnings
            .push(trf(T::WarnInvalidField, &[&self.name, &key]));
    }

    fn parsed<T>(&mut self, key: &str, default: T, parse: impl FnOnce(&Value) -> Option<T>) -> T {
        match self.get(key) {
            None => default,
            Some(v) => match parse(v) {
                Some(x) => x,
                None => {
                    self.invalid(key);
                    default
                }
            },
        }
    }

    fn bool(&mut self, key: &str, default: bool) -> bool {
        self.parsed(key, default, Value::as_bool)
    }

    fn u64(&mut self, key: &str, default: u64) -> u64 {
        self.parsed(key, default, Value::as_u64)
    }

    fn u32(&mut self, key: &str, default: u32) -> u32 {
        self.parsed(key, default, |v| {
            v.as_u64().and_then(|n| u32::try_from(n).ok())
        })
    }

    fn color(&mut self, key: &str, default: u32) -> u32 {
        self.parsed(key, default, |v| {
            let hex = v.as_str()?.strip_prefix('#')?;
            (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok())?
        })
    }

    /// `null` o ausente → `None`.
    fn time(&mut self, key: &str) -> Option<i64> {
        self.parsed(key, None, |v| match v {
            Value::Null => Some(None),
            Value::String(s) => parse_utc(s).map(Some),
            _ => None,
        })
    }
}

/// Identificador de entrada: `key:0x002C`, `mouse:MB4`... o el formato del esquema 1 (`0x002C`).
fn parse_key(v: &Value) -> Option<KeyId> {
    KeyId::parse_id(v.as_str()?)
}

/// Entradas por pestaña → línea, y columna de cada entrada.
type ParsedInputs = (Vec<Vec<Vec<KeyId>>>, Vec<(KeyId, usize)>);

/// `configuration.inputs` (esquema 2): entradas con línea y posición. Se ordenan por
/// (línea, posición, orden en el archivo); los números de línea solo determinan el orden, de
/// modo que un hueco (líneas 0 y 3) no crea líneas vacías.
/// `configuration.inputs` agrupadas por pestaña (`tab_ids` en orden; una entrada sin «tab», o
/// con una pestaña que no existe, va a la primera) y dentro de cada una por línea y posición.
///
/// «position» es la **columna** de la entrada dentro de su línea y se
/// respeta tal cual, con huecos (se devuelve como `(entrada, columna)`). Una entrada sin
/// «position» va tras la anterior de su línea; una columna repetida o fuera del ancho máximo se
/// recoloca en la primera celda libre de su línea, con un aviso.
fn parse_inputs(items: &[Value], tab_ids: &[u32], warnings: &mut Vec<String>) -> ParsedInputs {
    let mut entries: Vec<(usize, u64, u64, usize, KeyId)> = Vec::new();
    let mut columns: Vec<(KeyId, usize)> = Vec::new();
    for (order, item) in items.iter().enumerate() {
        let key = item.get("id").and_then(parse_key);
        let line = item.get("line").map_or(Some(0), Value::as_u64);
        let explicit = item.get("position").and_then(Value::as_u64);
        if let (Some(key), Some(col)) = (key, explicit) {
            if !columns.iter().any(|&(k, _)| k == key) {
                // Una columna fuera del ancho máximo se conserva como tal: `layout::fit` la
                // recoloca en la primera celda libre y `parse_configuration` avisa.
                let col = usize::try_from(col).unwrap_or(usize::MAX);
                columns.push((key, col.min(crate::layout::MAX_COLUMNS)));
            }
        }
        let position = item
            .get("position")
            .map_or(Some(order as u64), Value::as_u64);
        let tab = match item.get("tab").map(Value::as_u64) {
            None => Some(0),
            Some(Some(id)) => match tab_ids.iter().position(|&t| u64::from(t) == id) {
                Some(t) => Some(t),
                None => {
                    warnings.push(tr(T::WarnUnknownTab).to_owned() + &format!(" {item}"));
                    Some(0)
                }
            },
            Some(None) => None,
        };
        match (key, line, position, tab) {
            (Some(key), Some(line), Some(position), Some(tab)) => {
                entries.push((tab, line, position, order, key))
            }
            _ => warnings.push(trf(T::WarnInvalidInput, &[item])),
        }
    }
    entries.sort_by_key(|&(tab, line, position, order, _)| (tab, line, position, order));
    // Una entrada solo puede estar una vez en toda la instancia: se conserva la primera (en el
    // orden de las pestañas) y las repeticiones se descartan con un aviso.
    let mut seen: Vec<KeyId> = Vec::with_capacity(entries.len());
    entries.retain(|&(_, _, _, order, key)| {
        if seen.contains(&key) {
            warnings.push(trf(T::WarnDuplicateInput, &[&items[order]]));
            false
        } else {
            seen.push(key);
            true
        }
    });
    let mut blocks: Vec<Vec<Vec<KeyId>>> = vec![Vec::new(); tab_ids.len().max(1)];
    let mut current: Option<(usize, u64)> = None;
    for (tab, line, _, _, key) in entries {
        if current != Some((tab, line)) {
            blocks[tab].push(Vec::new());
            current = Some((tab, line));
        }
        if let Some(last) = blocks[tab].last_mut() {
            last.push(key);
        }
    }
    (blocks, columns)
}

/// `configuration.tabs`: pestañas con id y nombre (las inválidas se omiten con un aviso).
fn parse_tabs(v: Option<&Value>, warnings: &mut Vec<String>) -> Vec<TabDef> {
    let mut tabs = Vec::new();
    match v {
        None => {}
        Some(Value::Array(items)) => {
            for item in items {
                let id = item
                    .get("id")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|&n| n > 0);
                let name = item.get("name").and_then(Value::as_str);
                match (id, name) {
                    (Some(id), Some(name)) if !tabs.iter().any(|t: &TabDef| t.id == id) => tabs
                        .push(TabDef {
                            id,
                            name: name.to_owned(),
                            lines: 0,
                        }),
                    _ => warnings.push(trf(T::WarnInvalidTab, &[item])),
                }
            }
        }
        Some(_) => warnings.push(trf(T::WarnInvalidValue, &[&"configuration.tabs"])),
    }
    tabs
}

fn parse_configuration(root: &Map<String, Value>, warnings: &mut Vec<String>) -> Config {
    let d = Config::default();
    let mut s = Section::new(root, "configuration", warnings);
    // Pestañas. Sin ellas (presets anteriores) todas las entradas van a una única
    // pestaña predeterminada, con la misma distribución que antes.
    let mut tabs = parse_tabs(s.get("tabs"), s.warnings);
    if tabs.is_empty() {
        tabs = d.tabs.clone();
    }
    let tab_ids: Vec<u32> = tabs.iter().map(|t| t.id).collect();
    let mut blocks: Option<Vec<Vec<Vec<KeyId>>>> = None;
    let mut columns = Vec::new();
    let (keys, lines) = match (s.get("inputs"), s.get("keys")) {
        (Some(Value::Array(items)), _) => {
            let (b, c) = parse_inputs(items, &tab_ids, s.warnings);
            blocks = Some(b);
            columns = c;
            (Vec::new(), Vec::new())
        }
        (Some(_), _) => {
            s.invalid("inputs");
            (d.keys.clone(), d.lines.clone())
        }
        // Esquema 1: lista de teclas en una sola fila.
        (None, Some(Value::Array(items))) => {
            let mut keys = Vec::new();
            for item in items {
                match parse_key(item).filter(|k| k.is_keyboard()) {
                    Some(k) => keys.push(k),
                    None => s.warnings.push(trf(T::WarnInvalidKey, &[item])),
                }
            }
            let lines = vec![keys.len()];
            (keys, lines)
        }
        (None, Some(_)) => {
            s.invalid("keys");
            (d.keys.clone(), d.lines.clone())
        }
        (None, None) => (d.keys.clone(), d.lines.clone()),
    };
    let vertical = s.parsed("layout", d.vertical, |v| {
        v.as_object()?;
        match v.get("orientation").map(Value::as_str) {
            None => Some(false),
            Some(Some("rows")) => Some(false),
            Some(Some("columns")) => Some(true),
            Some(_) => None,
        }
    });
    let hotkey = s.parsed("hotkey", d.hotkey, |v| {
        let vk = u16::try_from(v.get("vk")?.as_u64()?).ok()?;
        let mods = u32::try_from(v.get("mods")?.as_u64()?).ok()?;
        Some(Hotkey { vk, mods }).filter(|h| h.is_valid())
    });
    let window = s.parsed("window", None, |v| match v {
        Value::Null => Some(None),
        _ => {
            let field = |k: &str| v.get(k)?.as_i64().and_then(|n| i32::try_from(n).ok());
            let g = WindowGeometry {
                x: field("x")?,
                y: field("y")?,
                width: field("width")?,
                height: field("height")?,
            };
            g.is_plausible().then_some(Some(g))
        }
    });
    // Campos opcionales del esquema 2: si faltan (presets anteriores), se usan
    // los valores predeterminados, es decir, las funciones nuevas quedan desactivadas.
    let autosave = s.parsed("autosave", d.autosave, |v| {
        v.as_object()?;
        let mut a = d.autosave;
        if let Some(m) = v.get("mode") {
            a.mode = AutosaveMode::parse(m.as_str()?)?;
        }
        if let Some(ms) = v.get("interval_ms") {
            let ms = u32::try_from(ms.as_u64()?).ok()?;
            a.interval_ms = Some(ms).filter(|&ms| Autosave::interval_is_valid(ms))?;
        }
        if let Some(u) = v.get("unit") {
            a.unit = IntervalUnit::parse(u.as_str()?)?;
        }
        Some(a)
    });
    let kps_display = s.parsed("kps_display", d.kps_display, |v| {
        v.as_object()?;
        let mut k = d.kps_display;
        if let Some(e) = v.get("decimals_enabled") {
            k.decimals_enabled = e.as_bool()?;
        }
        if let Some(n) = v.get("decimals") {
            let n = u8::try_from(n.as_u64()?).ok()?;
            k.decimals = Some(n).filter(|n| (MIN_KPS_DECIMALS..=MAX_KPS_DECIMALS).contains(n))?;
        }
        Some(k)
    });
    let active_id = s.parsed("active_tab", tab_ids[0], |v| {
        v.as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|id| tab_ids.contains(id))
    });
    let stats_scope = s.parsed("stats_scope", d.stats_scope, |v| {
        StatsScope::parse(v.as_str()?)
    });
    let line_count = lines.len();
    let mut cfg = Config {
        autosave,
        kps_display,
        keys,
        lines,
        columns,
        active_tab: tab_ids.iter().position(|&id| id == active_id).unwrap_or(0),
        stats_scope,
        tabs: {
            // Sin bloques por pestaña (esquema 1, valores inválidos): todo en la primera.
            let mut t = tabs;
            t[0].lines = line_count;
            t
        },
        vertical,
        compact: s.bool("compact", d.compact),
        borderless: s.bool("borderless", d.borderless),
        always_on_top: s.bool("always_on_top", d.always_on_top),
        transparent_background: s.bool("transparent_background", d.transparent_background),
        click_through: s.bool("click_through", d.click_through),
        opacity: s.parsed("opacity", d.opacity, |v| {
            let n = u8::try_from(v.as_u64()?).ok()?;
            (MIN_OPACITY..=MAX_OPACITY).contains(&n).then_some(n)
        }),
        background_color: s.color("background_color", d.background_color),
        text_color: s.color("text_color", d.text_color),
        accent_color: s.color("accent_color", d.accent_color),
        hotkey,
        window,
        show_session_stats: s.bool("show_session_stats", d.show_session_stats),
    };
    if let Some(blocks) = blocks {
        for key in cfg.set_blocks(blocks) {
            s.warnings.push(trf(
                T::WarnInputRelocated,
                &[&key.id_string(), &crate::layout::MAX_COLUMNS],
            ));
        }
    }
    cfg.normalize();
    cfg
}

/// `memory.tabs`: récord e historial de cada pestaña.
fn parse_tab_memory(v: Option<&Value>, warnings: &mut Vec<String>) -> Vec<TabMemory> {
    let mut out: Vec<TabMemory> = Vec::new();
    let Some(v) = v else {
        return out;
    };
    let Some(items) = v.as_array() else {
        warnings.push(trf(T::WarnInvalidValue, &[&"memory.tabs"]));
        return out;
    };
    for item in items {
        let id = item
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok());
        let Some(id) = id.filter(|id| !out.iter().any(|t| t.id == *id)) else {
            warnings.push(trf(T::WarnInvalidTab, &[item]));
            continue;
        };
        let mut history: Vec<SessionRecord> = item
            .get("history")
            .and_then(Value::as_array)
            .map(|h| h.iter().filter_map(parse_session).collect())
            .unwrap_or_default();
        if history.len() > MAX_HISTORY {
            history.drain(..history.len() - MAX_HISTORY);
        }
        out.push(TabMemory {
            id,
            max_kps: item
                .get("max_kps")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0),
            max_kps_at: item
                .get("max_kps_at")
                .and_then(Value::as_str)
                .and_then(parse_utc),
            history,
        });
    }
    out
}

fn parse_memory(root: &Map<String, Value>, warnings: &mut Vec<String>) -> Memory {
    let mut s = Section::new(root, "memory", warnings);
    let mut per_key: Vec<(KeyId, u64)> = Vec::new();
    if let Some(v) = s.get("per_key") {
        match v.as_array() {
            Some(items) => {
                for item in items {
                    // «input» (esquema 2) o «key» (esquema 1).
                    let entry = item
                        .get("input")
                        .or_else(|| item.get("key"))
                        .and_then(parse_key)
                        .zip(item.get("presses").and_then(Value::as_u64));
                    match entry {
                        Some((k, n)) => match per_key.iter_mut().find(|(x, _)| *x == k) {
                            Some(e) => e.1 += n,
                            None => per_key.push((k, n)),
                        },
                        None => s.warnings.push(trf(T::WarnInvalidPerKey, &[item])),
                    }
                }
            }
            None => s.invalid("per_key"),
        }
    }
    let tabs = parse_tab_memory(s.get("tabs"), s.warnings);
    let mut history = Vec::new();
    if let Some(v) = s.get("history") {
        match v.as_array() {
            Some(items) => {
                for item in items {
                    match parse_session(item) {
                        Some(r) => history.push(r),
                        None => s.warnings.push(tr(T::WarnInvalidSession).to_owned()),
                    }
                }
            }
            None => s.invalid("history"),
        }
    }
    if history.len() > MAX_HISTORY {
        history.drain(..history.len() - MAX_HISTORY);
    }
    let mut m = Memory {
        total_presses: s.u64("total_presses", 0),
        max_kps: s.u32("max_kps", 0),
        max_kps_at: s.time("max_kps_at"),
        per_key,
        sessions: s.u64("sessions", 0),
        active_seconds: s.u64("active_seconds", 0),
        first_used_at: s.time("first_used_at"),
        last_used_at: s.time("last_used_at"),
        history,
        tabs,
    };
    // Coherencia: el total nunca puede ser menor que la suma por tecla.
    let sum: u64 = m.per_key.iter().map(|(_, n)| n).sum();
    if sum > m.total_presses {
        warnings.push(trf(T::WarnTotalFixed, &[&m.total_presses, &sum]));
        m.total_presses = sum;
    }
    m
}

/// Migraciones entre versiones del esquema. Los esquemas 2 y 3 solo añaden campos (y el 2 cambia
/// el formato de los identificadores); el lector acepta todos los formatos (`configuration.keys`
/// y `memory.per_key[].key` del esquema 1; entradas sin `tab` del esquema 2), así que el documento
/// no necesita transformarse.
fn migrate(version: u64, root: Map<String, Value>) -> Result<Map<String, Value>, LoadError> {
    match version {
        1..=3 => Ok(root),
        v if v > SCHEMA_VERSION => Err(LoadError::Newer(v)),
        v => Err(LoadError::Damaged(trf(T::ErrUnknownSchema, &[&v]))),
    }
}

/// Analiza y valida un preset. `fallback_name` se usa si falta el nombre (p. ej. el nombre del
/// archivo). Devuelve también los avisos de campos corregidos.
pub fn from_json(text: &str, fallback_name: &str) -> Result<(Preset, Vec<String>, i64), LoadError> {
    parse_document(text, fallback_name).map(|d| (d.preset, d.warnings, d.saved_at))
}

struct Document {
    preset: Preset,
    warnings: Vec<String>,
    saved_at: i64,
    schema: u64,
}

fn parse_document(text: &str, fallback_name: &str) -> Result<Document, LoadError> {
    let root: Value = serde_json::from_str(text)
        .map_err(|e| LoadError::Damaged(trf(T::ErrInvalidJson, &[&e])))?;
    let Value::Object(root) = root else {
        return Err(LoadError::Damaged(tr(T::ErrNotJsonObject).into()));
    };
    let version = root
        .get("schema_version")
        .and_then(Value::as_u64)
        .ok_or_else(|| LoadError::Damaged(tr(T::ErrNoSchema).into()))?;
    let root = migrate(version, root)?;
    let mut warnings = Vec::new();
    let name = match root.get("name").and_then(Value::as_str).map(str::trim) {
        Some(n) if !n.is_empty() => n.to_owned(),
        _ => {
            warnings.push(tr(T::WarnNoName).into());
            fallback_name.to_owned()
        }
    };
    let time = |k: &str| root.get(k).and_then(Value::as_str).and_then(parse_utc);
    let created_at = time("created_at").unwrap_or(0);
    let saved_at = time("saved_at").unwrap_or(0);
    let config = parse_configuration(&root, &mut warnings);
    let memory = parse_memory(&root, &mut warnings);
    Ok(Document {
        preset: Preset {
            name,
            created_at,
            config,
            memory,
        },
        warnings,
        saved_at,
        schema: version,
    })
}

// ---------------------------------------------------------------------------------------------
// Archivos
// ---------------------------------------------------------------------------------------------

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

pub fn temp_path(path: &Path) -> PathBuf {
    with_suffix(path, ".tmp")
}

pub fn backup_path(path: &Path) -> PathBuf {
    with_suffix(path, ".bak")
}

/// Escritura atómica con copia de seguridad (ver documentación del módulo).
pub fn atomic_write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = temp_path(path);
    {
        let mut f = File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    if path.exists() {
        // Copia (no renombra): el archivo principal sigue existiendo en todo momento.
        fs::copy(path, backup_path(path))?;
    }
    fs::rename(&tmp, path)
}

/// Origen del que se recuperó un preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Main,
    Temp,
    Backup,
}

#[derive(Clone, Debug)]
pub struct Loaded {
    pub preset: Preset,
    pub warnings: Vec<String>,
    pub source: Source,
    /// Versión del esquema del archivo leído (menor que [`SCHEMA_VERSION`] = se migrará al
    /// guardar).
    pub schema: u64,
}

impl Loaded {
    fn from_doc(doc: Document, source: Source, note: Option<String>) -> Loaded {
        let mut warnings = doc.warnings;
        warnings.extend(note);
        Loaded {
            preset: doc.preset,
            warnings,
            source,
            schema: doc.schema,
        }
    }
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn read_one(path: &Path, fallback: &str) -> Result<Document, LoadError> {
    match fs::read_to_string(path) {
        Ok(text) => parse_document(&text, fallback),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(LoadError::Missing),
        Err(e) => Err(LoadError::Damaged(e.to_string())),
    }
}

/// Carga un preset con recuperación: archivo principal, o la copia `.tmp` si es válida y más
/// reciente (cierre inesperado justo antes de renombrar), o la copia `.bak`.
pub fn load_file(path: &Path) -> Result<Loaded, LoadError> {
    let name = file_stem(path);
    let main = read_one(path, &name);
    if let Err(LoadError::Newer(v)) = main {
        return Err(LoadError::Newer(v)); // nunca se sustituye por una copia más antigua
    }
    let temp = read_one(&temp_path(path), &name).ok();
    match (main, temp) {
        (Ok(m), Some(t)) if t.saved_at > m.saved_at => Ok(Loaded::from_doc(
            t,
            Source::Temp,
            Some(tr(T::WarnRecoveredTemp).into()),
        )),
        (Ok(m), _) => Ok(Loaded::from_doc(m, Source::Main, None)),
        (Err(e), Some(t)) => Ok(Loaded::from_doc(
            t,
            Source::Temp,
            Some(trf(T::WarnMainUnreadableTemp, &[&e])),
        )),
        (Err(e), None) => match read_one(&backup_path(path), &name) {
            Ok(b) => Ok(Loaded::from_doc(
                b,
                Source::Backup,
                Some(trf(T::WarnMainUnreadableBackup, &[&e])),
            )),
            Err(_) => Err(e),
        },
    }
}

/// Abre un preset para usarlo.
/// - Si se recuperó de una copia, el archivo principal dañado se conserva con otro nombre en
///   lugar de sobrescribirse en el siguiente guardado.
/// - Si es de un esquema anterior, se guarda una copia del archivo original antes de que el
///   primer guardado lo convierta al esquema actual.
pub fn open_preset(path: &Path) -> Result<Loaded, LoadError> {
    let loaded = load_file(path)?;
    if loaded.source == Source::Main && loaded.schema < SCHEMA_VERSION {
        if let Err(e) = dated_copy(path, &format!("schema{}", loaded.schema)) {
            return Err(LoadError::Damaged(trf(
                T::ErrSchemaBackup,
                &[&SCHEMA_VERSION, &e],
            )));
        }
    }
    if loaded.source != Source::Main && path.exists() {
        let (y, m, d, h, mi, s) = utc_parts(now_unix());
        let kept = with_suffix(
            path,
            &format!(".damaged-{y:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}"),
        );
        if fs::rename(path, &kept).is_err() {
            return Err(LoadError::Damaged(tr(T::ErrSetAsideDamaged).into()));
        }
    }
    Ok(loaded)
}

/// Copia de seguridad con fecha (`<archivo>.<etiqueta>-AAAAMMDD-HHMMSS`), fuera de la lista de
/// presets porque su extensión no es `.json`. Devuelve la ruta de la copia.
pub fn dated_copy(path: &Path, label: &str) -> io::Result<PathBuf> {
    let (y, m, d, h, mi, s) = utc_parts(now_unix());
    let copy = with_suffix(
        path,
        &format!(".{label}-{y:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}"),
    );
    fs::copy(path, &copy)?;
    Ok(copy)
}

/// Nombre de archivo válido en Windows a partir del nombre del preset.
pub fn file_stem_for(name: &str) -> String {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(80)
        .collect();
    let mut stem = cleaned.trim().trim_end_matches(['.', ' ']).to_owned();
    if stem.is_empty() {
        stem = "preset".to_owned();
    }
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(&stem)) {
        stem.insert(0, '_');
    }
    stem
}

/// Ruta libre en `dir` para un preset con ese nombre (añade « (2)», « (3)»... si hace falta).
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let stem = file_stem_for(name);
    let mut candidate = dir.join(format!("{stem}.json"));
    let mut n = 2;
    while candidate.exists() || temp_path(&candidate).exists() || backup_path(&candidate).exists() {
        candidate = dir.join(format!("{stem} ({n}).json"));
        n += 1;
    }
    candidate
}

/// Crea un preset nuevo (sin sobrescribir ningún archivo existente).
pub fn create_preset(dir: &Path, preset: &Preset) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = unique_path(dir, &preset.name);
    atomic_write(&path, &to_json(preset, now_unix()))?;
    Ok(path)
}

/// Importa el antiguo `config.ini` como preset. El INI no se modifica.
pub fn from_legacy_ini(ini: &Path, now: i64) -> Option<Preset> {
    if !ini.is_file() {
        return None;
    }
    let (config, _) = Config::load(ini);
    Some(Preset {
        name: tr(T::LegacyPresetName).to_owned(),

        created_at: now,
        config,
        memory: Memory::default(),
    })
}

/// Comprueba que se puede escribir en la carpeta (creándola si hace falta).
pub fn ensure_writable_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let probe = dir.join(format!(".write-test-{}", std::process::id()));
    fs::write(&probe, b"ok")?;
    fs::remove_file(&probe)
}

/// Coincidencia parcial sin distinguir mayúsculas y minúsculas.
pub fn matches_query(query: &str, text: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || text.to_lowercase().contains(&q)
}

// ---------------------------------------------------------------------------------------------
// Catálogo de la carpeta de presets
// ---------------------------------------------------------------------------------------------

type Stamp = (Option<SystemTime>, u64);

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub preset: Preset,
    pub source: Source,
    stamp: Stamp,
}

#[derive(Clone, Debug)]
pub struct Rejected {
    pub path: PathBuf,
    pub reason: String,
    stamp: Stamp,
}

/// Lista de presets de una carpeta. `refresh` solo vuelve a leer los archivos que cambiaron
/// (fecha de modificación o tamaño), así que puede llamarse periódicamente para detectar
/// archivos nuevos sin coste apreciable. No hay límite de presets.
#[derive(Debug, Default)]
pub struct Catalog {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub rejected: Vec<Rejected>,
}

impl Catalog {
    pub fn scan(dir: &Path) -> Catalog {
        let mut c = Catalog {
            dir: dir.to_owned(),
            ..Catalog::default()
        };
        c.refresh();
        c
    }

    /// Vuelve a leer la carpeta. Devuelve `true` si algo cambió.
    pub fn refresh(&mut self) -> bool {
        let mut files: Vec<(PathBuf, Stamp)> = Vec::new();
        if let Ok(read) = fs::read_dir(&self.dir) {
            for entry in read.flatten() {
                let path = entry.path();
                let is_json = path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"));
                let Ok(meta) = entry.metadata() else { continue };
                if is_json && meta.is_file() {
                    files.push((path, (meta.modified().ok(), meta.len())));
                }
            }
        }
        let unchanged = files.len() == self.entries.len() + self.rejected.len()
            && files.iter().all(|(p, st)| {
                self.entries.iter().any(|e| &e.path == p && e.stamp == *st)
                    || self.rejected.iter().any(|r| &r.path == p && r.stamp == *st)
            });
        if unchanged {
            return false;
        }
        let mut entries = Vec::new();
        let mut rejected = Vec::new();
        for (path, stamp) in files {
            if let Some(e) = self
                .entries
                .iter()
                .find(|e| e.path == path && e.stamp == stamp)
            {
                entries.push(e.clone());
                continue;
            }
            match load_file(&path) {
                Ok(l) => entries.push(Entry {
                    path,
                    preset: l.preset,
                    source: l.source,
                    stamp,
                }),
                Err(e) => rejected.push(Rejected {
                    path,
                    reason: e.to_string(),
                    stamp,
                }),
            }
        }
        // Más recientes primero; los nunca usados, por nombre.
        entries.sort_by(|a, b| {
            b.preset
                .memory
                .last_used_at
                .cmp(&a.preset.memory.last_used_at)
                .then_with(|| {
                    a.preset
                        .name
                        .to_lowercase()
                        .cmp(&b.preset.name.to_lowercase())
                })
        });
        self.entries = entries;
        self.rejected = rejected;
        true
    }

    /// Último preset utilizado.
    pub fn latest(&self) -> Option<&Entry> {
        self.entries
            .iter()
            .filter(|e| e.preset.memory.last_used_at.is_some())
            .max_by_key(|e| e.preset.memory.last_used_at)
    }

    /// Índices de las entradas cuyo nombre (o nombre de archivo) contiene `query`.
    pub fn search(&self, query: &str) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&i| {
                let e = &self.entries[i];
                matches_query(query, &e.preset.name) || matches_query(query, &file_stem(&e.path))
            })
            .collect()
    }

    pub fn name_taken(&self, name: &str) -> bool {
        let name = name.trim().to_lowercase();
        self.entries
            .iter()
            .any(|e| e.preset.name.to_lowercase() == name)
    }
}

// ---------------------------------------------------------------------------------------------
// Guardado en segundo plano
// ---------------------------------------------------------------------------------------------

/// Datos del preset abierto que necesita el hilo de guardado para componer el archivo en el modo
/// «autoguardado por pulsación» (la interfaz los envía cada vez que cambian; la sesión en curso
/// llega con cada pulsación). Equivale a lo que la interfaz usa en sus propios guardados.
#[derive(Clone, Debug)]
pub struct PressContext {
    pub path: PathBuf,
    pub name: String,
    pub created_at: i64,
    pub config: Config,
    /// Memoria tal como se cargó (no incluye esta ejecución).
    pub memory: Memory,
    /// Pulsaciones de esta ejecución ya retiradas de la sesión.
    pub committed: Ledger,
    pub session_start: i64,
    /// Máximo de KPS de esta ejecución y cuándo se alcanzó.
    pub record: (u32, i64),
    /// Estado de la sesión leído por la interfaz al enviar el contexto.
    pub session: PressRecord,
}

/// Compone el texto JSON del preset: memoria cargada + `committed` + sesión en curso. Es la misma
/// cuenta que hace la interfaz, así que guardar varias veces nunca cuenta nada dos veces.
pub fn compose(ctx: &PressContext, session: &Ledger, now: i64) -> String {
    let mut run = ctx.committed.clone();
    run.absorb(session);
    let record = SessionRecord {
        started_at: ctx.session_start,
        ended_at: now.max(ctx.session_start),
        presses: run.total,
        max_kps: run.max_kps,
    };
    let record_at = if run.max_kps > ctx.record.0 {
        Some(now) // récord alcanzado con una pulsación posterior al último contexto
    } else {
        (ctx.record.0 == run.max_kps).then_some(ctx.record.1)
    };
    let preset = Preset {
        name: ctx.name.clone(),
        created_at: ctx.created_at,
        config: ctx.config.clone(),
        memory: ctx.memory.with_session_tabs(
            &run,
            &record,
            record_at,
            &ctx.config.tab_presses(&run.per_key),
        ),
    };
    to_json(&preset, now)
}

enum Job {
    /// Guardado normal (texto completo). Si se acumulan varios del mismo archivo, solo se escribe
    /// el último.
    Write(PathBuf, String),
    Flush(mpsc::SyncSender<()>),
    /// Activa (o desactiva con `None`) el modo de autoguardado por pulsación. `bool`: escribir el
    /// estado actual al recibirlo.
    Context(Option<Box<PressContext>>, bool),
    /// Una pulsación contabilizada: provoca su propia escritura (nunca se agrupa ni se descarta).
    Press(PressRecord),
    /// Fin del hilo tras procesar todo lo anterior. Necesario porque las copias de `PressSink`
    /// (en el hilo de captura) mantienen el canal abierto aunque `Saver` se destruya.
    Stop,
}

/// Contadores del hilo de guardado (para pruebas y diagnóstico).
#[derive(Debug, Default)]
pub struct SaverStats {
    /// Solicitudes de guardado por pulsación recibidas.
    pub press_requests: AtomicU64,
    /// Escrituras realizadas por esas solicitudes (una por solicitud).
    pub press_writes: AtomicU64,
    /// Escrituras fallidas (de cualquier tipo).
    pub failures: AtomicU64,
}

/// Envía las pulsaciones al hilo de guardado. Lo usa el hilo de captura: `send` nunca bloquea
/// (canal sin límite), así que la captura no espera nunca al disco.
#[derive(Clone)]
pub struct PressSink(mpsc::Sender<Job>);

impl PressSink {
    pub fn send(&self, record: PressRecord) {
        let _ = self.0.send(Job::Press(record));
    }
}

/// Estado del modo por pulsación dentro del hilo de guardado.
#[derive(Default)]
struct PressMode {
    ctx: Option<Box<PressContext>>,
    /// Sesión más reciente conocida para la generación del contexto.
    latest: Option<PressRecord>,
    /// Pulsaciones de una generación posterior (tras «Reiniciar estadísticas de la sesión» o un
    /// cambio de preset) que llegaron antes que su contexto: se procesan en orden cuando llega.
    deferred: Vec<PressRecord>,
}

/// Hilo de guardado: las escrituras (con `sync_all`) nunca se hacen en el hilo de la interfaz ni,
/// por supuesto, en el de captura. Todas las escrituras de todos los modos pasan por este único
/// hilo y en el orden en que se solicitaron, así que nunca hay dos escrituras simultáneas del
/// mismo archivo ni un estado antiguo escrito después de uno más reciente.
pub struct Saver {
    tx: Option<mpsc::Sender<Job>>,
    thread: Option<JoinHandle<()>>,
    error: Arc<Mutex<Option<String>>>,
    pub stats: Arc<SaverStats>,
}

impl Default for Saver {
    fn default() -> Self {
        Self::new()
    }
}

fn report(err: &Mutex<Option<String>>, stats: &SaverStats, path: &Path, result: io::Result<()>) {
    if let Err(e) = result {
        stats.failures.fetch_add(1, Ordering::Relaxed);
        *err.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(trf(T::ErrSaveFailed, &[&path.display(), &e]));
    }
}

impl PressMode {
    /// Escribe el estado actual (contexto + sesión más reciente).
    fn write(&self, err: &Mutex<Option<String>>, stats: &SaverStats) {
        if let Some(ctx) = &self.ctx {
            let session = self
                .latest
                .as_ref()
                .map_or(&ctx.session.ledger, |r| &r.ledger);
            let text = compose(ctx, session, now_unix());
            report(err, stats, &ctx.path, atomic_write(&ctx.path, &text));
        }
    }

    fn absorb(&mut self, record: PressRecord) {
        let newer = self.latest.as_ref().map_or(true, |l| {
            (record.generation, record.seq) > (l.generation, l.seq)
        });
        if newer {
            self.latest = Some(record);
        }
    }

    fn press(&mut self, record: PressRecord, err: &Mutex<Option<String>>, stats: &SaverStats) {
        stats.press_requests.fetch_add(1, Ordering::Relaxed);
        let Some(gen) = self.ctx.as_ref().map(|c| c.session.generation) else {
            return; // modo desactivado mientras la solicitud estaba en cola
        };
        if record.generation > gen {
            self.deferred.push(record);
            return;
        }
        // Una generación anterior ya está incluida en `committed` del contexto actual (se retiró
        // de la sesión y se guardó en ese momento): se escribe el estado actual, que la contiene.
        if record.generation == gen {
            self.absorb(record);
        }
        self.write(err, stats);
        stats.press_writes.fetch_add(1, Ordering::Relaxed);
    }

    fn context(
        &mut self,
        ctx: Option<Box<PressContext>>,
        write: bool,
        err: &Mutex<Option<String>>,
        stats: &SaverStats,
    ) {
        let Some(ctx) = ctx else {
            *self = PressMode::default();
            return;
        };
        let gen = ctx.session.generation;
        if self.latest.as_ref().is_some_and(|l| l.generation != gen) {
            self.latest = None;
        }
        self.absorb(ctx.session.clone());
        self.ctx = Some(ctx);
        if write {
            self.write(err, stats);
        }
        let (ready, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.deferred)
            .into_iter()
            .partition(|r| r.generation <= gen);
        self.deferred = later;
        for record in ready {
            // Ya se contó como solicitud al llegar; ahora se escribe.
            stats.press_requests.fetch_sub(1, Ordering::Relaxed);
            self.press(record, err, stats);
        }
    }
}

impl Saver {
    pub fn new() -> Saver {
        let (tx, rx) = mpsc::channel::<Job>();
        let error = Arc::new(Mutex::new(None));
        let stats = Arc::new(SaverStats::default());
        let (err, st) = (error.clone(), stats.clone());
        let thread = std::thread::Builder::new()
            .name("kps-saver".into())
            .spawn(move || {
                let mut mode = PressMode::default();
                let mut stop = false;
                while let Ok(first) = rx.recv() {
                    let mut batch = vec![first];
                    while let Ok(job) = rx.try_recv() {
                        batch.push(job);
                    }
                    // Lo posterior a `Stop` no se procesa (solo pueden ser pulsaciones tardías).
                    if let Some(end) = batch.iter().position(|j| matches!(j, Job::Stop)) {
                        batch.truncate(end);
                        stop = true;
                    }
                    let mut flushes = Vec::new();
                    for i in 0..batch.len() {
                        match std::mem::replace(&mut batch[i], Job::Context(None, false)) {
                            Job::Write(path, text) => {
                                // Agrupación de guardados normales: solo el último de cada archivo.
                                let superseded = batch[i + 1..]
                                    .iter()
                                    .any(|j| matches!(j, Job::Write(p, _) if *p == path));
                                if !superseded {
                                    report(&err, &st, &path, atomic_write(&path, &text));
                                }
                            }
                            Job::Flush(done) => flushes.push(done),
                            Job::Context(ctx, write) => mode.context(ctx, write, &err, &st),
                            Job::Press(record) => mode.press(record, &err, &st),
                            Job::Stop => {}
                        }
                    }
                    for done in flushes {
                        let _ = done.send(());
                    }
                    if stop {
                        break;
                    }
                }
            })
            .ok();
        Saver {
            tx: Some(tx),
            thread,
            error,
            stats,
        }
    }

    /// Canal para que el hilo de captura envíe pulsaciones (modo por pulsación).
    pub fn press_sink(&self) -> Option<PressSink> {
        self.thread.as_ref()?;
        self.tx.clone().map(PressSink)
    }

    /// Activa el modo por pulsación con el contexto dado, o lo desactiva (`None`). El hilo de
    /// guardado escribe el estado actual al recibirlo.
    pub fn set_context(&self, ctx: Option<PressContext>, write: bool) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Job::Context(ctx.map(Box::new), write));
        }
    }

    /// Encola un guardado (no bloquea).
    pub fn save(&self, path: PathBuf, text: String) {
        if self.thread.is_some() {
            if let Some(tx) = &self.tx {
                let _ = tx.send(Job::Write(path, text));
                return;
            }
        }
        // Sin hilo (no debería ocurrir): guardado síncrono.
        if let Err(e) = atomic_write(&path, &text) {
            *self.error.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(trf(T::ErrSaveFailed, &[&path.display(), &e]));
        }
    }

    /// Espera a que se completen todos los guardados encolados.
    pub fn flush(&self) {
        let (done_tx, done_rx) = mpsc::sync_channel(1);
        if let Some(tx) = &self.tx {
            if tx.send(Job::Flush(done_tx)).is_ok() {
                let _ = done_rx.recv();
            }
        }
    }

    /// Último error de guardado (se consume al leerlo).
    pub fn take_error(&self) -> Option<String> {
        self.error
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        // El hilo termina tras escribir lo pendiente, aunque queden copias de `PressSink`.
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(Job::Stop);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kps-preset-test-{tag}-{}-{}",
            std::process::id(),
            now_unix()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample() -> Preset {
        let mut p = Preset::new("osu! principal", 1_764_612_000);
        p.config.keys = vec![
            KeyId::Z,
            KeyId::X,
            KeyId::from_code(0xE01C).unwrap(),
            KeyId::mouse_button(4).unwrap(),
            KeyId::wheel(crate::keys::Wheel::Down),
        ];
        p.config.lines = vec![2, 1, 2];
        p.config.tabs = vec![
            TabDef {
                id: 1,
                name: "Teclas".into(),
                lines: 2,
            },
            TabDef {
                id: 7,
                name: "Ratón 🖱".into(),
                lines: 1,
            },
        ];
        p.config.active_tab = 1;
        p.config.stats_scope = StatsScope::Shared;
        p.config.vertical = true;
        p.config.compact = true;
        p.config.opacity = 70;
        p.config.window = Some(WindowGeometry {
            x: -5,
            y: 10,
            width: 300,
            height: 140,
        });
        // Fila del ratón con huecos: MB4 en la columna 1 y la rueda en la 3.
        p.config.columns = vec![
            (KeyId::mouse_button(4).unwrap(), 1),
            (KeyId::wheel(crate::keys::Wheel::Down), 3),
        ];
        p.config.normalize();
        p.memory = Memory {
            total_presses: 1500,
            max_kps: 23,
            max_kps_at: Some(1_764_612_345),
            per_key: vec![
                (KeyId::Z, 700),
                (KeyId::X, 700),
                (KeyId::from_code(0x2E).unwrap(), 50),
                (KeyId::mouse_button(4).unwrap(), 30),
                (KeyId::wheel(crate::keys::Wheel::Down), 20),
            ],
            sessions: 3,
            active_seconds: 5400,
            first_used_at: Some(1_764_612_000),
            last_used_at: Some(1_764_700_000),
            history: vec![SessionRecord {
                started_at: 1_764_690_000,
                ended_at: 1_764_700_000,
                presses: 300,
                max_kps: 19,
            }],
            tabs: vec![TabMemory {
                id: 7,
                max_kps: 11,
                max_kps_at: Some(1_764_695_000),
                history: vec![SessionRecord {
                    started_at: 1_764_690_000,
                    ended_at: 1_764_700_000,
                    presses: 50,
                    max_kps: 11,
                }],
            }],
        };
        p
    }

    /// Preset del esquema 2 (sin pestañas).
    const SCHEMA2: &str = r##"{
  "schema_version": 2, "app": "KPS Counter", "name": "osu!mania",
  "created_at": "2026-12-01T10:00:00Z", "saved_at": "2026-12-02T12:00:00Z",
  "configuration": {
    "inputs": [
      { "id": "key:0x0020", "line": 0, "position": 0 }, { "id": "key:0x0021", "line": 0, "position": 1 },
      { "id": "key:0x0024", "line": 1, "position": 0 }, { "id": "mouse:MB4", "line": 1, "position": 1 }
    ],
    "layout": { "orientation": "rows" }, "opacity": 90,
    "autosave": { "mode": "interval", "interval_ms": 2000, "unit": "s" },
    "kps_display": { "decimals_enabled": true, "decimals": 2 }
  },
  "memory": { "total_presses": 29579, "max_kps": 68,
    "per_key": [ { "input": "key:0x0020", "presses": 15000 }, { "input": "mouse:MB4", "presses": 14579 } ],
    "sessions": 3, "history": [] }
}"##;

    #[test]
    fn schema2_presets_get_one_default_tab_without_losing_anything() {
        let (p, warnings, _) = from_json(SCHEMA2, "x").unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(p.config.tabs.len(), 1);
        assert_eq!(p.config.tabs[0].lines, 2);
        assert_eq!(p.config.lines, vec![2, 2], "misma distribución que antes");
        assert_eq!(p.config.keys.len(), 4);
        assert_eq!(p.config.stats_scope, StatsScope::Independent);
        assert_eq!(p.config.opacity, 90);
        assert_eq!(p.config.autosave.interval_ms, 2000);
        assert!(p.config.kps_display.decimals_enabled);
        assert_eq!((p.memory.total_presses, p.memory.max_kps), (29579, 68));
        assert_eq!(p.memory.get(KeyId::mouse_button(4).unwrap()), 14579);
        // Guardado con el esquema 3 y releído: idéntico.
        let (again, w, _) = from_json(&to_json(&p, 1), "x").unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(again, p);
        // Al abrirlo se guarda una copia exacta del original.
        let dir = temp_dir("schema2");
        let path = dir.join("osu!mania.json");
        fs::write(&path, SCHEMA2).unwrap();
        let loaded = open_preset(&path).unwrap();
        assert_eq!(loaded.schema, 2);
        let copies: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".schema2-"))
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(fs::read_to_string(copies[0].path()).unwrap(), SCHEMA2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn json_tabs_never_duplicate_an_entry_and_unknown_tabs_fall_back() {
        let text = r##"{ "schema_version": 3, "name": "d",
          "configuration": {
            "tabs": [ { "id": 1, "name": "A" }, { "id": 2, "name": "B" }, { "id": 2, "name": "otra con id repetido" } ],
            "active_tab": 2,
            "inputs": [
              { "id": "key:0x002C", "tab": 1, "line": 0, "position": 0 },
              { "id": "key:0x002C", "tab": 2, "line": 0, "position": 0 },
              { "id": "key:0x002D", "tab": 2, "line": 0, "position": 1 },
              { "id": "mouse:MB1", "tab": 9, "line": 0, "position": 1 }
            ] } }"##;
        let (p, warnings, _) = from_json(text, "x").unwrap();
        assert_eq!(p.config.tabs.len(), 2);
        assert_eq!(p.config.keys.iter().filter(|&&k| k == KeyId::Z).count(), 1);
        assert_eq!(
            p.config.view(0).0,
            vec![KeyId::Z, KeyId::mouse_button(1).unwrap()]
        );
        assert_eq!(p.config.view(1).0, vec![KeyId::X]);
        assert_eq!(p.config.active_tab, 1);
        // Pestaña repetida, pestaña inexistente y entrada repetida.
        assert_eq!(warnings.len(), 3, "{warnings:?}");
    }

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
    fn utc_format_and_parse_roundtrip() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(951_782_400), "2000-02-29T00:00:00Z");
        for t in [0, 951_782_400, 1_764_612_345, 4_102_444_799, -86_400] {
            assert_eq!(parse_utc(&format_utc(t)), Some(t));
        }
        assert_eq!(parse_utc("2026-04-31T00:00:00Z"), None);
        assert_eq!(parse_utc("2026-12-01 18:00:00"), None);
        assert_eq!(parse_utc("2026-13-01T00:00:00Z"), None);
    }

    #[test]
    fn columns_with_gaps_load_as_saved_and_bad_ones_go_to_the_first_free_cell() {
        let text = r#"{ "schema_version": 3, "configuration": { "inputs": [
            { "id": "key:0x002C", "line": 0, "position": 0 },
            { "id": "key:0x002D", "line": 0, "position": 2 },
            { "id": "key:0x002E", "line": 0, "position": 2 },
            { "id": "key:0x002F", "line": 0, "position": 500 },
            { "id": "key:0x001E", "line": 1, "position": 4 }
        ] } }"#;
        let (p, warnings, _) = from_json(text, "x").unwrap();
        let c = &p.config;
        let names: Vec<String> = c.view(0).0.iter().map(|k| k.id_string()).collect();
        assert_eq!(
            names,
            [
                "key:0x002C",
                "key:0x002E",
                "key:0x002D",
                "key:0x002F",
                "key:0x001E"
            ]
        );
        // Z y X conservan su columna; C (repetida) y V (fuera del ancho) van a la primera
        // celda libre; A conserva su hueco (columna 4 de la segunda fila).
        assert_eq!(c.view_cols(0), vec![0, 1, 2, 3, 4]);
        let relocated = warnings
            .iter()
            .filter(|w| w.contains("key:0x002E") || w.contains("key:0x002F"))
            .count();
        assert_eq!(relocated, 2, "{warnings:?}");
        // Guardar y volver a cargar conserva exactamente el acomodo.
        let again = from_json(&to_json(&p, 1), "x").unwrap().0;
        assert_eq!(again.config, p.config);
        assert_eq!(again.config.view_cols(0), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn json_roundtrip_preserves_configuration_and_memory() {
        let p = sample();
        let text = to_json(&p, 1_764_700_001);
        let (back, warnings, saved) = from_json(&text, "x").unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back, p);
        assert_eq!(saved, 1_764_700_001);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["schema_version"], SCHEMA_VERSION);
        let inputs = &v["configuration"]["inputs"];
        assert_eq!(inputs[0]["id"], "key:0x002C");
        assert_eq!(inputs[0]["device"], "keyboard");
        assert_eq!(
            (inputs[0]["line"].as_u64(), inputs[0]["position"].as_u64()),
            (Some(0), Some(0))
        );
        assert_eq!(inputs[3]["id"], "mouse:MB4");
        assert_eq!(inputs[3]["device"], "mouse");
        assert_eq!(inputs[3]["label"], "MB4");
        // Las líneas son relativas a cada pestaña: la quinta entrada está en «Ratón», línea 0.
        assert_eq!(
            (
                inputs[4]["tab"].as_u64(),
                inputs[4]["line"].as_u64(),
                inputs[4]["position"].as_u64()
            ),
            (Some(7), Some(0), Some(3)),
            "«position» es la columna (con el hueco), no el índice"
        );
        assert_eq!(inputs[3]["position"].as_u64(), Some(1));
        assert_eq!(inputs[2]["tab"].as_u64(), Some(1));
        assert_eq!(v["configuration"]["tabs"][1]["name"], "Ratón 🖱");
        assert_eq!(v["configuration"]["active_tab"].as_u64(), Some(7));
        assert_eq!(v["configuration"]["stats_scope"], "shared");
        assert_eq!(v["memory"]["tabs"][0]["max_kps"].as_u64(), Some(11));
        assert_eq!(v["configuration"]["layout"]["orientation"], "columns");
        assert_eq!(v["memory"]["per_key"][3]["input"], "mouse:MB4");
        assert_eq!(v["memory"]["per_key"][4]["input"], "mouse:SCROLL_DOWN");
    }

    /// Archivo del esquema 1.
    const SCHEMA1: &str = r##"{
  "schema_version": 1,
  "app": "KPS Counter",
  "name": "Antiguo",
  "created_at": "2026-11-30T10:00:00Z",
  "saved_at": "2026-11-30T12:00:00Z",
  "configuration": {
    "keys": ["0x002C", "0x002D", "0xE01C"],
    "compact": false, "borderless": true, "always_on_top": true,
    "transparent_background": false, "click_through": false, "opacity": 80,
    "background_color": "#16181D", "text_color": "#F2F4F8", "accent_color": "#FF66AA",
    "hotkey": { "vk": 75, "mods": 6 }, "window": null, "show_session_stats": false
  },
  "memory": {
    "total_presses": 1020, "max_kps": 17, "max_kps_at": "2026-11-30T11:00:00Z",
    "per_key": [ { "key": "0x002C", "presses": 600 }, { "key": "0x002D", "presses": 420 } ],
    "sessions": 4, "active_seconds": 3600,
    "first_used_at": "2026-11-30T10:00:00Z", "last_used_at": "2026-11-30T12:00:00Z",
    "history": []
  }
}"##;

    #[test]
    fn schema1_files_are_migrated_without_losses() {
        let (p, warnings, _) = from_json(SCHEMA1, "x").unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            p.config.keys,
            vec![KeyId::Z, KeyId::X, KeyId::from_code(0xE01C).unwrap()]
        );
        assert_eq!(
            p.config.lines,
            vec![3],
            "las teclas antiguas quedan en una fila"
        );
        assert!(!p.config.vertical);
        assert!(p.config.borderless);
        assert_eq!(p.config.opacity, 80);
        assert_eq!(p.memory.total_presses, 1020);
        assert_eq!((p.memory.get(KeyId::Z), p.memory.get(KeyId::X)), (600, 420));
        assert_eq!((p.memory.max_kps, p.memory.sessions), (17, 4));
        // Guardado con el esquema 2 y releído: idéntico.
        let (again, w, _) = from_json(&to_json(&p, 1), "x").unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(again, p);
    }

    #[test]
    fn inputs_with_lines_positions_and_invalid_entries() {
        let text = r##"{
            "schema_version": 2,
            "configuration": {
                "inputs": [
                    { "id": "mouse:SCROLL_UP", "line": 5, "position": 0 },
                    { "id": "key:0x002D", "line": 0, "position": 1 },
                    { "id": "key:0x002C", "line": 0, "position": 0 },
                    { "id": "mouse:MB5", "line": 2, "position": 3 },
                    { "id": "mouse:MB4", "line": 2, "position": 1 },
                    { "id": "key:0x002C", "line": 9 },
                    { "id": "mouse:MB9X" },
                    { "line": 1 },
                    { "id": "key:0x0039", "line": "dos" }
                ],
                "layout": { "orientation": "diagonal" }
            }
        }"##;
        let (p, warnings, _) = from_json(text, "x").unwrap();
        let mb = |n| KeyId::mouse_button(n).unwrap();
        assert_eq!(
            p.config.keys,
            vec![
                KeyId::Z,
                KeyId::X,
                mb(4),
                mb(5),
                KeyId::wheel(crate::keys::Wheel::Up)
            ]
        );
        // Los números de línea solo ordenan (0, 2, 5 → tres líneas); el duplicado se descarta.
        assert_eq!(p.config.lines, vec![2, 2, 1]);
        assert!(!p.config.vertical, "orientación inválida: filas");
        // Nombre ausente, tres entradas inválidas, la repetida y la orientación.
        assert_eq!(warnings.len(), 6, "{warnings:?}");
        // Sin «inputs» ni «keys»: Z y X.
        let (p, _, _) = from_json(r#"{"schema_version": 2, "name": "a"}"#, "x").unwrap();
        assert_eq!((p.config.keys.len(), p.config.lines.clone()), (2, vec![2]));
    }

    #[test]
    fn opening_a_schema1_file_keeps_a_copy_of_the_original() {
        let dir = temp_dir("schema1");
        let path = dir.join("Antiguo.json");
        fs::write(&path, SCHEMA1).unwrap();
        let loaded = open_preset(&path).unwrap();
        assert_eq!((loaded.schema, loaded.source), (1, Source::Main));
        let copies: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".schema1-"))
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(fs::read_to_string(copies[0].path()).unwrap(), SCHEMA1);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            SCHEMA1,
            "abrir no modifica nada"
        );
        // Tras guardar con el esquema 2, abrirlo otra vez no crea más copias.
        atomic_write(&path, &to_json(&loaded.preset, now_unix())).unwrap();
        let again = open_preset(&path).unwrap();
        assert_eq!(again.schema, SCHEMA_VERSION);
        assert_eq!(again.preset.memory.total_presses, 1020);
        let n = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".schema1-"))
            .count();
        assert_eq!(n, 1);
        // El catálogo no lista las copias (no son .json).
        assert_eq!(Catalog::scan(&dir).entries.len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn new_preset_has_defaults_and_empty_memory() {
        let p = Preset::new("  Nuevo  ", 10);
        assert_eq!(p.name, "Nuevo");
        assert_eq!(p.config.keys, vec![KeyId::Z, KeyId::X]);
        assert_eq!(p.memory, Memory::default());
        assert_eq!(
            (p.memory.total_presses, p.memory.max_kps, p.memory.sessions),
            (0, 0, 0)
        );
    }

    #[test]
    fn invalid_fields_fall_back_without_losing_memory() {
        let text = r##"{
            "schema_version": 1,
            "name": "dañado parcial",
            "configuration": { "keys": ["0x002C", "zz", 5], "opacity": 3, "compact": "sí",
                               "accent_color": "#12345", "hotkey": { "vk": 90, "mods": 0 },
                               "window": { "x": 1 }, "desconocido": true },
            "memory": { "total_presses": 10, "per_key": [{ "key": "0x002C", "presses": 40 }, {"key": 1}],
                        "max_kps": 12, "last_used_at": "ayer", "history": [ {"started_at": 3} ] }
        }"##;
        let (p, warnings, _) = from_json(text, "x").unwrap();
        assert_eq!(p.config.keys, vec![KeyId::Z]);
        assert_eq!(p.config.opacity, 100);
        assert!(!p.config.compact);
        assert_eq!(p.config.hotkey, Hotkey::DEFAULT);
        assert_eq!(p.config.window, None);
        assert_eq!(p.memory.max_kps, 12);
        assert_eq!(
            p.memory.total_presses, 40,
            "total corregido a la suma por tecla"
        );
        assert_eq!(p.memory.last_used_at, None);
        assert!(p.memory.history.is_empty());
        assert!(warnings.len() >= 9, "{warnings:?}");
    }

    #[test]
    fn rejects_non_presets_damaged_and_newer_files() {
        assert!(matches!(
            from_json("{ no json", "x"),
            Err(LoadError::Damaged(_))
        ));
        assert!(matches!(
            from_json("[1,2]", "x"),
            Err(LoadError::Damaged(_))
        ));
        assert!(matches!(
            from_json(r#"{"name":"a"}"#, "x"),
            Err(LoadError::Damaged(_))
        ));
        assert_eq!(
            from_json(r#"{"schema_version": 99}"#, "x").unwrap_err(),
            LoadError::Newer(99)
        );
        // Campos ausentes = valores predeterminados (compatibilidad hacia atrás).
        let (p, w, _) = from_json(r#"{"schema_version": 1}"#, "archivo").unwrap();
        assert_eq!(p.name, "archivo");
        assert_eq!(p.config, Config::default());
        assert_eq!(w.len(), 1);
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

    #[test]
    fn atomic_write_keeps_backup_and_recovers() {
        let dir = temp_dir("atomic");
        let path = dir.join("a.json");
        let mut p = sample();
        atomic_write(&path, &to_json(&p, 100)).unwrap();
        assert!(!temp_path(&path).exists());
        p.memory.total_presses = 9999;
        p.memory.per_key.clear();
        atomic_write(&path, &to_json(&p, 200)).unwrap();
        // .bak = versión anterior.
        let bak = load_file(&backup_path(&path)).unwrap();
        assert_eq!(bak.preset.memory.total_presses, 1500);

        // Archivo principal dañado (p. ej. corte de luz): se recupera la copia de seguridad.
        fs::write(&path, "{\"schema_version\": 1, \"name\": \"tru").unwrap();
        let l = load_file(&path).unwrap();
        assert_eq!(l.source, Source::Backup);
        assert_eq!(l.preset.memory.total_presses, 1500);
        // Al abrirlo, el archivo dañado se aparta en lugar de sobrescribirse.
        let opened = open_preset(&path).unwrap();
        assert_eq!(opened.source, Source::Backup);
        assert!(!path.exists());
        let kept: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".damaged-"))
            .collect();
        assert_eq!(kept.len(), 1);

        // Cierre inesperado entre escribir el .tmp y renombrarlo: gana la copia más reciente.
        atomic_write(&path, &to_json(&sample(), 300)).unwrap();
        p.memory.total_presses = 4242;
        fs::write(temp_path(&path), to_json(&p, 400)).unwrap();
        let l = load_file(&path).unwrap();
        assert_eq!(
            (l.source, l.preset.memory.total_presses),
            (Source::Temp, 4242)
        );
        // Un .tmp a medio escribir se ignora.
        fs::write(temp_path(&path), "{\"schema_vers").unwrap();
        assert_eq!(load_file(&path).unwrap().source, Source::Main);

        assert_eq!(
            load_file(&dir.join("no.json")).unwrap_err(),
            LoadError::Missing
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn newer_schema_is_never_replaced_by_backup() {
        let dir = temp_dir("newer");
        let path = dir.join("n.json");
        atomic_write(&path, &to_json(&sample(), 1)).unwrap();
        atomic_write(&path, r#"{"schema_version": 7, "name": "futuro"}"#).unwrap();
        assert_eq!(load_file(&path).unwrap_err(), LoadError::Newer(7));
        assert!(open_preset(&path).is_err());
        assert!(
            path.exists(),
            "no se toca un archivo de una versión más reciente"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn file_names_are_safe_and_unique() {
        assert_eq!(file_stem_for("osu! mania 4K"), "osu! mania 4K");
        assert_eq!(file_stem_for("a/b:c*?"), "a_b_c__");
        assert_eq!(file_stem_for("  ...  "), "preset");
        assert_eq!(file_stem_for("con"), "_con");
        assert_eq!(file_stem_for("fin. "), "fin");
        let dir = temp_dir("unique");
        let first = create_preset(&dir, &Preset::new("Mismo", 1)).unwrap();
        let second = create_preset(&dir, &Preset::new("Mismo", 1)).unwrap();
        assert_ne!(first, second);
        assert!(second.to_string_lossy().ends_with("Mismo (2).json"));
        assert_eq!(load_file(&first).unwrap().preset.name, "Mismo");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn catalog_lists_searches_detects_new_files_and_latest() {
        let dir = temp_dir("catalog");
        let mut a = Preset::new("Geometry Dash", 1);
        a.memory.last_used_at = Some(500);
        let mut b = Preset::new("osu! Standard", 1);
        b.memory.last_used_at = Some(900);
        b.memory.total_presses = 42;
        create_preset(&dir, &a).unwrap();
        create_preset(&dir, &b).unwrap();
        fs::write(dir.join("roto.json"), "no es json").unwrap();
        fs::write(dir.join("notas.txt"), "ignorado").unwrap();

        let mut cat = Catalog::scan(&dir);
        assert_eq!(cat.entries.len(), 2);
        assert_eq!(cat.rejected.len(), 1);
        assert_eq!(cat.latest().unwrap().preset.name, "osu! Standard");
        assert_eq!(
            cat.entries[0].preset.name, "osu! Standard",
            "más reciente primero"
        );
        assert_eq!(cat.search("OSU").len(), 1);
        assert_eq!(cat.search("a").len(), 2);
        assert_eq!(cat.search("  dash ").len(), 1);
        assert_eq!(cat.search("").len(), 2);
        assert!(cat.search("zzz").is_empty());
        assert!(cat.name_taken("geometry dash"));
        assert!(!cat.refresh(), "sin cambios no se relee nada");

        // Un archivo nuevo aparece en la siguiente actualización; no hay límite de presets.
        for i in 0..60 {
            create_preset(&dir, &Preset::new(&format!("Extra {i}"), 1)).unwrap();
        }
        assert!(cat.refresh());
        assert_eq!(cat.entries.len(), 62);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn legacy_ini_is_imported_without_touching_it() {
        let dir = temp_dir("legacy");
        let ini = dir.join("config.ini");
        let text = "keys = 0x0076, 0x002C\ncompact = true\nopacity = 60\n";
        fs::write(&ini, text).unwrap();
        let p = from_legacy_ini(&ini, 77).unwrap();
        assert_eq!(p.config.keys.len(), 2);
        assert!(p.config.compact);
        assert_eq!(p.config.opacity, 60);
        assert_eq!(p.memory, Memory::default());
        assert_eq!(fs::read_to_string(&ini).unwrap(), text);
        assert!(from_legacy_ini(&dir.join("no.ini"), 1).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saver_writes_last_version_and_flushes() {
        let dir = temp_dir("saver");
        let path = dir.join("s.json");
        let saver = Saver::new();
        for i in 0..50u64 {
            let mut p = sample();
            p.memory.total_presses = 2000 + i;
            saver.save(path.clone(), to_json(&p, i as i64));
        }
        saver.flush();
        assert_eq!(load_file(&path).unwrap().preset.memory.total_presses, 2049);
        assert!(saver.take_error().is_none());
        drop(saver);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn search_is_case_insensitive_and_partial() {
        assert!(matches_query("MANIA", "osu!mania 7K"));
        assert!(matches_query("ñ", "Configuración Ñandú"));
        assert!(!matches_query("taiko", "osu!mania"));
    }

    // --- Autoguardado por pulsación ---------------------------------------------------------

    use crate::stats::SessionStats;
    use std::time::{Duration, Instant};

    fn press_ctx(
        path: &Path,
        memory: Memory,
        stats: &SessionStats,
        committed: Ledger,
    ) -> PressContext {
        PressContext {
            path: path.to_path_buf(),
            name: "prueba".into(),
            created_at: 1_764_612_000,
            config: Config::default(),
            memory,
            committed,
            session_start: now_unix(),
            record: (0, 0),
            session: stats.press_record(),
        }
    }

    fn saved_memory(path: &Path) -> Memory {
        let text = fs::read_to_string(path).unwrap();
        from_json(&text, "prueba").expect("JSON válido").0.memory
    }

    fn keys() -> [KeyId; 2] {
        [KeyId::Z, KeyId::X]
    }

    /// Cada pulsación produce exactamente una escritura, en orden, y el archivo refleja justo esa
    /// pulsación (ni una de menos ni una de más) tras cada escritura.
    #[test]
    fn per_press_writes_every_press_in_order() {
        let dir = temp_dir("press-order");
        let path = dir.join("a.json");
        let memory = Memory {
            total_presses: 1000,
            ..Memory::default()
        };
        let mut stats = SessionStats::new(&keys());
        let (err, st) = (Mutex::new(None), SaverStats::default());
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &path,
                memory,
                &stats,
                Ledger::default(),
            ))),
            false,
            &err,
            &st,
        );
        assert!(!path.exists(), "activar el modo sin `write` no escribe");
        let t0 = Instant::now();
        for i in 1..=200u64 {
            stats.register((i % 2) as usize, t0 + Duration::from_millis(i));
            mode.press(stats.press_record(), &err, &st);
            let m = saved_memory(&path);
            assert_eq!(m.total_presses, 1000 + i);
            assert_eq!(m.get(KeyId::Z) + m.get(KeyId::X), i);
        }
        assert_eq!(st.press_requests.load(Ordering::Relaxed), 200);
        assert_eq!(st.press_writes.load(Ordering::Relaxed), 200);
        assert_eq!(st.failures.load(Ordering::Relaxed), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Con el hilo real y una ráfaga más rápida que el disco: ninguna solicitud se agrupa ni se
    /// pierde (una escritura por solicitud) y el archivo final contiene el estado más reciente.
    #[test]
    fn per_press_saver_thread_never_drops_requests() {
        let dir = temp_dir("press-burst");
        let path = dir.join("a.json");
        let other = dir.join("otro.json");
        fs::write(&other, "{\"intacto\": true}").unwrap();
        let mut stats = SessionStats::new(&keys());
        let saver = Saver::new();
        saver.set_context(
            Some(press_ctx(
                &path,
                Memory::default(),
                &stats,
                Ledger::default(),
            )),
            false,
        );
        let sink = saver.press_sink().expect("hilo de guardado");
        let t0 = Instant::now();
        let n = 2000u64;
        let started = Instant::now();
        for i in 1..=n {
            stats.register((i % 2) as usize, t0 + Duration::from_micros(i * 100));
            sink.send(stats.press_record());
        }
        let enqueue = started.elapsed();
        saver.flush();
        assert_eq!(saver.stats.press_requests.load(Ordering::Relaxed), n);
        assert_eq!(saver.stats.press_writes.load(Ordering::Relaxed), n);
        assert_eq!(saver.stats.failures.load(Ordering::Relaxed), 0);
        assert_eq!(saved_memory(&path).total_presses, n);
        // Encolar no espera al disco (2000 envíos muy por debajo de 2000 escrituras).
        assert!(
            enqueue < Duration::from_millis(200),
            "encolar tardó {enqueue:?}"
        );
        assert_eq!(fs::read_to_string(&other).unwrap(), "{\"intacto\": true}");
        assert!(!temp_path(&path).exists(), "no queda ningún .tmp");
        drop(saver);
        let _ = fs::remove_dir_all(&dir);
    }

    /// «Reiniciar estadísticas de la sesión»: pulsaciones de la generación nueva que llegan antes
    /// que su contexto se aplazan y se escriben después, sin contar nada dos veces.
    #[test]
    fn per_press_defers_presses_of_a_future_generation() {
        let dir = temp_dir("press-gen");
        let path = dir.join("a.json");
        let mut stats = SessionStats::new(&keys());
        let (err, st) = (Mutex::new(None), SaverStats::default());
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &path,
                Memory::default(),
                &stats,
                Ledger::default(),
            ))),
            false,
            &err,
            &st,
        );
        let t0 = Instant::now();
        for i in 1..=10u64 {
            stats.register(0, t0 + Duration::from_millis(i));
            mode.press(stats.press_record(), &err, &st);
        }
        let committed = stats.take(); // generación 1
        stats.register(1, t0 + Duration::from_millis(50));
        mode.press(stats.press_record(), &err, &st); // llega antes que su contexto
        assert_eq!(
            st.press_writes.load(Ordering::Relaxed),
            10,
            "aplazada, sin escribir"
        );
        assert_eq!(saved_memory(&path).total_presses, 10);
        mode.context(
            Some(Box::new(press_ctx(
                &path,
                Memory::default(),
                &stats,
                committed,
            ))),
            false,
            &err,
            &st,
        );
        assert_eq!(st.press_writes.load(Ordering::Relaxed), 11);
        assert_eq!(st.press_requests.load(Ordering::Relaxed), 11);
        let m = saved_memory(&path);
        assert_eq!(m.total_presses, 11);
        assert_eq!((m.get(KeyId::Z), m.get(KeyId::X)), (10, 1));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Al cambiar de preset, las pulsaciones solo se escriben en el preset activo: el anterior no
    /// vuelve a modificarse y el resto de archivos no se tocan.
    #[test]
    fn per_press_never_writes_another_profile() {
        let dir = temp_dir("press-profiles");
        let (a, b) = (dir.join("a.json"), dir.join("b.json"));
        let mut stats = SessionStats::new(&keys());
        let (err, st) = (Mutex::new(None), SaverStats::default());
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &a,
                Memory::default(),
                &stats,
                Ledger::default(),
            ))),
            false,
            &err,
            &st,
        );
        let t0 = Instant::now();
        for i in 1..=5u64 {
            stats.register(0, t0 + Duration::from_millis(i));
            mode.press(stats.press_record(), &err, &st);
        }
        let a_bytes = fs::read(&a).unwrap();
        // Cambio de preset: la interfaz desactiva el modo, retira la sesión y envía el nuevo
        // contexto (memoria propia de B).
        mode.context(None, false, &err, &st);
        let _ = stats.take();
        let b_memory = Memory {
            total_presses: 77,
            ..Memory::default()
        };
        mode.context(
            Some(Box::new(press_ctx(&b, b_memory, &stats, Ledger::default()))),
            false,
            &err,
            &st,
        );
        for i in 1..=3u64 {
            stats.register(1, t0 + Duration::from_millis(100 + i));
            mode.press(stats.press_record(), &err, &st);
        }
        assert_eq!(fs::read(&a).unwrap(), a_bytes, "A no cambia");
        assert_eq!(saved_memory(&b).total_presses, 80);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Un error de escritura se notifica (y se cuenta) sin detener las solicitudes siguientes; con
    /// el modo desactivado, las pulsaciones en cola no escriben nada.
    #[test]
    fn per_press_reports_errors_and_respects_off() {
        let dir = temp_dir("press-err");
        let bad = dir.join("a.json");
        // Una carpeta ocupa el lugar del temporal: cada escritura falla.
        fs::create_dir_all(temp_path(&bad)).unwrap();
        let mut stats = SessionStats::new(&keys());
        let (err, st) = (Mutex::new(None), SaverStats::default());
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &bad,
                Memory::default(),
                &stats,
                Ledger::default(),
            ))),
            false,
            &err,
            &st,
        );
        let t0 = Instant::now();
        for i in 1..=3u64 {
            stats.register(0, t0 + Duration::from_millis(i));
            mode.press(stats.press_record(), &err, &st);
        }
        assert_eq!(st.failures.load(Ordering::Relaxed), 3);
        assert_eq!(st.press_requests.load(Ordering::Relaxed), 3);
        assert!(err
            .lock()
            .unwrap()
            .as_deref()
            .is_some_and(|e| e.contains(".json")));
        mode.context(None, false, &err, &st);
        stats.register(0, t0 + Duration::from_millis(10));
        mode.press(stats.press_record(), &err, &st);
        assert_eq!(
            st.press_writes.load(Ordering::Relaxed),
            3,
            "desactivado: sin escribir"
        );
        assert!(!bad.exists(), "ningún archivo a medio escribir");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1); // solo la carpeta del obstáculo
        let _ = fs::remove_dir_all(&dir);
    }

    /// El archivo escrito por pulsación solo contiene contadores agregados: ningún texto escrito.
    #[test]
    fn per_press_file_holds_counts_only() {
        let dir = temp_dir("press-text");
        let path = dir.join("a.json");
        let mut stats = SessionStats::new(&keys());
        let (err, st) = (Mutex::new(None), SaverStats::default());
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &path,
                Memory::default(),
                &stats,
                Ledger::default(),
            ))),
            false,
            &err,
            &st,
        );
        let t0 = Instant::now();
        for (i, slot) in [0usize, 1, 1, 0, 1].into_iter().enumerate() {
            stats.register(slot, t0 + Duration::from_millis(i as u64));
            mode.press(stats.press_record(), &err, &st);
        }
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let memory = v["memory"].as_object().unwrap();
        let mut fields: Vec<&str> = memory.keys().map(String::as_str).collect();
        fields.sort_unstable();
        assert!(
            !fields
                .iter()
                .any(|f| f.contains("text") || f.contains("sequence") || f.contains("log")),
            "{fields:?}"
        );
        // Sin secuencia ni orden de pulsaciones: solo totales por entrada.
        let m = saved_memory(&path);
        assert_eq!((m.get(KeyId::Z), m.get(KeyId::X)), (2, 3));
        let _ = fs::remove_dir_all(&dir);
    }
}
