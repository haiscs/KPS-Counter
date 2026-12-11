//! Inicio automático con Windows (opción «Iniciar con Windows en modo oculto (Latest Config)»).
//!
//! Mecanismo: el valor `KPS-Counter` de `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, el
//! que Windows 11 muestra en *Administrador de tareas → Aplicaciones de inicio*. Es por usuario,
//! así que no requiere permisos de administrador.
//!
//! Cuando el usuario deshabilita la aplicación desde el Administrador de tareas, Windows no borra
//! el valor de `Run`: anota la decisión en
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run` (primer byte
//! impar = deshabilitada). KPS Counter lee ambos valores para mostrar el estado real y **nunca**
//! los modifica por su cuenta: solo cuando el usuario cambia la opción desde el menú.
//!
//! La fuente de verdad de esta preferencia global es el propio registro de Windows (no se duplica
//! en ningún archivo de la aplicación), así que el menú siempre refleja lo que hará Windows.

use crate::win::wide;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_BINARY, REG_SZ,
    RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};

pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Nombre del valor del registro (solo se toca este valor, nunca otros).
pub const VALUE_NAME: &str = "KPS-Counter";
/// Argumento con el que Windows inicia la aplicación: oculta y con «Latest Config».
pub const AUTOSTART_ARG: &str = "--autostart";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// No hay entrada de inicio.
    Off,
    /// Habilitada. `other_exe`: la entrada apunta a otro ejecutable (se movió el programa).
    On { other_exe: Option<PathBuf> },
    /// La entrada existe pero el usuario la deshabilitó en el Administrador de tareas.
    DisabledByWindows,
}

impl State {
    pub fn is_on(&self) -> bool {
        matches!(self, State::On { .. })
    }
}

/// Línea de órdenes registrada: ruta entre comillas (admite espacios) + `--autostart`.
pub fn command_line(exe: &Path) -> String {
    format!("\"{}\" {AUTOSTART_ARG}", exe.display())
}

/// Ejecutable de una línea de órdenes (`"C:\ruta con espacios\x.exe" args` o `C:\x.exe args`).
pub fn exe_of(command: &str) -> PathBuf {
    let c = command.trim();
    match c.strip_prefix('"') {
        Some(rest) => PathBuf::from(rest.split('"').next().unwrap_or("")),
        None => PathBuf::from(c.split(' ').next().unwrap_or("")),
    }
}

/// `StartupApproved`: el primer byte par (02, 06) = habilitada; impar (03, 07) = deshabilitada
/// desde el Administrador de tareas o Configuración. Sin valor = habilitada.
pub fn approved(bytes: Option<&[u8]>) -> bool {
    match bytes.and_then(|b| b.first()) {
        Some(first) => first & 1 == 0,
        None => true,
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    canon(a).to_string_lossy().to_lowercase() == canon(b).to_string_lossy().to_lowercase()
}

/// Estado combinado de `Run` y `StartupApproved` para el ejecutable `exe`.
pub fn state_from(run: Option<&str>, approved_bytes: Option<&[u8]>, exe: &Path) -> State {
    let Some(command) = run else {
        return State::Off;
    };
    if !approved(approved_bytes) {
        return State::DisabledByWindows;
    }
    let target = exe_of(command);
    let other_exe = (!same_file(&target, exe)).then_some(target);
    State::On { other_exe }
}

// ---------------------------------------------------------------------------------------------
// Registro
// ---------------------------------------------------------------------------------------------

fn read_string(key: &str, value: &str) -> Option<String> {
    let (key, value) = (wide(key), wide(value));
    let mut len: u32 = 0;
    // SAFETY: cadenas terminadas en NUL; primera llamada solo para obtener el tamaño.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut len,
        )
    };
    if r != ERROR_SUCCESS || len == 0 {
        return None;
    }
    let mut buf = vec![0u16; (len as usize).div_ceil(2)];
    // SAFETY: búfer del tamaño indicado por la llamada anterior.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

fn read_binary(key: &str, value: &str) -> Option<Vec<u8>> {
    let (key, value) = (wide(key), wide(value));
    let mut buf = vec![0u8; 64];
    let mut len = buf.len() as u32;
    // SAFETY: búfer local de 64 bytes (el valor de StartupApproved ocupa 12).
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_BINARY,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    (r == ERROR_SUCCESS).then(|| {
        buf.truncate(len as usize);
        buf
    })
}

fn set_value(key: &str, value: &str, kind: u32, data: &[u8]) -> Result<(), String> {
    let (k, v) = (wide(key), wide(value));
    // SAFETY: cadenas terminadas en NUL y datos que viven durante la llamada.
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            v.as_ptr(),
            kind,
            data.as_ptr().cast(),
            data.len() as u32,
        )
    };
    if r == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(crate::i18n::trf(
            crate::i18n::T::ErrRegWrite,
            &[&format!("HKCU\\{key}\\{value}"), &r],
        ))
    }
}

/// Borra un valor; que no exista no es un error.
fn delete_value(key: &str, value: &str) -> Result<(), String> {
    let (k, v) = (wide(key), wide(value));
    // SAFETY: cadenas terminadas en NUL.
    let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr()) };
    if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(crate::i18n::trf(
            crate::i18n::T::ErrRegDelete,
            &[&format!("HKCU\\{key}\\{value}"), &r],
        ))
    }
}

pub fn current_exe() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

/// Estado actual leído del registro (se consulta cada vez que se abre el menú, así que refleja
/// los cambios hechos desde el Administrador de tareas).
pub fn state() -> State {
    let run = read_string(RUN_KEY, VALUE_NAME);
    let approved = read_binary(APPROVED_KEY, VALUE_NAME);
    let exe = current_exe().unwrap_or_default();
    state_from(run.as_deref(), approved.as_deref(), &exe)
}

/// Habilita el inicio automático para el usuario actual (decisión explícita del usuario desde el
/// menú). Si estaba deshabilitada desde el Administrador de tareas, se vuelve a marcar como
/// habilitada porque es lo que el usuario acaba de pedir.
pub fn enable() -> Result<(), String> {
    let exe = current_exe().ok_or(crate::i18n::tr(crate::i18n::T::ErrExePath))?;
    let text: Vec<u8> = wide(&command_line(&exe))
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    set_value(RUN_KEY, VALUE_NAME, REG_SZ, &text)?;
    if !approved(read_binary(APPROVED_KEY, VALUE_NAME).as_deref()) {
        // 02 seguido de ceros: «habilitada», el mismo formato que escribe Windows.
        set_value(
            APPROVED_KEY,
            VALUE_NAME,
            REG_BINARY,
            &[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        )?;
    }
    Ok(())
}

/// Deshabilita el inicio automático: borra únicamente los valores `KPS-Counter` de `Run` y de
/// `StartupApproved\Run` (ninguna otra entrada).
pub fn disable() -> Result<(), String> {
    delete_value(RUN_KEY, VALUE_NAME)?;
    delete_value(APPROVED_KEY, VALUE_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_is_quoted_and_parsed_back() {
        let exe = Path::new(r"C:\Program Files\KPS Counter\KPS-Counter.exe");
        let cmd = command_line(exe);
        assert_eq!(
            cmd,
            r#""C:\Program Files\KPS Counter\KPS-Counter.exe" --autostart"#
        );
        assert_eq!(exe_of(&cmd), exe);
        assert_eq!(exe_of(r"C:\x\a.exe --autostart"), Path::new(r"C:\x\a.exe"));
    }

    /// Prueba real contra HKCU (se ejecuta a mano con `--ignored`): activar, deshabilitar «desde el
    /// Administrador de tareas» (byte impar en StartupApproved), volver a habilitar y desactivar.
    /// Solo se ejecuta si no existe ya una entrada KPS-Counter, y la deja igual que estaba.
    #[test]
    #[ignore]
    fn real_registry_roundtrip() {
        assert_eq!(
            state(),
            State::Off,
            "ya hay una entrada KPS-Counter: no se toca"
        );
        enable().unwrap();
        let exe = current_exe().unwrap();
        assert_eq!(
            read_string(RUN_KEY, VALUE_NAME).as_deref(),
            Some(command_line(&exe).as_str())
        );
        assert_eq!(state(), State::On { other_exe: None });
        // Administrador de tareas → Deshabilitar (Windows escribe 03 + marca de tiempo).
        let disabled = [3, 0, 0, 0, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x01];
        set_value(APPROVED_KEY, VALUE_NAME, REG_BINARY, &disabled).unwrap();
        for _ in 0..3 {
            // Consultar el estado (abrir el menú) nunca lo vuelve a habilitar.
            assert_eq!(state(), State::DisabledByWindows);
        }
        assert_eq!(
            read_binary(APPROVED_KEY, VALUE_NAME).as_deref(),
            Some(&disabled[..])
        );
        // Administrador de tareas → Habilitar.
        set_value(
            APPROVED_KEY,
            VALUE_NAME,
            REG_BINARY,
            &[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        )
        .unwrap();
        assert_eq!(state(), State::On { other_exe: None });
        disable().unwrap();
        assert_eq!(state(), State::Off);
        assert_eq!(read_string(RUN_KEY, VALUE_NAME), None);
        assert_eq!(read_binary(APPROVED_KEY, VALUE_NAME), None);
        // Desactivar otra vez no falla (valores ya inexistentes).
        disable().unwrap();
    }

    #[test]
    fn startup_approved_bytes() {
        assert!(approved(None));
        assert!(approved(Some(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])));
        assert!(approved(Some(&[6, 0, 0])));
        assert!(!approved(Some(&[3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8])));
        assert!(!approved(Some(&[7])));
    }

    #[test]
    fn combined_state() {
        let exe = Path::new(r"C:\kps\KPS-Counter.exe");
        let cmd = command_line(exe);
        assert_eq!(state_from(None, None, exe), State::Off);
        assert_eq!(
            state_from(Some(&cmd), None, exe),
            State::On { other_exe: None }
        );
        assert_eq!(
            state_from(Some(&cmd), Some(&[3, 0]), exe),
            State::DisabledByWindows
        );
        assert_eq!(
            state_from(Some(r#""D:\otro\KPS-Counter.exe" --autostart"#), None, exe),
            State::On {
                other_exe: Some(PathBuf::from(r"D:\otro\KPS-Counter.exe"))
            }
        );
    }
}
