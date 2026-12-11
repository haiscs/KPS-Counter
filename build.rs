//! Recursos del ejecutable, incrustados mediante el enlazador de MSVC (sin dependencias
//! adicionales ni herramientas externas):
//!
//! - Manifiesto de la aplicación (Common Controls 6 para el selector de presets).
//! - Icono: las imágenes de **todos** los archivos `.ico` de la carpeta `icon/` (tal cual, sin
//!   convertirlas ni redimensionarlas), reunidas en un único RT_GROUP_ICON con id 1. Explorador,
//!   ventana, barra de tareas y bandeja lo cargan desde el propio .exe, y Windows elige y escala la
//!   imagen más adecuada para cada tamaño; no se usa ninguna ruta externa en tiempo de ejecución.
//!   Los archivos originales solo se leen. Los `.png` no se usan: los iconos de Win32 necesitan
//!   el formato ICO.
//! - Información de versión (VERSIONINFO) con el nombre y la versión del paquete.
//!
//! El icono y la versión se escriben en un archivo `.res` en `OUT_DIR`, que link.exe acepta
//! directamente como entrada.

use std::path::Path;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const LANG_EN_US: u16 = 0x0409;
const APP_ICON_ID: u16 = 1; // debe coincidir con `ui::tray::APP_ICON_ID`

fn main() {
    println!("cargo:rerun-if-changed=res/KPS-Counter.manifest");
    // Una carpeta: Cargo vuelve a ejecutar el script si cambia cualquier archivo de ella.
    println!("cargo:rerun-if-changed=icon");
    println!("cargo:rerun-if-changed=build.rs");
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.ends_with("windows-msvc") {
        return;
    }
    let dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let dir = Path::new(&dir);
    let manifest = dir.join("res").join("KPS-Counter.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
        manifest.display()
    );

    let icon_dir = dir.join("icon");
    let mut ico_paths: Vec<_> = std::fs::read_dir(&icon_dir)
        .unwrap_or_else(|e| panic!("no se pudo leer la carpeta {}: {e}", icon_dir.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ico")))
        .collect();
    ico_paths.sort();
    if ico_paths.is_empty() {
        panic!("no hay ningún archivo .ico en {}", icon_dir.display());
    }
    let files: Vec<Vec<u8>> = ico_paths
        .iter()
        .map(|p| {
            std::fs::read(p).unwrap_or_else(|e| panic!("no se pudo leer {}: {e}", p.display()))
        })
        .collect();
    let mut images = Vec::new();
    for (path, bytes) in ico_paths.iter().zip(&files) {
        let parsed =
            parse_ico(bytes).unwrap_or_else(|e| panic!("{} no es válido: {e}", path.display()));
        images.extend(parsed);
    }

    let mut res = Vec::new();
    // Un archivo .res de 32 bits empieza con una entrada vacía.
    resource(&mut res, 0, 0, 0, 0, &[]);
    let mut group = Vec::new();
    group.extend(0u16.to_le_bytes());
    group.extend(1u16.to_le_bytes());
    group.extend((images.len() as u16).to_le_bytes());
    for (i, img) in images.iter().enumerate() {
        let id = i as u16 + 1;
        resource(&mut res, RT_ICON, id, 0x1010, LANG_EN_US, img.data);
        group.extend_from_slice(&img.header[..12]); // ancho..bytes (sin el desplazamiento)
        group.extend(id.to_le_bytes());
    }
    resource(
        &mut res,
        RT_GROUP_ICON,
        APP_ICON_ID,
        0x1030,
        LANG_EN_US,
        &group,
    );
    let version = std::env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    resource(
        &mut res,
        RT_VERSION,
        1,
        0x0030,
        LANG_EN_US,
        &version_info(&version),
    );

    let out = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("kps-counter.res");
    std::fs::write(&out, res).expect("escribir el archivo .res");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

struct IcoImage<'a> {
    /// Entrada ICONDIRENTRY original (16 bytes).
    header: &'a [u8],
    data: &'a [u8],
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn parse_ico(b: &[u8]) -> Result<Vec<IcoImage<'_>>, String> {
    if b.len() < 6 || u16_at(b, 0) != 0 || u16_at(b, 2) != 1 {
        return Err("cabecera ICONDIR incorrecta".into());
    }
    let count = usize::from(u16_at(b, 4));
    if count == 0 || b.len() < 6 + 16 * count {
        return Err("número de imágenes incorrecto".into());
    }
    (0..count)
        .map(|i| {
            let header = &b[6 + 16 * i..6 + 16 * (i + 1)];
            let size = u32_at(header, 8) as usize;
            let offset = u32_at(header, 12) as usize;
            let data = offset
                .checked_add(size)
                .and_then(|end| b.get(offset..end))
                .filter(|d| d.len() >= 8)
                .ok_or_else(|| format!("la imagen {} se sale del archivo", i + 1))?;
            Ok(IcoImage { header, data })
        })
        .collect()
}

fn pad4(b: &mut Vec<u8>) {
    while b.len() % 4 != 0 {
        b.push(0);
    }
}

/// Añade una entrada RESOURCEHEADER + datos (tipo y nombre por ordinal).
fn resource(out: &mut Vec<u8>, kind: u16, id: u16, flags: u16, lang: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for v in [0xFFFF, kind, 0xFFFF, id] {
        out.extend(v.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes()); // DataVersion
    out.extend(flags.to_le_bytes());
    out.extend(lang.to_le_bytes());
    out.extend(0u32.to_le_bytes()); // Version
    out.extend(0u32.to_le_bytes()); // Characteristics
    out.extend_from_slice(data);
    pad4(out);
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Nodo genérico de VS_VERSIONINFO: wLength, wValueLength, wType, szKey, valor e hijos.
fn node(key: &str, value: &[u8], value_len: u16, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend(value_len.to_le_bytes());
    b.extend(u16::from(text).to_le_bytes());
    b.extend(utf16z(key));
    pad4(&mut b);
    b.extend_from_slice(value);
    for c in children {
        pad4(&mut b);
        b.extend_from_slice(c);
    }
    let len = b.len() as u16;
    b[..2].copy_from_slice(&len.to_le_bytes());
    b
}

fn version_info(version: &str) -> Vec<u8> {
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .map(|p| p.parse::<u32>().unwrap_or(0));
    let (major, minor, patch) = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    );
    let (ms, ls) = ((major << 16) | minor, patch << 16);
    let fixed: Vec<u8> = [
        0xFEEF_04BD, // firma
        0x0001_0000, // versión de la estructura
        ms,
        ls,
        ms,
        ls,
        0x3F,        // FileFlagsMask
        0,           // FileFlags
        0x0004_0004, // VOS_NT_WINDOWS32
        1,           // VFT_APP
        0,
        0,
        0,
    ]
    .iter()
    .flat_map(|v: &u32| v.to_le_bytes())
    .collect();
    let full = format!("{major}.{minor}.{patch}.0");
    let string = |k: &str, v: &str| {
        let value = utf16z(v);
        node(k, &value, (value.len() / 2) as u16, true, &[])
    };
    let table = node(
        "040904B0",
        &[],
        0,
        true,
        &[
            string("CompanyName", "KPS Counter"),
            string("FileDescription", "KPS Counter"),
            string("FileVersion", &full),
            string("InternalName", "KPS-Counter"),
            string("OriginalFilename", "KPS-Counter.exe"),
            string("ProductName", "KPS Counter"),
            string("ProductVersion", &full),
        ],
    );
    let strings = node("StringFileInfo", &[], 0, true, &[table]);
    let translation = node("Translation", &[0x09, 0x04, 0xB0, 0x04], 4, false, &[]);
    let vars = node("VarFileInfo", &[], 0, true, &[translation]);
    node("VS_VERSION_INFO", &fixed, 52, false, &[strings, vars])
}
