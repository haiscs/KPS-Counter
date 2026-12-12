//! Migraciones: esquemas anteriores del JSON y el antiguo `config.ini`.

use super::{LoadError, Memory, Preset, SCHEMA_VERSION};
use crate::config::Config;
use crate::i18n::{tr, trf, T};
use serde_json::{Map, Value};
use std::path::Path;

/// Migraciones entre versiones del esquema. Los esquemas 2, 3 y 4 solo añaden campos (el 4:
/// `configuration.features` y `memory.taps`; el 2 cambia además el formato de los
/// identificadores) y el lector acepta todos los formatos (`configuration.keys` y
/// `memory.per_key[].key` del esquema 1; entradas sin `tab` del esquema 2). El 5 mide
/// `configuration.inputs[].position` en cuartos de casilla en vez de casillas: al leer un
/// archivo anterior se multiplica por 4 (la distribución queda exactamente igual).
pub(super) fn migrate(
    version: u64,
    mut root: Map<String, Value>,
) -> Result<Map<String, Value>, LoadError> {
    match version {
        1..=4 => {
            let inputs = root
                .get_mut("configuration")
                .and_then(|c| c.get_mut("inputs"))
                .and_then(Value::as_array_mut);
            for item in inputs.into_iter().flatten() {
                if let Some(p) = item.get("position").and_then(Value::as_u64) {
                    item["position"] = Value::from(p.saturating_mul(crate::layout::UNIT as u64));
                }
            }
            Ok(root)
        }
        5 => Ok(root),
        v if v > SCHEMA_VERSION => Err(LoadError::Newer(v)),
        v => Err(LoadError::Damaged(trf(T::ErrUnknownSchema, &[&v]))),
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::test_util::*;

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
}
