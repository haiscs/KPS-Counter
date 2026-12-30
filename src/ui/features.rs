//! Funciones de la 2.0.0 en la ventana del overlay: gráfica en vivo, mapa de calor, duración de
//! la pulsación, balance entre manos, prueba de tapping, aviso de récord, imágenes/vídeo, salida
//! para OBS y cambio automático de perfil.
//!
//! Todo es opcional y está desactivado por defecto: sin ninguna función activa no hay ningún
//! temporizador nuevo ni trabajo extra (el overlay sigue repintando solo cuando hay pulsaciones).
//! Las funciones que animan algo (gráfica, mapa de calor, cuenta atrás, destello) comparten un
//! único temporizador, `TIMER_FEATURES`, con el periodo más corto que necesite alguna de ellas.

use super::*;
use crate::assets;
use crate::features::{self, Hand};
use crate::media::audio::Sound;
use crate::media::Media;
use crate::tapping::{self, Consistency, Phase};
use std::collections::VecDeque;
use std::path::Path;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

/// Temporizador compartido de las animaciones (periodo variable).
pub(super) const TIMER_FEATURES: usize = 4;
/// Siguiente fotograma de un GIF o vídeo (un solo disparo).
pub(super) const TIMER_MEDIA: usize = 5;
/// Comprobación del programa en primer plano (cambio automático de perfil).
pub(super) const TIMER_AUTO: usize = 6;
/// Atajo para reiniciar la sesión.
pub(super) const RESET_HOTKEY_ID: i32 = 2;
/// Resultado de la búsqueda de perfil para el cambio automático (hilo de fondo → interfaz).
pub(super) const WM_APP_AUTOSWITCH: u32 = WM_APP + 6;

/// Muestras por segundo de la gráfica en vivo.
const GRAPH_HZ: u32 = 10;
/// Constante de tiempo de la transición de colores del mapa de calor.
const HEAT_TAU: f64 = 0.25;
/// Duración del destello de récord.
const FLASH: Duration = Duration::from_millis(700);
/// Tiempo mínimo entre dos avisos de récord (una ráfaga que bate el récord varias veces seguidas
/// solo avisa una vez).
const ALERT_GAP: Duration = Duration::from_millis(1500);
/// Fotogramas por segundo máximos de la salida para OBS.
const OBS_MIN_FRAME: Duration = Duration::from_millis(33);
/// Periodo de comprobación del programa en primer plano.
const AUTO_POLL_MS: u32 = 1000;
/// Comprobaciones seguidas con el mismo programa antes de cambiar de perfil (evita cambios por un
/// Alt+Tab momentáneo).
const AUTO_STABLE: u8 = 2;

/// Imágenes cargadas para la vista actual.
#[derive(Default)]
struct MediaState {
    /// Qué se cargó (perfil, entradas de la vista, opciones): si cambia, se recarga.
    key: String,
    background: Option<Media>,
    cells: Vec<Option<Media>>,
}

/// Resultado de una búsqueda: (programa, perfil asociado).
type Found = (String, Option<PathBuf>);

/// Cambio automático de perfil.
#[derive(Default)]
pub(super) struct AutoSwitch {
    /// Último programa en primer plano visto y cuántas comprobaciones seguidas lleva.
    seen: String,
    stable: u8,
    /// Programa ya tratado (no se vuelve a buscar mientras siga en primer plano).
    handled: String,
    /// Perfil abierto antes del cambio automático (al salir del juego se vuelve a él).
    previous: Option<PathBuf>,
    /// Programa que provocó el cambio.
    trigger: Option<String>,
    /// Búsqueda en curso en un hilo de fondo: (programa, resultado).
    pending: Arc<std::sync::Mutex<Option<Found>>>,
    searching: bool,
}

#[derive(Default)]
pub(super) struct Fx {
    graph: VecDeque<f32>,
    graph_next: Option<Instant>,
    graph_buf: Vec<f32>,
    heat: Vec<f64>,
    heat_big: f64,
    heat_at: Option<Instant>,
    heat_colors: Vec<u32>,
    holds: Vec<Option<u64>>,
    hands: Vec<u16>,
    tap_lines: Vec<Vec<u16>>,
    tap_saved: bool,
    flash_until: Option<Instant>,
    /// Récord histórico al abrir el perfil y último valor avisado.
    record_base: u32,
    record_alerted: u32,
    last_alert: Option<Instant>,
    sound: Option<(String, Sound)>,
    media: MediaState,
    media_error: Option<String>,
    pub(super) obs: Option<crate::obs::Server>,
    obs_port: u16,
    obs_last: Option<Instant>,
    pub(super) auto: AutoSwitch,
    /// Copia de `settings.json` (se vuelve a leer al cambiar algo en Settings).
    pub(super) globals: crate::settings::Settings,
    timer_ms: u32,
    auto_timer: bool,
    /// Sonido de la prueba desde Settings (se conserva mientras suena).
    test_sound: Option<Sound>,
    /// Buzón del hilo de actualizaciones.
    pub(super) updates: super::updates::Mailbox,
}

/// Nombre del ejecutable de un proceso (`osu!.exe`).
fn process_exe(pid: u32) -> Option<String> {
    // SAFETY: handle propio cerrado al terminar; búfer local con su tamaño.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    }
}

/// Programa en primer plano (`None`: ninguno, o es este mismo programa).
fn foreground_exe() -> Option<String> {
    // SAFETY: consultas sin efectos; punteros a variables locales.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        process_exe(pid)
    }
}

impl App {
    /// Rutas de las imágenes.
    fn assets_root(&self) -> PathBuf {
        assets::root_for(&self.presets_dir)
    }

    /// Se llama al abrir un perfil (al arrancar y al cambiar de perfil).
    pub(super) fn fx_preset_opened(&mut self) {
        let fx = &mut self.fx;
        fx.record_base = self.active.run.memory.max_kps;
        fx.record_alerted = fx.record_base;
        fx.flash_until = None;
        fx.graph.clear();
        fx.graph_next = None;
        fx.heat.clear();
        fx.heat_big = 0.0;
        fx.heat_at = None;
        fx.media.key.clear();
        if self.shared.stop_tap().is_some() {
            fx.tap_lines.clear();
        }
        self.fx_sync();
    }

    /// Ajusta temporizadores, imágenes, sonido y servidor a la configuración actual. Barato: se
    /// llama tras cualquier cambio de preferencias.
    pub(super) fn fx_sync(&mut self) {
        self.fx_sync_obs();
        let f = &self.config.features;
        // --- Temporizador compartido ---
        let tap_active = self.shared.with_tap(|_| ()).is_some();
        let mut period = u32::MAX;
        if f.live_graph.enabled {
            period = period.min(1000 / GRAPH_HZ);
        }
        if f.heatmap.enabled() {
            period = period.min(1000 / u32::from(f.heatmap.fps.max(1)));
        }
        if tap_active {
            period = period.min(100);
        }
        if self.fx.flash_until.is_some() {
            period = period.min(33);
        }
        if !self.is_watched() && !tap_active {
            period = u32::MAX; // oculta y sin OBS: nada que animar
        }
        if period != self.fx.timer_ms {
            self.fx.timer_ms = period;
            // SAFETY: temporizador de la ventana propia.
            unsafe {
                if period == u32::MAX {
                    KillTimer(self.hwnd, TIMER_FEATURES);
                } else {
                    SetTimer(self.hwnd, TIMER_FEATURES, period, None);
                }
            }
        }
        if !f.live_graph.enabled {
            self.fx.graph.clear();
        }

        // --- Sonido del aviso de récord ---
        let ra = &f.record_alert;
        let wanted = (ra.sound && !ra.sound_path.is_empty()).then(|| ra.sound_path.clone());
        if self.fx.sound.as_ref().map(|(p, _)| p) != wanted.as_ref() {
            self.fx.sound = None;
            if let Some(path) = wanted {
                match Sound::load(Path::new(&path)) {
                    Ok(sound) => self.fx.sound = Some((path, sound)),
                    Err(e) => self
                        .pending_notices
                        .push(trf(T::FxSoundError, &[&path, &e])),
                }
            }
        }

        // --- Imágenes ---
        self.fx_reload_media(false);
        // Al volver a mostrar la ventana, los GIF y vídeos en pausa continúan.
        self.fx_schedule_media();

        // --- Cambio automático de perfil ---
        let want_auto = self.fx.globals.auto_switch;
        if want_auto != self.fx.auto_timer {
            self.fx.auto_timer = want_auto;
            // SAFETY: temporizador de la ventana propia.
            unsafe {
                if want_auto {
                    SetTimer(self.hwnd, TIMER_AUTO, AUTO_POLL_MS, None);
                } else {
                    KillTimer(self.hwnd, TIMER_AUTO);
                }
            }
            if !want_auto {
                self.fx.auto = AutoSwitch::default();
            }
        }
    }

    /// Arranca o detiene el servidor para OBS según las opciones generales. Va antes que los
    /// temporizadores: con OBS activo siguen en marcha aunque la ventana esté oculta.
    pub(super) fn fx_sync_obs(&mut self) {
        let g = self.fx.globals;
        let want_port = g.obs_enabled.then_some(g.obs_port);
        if want_port != self.fx.obs.as_ref().map(|s| s.port) {
            self.fx.obs = None;
            if let Some(port) = want_port {
                match crate::obs::Server::start(port) {
                    Ok(s) => {
                        self.fx.obs = Some(s);
                        self.fx.obs_last = None;
                    }
                    Err(e) => {
                        // Un solo aviso por puerto (no se repite en cada cambio de preferencias).
                        if self.fx.obs_port != port {
                            self.pending_notices.push(trf(T::FxObsError, &[&port, &e]));
                        }
                    }
                }
            }
            self.fx.obs_port = want_port.unwrap_or(0);
            OBS_ACTIVE.store(self.fx.obs.is_some(), Ordering::Release);
            invalidate(self.hwnd);
        }
    }

    /// Vuelve a leer `settings.json` (tras cambiar algo general en Settings).
    pub(super) fn fx_reload_globals(&mut self) {
        self.fx.globals = crate::settings::load(&self.settings_path);
        self.fx.media.key.clear();
        // También el KPS con decimales: depende de si la salida para OBS está activa.
        self.sync_runtime(false);
    }

    /// Carga (o descarga) las imágenes de la vista actual. `force`: aunque nada haya cambiado
    /// (p. ej. tras elegir un archivo nuevo en Settings).
    pub(super) fn fx_reload_media(&mut self, force: bool) {
        let img = self.config.features.images;
        let universal = self.fx.globals.universal_image;
        let key = format!(
            "{}|{}|{}|{}|{}",
            self.active.name,
            img.background,
            img.cells,
            universal,
            self.labels.join("\u{1}")
        );
        if !force && key == self.fx.media.key {
            return;
        }
        self.fx.media.key = key;
        let root = self.assets_root();
        let mut errors = Vec::new();
        let mut open = |path: Option<PathBuf>| -> Option<Media> {
            let path = path?;
            match Media::open(&path) {
                Ok(m) => Some(m),
                Err(e) => {
                    errors.push(format!(
                        "{}: {e}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ));
                    None
                }
            }
        };
        self.fx.media.background = None;
        self.fx.media.cells.clear();
        if img.background {
            self.fx.media.background =
                open(assets::background_for(&root, &self.active.name, universal));
        }
        if img.cells {
            let dir = assets::preset_dir(&root, &self.active.name);
            self.fx.media.cells = self
                .labels
                .iter()
                .map(|label| {
                    open(assets::find(
                        &dir,
                        &assets::cell_stem(&self.active.name, label),
                    ))
                })
                .collect();
            if self.fx.media.cells.iter().all(Option::is_none) {
                self.fx.media.cells.clear();
            }
        }
        let error = (!errors.is_empty()).then(|| errors.join("\n"));
        if error.is_some() && error != self.fx.media_error {
            self.pending_notices.push(trf(
                T::FxImageError,
                &[&error.as_deref().unwrap_or_default()],
            ));
        }
        self.fx.media_error = error;
        self.fx_schedule_media();
        invalidate(self.hwnd);
    }

    /// Programa el siguiente fotograma de GIF/vídeo.
    fn fx_schedule_media(&mut self) {
        let m = &self.fx.media;
        let due = m
            .background
            .iter()
            .chain(m.cells.iter().flatten())
            .filter_map(Media::next_due)
            .min();
        // SAFETY: temporizador de la ventana propia.
        unsafe {
            match due {
                Some(t) if self.is_watched() => {
                    let ms = t
                        .saturating_duration_since(Instant::now())
                        .as_millis()
                        .clamp(1, 60_000) as u32;
                    SetTimer(self.hwnd, TIMER_MEDIA, ms, None);
                }
                _ => {
                    KillTimer(self.hwnd, TIMER_MEDIA);
                }
            }
        }
    }

    /// Venció el temporizador de imágenes: avanza los fotogramas que toque.
    pub(super) fn fx_media_tick(&mut self) {
        let now = Instant::now();
        let mut changed = false;
        let m = &mut self.fx.media;
        for media in m.background.iter_mut().chain(m.cells.iter_mut().flatten()) {
            changed |= media.advance(now);
        }
        if changed {
            invalidate(self.hwnd);
        }
        self.fx_schedule_media();
    }

    /// Venció el temporizador compartido.
    pub(super) fn fx_tick(&mut self) {
        let now = Instant::now();
        let f = self.config.features.clone();
        let (snapshot, _) = if self.tab_scope() {
            self.shared
                .view_tab(&self.view_keys, self.active_tab_id(), now)
        } else {
            self.shared.view(&self.view_keys, now)
        };
        let mut redraw = false;
        // Gráfica: siempre el KPS total de la instancia (nunca por pestaña ni por tecla).
        if f.live_graph.enabled {
            let step = Duration::from_millis(u64::from(1000 / GRAPH_HZ));
            let due = self.fx.graph_next.get_or_insert(now);
            if now >= *due {
                *due = now + step;
                let total = self.shared.snapshot(now).kps as f32;
                let cap = (f.live_graph.seconds * GRAPH_HZ) as usize;
                self.fx.graph.push_back(total);
                while self.fx.graph.len() > cap {
                    self.fx.graph.pop_front();
                }
                redraw = true;
            }
        }
        // Mapa de calor: transición suave hacia el KPS en vivo.
        if f.heatmap.enabled() {
            let dt = self
                .fx
                .heat_at
                .map_or(1.0, |t| now.duration_since(t).as_secs_f64());
            self.fx.heat_at = Some(now);
            let n = self.view_keys.len().min(MAX_KEYS);
            self.fx.heat.resize(n, 0.0);
            for (i, h) in self.fx.heat.iter_mut().enumerate() {
                *h = features::ease(*h, f64::from(snapshot.per_key_kps[i]), dt, HEAT_TAU);
            }
            self.fx.heat_big =
                features::ease(self.fx.heat_big, f64::from(snapshot.kps), dt, HEAT_TAU);
            redraw = true;
        }
        // Prueba de tapping.
        if let Some(done) = self.shared.with_tap(|t| {
            t.tick(now);
            matches!(t.phase(), Phase::Done(_))
        }) {
            if done && !self.fx.tap_saved {
                self.fx_save_tap();
            }
            redraw = true;
        }
        // Destello.
        if let Some(until) = self.fx.flash_until {
            if now >= until {
                self.fx.flash_until = None;
            }
            redraw = true;
        }
        if redraw {
            invalidate(self.hwnd);
        }
        self.fx_sync();
    }

    /// Guarda el resultado de la prueba en la memoria del perfil.
    fn fx_save_tap(&mut self) {
        let Some(Some(result)) = self.shared.with_tap(|t| t.result().cloned()) else {
            return;
        };
        self.fx.tap_saved = true;
        self.active
            .run
            .memory
            .add_tap(preset::TapRecord::from_result(&result, preset::now_unix()));
        let notice = self.persist();
        notify(self.hwnd, notice);
    }

    /// Empieza una prueba de tapping de `seconds` segundos.
    pub(super) fn fx_start_tap(&mut self, seconds: u32) {
        self.config.features.tapping.seconds = seconds;
        let settings = self.config.features.tapping;
        self.fx.tap_saved = false;
        self.shared.start_tap(settings, Instant::now());
        self.fx_sync();
        invalidate(self.hwnd);
    }

    /// Cierra la prueba (o su resultado).
    pub(super) fn fx_stop_tap(&mut self) -> bool {
        let stopped = self.shared.stop_tap().is_some();
        self.fx.tap_lines.clear();
        self.fx_sync();
        invalidate(self.hwnd);
        stopped
    }

    /// Prueba del sonido desde Settings (se conserva mientras suena).
    pub(super) fn fx_play_test_sound(&mut self, sound: Sound) {
        self.fx.test_sound = Some(sound);
        if let Some(s) = &self.fx.test_sound {
            s.play();
        }
    }

    pub(super) fn fx_tap_active(&self) -> bool {
        self.shared.with_tap(|_| ()).is_some()
    }

    /// Comprueba si se superó el récord (se llama al pintar con el máximo de la ejecución).
    pub(super) fn fx_check_record(&mut self, run_max: u32) {
        let ra = &self.config.features.record_alert;
        if !ra.enabled() || self.fx.record_base == 0 || run_max <= self.fx.record_alerted {
            return;
        }
        let now = Instant::now();
        if self
            .fx
            .last_alert
            .is_some_and(|t| now.duration_since(t) < ALERT_GAP)
        {
            return;
        }
        self.fx.record_alerted = run_max;
        self.fx.last_alert = Some(now);
        if ra.flash {
            self.fx.flash_until = Some(now + FLASH);
        }
        if ra.sound {
            if let Some((_, sound)) = &self.fx.sound {
                sound.play();
            }
        }
        self.fx_sync();
    }

    /// Prepara los datos que se dibujan este fotograma (duraciones, manos, panel de tapping,
    /// colores del mapa de calor). `displayed`: estadísticas mostradas (sesión o históricas).
    pub(super) fn fx_prepare(&mut self, now: Instant, displayed: &Snapshot) {
        let f = &self.config.features;
        let n = self.view_keys.len().min(MAX_KEYS);
        // Duración de la pulsación.
        if f.hold_time {
            self.fx.holds = self.shared.holds(&self.view_keys[..n]);
        }
        // Balance entre manos.
        if f.hands.show {
            let totals: Vec<(KeyId, u64)> = self.view_keys[..n]
                .iter()
                .zip(displayed.per_key_total.iter())
                .map(|(&k, &t)| (k, t))
                .collect();
            let text = match f.hands.left_percent(&self.config, &totals) {
                Some(left) => trf(
                    T::FxHands,
                    &[&format!("{left:.0}"), &format!("{:.0}", 100.0 - left)],
                ),
                None => trf(T::FxHands, &[&"–", &"–"]),
            };
            self.fx.hands = wide_no_nul(&text);
        }
        // Mapa de calor.
        if f.heatmap.per_key {
            self.fx.heat_colors = (0..n)
                .map(|i| {
                    f.heatmap
                        .color_at(self.fx.heat.get(i).copied().unwrap_or(0.0))
                })
                .collect();
        }
        // Panel de tapping.
        let lines = self.shared.with_tap(|t| tap_lines(t, now));
        self.fx.tap_lines = lines.unwrap_or_default();
        self.fx.graph_buf.clear();
        if f.live_graph.enabled {
            // Antes de la primera muestra la gráfica ya ocupa su sitio (línea plana).
            let cap = (f.live_graph.seconds * GRAPH_HZ) as usize;
            let missing = cap.saturating_sub(self.fx.graph.len());
            self.fx
                .graph_buf
                .extend(std::iter::repeat(0.0).take(missing));
            self.fx.graph_buf.extend(self.fx.graph.iter().copied());
        }
    }

    /// Tiempo que falta para poder enviar otro fotograma a OBS (`None` = ya).
    pub(super) fn fx_obs_wait(&self) -> Option<Duration> {
        OBS_MIN_FRAME
            .checked_sub(self.fx.obs_last?.elapsed())
            .filter(|d| d.as_millis() > 0)
    }

    /// Envía el fotograma recién pintado al servidor para OBS (como mucho ~30 por segundo).
    pub(super) fn fx_after_paint(&mut self) {
        if self.fx.obs.is_none() {
            return;
        }
        if self.fx_obs_wait().is_some() {
            // Demasiado pronto: el siguiente fotograma lo enviará.
            // SAFETY: temporizador de la ventana propia.
            unsafe {
                SetTimer(
                    self.hwnd,
                    TIMER_FRAME,
                    OBS_MIN_FRAME.as_millis() as u32,
                    None,
                )
            };
            self.frame_pending = true;
            return;
        }
        self.fx.obs_last = Some(Instant::now());
        let transparent = self.config.transparent_background;
        if let Some((w, h, rgba)) = self.renderer.snapshot_rgba(transparent) {
            if let Some(server) = &self.fx.obs {
                server.publish(w, h, rgba);
            }
        }
    }

    // ---------------------------------------------------------------------------------------
    // Cambio automático de perfil
    // ---------------------------------------------------------------------------------------

    /// Comprobación periódica del programa en primer plano.
    pub(super) fn fx_auto_poll(&mut self) {
        if !self.fx.globals.auto_switch || self.binding.is_some() || self.fx.auto.searching {
            return;
        }
        // Con un diálogo modal abierto (Settings, selector…) no se cambia nada.
        // SAFETY: consulta sobre la ventana propia.
        if unsafe { IsWindowEnabled(self.hwnd) } == 0 || self.fx_tap_active() {
            return;
        }
        let Some(exe) = foreground_exe() else {
            return; // este mismo programa o nada en primer plano: sin cambios
        };
        let a = &mut self.fx.auto;
        if exe != a.seen {
            a.seen = exe;
            a.stable = 1;
            return;
        }
        a.stable = a.stable.saturating_add(1);
        if a.stable < AUTO_STABLE || a.handled == exe {
            return;
        }
        a.handled = exe.clone();
        // ¿Salió del juego que provocó el cambio? Volver al perfil anterior.
        if let Some(trigger) = a.trigger.clone() {
            if !features::exe_matches(&trigger, &exe) {
                // Aun así, el programa nuevo puede tener su propio perfil.
                self.fx_auto_search(exe);
                return;
            }
            return;
        }
        if features::exe_matches(&self.config.features.auto_exe, &exe) {
            return; // el perfil abierto ya es el de este programa
        }
        self.fx_auto_search(exe);
    }

    /// Busca en un hilo de fondo el perfil asociado a `exe` (leer todos los perfiles puede tardar).
    fn fx_auto_search(&mut self, exe: String) {
        let dir = self.presets_dir.clone();
        let current = self.active.path.clone();
        let pending = self.fx.auto.pending.clone();
        let target = self.hwnd as isize;
        self.fx.auto.searching = true;
        let spawned = std::thread::Builder::new()
            .name("kps-autoswitch".into())
            .spawn(move || {
                let catalog = preset::Catalog::scan(&dir);
                let found = catalog
                    .entries
                    .iter()
                    .find(|e| {
                        e.path != current
                            && features::exe_matches(&e.preset.config.features.auto_exe, &exe)
                    })
                    .map(|e| e.path.clone());
                if let Ok(mut p) = pending.lock() {
                    *p = Some((exe, found));
                }
                // SAFETY: PostMessageW es seguro entre hilos.
                unsafe { PostMessageW(target as HWND, WM_APP_AUTOSWITCH, 0, 0) };
            });
        if spawned.is_err() {
            self.fx.auto.searching = false;
        }
    }

    /// Resultado de la búsqueda: abre el perfil del juego o vuelve al anterior.
    pub(super) fn fx_auto_result(&mut self) -> Option<String> {
        self.fx.auto.searching = false;
        let (exe, found) = self.fx.auto.pending.lock().ok()?.take()?;
        // SAFETY: consulta sobre la ventana propia.
        if unsafe { IsWindowEnabled(self.hwnd) } == 0 || self.binding.is_some() {
            self.fx.auto.handled.clear(); // se reintentará en la próxima comprobación
            return None;
        }
        let target = match found {
            Some(path) => {
                if self.fx.auto.previous.is_none() {
                    self.fx.auto.previous = Some(self.active.path.clone());
                }
                self.fx.auto.trigger = Some(exe);
                path
            }
            None => {
                // Sin perfil para este programa: si veníamos de un cambio automático, volver.
                self.fx.auto.trigger.as_ref()?;
                self.fx.auto.trigger = None;
                self.fx.auto.previous.take()?
            }
        };
        if instance_id(&target) == instance_id(&self.active.path) {
            return None;
        }
        let loaded = match preset::open_preset(&target) {
            Ok(l) => l,
            Err(e) => return Some(trf(T::FxAutoError, &[&target.display(), &e])),
        };
        let name = loaded.preset.name.clone();
        let instance = match SingleInstance::acquire(&instance_id(&target)) {
            Ok(i) => i,
            Err(e) => return Some(lock_notice(e, &name)),
        };
        let keep = std::mem::take(&mut self.fx.auto);
        let notice = self.load_preset(
            Selection {
                path: target,
                loaded,
            },
            instance,
        );
        // `load_preset` reinicia el estado de las funciones; el del cambio automático se conserva.
        let a = &mut self.fx.auto;
        a.previous = keep.previous;
        a.trigger = keep.trigger;
        a.handled = keep.handled;
        a.seen = keep.seen;
        a.stable = keep.stable;
        notice
    }
}

/// Líneas del panel de la prueba de tapping.
fn tap_lines(t: &tapping::TapTest, now: Instant) -> Vec<Vec<u16>> {
    let s = t.settings();
    let lines: Vec<String> = match t.phase() {
        Phase::Countdown { .. } => vec![
            t.countdown_left(now).unwrap_or(1).to_string(),
            trf(T::TapGetReady, &[&s.seconds]),
            tr(T::TapCancelHint).to_owned(),
        ],
        Phase::Waiting => vec![
            tr(T::TapGo).to_owned(),
            tr(T::TapWaiting).to_owned(),
            tr(T::TapCancelHint).to_owned(),
        ],
        Phase::Running { start, .. } => {
            let left = t.time_left(now).unwrap_or_default().as_secs_f64();
            let elapsed = now.duration_since(*start).as_secs_f64().max(0.001);
            vec![
                format!("{left:.1} s"),
                trf(
                    T::TapRunning,
                    &[
                        &t.presses(),
                        &format!("{:.2}", t.presses() as f64 / elapsed),
                    ],
                ),
            ]
        }
        Phase::Done(r) => {
            let mut v = vec![
                trf(T::TapAvg, &[&format!("{:.2}", r.avg_kps)]),
                trf(
                    T::TapMaxBpm,
                    &[
                        &r.max_kps,
                        &tapping::format_bpm(r.bpm, s.bpm_decimals),
                        &r.presses,
                        &r.seconds,
                    ],
                ),
            ];
            if let (Some(sd), Some(ur)) = (r.interval_sd_ms, r.unstable_rate()) {
                v.push(match s.consistency {
                    Consistency::Ms => trf(T::TapConsistencyMs, &[&format!("{sd:.1}")]),
                    Consistency::UnstableRate => trf(T::TapConsistencyUr, &[&format!("{ur:.0}")]),
                    Consistency::Both => trf(
                        T::TapConsistencyBoth,
                        &[&format!("{sd:.1}"), &format!("{ur:.0}")],
                    ),
                });
            }
            v.push(tr(T::TapCloseHint).to_owned());
            v
        }
    };
    lines.iter().map(|l| wide_no_nul(l)).collect()
}

/// Mano de cada entrada (para el diálogo «Manos…»): marca guardada o `None` (= Default).
pub(super) fn hand_label(hand: Option<Hand>, default: Hand) -> String {
    let side = |h: Hand| {
        tr(match h {
            Hand::Left => T::FxHandLeft,
            Hand::Right => T::FxHandRight,
        })
    };
    match hand {
        Some(h) => side(h).to_owned(),
        None => trf(T::FxHandDefault, &[&side(default)]),
    }
}

impl Fx {
    /// Datos de dibujo de este fotograma (ver [`render::Extras`]).
    pub(super) fn extras<'a>(
        &'a self,
        config: &Config,
        cells: &'a [Option<&'a crate::media::Frame>],
    ) -> render::Extras<'a> {
        let f = &config.features;
        let flash = self.flash_until.map_or(0.0, |until| {
            let left = until
                .saturating_duration_since(Instant::now())
                .as_secs_f32();
            (left / FLASH.as_secs_f32()).clamp(0.0, 1.0)
        });
        render::Extras {
            holds: f.hold_time.then_some(&self.holds[..]),
            graph: f.live_graph.enabled.then_some(&self.graph_buf[..]),
            hands: f.hands.show.then_some(&self.hands[..]),
            tap: (!self.tap_lines.is_empty()).then_some(&self.tap_lines[..]),
            flash,
            heat_keys: f.heatmap.per_key.then_some(&self.heat_colors[..]),
            heat_big: f
                .heatmap
                .universal
                .then(|| f.heatmap.color_at(self.heat_big)),
            background: self.media.background.as_ref().map(Media::frame),
            cells,
        }
    }

    /// Fotograma de la imagen de cada entrada visible.
    pub(super) fn cell_frames(&self) -> Vec<Option<&crate::media::Frame>> {
        self.media
            .cells
            .iter()
            .map(|m| m.as_ref().map(Media::frame))
            .collect()
    }
}
