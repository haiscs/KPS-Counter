//! Recuperación ante fallos de persistencia.
//!
//! Cada prueba simula un fallo concreto y comprueba que nunca se pierde lo que ya estaba
//! guardado, que nunca se cuenta nada dos veces y que el perfil se vuelve a abrir en un estado
//! válido.
//!
//! | Fallo | Pruebas |
//! |---|---|
//! | El proceso termina mientras escribe el temporal | [`process_dies_while_writing_the_temp_file`] y `storage::atomic_write_keeps_backup_and_recovers` |
//! | El archivo principal está dañado | `storage::atomic_write_keeps_backup_and_recovers` |
//! | La copia `.bak` está dañada (sola o con el principal) | [`damaged_backup_never_replaces_good_data`] |
//! | El disco se queda sin espacio | [`disk_full_at_any_step_keeps_the_saved_data`], [`disk_full_while_saving_in_background_is_reported_and_recovers`] |
//! | El hilo de guardado deja de funcionar | `autosave::saver_thread_death_is_detected_and_recovered`, `autosave::internal_error_in_the_saver_is_reported_and_the_thread_keeps_working` |
//! | Dos instancias abren el mismo perfil | `tests/instances.rs` (procesos reales, del crate de la aplicación) |
//! | Cierre después de guardar y antes de actualizar el estado | [`crash_between_save_and_commit_never_loses_or_double_counts`] |

use super::fault::{self, Fault, Step};
use super::test_util::*;
use crate::stats::SessionStats;
use std::time::{Duration, Instant};

/// Texto de un perfil con `total` pulsaciones (guardado en el instante `total`, así que un
/// total mayor es también una copia más reciente).
fn with_total(total: u64) -> String {
    let mut p = sample();
    p.memory.per_key.clear();
    p.memory.total_presses = total;
    to_json(&p, total as i64)
}

/// Total guardado en un archivo concreto, sin recuperación.
fn total_in(path: &Path) -> u64 {
    let text = fs::read_to_string(path).unwrap();
    from_json(&text, "x").unwrap().0.memory.total_presses
}

fn files_in(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

/// Disco lleno en cada paso de la escritura atómica: el archivo principal y la copia `.bak`
/// quedan intactos, no queda ningún archivo a medias, abrir el perfil da la copia válida más
/// reciente y, al liberar espacio, el siguiente guardado funciona con normalidad.
#[test]
fn disk_full_at_any_step_keeps_the_saved_data() {
    let steps = [
        Step::CreateTemp,
        Step::WriteTemp,
        Step::SyncTemp,
        Step::Backup,
        Step::Rename,
    ];
    for step in steps {
        let dir = temp_dir(&format!("diskfull-{step:?}"));
        let path = dir.join("p.json");
        atomic_write(&path, &with_total(100)).unwrap();
        atomic_write(&path, &with_total(200)).unwrap();

        fault::inject(&path, step, Fault::DiskFull);
        let err = atomic_write(&path, &with_total(300)).unwrap_err();
        assert_eq!(
            err.raw_os_error(),
            Some(if cfg!(windows) { 112 } else { 28 })
        );

        // Lo ya guardado no cambia.
        assert_eq!(total_in(&path), 200, "{step:?}: principal");
        let bak = if step == Step::Rename { 200 } else { 100 };
        assert_eq!(total_in(&backup_path(&path)), bak, "{step:?}: copia");
        assert!(
            !dir.join("p.json.bak.tmp").exists(),
            "{step:?}: copia a medias"
        );
        // El temporal solo se conserva si está completo (es la copia más reciente).
        let complete = matches!(step, Step::Backup | Step::Rename);
        assert_eq!(temp_path(&path).exists(), complete, "{step:?}: temporal");
        let l = load_file(&path).unwrap();
        let expected = if complete {
            (Source::Temp, 300)
        } else {
            (Source::Main, 200)
        };
        assert_eq!(
            (l.source, l.preset.memory.total_presses),
            expected,
            "{step:?}"
        );

        // Se libera espacio: el siguiente guardado funciona y lo deja todo en orden.
        fault::clear(&path);
        atomic_write(&path, &with_total(400)).unwrap();
        assert_eq!(total_in(&path), 400);
        assert_eq!(total_in(&backup_path(&path)), 200);
        assert!(!temp_path(&path).exists());
        assert_eq!(load_file(&path).unwrap().source, Source::Main);
        let _ = fs::remove_dir_all(&dir);
    }
}

/// Disco lleno con el guardado en segundo plano: el error se notifica (una vez por fallo), el
/// archivo conserva el último estado guardado y, al liberar espacio, se guarda el siguiente.
#[test]
fn disk_full_while_saving_in_background_is_reported_and_recovers() {
    let dir = temp_dir("diskfull-saver");
    let path = dir.join("p.json");
    let mut saver = Saver::new();
    saver.save(path.clone(), with_total(200));
    saver.flush();
    fault::inject(&path, Step::WriteTemp, Fault::DiskFull);
    saver.save(path.clone(), with_total(300));
    saver.flush();
    let error = saver.take_error().expect("el error se notifica");
    assert!(error.contains("p.json"), "{error}");
    assert!(saver.take_error().is_none(), "se consume al leerlo");
    assert_eq!(
        saver
            .stats
            .failures
            .load(std::sync::atomic::Ordering::Relaxed),
        1
    );
    assert_eq!(total_in(&path), 200);
    assert!(!temp_path(&path).exists(), "sin temporales a medias");
    fault::clear(&path);
    saver.save(path.clone(), with_total(400));
    saver.flush();
    assert!(saver.take_error().is_none());
    assert_eq!(total_in(&path), 400);
    drop(saver);
    let _ = fs::remove_dir_all(&dir);
}

/// La copia `.bak` dañada nunca sustituye a datos buenos y nunca provoca que se toque nada:
/// - Principal válido: se usa el principal y el siguiente guardado repara la copia.
/// - Principal y copia dañados: el perfil no se abre y ningún archivo cambia (se pueden
///   recuperar a mano); aparece en el selector como no válido.
/// - Principal y copia dañados con un temporal completo: se recupera el temporal.
/// - Sin principal y con la copia dañada: no se abre ni se crea nada.
#[test]
fn damaged_backup_never_replaces_good_data() {
    let dir = temp_dir("badbak");
    let path = dir.join("p.json");
    let damaged = "{\"schema_version\": 3, \"name\": \"cor";
    atomic_write(&path, &with_total(100)).unwrap();
    atomic_write(&path, &with_total(200)).unwrap();

    // Copia dañada, principal válido.
    fs::write(backup_path(&path), damaged).unwrap();
    let l = load_file(&path).unwrap();
    assert_eq!(
        (l.source, l.preset.memory.total_presses),
        (Source::Main, 200)
    );
    atomic_write(&path, &with_total(300)).unwrap();
    assert_eq!(total_in(&backup_path(&path)), 200, "copia reparada");

    // Los dos dañados: no se abre y no se modifica nada.
    fs::write(&path, damaged).unwrap();
    fs::write(backup_path(&path), damaged).unwrap();
    let before = files_in(&dir);
    assert!(matches!(load_file(&path), Err(LoadError::Damaged(_))));
    assert!(open_preset(&path).is_err());
    assert_eq!(files_in(&dir), before, "ningún archivo cambia");
    let cat = Catalog::scan(&dir);
    assert!(cat.entries.is_empty());
    assert_eq!(cat.rejected.len(), 1);

    // Los dos dañados, pero hay un temporal completo: se recupera.
    fs::write(temp_path(&path), with_total(350)).unwrap();
    let l = load_file(&path).unwrap();
    assert_eq!(
        (l.source, l.preset.memory.total_presses),
        (Source::Temp, 350)
    );

    // Sin principal y con la copia dañada.
    let lone = dir.join("solo.json");
    fs::write(backup_path(&lone), damaged).unwrap();
    assert!(load_file(&lone).is_err());
    assert!(open_preset(&lone).is_err());
    assert!(!lone.exists(), "no se crea nada");
    let _ = fs::remove_dir_all(&dir);
}

/// El proceso termina en cualquier punto de la escritura del temporal (archivo cortado en
/// distintos puntos, incluso vacío): se usa siempre el archivo principal, sin perder nada.
#[test]
fn process_dies_while_writing_the_temp_file() {
    let dir = temp_dir("tmpcut");
    let path = dir.join("p.json");
    atomic_write(&path, &with_total(100)).unwrap();
    atomic_write(&path, &with_total(200)).unwrap();
    let full = with_total(300);
    for cut in [0, 1, full.len() / 3, full.len() / 2, full.len() - 3] {
        fs::write(temp_path(&path), &full.as_bytes()[..cut]).unwrap();
        let l = load_file(&path).unwrap();
        assert_eq!(
            (l.source, l.preset.memory.total_presses),
            (Source::Main, 200),
            "corte en {cut}"
        );
    }
    // Completo (terminó justo antes de renombrar): gana por ser más reciente.
    fs::write(temp_path(&path), &full).unwrap();
    assert_eq!(load_file(&path).unwrap().source, Source::Temp);
    // El siguiente guardado normal lo sustituye y no deja restos.
    atomic_write(&path, &with_total(400)).unwrap();
    assert!(!temp_path(&path).exists());
    assert_eq!(total_in(&path), 400);
    let _ = fs::remove_dir_all(&dir);
}

/// Generador congruencial lineal: secuencia pseudoaleatoria reproducible sin dependencias.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

/// Un perfil abierto, como lo lleva la interfaz: memoria cargada + contabilidad de la ejecución
/// + sesión en curso.
struct Process {
    run: ProfileRun,
    session: SessionStats,
    saved_once: bool,
}

impl Process {
    fn open(path: &Path, keys: &[KeyId]) -> Process {
        let memory = open_preset(path).unwrap().preset.memory;
        Process {
            run: ProfileRun::new(memory, now_unix()),
            session: SessionStats::new(keys),
            saved_once: false,
        }
    }

    fn save(&mut self, path: &Path, config: &Config) -> std::io::Result<()> {
        let now = now_unix();
        let preset = Preset {
            name: "p".into(),
            created_at: 1,
            config: config.clone(),
            memory: self.run.memory_with(config, &self.session.ledger(), now),
        };
        atomic_write(path, &to_json(&preset, now))?;
        self.saved_once = true;
        Ok(())
    }
}

/// Simulación de muchas ejecuciones con cierres inesperados en los puntos delicados:
/// - justo después de guardar y antes de retirar la sesión (`commit`);
/// - después de retirarla y antes del siguiente guardado;
/// - a mitad de una escritura (disco lleno en un paso cualquiera).
///
/// Tras cada cierre se vuelve a abrir el perfil desde el disco y se comprueba que contiene
/// exactamente lo que había en el último guardado completo: ni una pulsación de menos (nada
/// guardado se pierde) ni una de más (nada se cuenta dos veces), con los totales por entrada
/// coherentes y una sesión por cada ejecución que llegó a guardar.
#[test]
fn crash_between_save_and_commit_never_loses_or_double_counts() {
    let dir = temp_dir("crash-commit");
    let path = dir.join("p.json");
    let config = Config::default();
    let keys = config.keys.clone();
    atomic_write(&path, &to_json(&Preset::new("p", 1), 1)).unwrap();
    let mut rng = Lcg(7);
    let t0 = Instant::now();
    let mut clock = 0u64;
    let mut process = Process::open(&path, &keys);
    // Lo que debe haber en el disco: pulsaciones y sesiones del último guardado completo.
    let (mut on_disk, mut sessions_on_disk) = (0u64, 0u64);
    // Pulsaciones de esta ejecución hasta ahora (aún no todas guardadas).
    let mut pressed = 0u64;
    let mut crashes = 0;

    for _ in 0..1200 {
        match rng.next() % 20 {
            0..=11 => {
                clock += 1 + rng.next() % 40;
                let slot = (rng.next() % keys.len() as u64) as usize;
                process
                    .session
                    .register(slot, t0 + Duration::from_millis(clock));
                pressed += 1;
            }
            12..=14 => {
                // Guardado periódico.
                let first = !process.saved_once;
                process.save(&path, &config).unwrap();
                on_disk = pressed;
                sessions_on_disk += u64::from(first);
            }
            15 | 16 => {
                // «Reiniciar estadísticas de la sesión»: retirar y guardar (como la interfaz).
                let taken = process.session.take();
                process.run.commit(&taken);
                let first = !process.saved_once;
                process.save(&path, &config).unwrap();
                on_disk = pressed;
                sessions_on_disk += u64::from(first);
            }
            k => {
                // Cierre inesperado en un punto delicado.
                match k {
                    17 => {
                        // Después de guardar y antes de retirar la sesión.
                        let first = !process.saved_once;
                        process.save(&path, &config).unwrap();
                        on_disk = pressed;
                        sessions_on_disk += u64::from(first);
                        let _taken = process.session.take(); // y aquí termina el proceso
                    }
                    18 => {
                        // Después de retirarla y antes del siguiente guardado.
                        let taken = process.session.take();
                        process.run.commit(&taken);
                    }
                    _ => {
                        // A mitad de una escritura.
                        let step = [
                            Step::CreateTemp,
                            Step::WriteTemp,
                            Step::SyncTemp,
                            Step::Backup,
                            Step::Rename,
                        ][(rng.next() % 5) as usize];
                        fault::inject(&path, step, Fault::DiskFull);
                        assert!(process.save(&path, &config).is_err());
                        fault::clear(&path);
                        if matches!(step, Step::Backup | Step::Rename) {
                            // El temporal completo es la copia más reciente: se recupera al abrir.
                            on_disk = pressed;
                            sessions_on_disk += u64::from(!process.saved_once);
                        }
                    }
                }
                crashes += 1;
                // Nueva ejecución desde el disco.
                process = Process::open(&path, &keys);
                let m = &process.run.memory;
                assert_eq!(m.total_presses, on_disk, "cierre {crashes}");
                assert_eq!(m.per_key.iter().map(|&(_, n)| n).sum::<u64>(), on_disk);
                assert_eq!(m.sessions, sessions_on_disk, "cierre {crashes}");
                // Las pulsaciones posteriores al último guardado se pierden (como mucho las de un
                // intervalo de guardado): la nueva ejecución parte de lo que hay en el disco.
                pressed = on_disk;
            }
        }
    }
    assert!(crashes > 100, "{crashes} cierres simulados");
    process.save(&path, &config).unwrap();
    assert_eq!(total_in(&path), pressed);
    let _ = fs::remove_dir_all(&dir);
}
