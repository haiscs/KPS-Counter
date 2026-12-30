//! Visualización del overlay: pintado, estilos de ventana, etiquetas, atajo, visibilidad y
//! funciones en tiempo de ejecución (autoguardado y KPS con decimales).

use super::*;

impl App {
    /// Solicita un repintado respetando [`MIN_FRAME`].
    pub(super) fn request_frame(&mut self) {
        if self.frame_pending {
            return;
        }
        // Con «KPS con decimales» el límite baja a 1 ms: el valor puede cambiar cada milisegundo.
        let min_frame = if self.precision.is_some() {
            PRECISION_PERIOD
        } else {
            MIN_FRAME
        };
        let since = self.last_paint.map_or(min_frame, |t| t.elapsed());
        if since >= min_frame {
            invalidate(self.hwnd);
        } else {
            let wait = (min_frame - since).as_millis() as u32 + 1;
            // SAFETY: temporizador de la ventana propia.
            unsafe { SetTimer(self.hwnd, TIMER_FRAME, wait, None) };
            self.frame_pending = true;
        }
    }

    /// Estadísticas por pestaña: con la opción «independientes» y al menos dos pestañas. Con una
    /// sola pestaña la cabecera muestra exactamente lo mismo que en versiones anteriores.
    pub(super) fn tab_scope(&self) -> bool {
        self.config.stats_scope == crate::config::StatsScope::Independent
            && self.config.tabs.len() >= 2
    }

    pub(super) fn active_tab_id(&self) -> u32 {
        self.config
            .tabs
            .get(self.config.active_tab)
            .map_or(1, |t| t.id)
    }

    pub(super) fn paint(&mut self, hdc: windows_sys::Win32::Graphics::Gdi::HDC) {
        let now = Instant::now();
        self.last_paint = Some(now);
        // Instantánea en el orden de la interfaz (ver `SessionStats::snapshot_for`).
        let (session, held) = if self.tab_scope() {
            self.shared
                .view_tab(&self.view_keys, self.active_tab_id(), now)
        } else {
            let v = self.shared.view(&self.view_keys, now);
            let run_max = v.0.max_kps.max(self.active.run.committed.max_kps);
            self.note_record(run_max);
            self.fx_check_record(run_max);
            v
        };
        let (snapshot, header_words) = if self.config.show_session_stats {
            (session, [tr(T::HeaderMax), tr(T::HeaderSession)])
        } else {
            (
                self.historical(&session),
                [tr(T::HeaderRecord), tr(T::HeaderTotal)],
            )
        };
        self.fx_prepare(now, &snapshot);
        let capture_ok = self.capture.is_some() && self.shared.active.load(Ordering::Acquire);
        let status = match self.binding {
            Some(_) => Status::Binding(&self.bind_prompt),
            None if capture_ok => Status::Active,
            None => Status::Inactive,
        };
        let mut client: RECT = unsafe { zeroed() };
        // SAFETY: ventana propia; puntero a un RECT local.
        unsafe { GetClientRect(self.hwnd, &mut client) };
        // Minimizada no tiene área de cliente: se dibuja con el último tamaño conocido.
        if client.right > 0 && client.bottom > 0 {
            self.last_client = (client.right, client.bottom);
        } else {
            (client.right, client.bottom) = self.last_client;
        }
        // Con teclado y ratón a la vez, el KPS se desglosa por dispositivo.
        let keys = &self.view_keys;
        let has = |d: Device| keys.iter().any(|k| k.device() == d);
        let device_kps = (has(Device::Keyboard) && has(Device::Mouse)).then(|| {
            keys.iter()
                .zip(session.per_key_kps.iter())
                .fold((0, 0), |(kb, ms), (k, &n)| match k.device() {
                    Device::Keyboard => (kb + n, ms),
                    Device::Mouse => (kb, ms + n),
                })
        });
        let drag = self.drag_view().map(|d| DragView {
            label: self.labels_wide.get(d.from).map_or(&[][..], Vec::as_slice),
            ..d
        });
        self.paints += 1;
        // KPS con decimales: el último valor del temporizador de 1 ms (calculado hace menos de un
        // milisegundo) o, si no está en marcha, la misma estimación calculada ahora.
        let kps_text = self.config.kps_display.decimals_enabled.then(|| {
            let value = match &self.precision {
                Some(p) => f64::from_bits(p.value.load(Ordering::Acquire)),
                None => self.fraction.update(&session, now),
            };
            format_kps(value, self.config.kps_display.decimals)
        });
        let cells = self.fx.cell_frames();
        let view = View {
            kps_text: kps_text.as_deref(),
            snapshot: &snapshot,
            labels: &self.labels_wide,
            held,
            config: &self.config,
            keys: &self.view_keys,
            lines: &self.view_lines,
            cols: &self.view_cols,
            spans: &self.view_spans,
            tabs: &self.tab_names,
            active_tab: self.config.active_tab,
            tab_drag: self.tab_drag_view(),
            status,
            hint: &self.hint,
            header_words,
            edit: self.edit,
            drag,
            device_kps,
            extras: self.fx.extras(&self.config, &cells),
        };
        self.renderer.paint(hdc, client.right, client.bottom, &view);
        drop(cells);
        self.fx_after_paint();

        // Programa el repintado para el instante en que caduca la pulsación más antigua (nunca
        // antes de MIN_FRAME: en una ráfaga caducan pulsaciones cada milisegundo y se agrupan).
        // SAFETY: temporizador de la ventana propia.
        unsafe {
            match snapshot.next_change {
                Some(t) => {
                    let wait = t.saturating_duration_since(now).max(MIN_FRAME);
                    let ms = wait.as_millis().min(1000) as u32 + 1;
                    SetTimer(self.hwnd, TIMER_DECAY, ms, None);
                }
                None => {
                    KillTimer(self.hwnd, TIMER_DECAY);
                }
            }
        }
    }

    /// Dibuja en memoria un fotograma para OBS: la ventana está oculta o minimizada y Windows no
    /// envía WM_PAINT. Respeta el límite de fotogramas de esa salida.
    pub(super) fn paint_offscreen(&mut self) {
        if self.fx.obs.is_none() || on_screen(self.hwnd) {
            return; // en pantalla ya se encarga WM_PAINT
        }
        if let Some(wait) = self.fx_obs_wait() {
            schedule_offscreen(self.hwnd, wait);
            return;
        }
        // SAFETY: DC de la ventana propia, liberado al terminar. Sirve para crear superficies
        // compatibles; lo que se copia en él se descarta porque la ventana no está en pantalla.
        unsafe {
            let hdc = GetDC(self.hwnd);
            if !hdc.is_null() {
                self.paint(hdc);
                ReleaseDC(self.hwnd, hdc);
            }
        }
    }

    /// `true` si alguien ve los fotogramas: la ventana está visible o la salida para OBS activa.
    pub(super) fn is_watched(&self) -> bool {
        self.is_visible() || self.fx.obs.is_some()
    }

    pub(super) fn is_visible(&self) -> bool {
        // SAFETY: consulta sobre la ventana propia.
        unsafe { IsWindowVisible(self.hwnd) != 0 }
    }

    pub(super) fn set_visible(&mut self, visible: bool) {
        // SW_SHOWNOACTIVATE: al mostrarla con el atajo no se roba el foco al juego.
        // SAFETY: ventana propia.
        unsafe { ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        // Oculta y sin salida para OBS: el temporizador de 1 ms se detiene (nada que dibujar).
        self.sync_runtime(true);
        self.fx_sync();
    }

    /// Recalcula la vista de la pestaña activa (entradas, líneas, nombres) y las etiquetas en el
    /// idioma actual. Se llama tras cualquier cambio de entradas, pestañas o idioma.
    pub(super) fn refresh_labels(&mut self) {
        let (keys, lines) = self.config.view(self.config.active_tab);
        self.view_cols = self.config.view_cols(self.config.active_tab);
        self.view_spans = self.config.view_spans(self.config.active_tab);
        self.view_keys = keys;
        self.view_lines = lines;
        self.tab_names = if self.config.tabs.len() >= 2 {
            self.config
                .tabs
                .iter()
                .map(|t| wide_no_nul(&t.name))
                .collect()
        } else {
            Vec::new()
        };
        self.labels = self.view_keys.iter().map(|&k| win::key_label(k)).collect();
        self.descriptions = self
            .view_keys
            .iter()
            .map(|&k| win::input_description(k))
            .collect();
        self.labels_wide = self.labels.iter().map(|l| wide_no_nul(l)).collect();
        self.fx_reload_media(false);
        invalidate(self.hwnd);
    }

    pub(super) fn refresh_hint(&mut self) {
        self.hotkey_label = win::hotkey_label(self.config.hotkey);
        let hint = if self.hotkey_ok {
            trf(T::HintHide, &[&self.hotkey_label])
        } else {
            trf(T::HintUnavailable, &[&self.hotkey_label])
        };
        self.hint = wide_no_nul(&hint);
        invalidate(self.hwnd);
    }

    /// Frecuencias medidas del modo «KPS con decimales» para el menú. Distingue la frecuencia de
    /// cálculo (objetivo 1000 Hz) de los fotogramas realmente dibujados y del refresco del monitor.
    pub(super) fn precision_info(&mut self) -> Vec<String> {
        if !self.config.kps_display.decimals_enabled {
            return Vec::new();
        }
        let Some(p) = &self.precision else {
            return vec![tr(T::PrecisionPaused).to_owned()];
        };
        let ticks = p.ticker.stats.ticks.load(Ordering::Relaxed);
        let now = Instant::now();
        if let Some((t0, ticks0, paints0)) = self.meter {
            let secs = now.duration_since(t0).as_secs_f64();
            if secs >= 0.25 {
                self.measured = Some((
                    (ticks - ticks0) as f64 / secs,
                    (self.paints - paints0) as f64 / secs,
                ));
                self.meter = Some((now, ticks, self.paints));
            }
        }
        let mut lines = Vec::new();
        match self.measured {
            Some((hz, fps)) => {
                lines.push(trf(T::PrecisionCalc, &[&format!("{hz:.0}")]));
                lines.push(trf(T::PrecisionDraw, &[&format!("{fps:.0}")]));
            }
            None => lines.push(tr(T::PrecisionMeasuring).to_owned()),
        }
        let refresh = monitor_refresh(self.hwnd);
        lines.push(trf(
            T::PrecisionMonitor,
            &[
                &refresh.map_or(tr(T::RefreshUnknown).to_owned(), |r| format!("{r} Hz")),
                &tr(if p.ticker.high_resolution {
                    T::Yes
                } else {
                    T::No
                }),
            ],
        ));
        lines
    }

    /// Aplica las preferencias que tienen efecto en tiempo de ejecución (sin reiniciar): modo de
    /// autoguardado y KPS con decimales. Cada función es independiente de las demás.
    /// `write`: al activar el autoguardado por pulsación, escribir ya el estado actual.
    pub(super) fn sync_runtime(&mut self, write: bool) {
        // --- Autoguardado por pulsación ---
        let per_press = self.config.autosave.mode == AutosaveMode::PerPress;
        if per_press && !self.press_live {
            self.press_live = true;
            let ctx = self.press_context();
            self.saver.set_context(Some(ctx), write);
        } else if !per_press && self.press_live {
            self.press_live = false;
            self.saver.set_context(None, false);
        }
        self.shared
            .press_autosave
            .store(per_press, Ordering::Release);

        // --- Autoguardado por intervalo ---
        let wanted = (self.config.autosave.mode == AutosaveMode::Interval)
            .then_some(self.config.autosave.interval_ms);
        if self.autosave_ticker.as_ref().map(|(_, ms)| *ms) != wanted {
            self.autosave_ticker = None; // detiene el anterior
            if let Some(ms) = wanted {
                let (target, pending) = (self.hwnd as isize, self.autosave_pending.clone());
                self.autosave_ticker = Ticker::start(
                    "kps-autosave",
                    Duration::from_millis(u64::from(ms)),
                    move || {
                        // Un solo aviso pendiente a la vez: la cola de la interfaz nunca se satura.
                        // SAFETY: PostMessageW es seguro entre hilos.
                        post_once(&pending, || unsafe {
                            PostMessageW(target as HWND, WM_APP_AUTOSAVE, 0, 0) != 0
                        });
                    },
                )
                .map(|t| (t, ms));
                if self.autosave_ticker.is_none() {
                    self.pending_notices
                        .push(tr(T::ErrAutosaveTimer).to_owned());
                }
            }
        }

        // --- KPS con decimales a 1000 Hz (solo si alguien ve los fotogramas) ---
        self.fx_sync_obs();
        let kd = self.config.kps_display;
        let wanted = kd.decimals_enabled && self.is_watched();
        // Ámbito del cálculo: la pestaña activa (estadísticas independientes) o toda la instancia.
        let scope = self
            .tab_scope()
            .then(|| (self.active_tab_id(), self.view_keys.clone()));
        let current = self
            .precision
            .as_ref()
            .map(|p| (p.decimals, p.scope.clone()));
        if !wanted {
            self.precision = None;
        } else if current != Some((kd.decimals, scope.clone())) {
            self.precision = None;
            let value = Arc::new(AtomicU64::new(0f64.to_bits()));
            let pending = Arc::new(AtomicBool::new(false));
            let (shared, v, pend) = (self.shared.clone(), value.clone(), pending.clone());
            let (target, decimals) = (self.hwnd as isize, kd.decimals);
            let mut fraction = FractionalKps::default();
            let mut shown = String::new();
            let tab = scope.clone();
            let ticker = Ticker::start("kps-precision", PRECISION_PERIOD, move || {
                // Cálculo con las marcas temporales reales de las pulsaciones (bajo el mutex).
                let now = Instant::now();
                let s = match &tab {
                    Some((id, keys)) => shared.view_tab(keys, *id, now).0,
                    None => shared.snapshot(now),
                };
                let f = fraction.update(&s, now);
                v.store(f.to_bits(), Ordering::Release);
                let text = format_kps(f, decimals);
                if text != shown {
                    shown = text;
                    // SAFETY: PostMessageW es seguro entre hilos.
                    post_once(&pend, || unsafe {
                        PostMessageW(target as HWND, WM_APP_TICK, 0, 0) != 0
                    });
                }
            });
            match ticker {
                Some(ticker) => {
                    self.meter = Some((Instant::now(), 0, self.paints));
                    self.measured = None;
                    self.precision = Some(Precision {
                        ticker,
                        value,
                        pending,
                        decimals,
                        scope,
                    });
                }
                None => self
                    .pending_notices
                    .push(tr(T::ErrPrecisionTimer).to_owned()),
            }
        }
        self.fx_sync();
        invalidate(self.hwnd);
    }

    /// Tras cambiar una preferencia nueva: aplicarla y guardarla (sin tocar las estadísticas).
    pub(super) fn option_changed(&mut self) -> Option<String> {
        self.sync_runtime(true);
        let saved = self.persist();
        saved.or_else(|| self.take_pending_notice())
    }

    pub(super) fn take_pending_notice(&mut self) -> Option<String> {
        (!self.pending_notices.is_empty()).then(|| {
            let text = self.pending_notices.join("\n\n");
            self.pending_notices.clear();
            text
        })
    }

    pub(super) fn apply_window_style(&self) {
        let cfg = &self.config;
        // SAFETY: modificación de estilos de la ventana propia seguida de SWP_FRAMECHANGED, que es
        // lo que exige la documentación para que Windows aplique el cambio.
        unsafe {
            // Sin bordes: WS_SYSMENU y WS_MINIMIZEBOX no dibujan nada sin barra de título, pero
            // mantienen el menú de la ventana en la barra de tareas y permiten que su botón
            // minimice/oculte la ventana como con bordes.
            let mut style = if cfg.borderless {
                WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX
            } else {
                WS_OVERLAPPEDWINDOW & !WS_MAXIMIZEBOX
            };
            if self.is_visible() {
                style |= WS_VISIBLE;
            }
            let mut ex = WS_EX_LAYERED;
            if cfg.click_through && !self.edit {
                ex |= WS_EX_TRANSPARENT;
            }
            SetWindowLongPtrW(self.hwnd, GWL_STYLE, style as isize);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex as isize);
            let alpha = (u32::from(cfg.opacity) * 255 / 100) as u8;
            let mut flags = LWA_ALPHA;
            if cfg.transparent_background {
                flags |= LWA_COLORKEY;
            }
            SetLayeredWindowAttributes(self.hwnd, render::COLOR_KEY, alpha, flags);
            let z = if cfg.always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            SetWindowPos(
                self.hwnd,
                z,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        // Tras cambiar el estilo, se vuelve a asignar el icono incrustado (ventana y barra de tareas).
        self.tray.set_window_icons(self.hwnd);
        invalidate(self.hwnd);
    }

    pub(super) fn register_hotkey(&mut self) -> bool {
        let hk = self.config.hotkey;
        // SAFETY: atajo asociado a la ventana propia; Unregister de un id no registrado no falla.
        self.hotkey_ok = unsafe {
            UnregisterHotKey(self.hwnd, HOTKEY_ID);
            RegisterHotKey(
                self.hwnd,
                HOTKEY_ID,
                hk.mods | MOD_NOREPEAT,
                u32::from(hk.vk),
            ) != 0
        };
        self.register_reset_hotkey();
        self.refresh_hint();
        self.hotkey_ok
    }

    /// Atajo opcional para reiniciar la sesión. Devuelve `false` si otro programa ya lo usa.
    pub(super) fn register_reset_hotkey(&mut self) -> bool {
        // SAFETY: atajo asociado a la ventana propia; Unregister de un id no registrado no falla.
        unsafe {
            UnregisterHotKey(self.hwnd, features::RESET_HOTKEY_ID);
            match self.config.features.reset_hotkey {
                Some(hk) => {
                    RegisterHotKey(
                        self.hwnd,
                        features::RESET_HOTKEY_ID,
                        hk.mods | MOD_NOREPEAT,
                        u32::from(hk.vk),
                    ) != 0
                }
                None => true,
            }
        }
    }

    pub(super) fn remember_geometry(&mut self) {
        // SAFETY: consultas sobre la ventana propia; puntero a un RECT local.
        unsafe {
            if !self.is_visible() || IsIconic(self.hwnd) != 0 {
                return;
            }
            let mut r: RECT = zeroed();
            if GetWindowRect(self.hwnd, &mut r) != 0 {
                self.config.window = Some(WindowGeometry {
                    x: r.left,
                    y: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                })
                .filter(WindowGeometry::is_plausible);
            }
        }
    }

    pub(super) fn on_destroy(&mut self) {
        // Primero se detienen los temporizadores propios (ya no se pide nada a la ventana).
        self.precision = None;
        self.autosave_ticker = None;
        // Servidor para OBS, vídeos e imágenes: se detienen y liberan aquí.
        self.fx = features::Fx::default();
        OBS_ACTIVE.store(false, Ordering::Release);
        self.remember_geometry();
        self.save_now();
        self.tray.remove(self.hwnd);
        // SAFETY: recursos asociados a la ventana propia.
        unsafe {
            UnregisterHotKey(self.hwnd, HOTKEY_ID);
            UnregisterHotKey(self.hwnd, features::RESET_HOTKEY_ID);
            KillTimer(self.hwnd, features::TIMER_FEATURES);
            KillTimer(self.hwnd, features::TIMER_MEDIA);
            KillTimer(self.hwnd, features::TIMER_AUTO);
            KillTimer(self.hwnd, TIMER_DECAY);
            KillTimer(self.hwnd, TIMER_FRAME);
            KillTimer(self.hwnd, TIMER_OFFSCREEN);
            KillTimer(self.hwnd, TIMER_SAVE);
        }
        self.renderer.release();
    }
}
