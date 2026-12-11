//! Archivos de perfil: escritura atómica con copia de seguridad, recuperación y nombres.

use super::fault::{self, Step};
use super::parser::{parse_document, Document};
use super::{now_unix, to_json, utc_parts, LoadError, Preset, SCHEMA_VERSION};
use crate::i18n::{tr, trf, T};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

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
///
/// Si falla en cualquier paso (p. ej. disco lleno), el archivo principal y su copia `.bak`
/// quedan como estaban:
/// - Antes de que el temporal esté completo en disco: el temporal se elimina (no serviría para
///   recuperar nada y ocuparía espacio).
/// - Después: el temporal se conserva, porque es la copia más reciente y válida; al abrir el
///   perfil, la recuperación lo usa.
/// - La copia de seguridad se escribe primero con otro nombre y se renombra al terminar, así
///   que una copia a medias nunca sustituye a la anterior.
pub fn atomic_write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = temp_path(path);
    if let Err(e) = write_synced(path, &tmp, text.as_bytes()) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if path.exists() {
        // Copia (no renombra): el archivo principal sigue existiendo en todo momento.
        let partial = with_suffix(path, ".bak.tmp");
        let copied = fault::copy(path, path, &partial)
            .and_then(|()| fs::rename(&partial, backup_path(path)));
        if let Err(e) = copied {
            let _ = fs::remove_file(&partial);
            return Err(e);
        }
    }
    fault::check(path, Step::Rename)?;
    fs::rename(&tmp, path)
}

/// Escribe el temporal y lo fuerza a disco (`sync_all`).
fn write_synced(path: &Path, tmp: &Path, bytes: &[u8]) -> io::Result<()> {
    fault::check(path, Step::CreateTemp)?;
    let mut file = File::create(tmp)?;
    fault::write(path, &mut file, bytes)?;
    fault::check(path, Step::SyncTemp)?;
    file.sync_all()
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

pub(super) fn file_stem(path: &Path) -> String {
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
        // Un temporal completo solo existe si una escritura no llegó a renombrarlo (cierre
        // inesperado o error justo antes): es más reciente que el principal aunque los dos se
        // guardaran dentro del mismo segundo.
        (Ok(m), Some(t)) if t.saved_at >= m.saved_at => Ok(Loaded::from_doc(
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
    if loaded.source == Source::Temp {
        // El temporal recuperado pasa a ser el archivo principal: si el siguiente guardado
        // fallase, los datos recuperados no dependen de un archivo temporal.
        if fs::rename(temp_path(path), path).is_err() {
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

/// Comprueba que se puede escribir en la carpeta (creándola si hace falta).
pub fn ensure_writable_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let probe = dir.join(format!(".write-test-{}", std::process::id()));
    fs::write(&probe, b"ok")?;
    fs::remove_file(&probe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::test_util::*;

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
}
