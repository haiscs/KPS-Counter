//! Guardado en segundo plano (hilo de guardado) y autoguardado por pulsación.
//!
//! Todas las escrituras de un perfil pasan por un único hilo y en el orden en que se pidieron,
//! así que nunca hay dos escrituras simultáneas del mismo archivo ni un estado antiguo escrito
//! después de uno más reciente. La interfaz y el hilo de captura nunca esperan al disco.
//!
//! Memoria acotada: cada estado contiene los totales acumulados, así que el más reciente incluye
//! todos los anteriores. Por eso las solicitudes pendientes se agrupan («la última versión
//! gana»):
//! - Guardados normales del mismo archivo: solo se escribe el último.
//! - Autoguardado por pulsación: el hilo de captura deja el estado más reciente en un único
//!   hueco y avisa al hilo de guardado como mucho una vez hasta que este lo recoge. Si el disco
//!   sigue el ritmo, cada pulsación tiene su propia escritura; si no, las pulsaciones que llegan
//!   mientras se escribe se agrupan en la siguiente escritura. La cola nunca crece: con el disco
//!   más lento, como mucho hay un estado pendiente y un aviso en cola.
//!
//! Fallos:
//! - Un error de escritura (p. ej. disco lleno) se notifica con [`Saver::take_error`] y no
//!   detiene las escrituras siguientes; la escritura atómica deja intactos el archivo y su copia.
//! - Un error interno (pánico) al procesar una solicitud se captura, se notifica y el hilo sigue.
//! - Si aun así el hilo terminase, se detecta ([`Saver::ensure_running`]): los guardados
//!   normales se hacen mientras tanto directamente, y el hilo se reinicia con el último contexto
//!   del modo por pulsación, que vuelve a escribir el estado actual.

use super::{atomic_write, now_unix, to_json, Preset, ProfileRun};
use crate::config::Config;
use crate::i18n::{tr, trf, T};
use crate::stats::{Ledger, PressRecord};
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

/// Datos del perfil abierto que necesita el hilo de guardado para componer el archivo en el modo
/// «autoguardado por pulsación» (la interfaz los envía cada vez que cambian; la sesión en curso
/// llega con cada pulsación). Es lo mismo que usa la interfaz en sus propios guardados.
#[derive(Clone, Debug)]
pub struct PressContext {
    pub path: PathBuf,
    pub name: String,
    pub created_at: i64,
    pub config: Config,
    /// Memoria cargada y contabilidad de esta ejecución.
    pub run: ProfileRun,
    /// Estado de la sesión leído por la interfaz al enviar el contexto.
    pub session: PressRecord,
}

/// Compone el texto JSON del perfil: memoria cargada + lo ya retirado + sesión en curso. Es la
/// misma cuenta que hace la interfaz, así que guardar varias veces nunca cuenta nada dos veces.
pub fn compose(ctx: &PressContext, session: &Ledger, now: i64) -> String {
    let preset = Preset {
        name: ctx.name.clone(),
        created_at: ctx.created_at,
        config: ctx.config.clone(),
        memory: ctx.run.memory_with(&ctx.config, session, now),
    };
    to_json(&preset, now)
}

enum Job {
    /// Guardado normal (texto completo). Si se acumulan varios del mismo archivo, solo se escribe
    /// el último.
    Write(PathBuf, String),
    Flush(mpsc::SyncSender<()>),
    /// Activa (o desactiva con `None`) el modo de autoguardado por pulsación. `bool`: escribir el
    /// estado actual al recibirlo.
    Context(Option<Box<PressContext>>, bool),
    /// Hay un estado de pulsación nuevo en el hueco compartido ([`PressSink`]).
    Press,
    /// Fin del hilo tras procesar todo lo anterior. Necesario porque las copias de `PressSink`
    /// (en el hilo de captura) mantienen el canal abierto aunque `Saver` se destruya.
    Stop,
    /// Solo en las pruebas: un error interno al procesar la solicitud.
    #[cfg(test)]
    Panic,
    /// Solo en las pruebas: el hilo termina sin que se le pida (como si hubiera fallado).
    #[cfg(test)]
    Die,
}

/// Contadores del hilo de guardado (para pruebas y diagnóstico).
#[derive(Debug, Default)]
pub struct SaverStats {
    /// Pulsaciones notificadas por el hilo de captura (modo por pulsación).
    pub press_requests: AtomicU64,
    /// Escrituras hechas por esas pulsaciones (una por pulsación si el disco sigue el ritmo;
    /// menos si se agruparon).
    pub press_writes: AtomicU64,
    /// Escrituras fallidas (de cualquier tipo) y errores internos.
    pub failures: AtomicU64,
    /// Solicitudes en la cola del hilo ahora mismo y máximo alcanzado.
    pub queued: AtomicU64,
    pub queue_peak: AtomicU64,
    /// Veces que el hilo se reinició tras terminar inesperadamente.
    pub restarts: AtomicU64,
}

impl SaverStats {
    /// Cuenta una solicitud antes de enviarla (el hilo la descuenta al recibirla, así que el
    /// contador nunca baja de cero).
    fn enqueue(&self) {
        let now = self.queued.fetch_add(1, Ordering::Relaxed) + 1;
        self.queue_peak.fetch_max(now, Ordering::Relaxed);
    }

    /// La solicitud no llegó a enviarse.
    fn unqueue(&self) {
        self.queued.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Hueco compartido entre el hilo de captura y el de guardado (modo por pulsación).
struct Slot {
    /// Estado de pulsación más reciente (recogido o no por el hilo de guardado): sirve también
    /// para restaurar el estado si el hilo se reinicia.
    latest: Option<PressRecord>,
    /// Hay un [`Job::Press`] en la cola que el hilo todavía no ha atendido.
    queued: bool,
    /// Canal del hilo de guardado actual (se sustituye si el hilo se reinicia).
    tx: mpsc::Sender<Job>,
}

struct Shared {
    slot: Mutex<Slot>,
    stats: Arc<SaverStats>,
    error: Mutex<Option<String>>,
}

impl Shared {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set_error(&self, text: String) {
        *self.error.lock().unwrap_or_else(PoisonError::into_inner) = Some(text);
    }

    fn report(&self, path: &Path, result: io::Result<()>) {
        if let Err(e) = result {
            self.stats.failures.fetch_add(1, Ordering::Relaxed);
            self.set_error(trf(T::ErrSaveFailed, &[&path.display(), &e]));
        }
    }

    /// Recoge el estado de pulsación más reciente (el siguiente estado volverá a avisar).
    fn take_press(&self) -> Option<PressRecord> {
        let mut slot = self.slot();
        slot.queued = false;
        slot.latest.clone()
    }

    /// Avisa al hilo de guardado si hay un estado pendiente y no hay ya un aviso en cola.
    fn wake(&self, slot: &mut Slot) {
        if slot.latest.is_some() && !slot.queued {
            self.stats.enqueue();
            if slot.tx.send(Job::Press).is_ok() {
                slot.queued = true;
            } else {
                self.stats.unqueue();
            }
        }
    }
}

/// Envía las pulsaciones al hilo de guardado. Lo usa el hilo de captura: `send` nunca bloquea
/// por el disco (solo toma un instante el mutex del hueco) y no acumula memoria: un estado nuevo
/// sustituye al pendiente, que ya está contenido en él.
#[derive(Clone)]
pub struct PressSink(Arc<Shared>);

impl PressSink {
    pub fn send(&self, record: PressRecord) {
        let shared = &self.0;
        shared.stats.press_requests.fetch_add(1, Ordering::Relaxed);
        let mut slot = shared.slot();
        let newer = slot.latest.as_ref().map_or(true, |l| {
            (record.generation, record.seq) > (l.generation, l.seq)
        });
        if newer {
            slot.latest = Some(record);
        }
        shared.wake(&mut slot);
    }
}

fn newer(a: &PressRecord, b: &PressRecord) -> bool {
    (a.generation, a.seq) > (b.generation, b.seq)
}

/// Estado del modo por pulsación dentro del hilo de guardado.
#[derive(Default)]
struct PressMode {
    ctx: Option<Box<PressContext>>,
    /// Sesión más reciente conocida para la generación del contexto.
    latest: Option<PressRecord>,
    /// Estado de una generación posterior (tras «Reiniciar estadísticas de la sesión» o un
    /// cambio de perfil) que llegó antes que su contexto: se escribe cuando llega. Solo hace
    /// falta el más reciente (contiene a los anteriores).
    deferred: Option<PressRecord>,
}

impl PressMode {
    /// Escribe el estado actual (contexto + sesión más reciente).
    fn write(&self, shared: &Shared) {
        if let Some(ctx) = &self.ctx {
            let session = self
                .latest
                .as_ref()
                .map_or(&ctx.session.ledger, |r| &r.ledger);
            let text = compose(ctx, session, now_unix());
            shared.report(&ctx.path, atomic_write(&ctx.path, &text));
        }
    }

    fn absorb(&mut self, record: PressRecord) {
        if self.latest.as_ref().map_or(true, |l| newer(&record, l)) {
            self.latest = Some(record);
        }
    }

    fn press(&mut self, record: PressRecord, shared: &Shared) {
        let Some(gen) = self.ctx.as_ref().map(|c| c.session.generation) else {
            return; // modo desactivado mientras la solicitud estaba en cola
        };
        if record.generation > gen {
            if self.deferred.as_ref().map_or(true, |d| newer(&record, d)) {
                self.deferred = Some(record);
            }
            return;
        }
        // Una generación anterior ya está incluida en `committed` del contexto actual (se retiró
        // de la sesión y se guardó en ese momento): se escribe el estado actual, que la contiene.
        if record.generation == gen {
            self.absorb(record);
        }
        self.write(shared);
        shared.stats.press_writes.fetch_add(1, Ordering::Relaxed);
    }

    fn context(&mut self, ctx: Option<Box<PressContext>>, write: bool, shared: &Shared) {
        let Some(ctx) = ctx else {
            *self = PressMode::default();
            return;
        };
        let gen = ctx.session.generation;
        if self.latest.as_ref().is_some_and(|l| l.generation != gen) {
            self.latest = None;
        }
        self.absorb(ctx.session.clone());
        self.ctx = Some(ctx);
        if write {
            self.write(shared);
        }
        if self.deferred.as_ref().is_some_and(|d| d.generation <= gen) {
            if let Some(record) = self.deferred.take() {
                self.press(record, shared);
            }
        }
    }
}

/// Bucle del hilo de guardado.
fn run(rx: mpsc::Receiver<Job>, shared: &Shared) {
    let mut mode = PressMode::default();
    while let Ok(first) = rx.recv() {
        let mut batch = vec![first];
        while let Ok(job) = rx.try_recv() {
            batch.push(job);
        }
        shared
            .stats
            .queued
            .fetch_sub(batch.len() as u64, Ordering::Relaxed);
        // Lo posterior a `Stop` no se procesa (solo pueden ser pulsaciones tardías).
        let stop = match batch.iter().position(|j| matches!(j, Job::Stop)) {
            Some(end) => {
                batch.truncate(end);
                true
            }
            None => false,
        };
        let mut flushes = Vec::new();
        for i in 0..batch.len() {
            let job = std::mem::replace(&mut batch[i], Job::Context(None, false));
            if let Job::Write(path, _) = &job {
                // Agrupación de guardados normales: solo el último de cada archivo.
                let superseded = batch[i + 1..]
                    .iter()
                    .any(|j| matches!(j, Job::Write(p, _) if p == path));
                if superseded {
                    continue;
                }
            }
            match job {
                Job::Flush(done) => flushes.push(done),
                #[cfg(test)]
                Job::Die => return,
                job => {
                    // Un error interno al procesar una solicitud no detiene el hilo: se notifica
                    // y las solicitudes siguientes se atienden con normalidad.
                    let result =
                        panic::catch_unwind(AssertUnwindSafe(|| handle(job, &mut mode, shared)));
                    if result.is_err() {
                        shared.stats.failures.fetch_add(1, Ordering::Relaxed);
                        shared.set_error(tr(T::ErrSaverInternal).to_owned());
                    }
                }
            }
        }
        for done in flushes {
            let _ = done.send(());
        }
        if stop {
            break;
        }
    }
}

fn handle(job: Job, mode: &mut PressMode, shared: &Shared) {
    match job {
        Job::Write(path, text) => shared.report(&path, atomic_write(&path, &text)),
        Job::Context(ctx, write) => mode.context(ctx, write, shared),
        Job::Press => {
            if let Some(record) = shared.take_press() {
                mode.press(record, shared);
            }
        }
        #[cfg(test)]
        Job::Panic => panic!("error interno simulado"),
        Job::Flush(_) | Job::Stop => {}
        #[cfg(test)]
        Job::Die => {}
    }
}

/// Estado del hilo de guardado según [`Saver::ensure_running`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    /// Funciona con normalidad.
    Running,
    /// Había terminado inesperadamente y se ha reiniciado.
    Restarted,
    /// No hay hilo y no se pudo crear: los guardados se hacen directamente.
    Unavailable,
}

/// Hilo de guardado: las escrituras (con `sync_all`) nunca se hacen en el hilo de la interfaz ni,
/// por supuesto, en el de captura (salvo, como último recurso, si el hilo no está disponible).
pub struct Saver {
    shared: Arc<Shared>,
    tx: mpsc::Sender<Job>,
    thread: Option<JoinHandle<()>>,
    /// Último contexto del modo por pulsación y último guardado normal, para repetirlos si el
    /// hilo se reinicia (una solicitud en cola cuando el hilo terminó se habría perdido; cada una
    /// contiene el estado completo, así que basta con repetir la última).
    context: Option<PressContext>,
    last_write: Option<(PathBuf, String)>,
    pub stats: Arc<SaverStats>,
}

impl Default for Saver {
    fn default() -> Self {
        Self::new()
    }
}

/// Nombre del hilo de guardado (el gestor de pánicos de la aplicación lo reconoce: sus errores
/// internos se capturan y se notifican sin interrumpir nada).
pub const SAVER_THREAD: &str = "kps-saver";

fn spawn(rx: mpsc::Receiver<Job>, shared: Arc<Shared>) -> Option<JoinHandle<()>> {
    std::thread::Builder::new()
        .name(SAVER_THREAD.into())
        .spawn(move || run(rx, &shared))
        .ok()
}

impl Saver {
    pub fn new() -> Saver {
        let (tx, rx) = mpsc::channel::<Job>();
        let stats = Arc::new(SaverStats::default());
        let shared = Arc::new(Shared {
            slot: Mutex::new(Slot {
                latest: None,
                queued: false,
                tx: tx.clone(),
            }),
            stats: stats.clone(),
            error: Mutex::new(None),
        });
        let thread = spawn(rx, shared.clone());
        Saver {
            shared,
            tx,
            thread,
            context: None,
            last_write: None,
            stats,
        }
    }

    fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    /// Envía una solicitud al hilo. Si el hilo ya no está, la devuelve.
    fn send(&self, job: Job) -> Result<(), Job> {
        self.stats.enqueue();
        self.tx.send(job).map_err(|mpsc::SendError(job)| {
            self.stats.unqueue();
            job
        })
    }

    /// Comprueba que el hilo de guardado funciona y, si terminó inesperadamente (o no se pudo
    /// crear), lo reinicia con un canal nuevo y el último contexto del modo por pulsación, que
    /// vuelve a escribir el estado actual.
    pub fn ensure_running(&mut self) -> Health {
        if self.running() {
            return Health::Running;
        }
        if let Some(old) = self.thread.take() {
            let _ = old.join(); // ya terminó: no espera
        }
        let (tx, rx) = mpsc::channel::<Job>();
        self.thread = spawn(rx, self.shared.clone());
        if self.thread.is_none() {
            return Health::Unavailable;
        }
        self.tx = tx.clone();
        self.stats.restarts.fetch_add(1, Ordering::Relaxed);
        self.stats.queued.store(0, Ordering::Relaxed);
        {
            let mut slot = self.shared.slot();
            slot.tx = tx;
            slot.queued = false;
        }
        // Primero el último guardado normal (salvo si es del perfil en modo por pulsación: el
        // contexto es más reciente y escribir antes un estado anterior sería un paso atrás).
        if let Some((path, text)) = self.last_write.clone() {
            if self.context.as_ref().map_or(true, |c| c.path != path) {
                let _ = self.send(Job::Write(path, text));
            }
        }
        if let Some(mut ctx) = self.context.clone() {
            // El estado de pulsación más reciente, que el hilo anterior pudo haber escrito ya: el
            // archivo nunca vuelve a un estado anterior.
            if let Some(latest) = self.shared.slot().latest.clone() {
                if latest.generation == ctx.session.generation && newer(&latest, &ctx.session) {
                    ctx.session = latest;
                }
            }
            let _ = self.send(Job::Context(Some(Box::new(ctx)), true));
        }
        let mut slot = self.shared.slot();
        self.shared.wake(&mut slot);
        Health::Restarted
    }

    /// Canal para que el hilo de captura envíe pulsaciones (modo por pulsación).
    pub fn press_sink(&self) -> PressSink {
        PressSink(self.shared.clone())
    }

    /// Activa el modo por pulsación con el contexto dado, o lo desactiva (`None`). Con `write`,
    /// el hilo de guardado escribe el estado actual al recibirlo.
    pub fn set_context(&mut self, ctx: Option<PressContext>, write: bool) {
        self.context.clone_from(&ctx);
        let fallback = ctx
            .as_ref()
            .filter(|_| write)
            .map(|c| (c.path.clone(), compose(c, &c.session.ledger, now_unix())));
        if self.send(Job::Context(ctx.map(Box::new), write)).is_err() {
            // Sin hilo: el estado se escribe directamente (no se pierde el guardado).
            if let Some((path, text)) = fallback {
                self.shared.report(&path, atomic_write(&path, &text));
            }
        }
    }

    /// Encola un guardado (no bloquea). Si el hilo no está disponible, guarda directamente.
    pub fn save(&mut self, path: PathBuf, text: String) {
        self.last_write = Some((path.clone(), text.clone()));
        if let Err(Job::Write(path, text)) = self.send(Job::Write(path, text)) {
            self.shared.report(&path, atomic_write(&path, &text));
        }
    }

    /// Espera a que se completen todos los guardados encolados.
    pub fn flush(&self) {
        let (done_tx, done_rx) = mpsc::sync_channel(1);
        if self.send(Job::Flush(done_tx)).is_ok() {
            // Si el hilo terminase antes de atenderla, la solicitud se destruye y `recv` vuelve.
            let _ = done_rx.recv();
        }
    }

    /// Último error de guardado (se consume al leerlo).
    pub fn take_error(&self) -> Option<String> {
        self.shared
            .error
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    #[cfg(test)]
    fn inject(&self, job: Job) {
        let _ = self.send(job);
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        // El hilo termina tras escribir lo pendiente, aunque queden copias de `PressSink`.
        let _ = self.send(Job::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::fault::{self, Fault, Step};
    use crate::preset::test_util::*;
    use crate::stats::SessionStats;
    use std::time::{Duration, Instant};

    /// Estado compartido de un hilo de guardado que no existe (pruebas de `PressMode` directas).
    fn test_shared() -> Shared {
        let (tx, _) = mpsc::channel();
        Shared {
            slot: Mutex::new(Slot {
                latest: None,
                queued: false,
                tx,
            }),
            stats: Arc::new(SaverStats::default()),
            error: Mutex::new(None),
        }
    }

    #[test]
    fn saver_writes_last_version_and_flushes() {
        let dir = temp_dir("saver");
        let path = dir.join("s.json");
        let mut saver = Saver::new();
        for i in 0..50u64 {
            let mut p = sample();
            p.memory.total_presses = 2000 + i;
            saver.save(path.clone(), to_json(&p, i as i64));
        }
        saver.flush();
        assert_eq!(load_file(&path).unwrap().preset.memory.total_presses, 2049);
        assert!(saver.take_error().is_none());
        drop(saver);
        fs::remove_dir_all(&dir).unwrap();
    }

    fn press_ctx(
        path: &Path,
        memory: Memory,
        stats: &SessionStats,
        committed: Ledger,
    ) -> PressContext {
        PressContext {
            path: path.to_path_buf(),
            name: "prueba".into(),
            created_at: 1_764_612_000,
            config: Config::default(),
            run: ProfileRun {
                memory,
                committed,
                session_start: now_unix(),
                record: (0, 0),
            },
            session: stats.press_record(),
        }
    }

    fn saved_memory(path: &Path) -> Memory {
        let text = fs::read_to_string(path).unwrap();
        from_json(&text, "prueba").expect("JSON válido").0.memory
    }

    fn keys() -> [KeyId; 2] {
        [KeyId::Z, KeyId::X]
    }

    /// Cada pulsación entregada al modo produce exactamente una escritura, en orden, y el archivo
    /// refleja justo esa pulsación (ni una de menos ni una de más) tras cada escritura.
    #[test]
    fn per_press_writes_every_press_in_order() {
        let dir = temp_dir("press-order");
        let path = dir.join("a.json");
        let memory = Memory {
            total_presses: 1000,
            ..Memory::default()
        };
        let mut stats = SessionStats::new(&keys());
        let sh = test_shared();
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &path,
                memory,
                &stats,
                Ledger::default(),
            ))),
            false,
            &sh,
        );
        assert!(!path.exists(), "activar el modo sin `write` no escribe");
        let t0 = Instant::now();
        for i in 1..=200u64 {
            stats.register((i % 2) as usize, t0 + Duration::from_millis(i));
            mode.press(stats.press_record(), &sh);
            let m = saved_memory(&path);
            assert_eq!(m.total_presses, 1000 + i);
            assert_eq!(m.get(KeyId::Z) + m.get(KeyId::X), i);
        }
        assert_eq!(sh.stats.press_writes.load(Ordering::Relaxed), 200);
        assert_eq!(sh.stats.failures.load(Ordering::Relaxed), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Con el hilo real y un disco lento (cada escritura tarda 3 ms) frente a una ráfaga de 5000
    /// pulsaciones: las que llegan durante una escritura se agrupan en la siguiente, el archivo
    /// final contiene exactamente todas, la cola nunca crece y encolar no espera al disco.
    #[test]
    fn per_press_bursts_are_grouped_with_bounded_memory() {
        let dir = temp_dir("press-burst");
        let path = dir.join("a.json");
        let other = dir.join("otro.json");
        fs::write(&other, "{\"intacto\": true}").unwrap();
        fault::inject(&path, Step::Rename, Fault::Slow(Duration::from_millis(3)));
        let mut stats = SessionStats::new(&keys());
        let mut saver = Saver::new();
        saver.set_context(
            Some(press_ctx(
                &path,
                Memory::default(),
                &stats,
                Ledger::default(),
            )),
            false,
        );
        let sink = saver.press_sink();
        let t0 = Instant::now();
        let n = 5000u64;
        let started = Instant::now();
        for i in 1..=n {
            stats.register((i % 2) as usize, t0 + Duration::from_micros(i * 100));
            sink.send(stats.press_record());
        }
        let enqueue = started.elapsed();
        saver.flush();
        let writes = saver.stats.press_writes.load(Ordering::Relaxed);
        assert_eq!(saver.stats.press_requests.load(Ordering::Relaxed), n);
        assert!(writes >= 1 && writes < n / 10, "{writes} escrituras");
        assert_eq!(saver.stats.failures.load(Ordering::Relaxed), 0);
        let m = saved_memory(&path);
        assert_eq!(m.total_presses, n);
        assert_eq!(m.get(KeyId::Z) + m.get(KeyId::X), n);
        // Como mucho: el contexto inicial, un aviso de pulsación y la espera final.
        let peak = saver.stats.queue_peak.load(Ordering::Relaxed);
        assert!(peak <= 3, "cola máxima {peak}");
        assert!(
            enqueue < Duration::from_millis(500),
            "encolar tardó {enqueue:?}"
        );
        assert_eq!(fs::read_to_string(&other).unwrap(), "{\"intacto\": true}");
        assert!(!temp_path(&path).exists(), "no queda ningún .tmp");
        fault::clear(&path);
        drop(saver);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Si el disco sigue el ritmo, cada pulsación tiene su propia escritura y el archivo refleja
    /// exactamente esa pulsación.
    #[test]
    fn per_press_writes_each_press_when_the_disk_keeps_up() {
        let dir = temp_dir("press-each");
        let path = dir.join("a.json");
        let mut stats = SessionStats::new(&keys());
        let mut saver = Saver::new();
        saver.set_context(
            Some(press_ctx(
                &path,
                Memory::default(),
                &stats,
                Ledger::default(),
            )),
            false,
        );
        let sink = saver.press_sink();
        let t0 = Instant::now();
        for i in 1..=40u64 {
            stats.register(0, t0 + Duration::from_millis(i));
            sink.send(stats.press_record());
            saver.flush();
            assert_eq!(saved_memory(&path).total_presses, i);
        }
        assert_eq!(saver.stats.press_writes.load(Ordering::Relaxed), 40);
        drop(saver);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Un error interno (pánico) al procesar una solicitud se notifica y el hilo sigue
    /// funcionando: el siguiente guardado se escribe con normalidad.
    #[test]
    fn internal_error_in_the_saver_is_reported_and_the_thread_keeps_working() {
        let dir = temp_dir("saver-panic");
        let path = dir.join("a.json");
        let mut saver = Saver::new();
        saver.inject(Job::Panic);
        saver.save(path.clone(), to_json(&sample(), 5));
        saver.flush();
        assert_eq!(saver.ensure_running(), Health::Running);
        assert_eq!(saver.take_error().as_deref(), Some(tr(T::ErrSaverInternal)));
        assert_eq!(saver.stats.failures.load(Ordering::Relaxed), 1);
        assert_eq!(load_file(&path).unwrap().preset.memory.total_presses, 1500);
        drop(saver);
        let _ = fs::remove_dir_all(&dir);
    }

    /// El hilo de guardado deja de funcionar: los guardados normales no se pierden (se hacen
    /// directamente mientras tanto), esperar no bloquea, el fallo se detecta y el hilo se reinicia
    /// sin que el archivo vuelva nunca a un estado anterior; el autoguardado por pulsación
    /// continúa desde el estado más reciente.
    #[test]
    fn saver_thread_death_is_detected_and_recovered() {
        let dir = temp_dir("saver-death");
        let (path, other) = (dir.join("a.json"), dir.join("b.json"));
        let mut stats = SessionStats::new(&keys());
        let mut saver = Saver::new();
        let sink = saver.press_sink();
        saver.set_context(
            Some(press_ctx(
                &path,
                Memory::default(),
                &stats,
                Ledger::default(),
            )),
            false,
        );
        let t0 = Instant::now();
        let press = |stats: &mut SessionStats, i: u64| {
            stats.register((i % 2) as usize, t0 + Duration::from_millis(i));
            sink.send(stats.press_record());
        };
        for i in 1..=10 {
            press(&mut stats, i);
        }
        saver.flush();
        assert_eq!(saved_memory(&path).total_presses, 10);
        assert_eq!(saver.ensure_running(), Health::Running);

        // El hilo termina sin que se le pida.
        saver.inject(Job::Die);
        let start = Instant::now();
        while saver.running() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(1));
        }

        // Mientras tanto: un guardado normal se escribe directamente y esperar no se bloquea.
        let mut p = sample();
        p.memory.total_presses = 7777;
        saver.save(other.clone(), to_json(&p, 1));
        assert_eq!(load_file(&other).unwrap().preset.memory.total_presses, 7777);
        for i in 11..=15 {
            press(&mut stats, i);
        }
        saver.flush();
        assert_eq!(saved_memory(&path).total_presses, 10, "aún sin hilo");

        // Se detecta y se reinicia. Nunca se escribe un estado anterior: el archivo pasa de 10
        // directamente al estado más reciente.
        assert_eq!(saver.ensure_running(), Health::Restarted);
        saver.flush();
        assert_eq!(saved_memory(&path).total_presses, 15);
        for i in 16..=20 {
            press(&mut stats, i);
        }
        saver.flush();
        assert_eq!(saved_memory(&path).total_presses, 20);
        assert_eq!(saver.ensure_running(), Health::Running);
        assert_eq!(saver.stats.restarts.load(Ordering::Relaxed), 1);
        assert_eq!(load_file(&other).unwrap().preset.memory.total_presses, 7777);
        assert!(saver.take_error().is_none());
        drop(saver);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Sin hilo de guardado, activar o actualizar el modo por pulsación con `write` guarda el
    /// estado directamente (así el guardado periódico y el del cierre siguen funcionando).
    #[test]
    fn per_press_context_is_written_directly_without_thread() {
        let dir = temp_dir("saver-nothread");
        let path = dir.join("a.json");
        let mut stats = SessionStats::new(&keys());
        let mut saver = Saver::new();
        saver.inject(Job::Die);
        while saver.running() {
            std::thread::sleep(Duration::from_millis(1));
        }
        stats.register(0, Instant::now());
        let ctx = press_ctx(&path, Memory::default(), &stats, Ledger::default());
        saver.set_context(Some(ctx), true);
        assert_eq!(saved_memory(&path).total_presses, 1);
        drop(saver);
        let _ = fs::remove_dir_all(&dir);
    }

    /// «Reiniciar estadísticas de la sesión»: pulsaciones de la generación nueva que llegan antes
    /// que su contexto se aplazan y se escriben después, sin contar nada dos veces.
    #[test]
    fn per_press_defers_presses_of_a_future_generation() {
        let dir = temp_dir("press-gen");
        let path = dir.join("a.json");
        let mut stats = SessionStats::new(&keys());
        let sh = test_shared();
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &path,
                Memory::default(),
                &stats,
                Ledger::default(),
            ))),
            false,
            &sh,
        );
        let t0 = Instant::now();
        for i in 1..=10u64 {
            stats.register(0, t0 + Duration::from_millis(i));
            mode.press(stats.press_record(), &sh);
        }
        let committed = stats.take(); // generación 1
        stats.register(1, t0 + Duration::from_millis(50));
        mode.press(stats.press_record(), &sh); // llega antes que su contexto
        assert_eq!(
            sh.stats.press_writes.load(Ordering::Relaxed),
            10,
            "aplazada, sin escribir"
        );
        assert_eq!(saved_memory(&path).total_presses, 10);
        mode.context(
            Some(Box::new(press_ctx(
                &path,
                Memory::default(),
                &stats,
                committed,
            ))),
            false,
            &sh,
        );
        assert_eq!(sh.stats.press_writes.load(Ordering::Relaxed), 11);
        let m = saved_memory(&path);
        assert_eq!(m.total_presses, 11);
        assert_eq!((m.get(KeyId::Z), m.get(KeyId::X)), (10, 1));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Mover entradas entre pestañas sin pulsaciones nuevas cambia los máximos por pestaña de la
    /// sesión. El contexto que lo acompaña debe escribirse con ese estado, no con el de la última
    /// pulsación (que tenía la misma generación).
    #[test]
    fn per_press_writes_tab_changes_without_new_presses() {
        let dir = temp_dir("press-tabs");
        let path = dir.join("a.json");
        let mut stats = SessionStats::new(&keys());
        stats.reconfigure_tabs(&keys(), &[1, 1]);
        let sh = test_shared();
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &path,
                Memory::default(),
                &stats,
                Ledger::default(),
            ))),
            false,
            &sh,
        );
        let t0 = Instant::now();
        for i in 1..=3u64 {
            stats.register(0, t0 + Duration::from_millis(i));
            mode.press(stats.press_record(), &sh);
        }
        assert_eq!(saved_memory(&path).tab(2), None);

        // Z pasa a la pestaña 2: su ventana (3 pulsaciones) cuenta ya para el máximo de esa
        // pestaña, sin ninguna pulsación nueva.
        stats.reconfigure_tabs(&keys(), &[2, 1]);
        assert_eq!(stats.ledger().tab_max(2), 3);
        mode.context(
            Some(Box::new(press_ctx(
                &path,
                Memory::default(),
                &stats,
                Ledger::default(),
            ))),
            true,
            &sh,
        );
        assert_eq!(
            mode.latest.as_ref().map(|r| &r.ledger),
            Some(&stats.ledger())
        );
        let m = saved_memory(&path);
        assert_eq!(
            m.tab(2).map(|t| t.max_kps),
            Some(3),
            "máximo de la pestaña 2"
        );
        assert_eq!(
            m.tab(1).map(|t| t.max_kps),
            Some(3),
            "la pestaña 1 conserva el suyo"
        );
        assert_eq!(m.total_presses, 3, "mover no cuenta nada dos veces");

        // Una pulsación posterior sigue el orden normal.
        stats.register(1, t0 + Duration::from_millis(10));
        mode.press(stats.press_record(), &sh);
        assert_eq!(saved_memory(&path).total_presses, 4);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Al cambiar de preset, las pulsaciones solo se escriben en el preset activo: el anterior no
    /// vuelve a modificarse y el resto de archivos no se tocan.
    #[test]
    fn per_press_never_writes_another_profile() {
        let dir = temp_dir("press-profiles");
        let (a, b) = (dir.join("a.json"), dir.join("b.json"));
        let mut stats = SessionStats::new(&keys());
        let sh = test_shared();
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &a,
                Memory::default(),
                &stats,
                Ledger::default(),
            ))),
            false,
            &sh,
        );
        let t0 = Instant::now();
        for i in 1..=5u64 {
            stats.register(0, t0 + Duration::from_millis(i));
            mode.press(stats.press_record(), &sh);
        }
        let a_bytes = fs::read(&a).unwrap();
        // Cambio de preset: la interfaz desactiva el modo, retira la sesión y envía el nuevo
        // contexto (memoria propia de B).
        mode.context(None, false, &sh);
        let _ = stats.take();
        let b_memory = Memory {
            total_presses: 77,
            ..Memory::default()
        };
        mode.context(
            Some(Box::new(press_ctx(&b, b_memory, &stats, Ledger::default()))),
            false,
            &sh,
        );
        for i in 1..=3u64 {
            stats.register(1, t0 + Duration::from_millis(100 + i));
            mode.press(stats.press_record(), &sh);
        }
        assert_eq!(fs::read(&a).unwrap(), a_bytes, "A no cambia");
        assert_eq!(saved_memory(&b).total_presses, 80);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Un error de escritura se notifica (y se cuenta) sin detener las solicitudes siguientes; con
    /// el modo desactivado, las pulsaciones en cola no escriben nada.
    #[test]
    fn per_press_reports_errors_and_respects_off() {
        let dir = temp_dir("press-err");
        let bad = dir.join("a.json");
        // Una carpeta ocupa el lugar del temporal: cada escritura falla.
        fs::create_dir_all(temp_path(&bad)).unwrap();
        let mut stats = SessionStats::new(&keys());
        let sh = test_shared();
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &bad,
                Memory::default(),
                &stats,
                Ledger::default(),
            ))),
            false,
            &sh,
        );
        let t0 = Instant::now();
        for i in 1..=3u64 {
            stats.register(0, t0 + Duration::from_millis(i));
            mode.press(stats.press_record(), &sh);
        }
        assert_eq!(sh.stats.failures.load(Ordering::Relaxed), 3);
        assert!(sh
            .error
            .lock()
            .unwrap()
            .as_deref()
            .is_some_and(|e| e.contains(".json")));
        mode.context(None, false, &sh);
        stats.register(0, t0 + Duration::from_millis(10));
        mode.press(stats.press_record(), &sh);
        assert_eq!(
            sh.stats.press_writes.load(Ordering::Relaxed),
            3,
            "desactivado: sin escribir"
        );
        assert!(!bad.exists(), "ningún archivo a medio escribir");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1); // solo la carpeta del obstáculo
        let _ = fs::remove_dir_all(&dir);
    }

    /// El archivo escrito por pulsación solo contiene contadores agregados: ningún texto escrito.
    #[test]
    fn per_press_file_holds_counts_only() {
        let dir = temp_dir("press-text");
        let path = dir.join("a.json");
        let mut stats = SessionStats::new(&keys());
        let sh = test_shared();
        let mut mode = PressMode::default();
        mode.context(
            Some(Box::new(press_ctx(
                &path,
                Memory::default(),
                &stats,
                Ledger::default(),
            ))),
            false,
            &sh,
        );
        let t0 = Instant::now();
        for (i, slot) in [0usize, 1, 1, 0, 1].into_iter().enumerate() {
            stats.register(slot, t0 + Duration::from_millis(i as u64));
            mode.press(stats.press_record(), &sh);
        }
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let memory = v["memory"].as_object().unwrap();
        let mut fields: Vec<&str> = memory.keys().map(String::as_str).collect();
        fields.sort_unstable();
        assert!(
            !fields
                .iter()
                .any(|f| f.contains("text") || f.contains("sequence") || f.contains("log")),
            "{fields:?}"
        );
        // Sin secuencia ni orden de pulsaciones: solo totales por entrada.
        let m = saved_memory(&path);
        assert_eq!((m.get(KeyId::Z), m.get(KeyId::X)), (2, 3));
        let _ = fs::remove_dir_all(&dir);
    }
}
