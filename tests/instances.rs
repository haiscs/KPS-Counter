//! Bloqueo de perfiles entre instancias (procesos) de KPS Counter.
//!
//! Prueba real con procesos: este mismo ejecutable de pruebas se relanza como proceso hijo
//! (`helper_hold_lock`), que toma el bloqueo de un perfil y lo mantiene hasta que se le mata.
#![cfg(windows)]

use kps_counter::ui::instance_id;
use kps_counter::win::{LockError, SingleInstance};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn unique_id(tag: &str) -> String {
    format!(
        "test-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

/// Proceso hijo: toma el bloqueo indicado en KPS_TEST_LOCK_ID, crea el archivo de aviso y espera.
#[test]
fn helper_hold_lock() {
    let (Ok(id), Ok(flag)) = (
        std::env::var("KPS_TEST_LOCK_ID"),
        std::env::var("KPS_TEST_LOCK_FLAG"),
    ) else {
        return; // ejecución normal de la batería: no hace nada
    };
    let lock = SingleInstance::acquire(&id).unwrap_or_else(|e| panic!("el hijo: {e:?}"));
    std::fs::write(&flag, "locked").unwrap();
    std::thread::sleep(Duration::from_secs(60));
    drop(lock);
}

#[test]
fn lock_is_exclusive_across_processes_and_released_when_the_process_dies() {
    let id = unique_id("proc");
    let flag: PathBuf = std::env::temp_dir().join(format!("{id}.flag"));
    let _ = std::fs::remove_file(&flag);
    assert!(!SingleInstance::is_taken(&id));

    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "helper_hold_lock",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("KPS_TEST_LOCK_ID", &id)
        .env("KPS_TEST_LOCK_FLAG", &flag)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !flag.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "el hijo no tomó el bloqueo"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    // Otro proceso lo tiene: no se puede abrir el mismo perfil aquí.
    assert!(SingleInstance::is_taken(&id), "debe verse en uso");
    assert!(
        matches!(SingleInstance::acquire(&id), Err(LockError::InUse)),
        "no se puede tomar dos veces"
    );
    // Consultar no lo toma ni lo altera.
    assert!(SingleInstance::is_taken(&id));

    // Cierre inesperado (TerminateProcess): Windows cierra sus handles y el perfil queda libre.
    child.kill().unwrap();
    child.wait().unwrap();
    let _ = std::fs::remove_file(&flag);
    assert!(
        !SingleInstance::is_taken(&id),
        "bloqueo obsoleto tras matar el proceso"
    );
    let again = SingleInstance::acquire(&id)
        .unwrap_or_else(|e| panic!("se recupera tras el cierre inesperado: {e:?}"));
    assert!(SingleInstance::is_taken(&id));
    drop(again);
    assert!(!SingleInstance::is_taken(&id), "se libera al cerrar");
}

#[test]
fn simultaneous_acquisitions_only_one_wins() {
    for round in 0..20 {
        let id = unique_id(&format!("race{round}"));
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
        // Cada hilo intenta tomarlo a la vez y lo mantiene hasta que todos han intentado.
        let done = std::sync::Arc::new(std::sync::Barrier::new(8));
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let (id, barrier, done) = (id.clone(), barrier.clone(), done.clone());
                std::thread::spawn(move || {
                    barrier.wait();
                    let lock = SingleInstance::acquire(&id);
                    let won = lock.is_ok();
                    done.wait();
                    drop(lock);
                    won
                })
            })
            .collect();
        let wins = handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .filter(|&w| w)
            .count();
        assert_eq!(wins, 1, "ronda {round}");
    }
}

#[test]
fn same_profile_by_different_paths_has_the_same_identity() {
    let dir = std::env::temp_dir().join(unique_id("canon"));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let file = dir.join("Perfil.json");
    std::fs::write(&file, "{}").unwrap();
    let id = instance_id(&file);
    // Mayúsculas distintas, «..» y «.» en la ruta.
    let upper = PathBuf::from(file.to_string_lossy().to_uppercase());
    let dotted = dir.join("sub").join("..").join(".").join("Perfil.json");
    assert_eq!(instance_id(&upper), id);
    assert_eq!(instance_id(&dotted), id);
    // Otro archivo: otra identidad.
    let other = dir.join("Otro.json");
    std::fs::write(&other, "{}").unwrap();
    assert_ne!(instance_id(&other), id);
    // Estable (no depende del proceso ni de la compilación): FNV-1a de 16 cifras hex.
    assert_eq!(id.len(), 16);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Si Windows no puede crear el bloqueo por un motivo distinto de que otra instancia lo tenga
/// (aquí, porque ya existe un objeto de otro tipo con el mismo nombre), no se puede garantizar la
/// exclusión: el perfil no se abre (antes se abría igualmente).
#[test]
fn lock_fails_closed_when_exclusion_cannot_be_guaranteed() {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INVALID_HANDLE};
    use windows_sys::Win32::System::Threading::CreateEventW;
    let id = unique_id("closed");
    let name: Vec<u16> = format!("Local\\KPSCounter-{id}")
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: nombre válido terminado en NUL; el handle se cierra al final.
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    assert!(!event.is_null());
    for _ in 0..3 {
        assert!(
            matches!(
                SingleInstance::acquire(&id),
                Err(LockError::Unavailable(ERROR_INVALID_HANDLE))
            ),
            "sin garantía de exclusión no se abre"
        );
    }
    // SAFETY: handle propio.
    unsafe { CloseHandle(event) };
    // Sin el conflicto, el bloqueo se obtiene con normalidad.
    let lock = SingleInstance::acquire(&id).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(matches!(
        SingleInstance::acquire(&id),
        Err(LockError::InUse)
    ));
    drop(lock);
}
