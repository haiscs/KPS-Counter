//! Imágenes y vídeos de los perfiles (carpeta `presets\assets-for-presets`).
//!
//! Estructura:
//! - `assets-for-presets\<Perfil>-Assets\preset-<Perfil>.<ext>`: fondo del perfil.
//! - `assets-for-presets\<Perfil>-Assets\preset-<Perfil>-<Tecla>.<ext>`: imagen de una celda.
//! - `assets-for-presets\_Universal-Assets\universal.<ext>`: fondo para los perfiles sin uno
//!   propio (el `_` evita chocar con un perfil llamado «Universal»).
//!
//! Los caracteres que Windows no admite en un nombre de archivo se sustituyen por `_`. El archivo
//! elegido se copia (el perfil queda portátil). Renombrar un perfil renombra su carpeta y sus
//! archivos; borrarlo no borra la carpeta.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const ROOT_DIR: &str = "assets-for-presets";
pub const UNIVERSAL_DIR: &str = "_Universal-Assets";
pub const UNIVERSAL_STEM: &str = "universal";
/// Extensiones admitidas, en orden de preferencia si hubiese varias con el mismo nombre.
pub const EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "mp4"];
/// Tamaño máximo de un archivo copiado (un vídeo muy grande no tiene sentido en un overlay).
pub const MAX_ASSET_BYTES: u64 = 512 * 1024 * 1024;

/// Tipo de recurso según su extensión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    /// PNG o JPG: un solo fotograma.
    Image,
    /// GIF: uno o varios fotogramas con su duración propia.
    Gif,
    /// MP4: vídeo (más uso de recursos).
    Video,
}

pub fn kind_of(path: &Path) -> Option<MediaKind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" => Some(MediaKind::Image),
        "gif" => Some(MediaKind::Gif),
        "mp4" => Some(MediaKind::Video),
        _ => None,
    }
}

/// Nombre válido en Windows: `<>:"/\|?*` y los caracteres de control pasan a `_`; un punto o
/// espacio final también (Windows los quitaría en silencio).
pub fn safe_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if (c as u32) < 32 => '_',
            c => c,
        })
        .collect();
    if out.ends_with(['.', ' ']) {
        out.pop();
        out.push('_');
    }
    if out.is_empty() {
        out.push('_');
    }
    out
}

/// `presets\assets-for-presets` a partir de la carpeta de perfiles (`presets\config`).
pub fn root_for(presets_dir: &Path) -> PathBuf {
    presets_dir.parent().unwrap_or(presets_dir).join(ROOT_DIR)
}

pub fn preset_dir(root: &Path, preset: &str) -> PathBuf {
    root.join(format!("{}-Assets", safe_name(preset)))
}

pub fn universal_dir(root: &Path) -> PathBuf {
    root.join(UNIVERSAL_DIR)
}

/// Nombre (sin extensión) del fondo de un perfil.
pub fn background_stem(preset: &str) -> String {
    format!("preset-{}", safe_name(preset))
}

/// Nombre (sin extensión) de la imagen de una celda; `key` es el nombre de la tecla («Z»).
pub fn cell_stem(preset: &str, key: &str) -> String {
    format!("preset-{}-{}", safe_name(preset), safe_name(key))
}

/// Archivo existente `dir\stem.<ext>` con una extensión admitida.
pub fn find(dir: &Path, stem: &str) -> Option<PathBuf> {
    EXTENSIONS
        .iter()
        .map(|ext| dir.join(format!("{stem}.{ext}")))
        .find(|p| p.is_file())
}

/// Fondo del perfil: el propio (`local`) o, si no tiene y está permitido, el universal.
pub fn background_for(root: &Path, preset: &str, use_universal: bool) -> Option<PathBuf> {
    find(&preset_dir(root, preset), &background_stem(preset)).or_else(|| {
        use_universal
            .then(|| find(&universal_dir(root), UNIVERSAL_STEM))
            .flatten()
    })
}

/// Borra `dir\stem.*` (todas las extensiones admitidas).
pub fn remove(dir: &Path, stem: &str) -> io::Result<()> {
    for ext in EXTENSIONS {
        let p = dir.join(format!("{stem}.{ext}"));
        if p.is_file() {
            fs::remove_file(p)?;
        }
    }
    Ok(())
}

/// Copia `source` como `dir\stem.<ext>` (sustituye cualquier versión anterior con otra
/// extensión). Devuelve la ruta nueva.
pub fn import(source: &Path, dir: &Path, stem: &str) -> io::Result<PathBuf> {
    let invalid = |msg: &str| io::Error::new(io::ErrorKind::InvalidInput, msg.to_owned());
    kind_of(source).ok_or_else(|| invalid("unsupported file type"))?;
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| invalid("unsupported file type"))?;
    if fs::metadata(source)?.len() > MAX_ASSET_BYTES {
        return Err(invalid("file too large"));
    }
    fs::create_dir_all(dir)?;
    let target = dir.join(format!("{stem}.{ext}"));
    // Copia a un temporal y sustituye: si el origen es el propio destino no se pierde nada.
    let tmp = dir.join(format!("{stem}.{ext}.tmp"));
    fs::copy(source, &tmp)?;
    remove(dir, stem)?;
    fs::rename(&tmp, &target)?;
    Ok(target)
}

/// Renombra la carpeta de recursos de un perfil y sus archivos (`preset-<viejo>…` →
/// `preset-<nuevo>…`). Sin carpeta no hace nada. Si ya existe una carpeta con el nombre nuevo,
/// los archivos se mueven dentro sin sobrescribir ninguno.
pub fn rename_preset(root: &Path, old: &str, new: &str) -> io::Result<()> {
    let from = preset_dir(root, old);
    if !from.is_dir() || safe_name(old) == safe_name(new) {
        return Ok(());
    }
    let to = preset_dir(root, new);
    let (old_prefix, new_prefix) = (background_stem(old), background_stem(new));
    if !to.exists() {
        fs::rename(&from, &to)?;
    } else {
        fs::create_dir_all(&to)?;
    }
    let dir = if from.is_dir() { &from } else { &to };
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let renamed = match name.strip_prefix(&old_prefix) {
            Some(rest) if rest.starts_with(['.', '-']) => format!("{new_prefix}{rest}"),
            _ => name.clone(),
        };
        let target = to.join(&renamed);
        if target != entry.path() && !target.exists() {
            fs::rename(entry.path(), target)?;
        }
    }
    if from.is_dir() && fs::read_dir(&from)?.next().is_none() {
        let _ = fs::remove_dir(&from);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kps-assets-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_follow_the_agreed_structure() {
        let root = Path::new("presets").join(ROOT_DIR);
        assert_eq!(root_for(&Path::new("presets").join("config")), root);
        assert_eq!(
            preset_dir(&root, "osu!Mania"),
            root.join("osu!Mania-Assets")
        );
        assert_eq!(background_stem("osu!Mania"), "preset-osu!Mania");
        assert_eq!(cell_stem("osu!Mania", "Z"), "preset-osu!Mania-Z");
        assert_eq!(universal_dir(&root), root.join("_Universal-Assets"));
    }

    #[test]
    fn forbidden_characters_become_underscores() {
        assert_eq!(safe_name(r#"a<b>c:d"e/f\g|h?i*j"#), "a_b_c_d_e_f_g_h_i_j");
        assert_eq!(safe_name("tab\there"), "tab_here");
        assert_eq!(safe_name("dots."), "dots_");
        assert_eq!(safe_name(""), "_");
        assert_eq!(cell_stem("p", "Num /"), "preset-p-Num _");
    }

    #[test]
    fn import_find_replace_and_universal_fallback() {
        let d = temp("import");
        let root = d.join(ROOT_DIR);
        let src = d.join("pic.PNG");
        fs::write(&src, b"png").unwrap();
        let dir = preset_dir(&root, "P");
        assert_eq!(background_for(&root, "P", true), None);
        let u = d.join("u.gif");
        fs::write(&u, b"gif").unwrap();
        import(&u, &universal_dir(&root), UNIVERSAL_STEM).unwrap();
        assert_eq!(
            background_for(&root, "P", true),
            Some(universal_dir(&root).join("universal.gif"))
        );
        assert_eq!(background_for(&root, "P", false), None);
        let p = import(&src, &dir, &background_stem("P")).unwrap();
        assert_eq!(p, dir.join("preset-P.png"));
        assert_eq!(fs::read(&p).unwrap(), b"png", "se copia, el original queda");
        assert!(src.is_file());
        assert_eq!(
            background_for(&root, "P", true),
            Some(p.clone()),
            "la local manda"
        );
        let mp4 = d.join("v.mp4");
        fs::write(&mp4, b"mp4").unwrap();
        import(&mp4, &dir, &background_stem("P")).unwrap();
        assert!(
            !p.exists(),
            "la versión anterior con otra extensión se sustituye"
        );
        assert_eq!(find(&dir, "preset-P"), Some(dir.join("preset-P.mp4")));
        assert!(import(&d.join("x.txt"), &dir, "x").is_err());
        remove(&dir, "preset-P").unwrap();
        assert_eq!(find(&dir, "preset-P"), None);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn renaming_a_preset_renames_its_folder_and_files() {
        let d = temp("rename");
        let root = d.join(ROOT_DIR);
        let dir = preset_dir(&root, "Old");
        fs::create_dir_all(&dir).unwrap();
        for f in [
            "preset-Old.png",
            "preset-Old-Z.gif",
            "preset-Older.png",
            "notes.txt",
        ] {
            fs::write(dir.join(f), f).unwrap();
        }
        rename_preset(&root, "Old", "New:1").unwrap();
        let new = preset_dir(&root, "New:1");
        assert!(!dir.exists());
        assert_eq!(new, root.join("New_1-Assets"));
        let mut names: Vec<String> = fs::read_dir(&new)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "notes.txt",
                "preset-New_1-Z.gif",
                "preset-New_1.png",
                "preset-Older.png"
            ]
        );
        rename_preset(&root, "Missing", "Other").unwrap();
        assert!(!preset_dir(&root, "Other").exists());
        let _ = fs::remove_dir_all(&d);
    }
}
