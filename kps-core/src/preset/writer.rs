//! Escritura del JSON de un perfil (esquema actual).

use super::{format_utc, Preset, SessionRecord, SCHEMA_VERSION};
use crate::keys::{Device, KeyId};
use serde_json::{json, Value};
use std::sync::OnceLock;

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
                // «position» es la posición de la entrada en cuartos de casilla (con huecos);
                // «width» y «height» solo se escriben si está estirada, y «offset» si empieza por
                // debajo del inicio de su línea.
                let position = c.column_of(key).unwrap_or(index * crate::layout::UNIT);
                let mut entry = json!({
                    "id": key.id_string(),
                    "device": device_name(key),
                    "label": label(key),
                    "tab": tab,
                    "line": line,
                    "position": position,
                });
                let span = c.span_of(key);
                if (span.w, span.h) != (crate::layout::UNIT as u8, crate::layout::UNIT as u8) {
                    entry["width"] = json!(span.w);
                    entry["height"] = json!(span.h);
                }
                if span.drop > 0 {
                    entry["offset"] = json!(span.drop);
                }
                inputs.push(entry);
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
            "layout": {
                "orientation": if c.vertical { "columns" } else { "rows" },
                "spacing": match c.spacing {
                    crate::layout::Spacing::Full => "full",
                    crate::layout::Spacing::Half => "half",
                    crate::layout::Spacing::Quarter => "quarter",
                },
            },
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
            "features": crate::features::to_json(&c.features),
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
            "taps": m.taps.iter().map(|t| json!({
                "at": format_utc(t.at),
                "seconds": t.seconds,
                "presses": t.presses,
                "max_kps": t.max_kps,
                "avg_kps": t.avg_kps(),
                "bpm": t.bpm(),
                "interval_sd_ms": t.sd_ms(),
            })).collect::<Vec<_>>(),
        },
    });
    let mut text = serde_json::to_string_pretty(&doc).unwrap_or_default();
    text.push('\n');
    text
}
