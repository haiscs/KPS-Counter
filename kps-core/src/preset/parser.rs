//! Lectura y validación del JSON de un perfil (todos los esquemas conocidos).

use super::migration::migrate;
use super::{
    parse_utc, LoadError, Memory, Preset, SessionRecord, TabMemory, TapRecord, MAX_HISTORY,
};
use crate::config::{
    Autosave, AutosaveMode, Config, Hotkey, IntervalUnit, StatsScope, TabDef, WindowGeometry,
    MAX_KPS_DECIMALS, MAX_OPACITY, MIN_KPS_DECIMALS, MIN_OPACITY,
};
use crate::i18n::{tr, trf, T};
use crate::keys::KeyId;
use serde_json::{Map, Value};

/// Máximo de elementos que se leen de cada lista del archivo (entradas, pestañas, teclas,
/// pulsaciones por entrada, memoria por pestaña). Un perfil válido nunca se acerca: hay como
/// mucho 32 entradas y 32 pestañas, y menos de 1000 entradas distintas posibles. Así una lista
/// manipulada no multiplica el trabajo ni los avisos.
pub const MAX_LIST_ITEMS: usize = 4096;

/// Los primeros `max` elementos de una lista, con un aviso si sobran.
fn capped<'a>(
    items: &'a [Value],
    what: &str,
    max: usize,
    warnings: &mut Vec<String>,
) -> &'a [Value] {
    if items.len() > max {
        warnings.push(trf(T::WarnTooManyItems, &[&what, &max, &items.len()]));
        &items[..max]
    } else {
        items
    }
}

/// Las últimas [`MAX_HISTORY`] sesiones de un historial: las anteriores se descartarían igual.
fn recent(items: &[Value]) -> &[Value] {
    &items[items.len().saturating_sub(MAX_HISTORY)..]
}

/// Texto breve de un elemento para los avisos: uno enorme no agranda el mensaje.
fn brief(item: &Value) -> String {
    const MAX_CHARS: usize = 80;
    let text = item.to_string();
    match text.char_indices().nth(MAX_CHARS) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text,
    }
}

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
pub fn parse_key(v: &Value) -> Option<KeyId> {
    KeyId::parse_id(v.as_str()?)
}

/// Entradas por pestaña → línea, columna de cada entrada y tamaño de las estiradas.
type ParsedInputs = (
    Vec<Vec<Vec<KeyId>>>,
    Vec<(KeyId, usize)>,
    Vec<(KeyId, crate::layout::Span)>,
);

/// `configuration.inputs` (esquema 2): entradas con línea y posición. Se ordenan por
/// (línea, posición, orden en el archivo); los números de línea solo determinan el orden, de
/// modo que un hueco (líneas 0 y 3) no crea líneas vacías.
/// `configuration.inputs` agrupadas por pestaña (`tab_ids` en orden; una entrada sin «tab», o
/// con una pestaña que no existe, va a la primera) y dentro de cada una por línea y posición.
///
/// «position» es la **posición** de la entrada dentro de su línea, en cuartos de casilla (desde
/// el esquema 5; los anteriores se convierten al leer), y se respeta tal cual, con huecos (se
/// devuelve como `(entrada, posición)`). Una entrada sin «position» va tras la anterior de su
/// línea; una posición que pisa otra entrada o no cabe se recoloca en el primer hueco libre de
/// su línea, con un aviso. «width» y «height» (cuartos, 4 si faltan) son su tamaño;
/// «offset», cuántos cuartos empieza por debajo del inicio de su línea (0 si falta).
fn parse_inputs(items: &[Value], tab_ids: &[u32], warnings: &mut Vec<String>) -> ParsedInputs {
    let mut entries: Vec<(usize, u64, u64, usize, KeyId)> = Vec::new();
    let mut columns: Vec<(KeyId, usize)> = Vec::new();
    let mut spans: Vec<(KeyId, crate::layout::Span)> = Vec::new();
    for (order, item) in items.iter().enumerate() {
        let key = item.get("id").and_then(parse_key);
        let quarters = |name: &str| {
            item.get(name)
                .and_then(Value::as_u64)
                .map(|n| u8::try_from(n).unwrap_or(u8::MAX))
        };
        if let (Some(key), w, h) = (key, quarters("width"), quarters("height")) {
            let d = crate::layout::Span::default();
            let span = crate::layout::Span {
                w: w.unwrap_or(d.w),
                h: h.unwrap_or(d.h),
                drop: quarters("offset").unwrap_or(0),
            };
            if !span.is_default() && !spans.iter().any(|&(k, _)| k == key) {
                if span.clamped() != span {
                    warnings.push(trf(T::WarnInvalidInput, &[&brief(item)]));
                }
                spans.push((key, span.clamped()));
            }
        }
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
                    warnings.push(tr(T::WarnUnknownTab).to_owned() + " " + &brief(item));
                    Some(0)
                }
            },
            Some(None) => None,
        };
        match (key, line, position, tab) {
            (Some(key), Some(line), Some(position), Some(tab)) => {
                entries.push((tab, line, position, order, key))
            }
            _ => warnings.push(trf(T::WarnInvalidInput, &[&brief(item)])),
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
    (blocks, columns, spans)
}

/// `configuration.tabs`: pestañas con id y nombre (las inválidas se omiten con un aviso).
fn parse_tabs(v: Option<&Value>, warnings: &mut Vec<String>) -> Vec<TabDef> {
    let mut tabs = Vec::new();
    match v {
        None => {}
        Some(Value::Array(items)) => {
            for item in capped(items, "configuration.tabs", MAX_LIST_ITEMS, warnings) {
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
                    _ => warnings.push(trf(T::WarnInvalidTab, &[&brief(item)])),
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
    let mut spans = Vec::new();
    let (keys, lines) = match (s.get("inputs"), s.get("keys")) {
        (Some(Value::Array(items)), _) => {
            let items = capped(items, "configuration.inputs", MAX_LIST_ITEMS, s.warnings);
            let (b, c, sp) = parse_inputs(items, &tab_ids, s.warnings);
            blocks = Some(b);
            columns = c;
            spans = sp;
            (Vec::new(), Vec::new())
        }
        (Some(_), _) => {
            s.invalid("inputs");
            (d.keys.clone(), d.lines.clone())
        }
        // Esquema 1: lista de teclas en una sola fila.
        (None, Some(Value::Array(items))) => {
            let mut keys = Vec::new();
            for item in capped(items, "configuration.keys", MAX_LIST_ITEMS, s.warnings) {
                match parse_key(item).filter(|k| k.is_keyboard()) {
                    Some(k) => keys.push(k),
                    None => s.warnings.push(trf(T::WarnInvalidKey, &[&brief(item)])),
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
    let spacing = s.parsed("layout", d.spacing, |v| {
        use crate::layout::Spacing;
        v.as_object()?;
        match v.get("spacing").map(Value::as_str) {
            None => Some(Spacing::Full),
            Some(Some("full")) => Some(Spacing::Full),
            Some(Some("half")) => Some(Spacing::Half),
            Some(Some("quarter")) => Some(Spacing::Quarter),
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
    let (features, bad) = crate::features::from_json(s.get("features"), parse_key);
    for field in bad {
        s.warnings.push(trf(
            T::WarnInvalidValue,
            &[&format!("configuration.features.{field}")],
        ));
    }
    let line_count = lines.len();
    let mut cfg = Config {
        features,
        autosave,
        kps_display,
        keys,
        lines,
        columns,
        spans,
        spacing,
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
                &[
                    &key.id_string(),
                    &(crate::layout::MAX_COLUMNS / crate::layout::UNIT),
                ],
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
    for item in capped(items, "memory.tabs", MAX_LIST_ITEMS, warnings) {
        let id = item
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok());
        let Some(id) = id.filter(|id| !out.iter().any(|t| t.id == *id)) else {
            warnings.push(trf(T::WarnInvalidTab, &[&brief(item)]));
            continue;
        };
        let history: Vec<SessionRecord> = item
            .get("history")
            .and_then(Value::as_array)
            .map(|h| recent(h).iter().filter_map(parse_session).collect())
            .unwrap_or_default();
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
                for item in capped(items, "memory.per_key", MAX_LIST_ITEMS, s.warnings) {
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
                        None => s.warnings.push(trf(T::WarnInvalidPerKey, &[&brief(item)])),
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
                for item in recent(items) {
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
        taps: parse_taps(s.get("taps"), s.warnings),
    };
    // Coherencia: el total nunca puede ser menor que la suma por tecla.
    let sum: u64 = m.per_key.iter().map(|(_, n)| n).sum();
    if sum > m.total_presses {
        warnings.push(trf(T::WarnTotalFixed, &[&m.total_presses, &sum]));
        m.total_presses = sum;
    }
    m
}

/// `memory.taps`: resultados de la prueba de tapping (los inválidos se descartan con un aviso).
fn parse_taps(v: Option<&Value>, warnings: &mut Vec<String>) -> Vec<TapRecord> {
    let Some(items) = v.and_then(Value::as_array) else {
        if v.is_some() {
            warnings.push(trf(T::WarnInvalidValue, &[&"memory.taps"]));
        }
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in recent(items) {
        let time = item.get("at").and_then(Value::as_str).and_then(parse_utc);
        let milli = |k: &str| {
            item.get(k)
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite() && *x >= 0.0)
        };
        let record = (|| {
            Some(TapRecord {
                at: time?,
                seconds: u32::try_from(item.get("seconds")?.as_u64()?).ok()?,
                presses: item.get("presses")?.as_u64()?,
                max_kps: u32::try_from(item.get("max_kps")?.as_u64()?).ok()?,
                avg_kps_milli: (milli("avg_kps")? * 1000.0).round() as u64,
                bpm_milli: (milli("bpm")? * 1000.0).round() as u64,
                sd_micros: milli("interval_sd_ms").map(|x| (x * 1000.0).round() as u64),
            })
        })();
        match record {
            Some(r) => out.push(r),
            None => warnings.push(trf(T::WarnInvalidValue, &[&"memory.taps"])),
        }
    }
    out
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

/// Analiza y valida un preset. `fallback_name` se usa si falta el nombre (p. ej. el nombre del
/// archivo). Devuelve también los avisos de campos corregidos.
pub fn from_json(text: &str, fallback_name: &str) -> Result<(Preset, Vec<String>, i64), LoadError> {
    parse_document(text, fallback_name).map(|d| (d.preset, d.warnings, d.saved_at))
}

pub(super) struct Document {
    pub(super) preset: Preset,
    pub(super) warnings: Vec<String>,
    pub(super) saved_at: i64,
    pub(super) schema: u64,
}

pub(super) fn parse_document(text: &str, fallback_name: &str) -> Result<Document, LoadError> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::test_util::*;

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

    /// Listas desmesuradas (de un archivo manipulado): solo se procesa hasta el límite, con un
    /// aviso, y de un historial solo las sesiones más recientes. Los avisos no copian elementos
    /// enormes.
    #[test]
    fn oversized_lists_are_capped_before_processing() {
        let session = |i: usize| {
            format!(
                r#"{{"started_at":"2026-01-01T00:00:00Z","ended_at":"2026-01-01T00:00:01Z","presses":{i},"max_kps":1}}"#
            )
        };
        let many = |n: usize, item: &dyn Fn(usize) -> String| {
            (0..n).map(item).collect::<Vec<_>>().join(",")
        };
        let huge_name = "x".repeat(100_000);
        let text = format!(
            r#"{{ "schema_version": 3, "name": "d",
              "configuration": {{
                "tabs": [ {{ "id": 0, "name": "{huge_name}" }}, {tabs} ],
                "inputs": [ {inputs} ] }},
              "memory": {{
                "per_key": [ {per_key} ],
                "history": [ {history} ],
                "tabs": [ {{ "id": 1, "history": [ {history} ] }}, {mem_tabs} ] }} }}"#,
            tabs = many(MAX_LIST_ITEMS * 3, &|i| format!(
                r#"{{"id":{},"name":"t"}}"#,
                i + 1
            )),
            inputs = many(MAX_LIST_ITEMS * 3, &|_| r#"{"id":"key:0x002C"}"#.into()),
            per_key = many(MAX_LIST_ITEMS * 3, &|_| {
                r#"{"input":"key:0x002C","presses":1}"#.into()
            }),
            history = many(MAX_HISTORY * 3, &session),
            mem_tabs = many(MAX_LIST_ITEMS * 3, &|i| format!(r#"{{"id":{}}}"#, i + 2)),
        );
        let (p, warnings, _) = from_json(&text, "x").unwrap();
        assert_eq!(p.config.tabs.len(), crate::tabs::MAX_TABS);
        assert_eq!(p.config.keys, vec![KeyId::Z]);
        assert_eq!(
            p.memory.get(KeyId::Z),
            MAX_LIST_ITEMS as u64,
            "solo los primeros"
        );
        let presses: Vec<u64> = p.memory.history.iter().map(|r| r.presses).collect();
        let last: Vec<u64> = (MAX_HISTORY * 2..MAX_HISTORY * 3)
            .map(|i| i as u64)
            .collect();
        assert_eq!(presses, last, "las sesiones más recientes");
        assert_eq!(p.memory.tabs.len(), MAX_LIST_ITEMS);
        assert_eq!(p.memory.tabs[0].history.len(), MAX_HISTORY);
        for what in [
            "configuration.tabs",
            "configuration.inputs",
            "memory.per_key",
            "memory.tabs",
        ] {
            assert!(
                warnings
                    .iter()
                    .any(|w| w.starts_with(what) && w.contains("4096")),
                "{what}"
            );
        }
        assert!(
            warnings.iter().all(|w| w.chars().count() < 300),
            "ningún aviso copia el nombre enorme"
        );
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
        assert_eq!(c.view_cols(0), vec![0, 4, 8, 12, 16]);
        let relocated = warnings
            .iter()
            .filter(|w| w.contains("key:0x002E") || w.contains("key:0x002F"))
            .count();
        assert_eq!(relocated, 2, "{warnings:?}");
        // Guardar y volver a cargar conserva exactamente el acomodo.
        let again = from_json(&to_json(&p, 1), "x").unwrap().0;
        assert_eq!(again.config, p.config);
        assert_eq!(again.config.view_cols(0), vec![0, 4, 8, 12, 16]);
    }

    #[test]
    fn older_positions_become_quarters_and_sizes_are_read() {
        // Esquema 4 (2.0.0): «position» en casillas → en cuartos, misma distribución.
        let v4 = r#"{ "schema_version": 4, "name": "d", "configuration": { "inputs": [
            { "id": "key:0x002C", "line": 0, "position": 0 },
            { "id": "key:0x002D", "line": 0, "position": 3 }
        ] } }"#;
        let (p, warnings, _) = from_json(v4, "x").unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(p.config.view_cols(0), vec![0, 12]);
        assert_eq!(p.config.spacing, crate::layout::Spacing::Full);
        // Esquema 5: medias casillas, tamaños y paso; un tamaño fuera de límites se ajusta.
        let v5 = r#"{ "schema_version": 5, "name": "d", "configuration": {
            "layout": { "orientation": "rows", "spacing": "quarter" },
            "inputs": [
                { "id": "key:0x002C", "line": 0, "position": 0, "width": 7, "height": 4 },
                { "id": "key:0x002D", "line": 0, "position": 9, "width": 99 },
                { "id": "key:0x002E", "line": 1, "position": 2 }
            ] } }"#;
        let (p, warnings, _) = from_json(v5, "x").unwrap();
        let c = &p.config;
        assert_eq!(c.spacing, crate::layout::Spacing::Quarter);
        assert_eq!(c.view_cols(0), vec![0, 9, 2]);
        assert_eq!(c.span_of(KeyId::Z), crate::layout::Span::new(7, 4));
        assert_eq!(c.span_of(KeyId::X).w, crate::layout::MAX_SPAN_W);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let again = from_json(&to_json(&p, 1), "x").unwrap().0;
        assert_eq!(again.config, p.config);
    }

    #[test]
    fn entries_below_the_start_of_their_line_survive_the_file() {
        // X empieza media casilla por debajo de Z; C, un cuarto por debajo de su línea.
        let text = r#"{ "schema_version": 5, "name": "d", "configuration": { "inputs": [
            { "id": "key:0x002C", "line": 0, "position": 0, "height": 6 },
            { "id": "key:0x002D", "line": 0, "position": 4, "offset": 2 },
            { "id": "key:0x002E", "line": 1, "position": 8, "offset": 1 }
        ] } }"#;
        let (p, warnings, _) = from_json(text, "x").unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let at: Vec<_> = p
            .config
            .view_places(0)
            .1
            .iter()
            .map(|p| (p.x, p.y, p.h))
            .collect();
        assert_eq!(at, vec![(0, 0, 6), (4, 2, 4), (8, 5, 4)]);
        let v: Value = serde_json::from_str(&to_json(&p, 1)).unwrap();
        let inputs = &v["configuration"]["inputs"];
        assert!(inputs[0].get("offset").is_none());
        assert_eq!(inputs[1]["offset"].as_u64(), Some(2));
        assert!(inputs[1].get("width").is_none());
        assert_eq!(from_json(&to_json(&p, 1), "x").unwrap().0.config, p.config);
        // Un valor imposible (dos entradas en el mismo sitio) no se dibuja encima de otra.
        let bad = r#"{ "schema_version": 5, "configuration": { "inputs": [
            { "id": "key:0x002C", "line": 0, "position": 0, "offset": 4 },
            { "id": "key:0x002D", "line": 1, "position": 0 }
        ] } }"#;
        let c = from_json(bad, "x").unwrap().0.config;
        let (_, p) = c.view_places(0);
        assert!(!p[0].overlaps(&p[1]));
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
            (Some(7), Some(0), Some(12)),
            "«position» es la posición en cuartos (con el hueco), no el índice"
        );
        assert_eq!(inputs[3]["position"].as_u64(), Some(0));
        // Solo las entradas estiradas llevan tamaño; el paso va en «layout».
        assert_eq!(
            (inputs[4]["width"].as_u64(), inputs[4]["height"].as_u64()),
            (Some(6), Some(4))
        );
        assert!(inputs[3].get("width").is_none());
        assert_eq!(v["configuration"]["layout"]["spacing"], "half");
        assert_eq!(inputs[2]["tab"].as_u64(), Some(1));
        assert_eq!(v["configuration"]["tabs"][1]["name"], "Ratón 🖱");
        assert_eq!(v["configuration"]["active_tab"].as_u64(), Some(7));
        assert_eq!(v["configuration"]["stats_scope"], "shared");
        assert_eq!(v["memory"]["tabs"][0]["max_kps"].as_u64(), Some(11));
        assert_eq!(v["configuration"]["layout"]["orientation"], "columns");
        assert_eq!(v["memory"]["per_key"][3]["input"], "mouse:MB4");
        assert_eq!(v["memory"]["per_key"][4]["input"], "mouse:SCROLL_DOWN");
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
}
