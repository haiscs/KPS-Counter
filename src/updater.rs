//! Actualizaciones desde las Releases de GitHub (sección 4.4 del plan de la 2.0.0).
//!
//! - Consulta `GET https://api.github.com/repos/haiscs/KPS-Counter/releases/latest` con WinHTTP
//!   (cargada solo cuando hace falta) y un User-Agent genérico (sin datos del usuario).
//! - Descarga `KPS-Counter.exe` de esa Release y comprueba su SHA-256 contra el de las notas de la
//!   Release (o el resumen que publica GitHub). Sin SHA-256 conocido no se aplica nada.
//! - Aplica: guarda siempre una copia `<exe>.bak`, coloca el ejecutable nuevo en su sitio y, si
//!   algo falla, restaura la copia y escribe un log detallado en
//!   `update_log\log-upd-KPS-<versión>` (sin extensión), junto al ejecutable.
//! - Relanza el programa: el proceso nuevo espera a que termine el anterior (`--wait-pid`) para
//!   que el perfil abierto esté libre.
//!
//! Pruebas sin GitHub: la variable de entorno [`TEST_API_ENV`] cambia la dirección de la consulta;
//! solo se acepta una dirección local (`http://127.0.0.1:…`), y en ese caso también la descarga
//! puede venir de esa misma dirección local.

use crate::media::proc;
use crate::update::{self, Release, Version};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::{
    URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

/// Variable de entorno para probar con un servidor local.
pub const TEST_API_ENV: &str = "KPS_UPDATE_API";
/// Argumento con el que el programa relanzado espera a que termine el anterior.
pub const WAIT_PID_ARG: &str = "--wait-pid";
const USER_AGENT: &str = "KPS-Counter-Updater";
const LOCAL_PREFIX: &str = "http://127.0.0.1:";

/// Versión de este ejecutable.
pub fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version(0, 0, 0))
}

/// Dirección de la consulta (la de GitHub, o la local de pruebas).
fn api_url() -> (String, bool) {
    match std::env::var(TEST_API_ENV) {
        Ok(url) if url.starts_with(LOCAL_PREFIX) => (url, true),
        _ => (
            format!(
                "https://api.github.com/repos/{}/releases/latest",
                update::REPOSITORY
            ),
            false,
        ),
    }
}

type Open = unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> *mut c_void;
type Crack = unsafe extern "system" fn(*const u16, u32, u32, *mut URL_COMPONENTS) -> i32;
type Connect = unsafe extern "system" fn(*mut c_void, *const u16, u16, u32) -> *mut c_void;
type OpenRequest = unsafe extern "system" fn(
    *mut c_void,
    *const u16,
    *const u16,
    *const u16,
    *const u16,
    *const *const u16,
    u32,
) -> *mut c_void;
type Send =
    unsafe extern "system" fn(*mut c_void, *const u16, u32, *const c_void, u32, u32, usize) -> i32;
type Receive = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type Query =
    unsafe extern "system" fn(*mut c_void, u32, *const u16, *mut c_void, *mut u32, *mut u32) -> i32;
type ReadData = unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *mut u32) -> i32;
type Close = unsafe extern "system" fn(*mut c_void) -> i32;
type Timeouts = unsafe extern "system" fn(*mut c_void, i32, i32, i32, i32) -> i32;

struct WinHttp {
    open: Open,
    crack: Crack,
    connect: Connect,
    request: OpenRequest,
    send: Send,
    receive: Receive,
    query: Query,
    read: ReadData,
    close: Close,
    timeouts: Timeouts,
}

fn winhttp() -> Result<WinHttp, String> {
    let get = |name: &str| proc("winhttp.dll", name).ok_or_else(|| format!("winhttp.dll: {name}"));
    // SAFETY: firmas documentadas de WinHTTP.
    unsafe {
        Ok(WinHttp {
            open: std::mem::transmute::<usize, Open>(get("WinHttpOpen")?),
            crack: std::mem::transmute::<usize, Crack>(get("WinHttpCrackUrl")?),
            connect: std::mem::transmute::<usize, Connect>(get("WinHttpConnect")?),
            request: std::mem::transmute::<usize, OpenRequest>(get("WinHttpOpenRequest")?),
            send: std::mem::transmute::<usize, Send>(get("WinHttpSendRequest")?),
            receive: std::mem::transmute::<usize, Receive>(get("WinHttpReceiveResponse")?),
            query: std::mem::transmute::<usize, Query>(get("WinHttpQueryHeaders")?),
            read: std::mem::transmute::<usize, ReadData>(get("WinHttpReadData")?),
            close: std::mem::transmute::<usize, Close>(get("WinHttpCloseHandle")?),
            timeouts: std::mem::transmute::<usize, Timeouts>(get("WinHttpSetTimeouts")?),
        })
    }
}

/// Cierra un handle de WinHTTP al salir del ámbito.
struct Handle<'a>(*mut c_void, &'a WinHttp);
impl Drop for Handle<'_> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: handle propio abierto con WinHTTP.
            unsafe { (self.1.close)(self.0) };
        }
    }
}

fn last_error() -> u32 {
    // SAFETY: sin efectos.
    unsafe { windows_sys::Win32::Foundation::GetLastError() }
}

/// `GET url` (sigue las redirecciones; como mucho `limit` bytes).
pub fn get(url: &str, accept: &str, limit: u64) -> Result<Vec<u8>, String> {
    let api = winhttp()?;
    let wurl: Vec<u16> = url.encode_utf16().chain([0]).collect();
    let mut host = vec![0u16; 256];
    let mut path = vec![0u16; 2048];
    let mut parts = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: host.as_mut_ptr(),
        dwHostNameLength: host.len() as u32,
        lpszUrlPath: path.as_mut_ptr(),
        dwUrlPathLength: path.len() as u32,
        dwSchemeLength: 1,
        dwExtraInfoLength: 1,
        // SAFETY: estructura C sin invariantes; todo a cero es un valor válido.
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: llamadas a WinHTTP con cadenas terminadas en NUL y búferes vivos durante cada
    // llamada; todos los handles se cierran con `Handle`.
    unsafe {
        if (api.crack)(wurl.as_ptr(), 0, 0, &mut parts) == 0 {
            return Err(format!("WinHttpCrackUrl error {}", last_error()));
        }
        let secure = parts.nScheme == 2; // INTERNET_SCHEME_HTTPS
        let host_len = parts.dwHostNameLength as usize;
        let host: Vec<u16> = host[..host_len].iter().copied().chain([0]).collect();
        // Ruta + consulta (`?…`).
        let path_len = parts.dwUrlPathLength as usize;
        let mut object: Vec<u16> = path[..path_len].to_vec();
        if !parts.lpszExtraInfo.is_null() && parts.dwExtraInfoLength > 0 {
            object.extend_from_slice(std::slice::from_raw_parts(
                parts.lpszExtraInfo,
                parts.dwExtraInfoLength as usize,
            ));
        }
        object.push(0);
        let agent: Vec<u16> = USER_AGENT.encode_utf16().chain([0]).collect();
        let session = Handle(
            (api.open)(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ),
            &api,
        );
        if session.0.is_null() {
            return Err(format!("WinHttpOpen error {}", last_error()));
        }
        (api.timeouts)(session.0, 10_000, 10_000, 15_000, 30_000);
        let connection = Handle(
            (api.connect)(session.0, host.as_ptr(), parts.nPort, 0),
            &api,
        );
        if connection.0.is_null() {
            return Err(format!("WinHttpConnect error {}", last_error()));
        }
        let verb: Vec<u16> = "GET\0".encode_utf16().collect();
        let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
        let request = Handle(
            (api.request)(
                connection.0,
                verb.as_ptr(),
                object.as_ptr(),
                null(),
                null(),
                null(),
                flags,
            ),
            &api,
        );
        if request.0.is_null() {
            return Err(format!("WinHttpOpenRequest error {}", last_error()));
        }
        let headers: Vec<u16> = format!("Accept: {accept}\r\n")
            .encode_utf16()
            .chain([0])
            .collect();
        if (api.send)(request.0, headers.as_ptr(), u32::MAX, null(), 0, 0, 0) == 0 {
            return Err(format!("WinHttpSendRequest error {}", last_error()));
        }
        if (api.receive)(request.0, null_mut()) == 0 {
            return Err(format!("WinHttpReceiveResponse error {}", last_error()));
        }
        let mut status = 0u32;
        let mut size = 4u32;
        (api.query)(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        );
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        let mut body = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut got = 0u32;
            if (api.read)(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut got,
            ) == 0
            {
                return Err(format!("WinHttpReadData error {}", last_error()));
            }
            if got == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..got as usize]);
            if body.len() as u64 > limit {
                return Err(format!("download larger than {limit} bytes"));
            }
        }
        Ok(body)
    }
}

/// Consulta la última Release. `Ok(None)` si no hay una versión más reciente.
pub fn check() -> Result<Option<Release>, String> {
    let (url, local) = api_url();
    let body = get(&url, "application/vnd.github+json", 4 * 1024 * 1024)?;
    let text = String::from_utf8_lossy(&body);
    let release = update::parse_release_with(&text, |u| {
        u.starts_with("https://") || (local && u.starts_with(LOCAL_PREFIX))
    })?;
    Ok(current_version()
        .is_older_than(release.version)
        .then_some(release))
}

/// Descarga el ejecutable de la Release y comprueba su SHA-256.
pub fn download(release: &Release) -> Result<Vec<u8>, String> {
    let expected = release
        .sha256
        .as_deref()
        .ok_or("the Release does not publish the SHA-256 of the executable")?;
    let data = get(
        &release.exe_url,
        "application/octet-stream",
        update::MAX_DOWNLOAD_BYTES,
    )?;
    let actual = update::sha256_hex(&data);
    if actual != expected {
        return Err(format!(
            "SHA-256 mismatch: expected {expected}, downloaded {actual} ({} bytes)",
            data.len()
        ));
    }
    // Comprobación mínima de que es un ejecutable de Windows.
    if !data.starts_with(b"MZ") {
        return Err("the download is not a Windows executable".into());
    }
    Ok(data)
}

/// Ruta de la copia de seguridad (`KPS-Counter.exe.bak`).
pub fn backup_path(exe: &Path) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    exe.with_file_name(name)
}

/// Escribe el log detallado de un fallo. Devuelve su ruta.
pub fn write_log(version: &str, lines: &[String]) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join(update::LOG_DIR);
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(update::log_name(version));
    let mut text = String::new();
    text.push_str(&format!(
        "KPS Counter update log\ntime (UTC): {}\ncurrent version: {}\ntarget version: {version}\nexecutable: {}\nOS: Windows (build {})\n\n",
        crate::preset::format_utc(crate::preset::now_unix()),
        env!("CARGO_PKG_VERSION"),
        exe.display(),
        windows_build(),
    ));
    for l in lines {
        text.push_str(l);
        text.push('\n');
    }
    std::fs::write(&path, text).ok()?;
    Some(path)
}

fn windows_build() -> String {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let key: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "CurrentBuild\0".encode_utf16().collect();
    let mut buf = [0u16; 32];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: búfer local con su tamaño en bytes.
    let ok = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    } == 0;
    if !ok {
        return "?".into();
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

/// Sustituye el ejecutable en uso por `data` (Windows permite renombrar un ejecutable en
/// ejecución, no borrarlo). Pasos registrados en `log`; si algo falla se restaura la copia.
pub fn apply(data: &[u8], log: &mut Vec<String>) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let bak = backup_path(&exe);
    let mut new_name = exe.file_name().unwrap_or_default().to_os_string();
    new_name.push(".new");
    let new = exe.with_file_name(new_name);
    log.push(format!(
        "step 1: write {} ({} bytes)",
        new.display(),
        data.len()
    ));
    std::fs::write(&new, data).map_err(|e| format!("write {}: {e}", new.display()))?;
    if bak.exists() {
        log.push(format!("step 2: remove the previous {}", bak.display()));
        if let Err(e) = std::fs::remove_file(&bak) {
            let _ = std::fs::remove_file(&new);
            return Err(format!("remove {}: {e}", bak.display()));
        }
    }
    log.push(format!(
        "step 3: rename {} -> {}",
        exe.display(),
        bak.display()
    ));
    if let Err(e) = std::fs::rename(&exe, &bak) {
        let _ = std::fs::remove_file(&new);
        return Err(format!("rename to .bak: {e}"));
    }
    log.push(format!(
        "step 4: rename {} -> {}",
        new.display(),
        exe.display()
    ));
    if let Err(e) = std::fs::rename(&new, &exe) {
        log.push(format!("step 4 failed: {e}; restoring the backup"));
        let restored = std::fs::rename(&bak, &exe);
        let _ = std::fs::remove_file(&new);
        return Err(match restored {
            Ok(()) => format!("replace failed ({e}); the previous version was restored"),
            Err(r) => format!("replace failed ({e}) and the backup could not be restored ({r}); the previous version is {}", bak.display()),
        });
    }
    log.push("done".into());
    Ok(exe)
}

/// Arranca el ejecutable actualizado con los mismos argumentos; esperará a que termine este
/// proceso antes de abrir nada.
pub fn relaunch(exe: &Path) -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // No acumular esperas de relanzamientos anteriores.
    if let Some(i) = args.iter().position(|a| a == WAIT_PID_ARG) {
        args.drain(i..(i + 2).min(args.len()));
    }
    std::process::Command::new(exe)
        .args(&args)
        .arg(WAIT_PID_ARG)
        .arg(std::process::id().to_string())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("relaunch {}: {e}", exe.display()))
}

/// En el proceso relanzado: espera (como mucho 15 s) a que termine el proceso anterior.
pub fn wait_for_pid(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    // SAFETY: handle propio cerrado al terminar.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 15_000);
            CloseHandle(h);
        }
    }
}
