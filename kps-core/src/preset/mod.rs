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
//! - Recuperación: si el archivo principal falta o está dañado se usa `.tmp` (si es válido y al
//!   menos tan reciente) o `.bak`. Al abrir un preset recuperado, el archivo dañado se conserva
//!   renombrado (`.damaged-<fecha>`) y una copia `.tmp` recuperada pasa a ser el archivo
//!   principal, para que un guardado posterior fallido no pueda borrarla. Una copia `.bak`
//!   dañada nunca sustituye a datos válidos.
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
//!
//! Organización:
//! - `parser`, `writer`, `migration`: lectura y validación, escritura y formatos antiguos.
//! - `storage`: escritura atómica, carga con recuperación, creación y apertura de perfiles.
//! - `memory`, `run`: memoria histórica y la sesión en curso que se suma a ella al guardar.
//! - `autosave`: hilo de guardado y autoguardado por pulsación.
//! - `catalog`: lista de perfiles de la carpeta para el selector.
//! - `time`: fechas UTC (ISO-8601).
//! - `fault` y `recovery_tests`: inyección de fallos de disco y pruebas de recuperación.

mod autosave;
mod catalog;
mod fault;
mod memory;
mod migration;
mod parser;
#[cfg(test)]
mod recovery_tests;
mod run;
mod storage;
#[cfg(test)]
mod test_util;
mod time;
mod writer;

pub use autosave::{compose, Health, PressContext, PressSink, Saver, SaverStats, SAVER_THREAD};
pub use catalog::{matches_query, Catalog, Entry, Rejected};
pub use memory::{Memory, SessionRecord, TabMemory, TapRecord, MAX_HISTORY};
pub use migration::from_legacy_ini;
pub use parser::{from_json, parse_key as parse_key_value, MAX_LIST_ITEMS};
pub use run::ProfileRun;
pub use storage::{
    atomic_write, backup_path, create_preset, dated_copy, ensure_writable_dir, file_stem_for,
    load_file, open_preset, read_limited, temp_path, unique_path, Loaded, Source, MAX_PRESET_BYTES,
};
pub use time::{format_utc, now_unix, parse_utc, utc_parts};
pub use writer::{set_labeler, to_json};

use crate::config::Config;
use crate::i18n::{tr, trf, T};
use std::fmt;

/// Versión actual del esquema JSON.
pub const SCHEMA_VERSION: u64 = 4;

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
