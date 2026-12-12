//! Actualizaciones desde las Releases de GitHub: versiones, datos de la Release, SHA-256 y log.
//!
//! La descarga y la sustitución del ejecutable están en la aplicación (WinHTTP); aquí está todo lo
//! que se puede probar sin red ni Windows.

use serde_json::Value;
use std::cmp::Ordering;
use std::fmt;

/// Repositorio de las Releases.
pub const REPOSITORY: &str = "haiscs/KPS-Counter";
/// Nombre del ejecutable publicado en cada Release.
pub const ASSET_NAME: &str = "KPS-Counter.exe";
/// Carpeta de los logs de fallos de actualización (junto al ejecutable).
pub const LOG_DIR: &str = "update_log";
/// Tamaño máximo aceptado de la descarga (el ejecutable ocupa ~1,5 MB).
pub const MAX_DOWNLOAD_BYTES: u64 = 64 * 1024 * 1024;

/// Versión `mayor.menor.parche` (se admite un prefijo `v`; el resto del texto se ignora).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let t = text.trim();
        let t = t.strip_prefix(['v', 'V']).unwrap_or(t);
        let mut parts = t.split('.');
        let mut num = || -> Option<u32> {
            let p = parts.next()?;
            let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        };
        let major = num()?;
        let minor = num()?;
        let patch = num().unwrap_or(0);
        Some(Version(major, minor, patch))
    }

    /// `true` si `other` es más nueva que `self`.
    pub fn is_older_than(self, other: Version) -> bool {
        self.cmp(&other) == Ordering::Less
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Datos útiles de la última Release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    pub exe_url: String,
    /// SHA-256 esperado del ejecutable (de las notas o del resumen del recurso), en minúsculas.
    pub sha256: Option<String>,
}

/// Lee la respuesta de `GET /repos/<repo>/releases/latest` (solo descargas `https://`).
pub fn parse_release(json: &str) -> Result<Release, String> {
    parse_release_with(json, |u| u.starts_with("https://"))
}

/// Como [`parse_release`], con la comprobación de la dirección de descarga indicada (las pruebas
/// con un servidor local admiten `http://127.0.0.1`).
pub fn parse_release_with(json: &str, allowed: impl Fn(&str) -> bool) -> Result<Release, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let tag = v
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or("tag_name")?
        .to_owned();
    let version = Version::parse(&tag).ok_or_else(|| format!("version: {tag}"))?;
    let assets = v.get("assets").and_then(Value::as_array).ok_or("assets")?;
    let asset = assets
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some(ASSET_NAME))
        .ok_or_else(|| format!("{ASSET_NAME} not found"))?;
    let exe_url = asset
        .get("browser_download_url")
        .and_then(Value::as_str)
        .filter(|u| allowed(u))
        .ok_or("browser_download_url")?
        .to_owned();
    let body = v.get("body").and_then(Value::as_str).unwrap_or("");
    let digest = asset
        .get("digest")
        .and_then(Value::as_str)
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| is_sha256_hex(d))
        .map(str::to_ascii_lowercase);
    Ok(Release {
        version,
        tag,
        exe_url,
        sha256: sha256_from_notes(body).or(digest),
    })
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Primer valor hexadecimal de 64 caracteres después de «SHA-256» en las notas.
pub fn sha256_from_notes(body: &str) -> Option<String> {
    let at = body.find("SHA-256").or_else(|| body.find("SHA256"))?;
    let rest = &body[at..];
    rest.split(|c: char| !c.is_ascii_hexdigit())
        .find(|w| is_sha256_hex(w))
        .map(str::to_ascii_lowercase)
}

/// Nombre del log de un fallo al instalar `version` (sin extensión).
pub fn log_name(version: &str) -> String {
    format!("log-upd-KPS-{version}")
}

// ---------------------------------------------------------------------------------------------
// SHA-256 (FIPS 180-4)
// ---------------------------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn compress(h: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for (i, c) in block.chunks_exact(4).enumerate() {
        w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = hh
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        hh = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
        *x = x.wrapping_add(y);
    }
}

/// SHA-256 de `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut chunks = data.chunks_exact(64);
    for block in &mut chunks {
        compress(&mut h, block);
    }
    let rest = chunks.remainder();
    let mut tail = [0u8; 128];
    tail[..rest.len()].copy_from_slice(rest);
    tail[rest.len()] = 0x80;
    let len = if rest.len() < 56 { 64 } else { 128 };
    tail[len - 8..len].copy_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in tail[..len].chunks_exact(64) {
        compress(&mut h, block);
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    sha256(data).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        let million = vec![b'a'; 1_000_000];
        assert_eq!(
            sha256_hex(&million),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
        for n in [55usize, 56, 63, 64, 65, 119, 120] {
            assert_eq!(sha256(&vec![7u8; n]).len(), 32, "relleno con {n} bytes");
        }
    }

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(Version::parse("1.1.2"), Some(Version(1, 1, 2)));
        assert_eq!(Version::parse("v2.0.0"), Some(Version(2, 0, 0)));
        assert_eq!(Version::parse("2.0"), Some(Version(2, 0, 0)));
        assert_eq!(Version::parse("R1.0"), None);
        assert!(Version(1, 9, 9).is_older_than(Version(2, 0, 0)));
        assert!(Version(1, 1, 2).is_older_than(Version(1, 1, 10)));
        assert!(!Version(2, 0, 0).is_older_than(Version(2, 0, 0)));
        assert_eq!(Version(2, 0, 1).to_string(), "2.0.1");
    }

    #[test]
    fn release_json_gives_url_and_hash_from_the_notes() {
        let hash = "4EF0C9C7AE40DCF87A4D392B25ECAA7152BCB545E986CAB9608E560D28E771EA";
        let json = format!(
            r#"{{"tag_name":"2.0.0","body":"Notas\n\nSHA-256 de `KPS-Counter.exe`: `{hash}`",
               "assets":[{{"name":"other.zip","browser_download_url":"https://x/other.zip"}},
                         {{"name":"KPS-Counter.exe","browser_download_url":"https://github.com/haiscs/KPS-Counter/releases/download/2.0.0/KPS-Counter.exe",
                           "digest":"sha256:{}"}}]}}"#,
            "0".repeat(64)
        );
        let r = parse_release(&json).unwrap();
        assert_eq!(r.version, Version(2, 0, 0));
        assert!(r.exe_url.ends_with("/2.0.0/KPS-Counter.exe"));
        assert_eq!(
            r.sha256.as_deref(),
            Some(hash.to_ascii_lowercase().as_str())
        );
        let no_notes = json.replace("SHA-256", "Hash");
        assert_eq!(
            parse_release(&no_notes).unwrap().sha256,
            Some("0".repeat(64)),
            "sin hash en las notas se usa el resumen del recurso"
        );
        assert!(parse_release(r#"{"tag_name":"2.0.0","assets":[]}"#).is_err());
        assert!(parse_release(r#"{"tag_name":"2.0.0","assets":[{"name":"KPS-Counter.exe","browser_download_url":"http://insecure"}]}"#).is_err());
        assert!(parse_release("no json").is_err());
    }

    #[test]
    fn log_names_have_no_extension() {
        assert_eq!(log_name("2.0.0"), "log-upd-KPS-2.0.0");
    }
}
