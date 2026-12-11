//! Fallos simulados de la escritura atómica, para probar la recuperación: disco lleno a mitad de
//! un paso o disco lento. Fuera de las pruebas cada función es exactamente la operación real.

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::Path;

/// Pasos de [`super::atomic_write`] en los que se puede simular un fallo.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    CreateTemp,
    WriteTemp,
    SyncTemp,
    Backup,
    Rename,
}

pub(crate) use imp::*;

#[cfg(not(test))]
mod imp {
    use super::*;

    #[inline(always)]
    pub(crate) fn check(_: &Path, _: Step) -> io::Result<()> {
        Ok(())
    }

    #[inline(always)]
    pub(crate) fn write(_: &Path, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        file.write_all(bytes)
    }

    #[inline(always)]
    pub(crate) fn copy(_: &Path, from: &Path, to: &Path) -> io::Result<()> {
        fs::copy(from, to).map(drop)
    }
}

#[cfg(test)]
mod imp {
    use super::*;
    use std::path::PathBuf;
    use std::sync::{Mutex, PoisonError};
    use std::time::Duration;

    /// Fallo simulado.
    #[derive(Clone, Copy, Debug)]
    pub(crate) enum Fault {
        /// Disco lleno. En la escritura del temporal y en la copia de seguridad se escribe antes
        /// la mitad de los datos, como un disco que se llena a mitad de la operación.
        DiskFull,
        /// Disco lento: el paso tarda lo indicado y termina bien.
        Slow(Duration),
    }

    /// Fallos activos, por archivo (cada prueba usa sus propios archivos, así que las pruebas
    /// que se ejecutan en paralelo no se afectan entre sí).
    static FAULTS: Mutex<Vec<(PathBuf, Step, Fault)>> = Mutex::new(Vec::new());

    pub(crate) fn inject(path: &Path, step: Step, fault: Fault) {
        let mut f = FAULTS.lock().unwrap_or_else(PoisonError::into_inner);
        f.retain(|(p, s, _)| !(p == path && *s == step));
        f.push((path.to_owned(), step, fault));
    }

    /// Quita los fallos de un archivo («se libera espacio en el disco»).
    pub(crate) fn clear(path: &Path) {
        let mut f = FAULTS.lock().unwrap_or_else(PoisonError::into_inner);
        f.retain(|(p, _, _)| p != path);
    }

    fn find(path: &Path, step: Step) -> Option<Fault> {
        let f = FAULTS.lock().unwrap_or_else(PoisonError::into_inner);
        f.iter()
            .find(|(p, s, _)| p == path && *s == step)
            .map(|&(_, _, fault)| fault)
    }

    fn disk_full() -> io::Error {
        // ERROR_DISK_FULL en Windows; ENOSPC en el resto.
        io::Error::from_raw_os_error(if cfg!(windows) { 112 } else { 28 })
    }

    pub(crate) fn check(path: &Path, step: Step) -> io::Result<()> {
        match find(path, step) {
            Some(Fault::DiskFull) => Err(disk_full()),
            Some(Fault::Slow(d)) => {
                std::thread::sleep(d);
                Ok(())
            }
            None => Ok(()),
        }
    }

    pub(crate) fn write(path: &Path, file: &mut File, bytes: &[u8]) -> io::Result<()> {
        if let Some(Fault::DiskFull) = find(path, Step::WriteTemp) {
            file.write_all(&bytes[..bytes.len() / 2])?;
            return Err(disk_full());
        }
        check(path, Step::WriteTemp)?;
        file.write_all(bytes)
    }

    pub(crate) fn copy(path: &Path, from: &Path, to: &Path) -> io::Result<()> {
        if let Some(Fault::DiskFull) = find(path, Step::Backup) {
            let data = fs::read(from)?;
            fs::write(to, &data[..data.len() / 2])?;
            return Err(disk_full());
        }
        check(path, Step::Backup)?;
        fs::copy(from, to).map(drop)
    }
}
