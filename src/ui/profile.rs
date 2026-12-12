//! Perfil activo: estadísticas históricas, guardado (normal y por pulsación), cambio de
//! perfil y borrado de la memoria.

use super::*;

impl App {
    /// Totales de esta ejecución del preset: lo ya retirado de la sesión + la sesión en curso.
    pub(super) fn run_ledger(&self) -> Ledger {
        self.active.run.run_ledger(&self.shared.session_ledger())
    }

    /// Anota cuándo se alcanzó el máximo de KPS de esta ejecución (fecha del récord).
    pub(super) fn note_record(&mut self, run_max: u32) {
        self.active.run.note_record(run_max, preset::now_unix());
    }

    /// Estadísticas históricas: memoria del preset + esta ejecución. En el ámbito por pestaña,
    /// el total es la suma de las entradas de la pestaña y el récord es el de la pestaña.
    pub(super) fn historical(&self, session: &Snapshot) -> Snapshot {
        let a = &self.active.run;
        let mut d = *session;
        for (i, &key) in self.view_keys.iter().enumerate().take(MAX_KEYS) {
            d.per_key_total[i] =
                a.memory.get(key) + a.committed.get(key) + session.per_key_total[i];
        }
        if self.tab_scope() {
            let id = self.active_tab_id();
            d.total = d.per_key_total[..self.view_keys.len().min(MAX_KEYS)]
                .iter()
                .sum();
            d.max_kps = a
                .memory
                .tab(id)
                .map_or(0, |t| t.max_kps)
                .max(a.committed.tab_max(id))
                .max(session.max_kps);
        } else {
            d.total = a.memory.total_presses + a.committed.total + session.total;
            d.max_kps = a
                .memory
                .max_kps
                .max(a.committed.max_kps)
                .max(session.max_kps);
        }
        d
    }

    /// Datos para el hilo de guardado en el modo por pulsación (lo mismo que usa `preset_json`).
    pub(super) fn press_context(&mut self) -> PressContext {
        let session = self.shared.session_state();
        let run = self.active.run.run_ledger(&session.ledger);
        self.note_record(run.max_kps);
        self.active.saved = (run.total, run.max_kps);
        let a = &self.active;
        PressContext {
            path: a.path.clone(),
            name: a.name.clone(),
            created_at: a.created_at,
            config: self.config.clone(),
            run: a.run.clone(),
            session,
        }
    }

    /// Líneas informativas de la memoria histórica para el menú «Estadísticas».
    pub(super) fn memory_summary(&self) -> Vec<String> {
        let a = &self.active.run;
        let run = self.run_ledger();
        let now = preset::now_unix();
        let total = a.memory.total_presses + run.total;
        let (max, max_at) = if run.max_kps > a.memory.max_kps {
            (run.max_kps, Some(a.record.1))
        } else {
            (a.memory.max_kps, a.memory.max_kps_at)
        };
        let record = match max_at {
            Some(t) if max > 0 => format!("{max} KPS ({})", win::format_local(t)),
            _ => format!("{max} KPS"),
        };
        // Pestaña activa (con dos o más pestañas): su propio total y récord.
        let tab_line = (self.config.tabs.len() >= 2).then(|| {
            let t = self.config.active_tab;
            let id = self.active_tab_id();
            let keys = &self.config.keys[self.config.tab_key_range(t)];
            let tab_total: u64 = keys.iter().map(|&k| a.memory.get(k) + run.get(k)).sum();
            let tab_max = a
                .memory
                .tab(id)
                .map_or(0, |m| m.max_kps)
                .max(run.tab_max(id));
            trf(
                T::SummaryTab,
                &[
                    &self.config.tabs[t].name,
                    &selector::group_thousands(tab_total),
                    &tab_max,
                ],
            )
        });
        let seconds = a.memory.active_seconds + (now - a.session_start).max(0) as u64;
        let first = a.memory.first_used_at.unwrap_or(a.session_start);
        let mut by_device = (0u64, 0u64);
        for (key, n) in a.memory.per_key.iter().chain(run.per_key.iter()) {
            match key.device() {
                Device::Keyboard => by_device.0 += n,
                Device::Mouse => by_device.1 += n,
            }
        }
        let mut lines: Vec<String> = tab_line.into_iter().collect();
        lines.extend([
            trf(
                T::SummaryDevices,
                &[
                    &selector::group_thousands(by_device.0),
                    &selector::group_thousands(by_device.1),
                ],
            ),
            trf(
                T::SummaryHistory,
                &[&selector::group_thousands(total), &record],
            ),
            trf(
                T::SummarySessions,
                &[
                    &(a.memory.sessions + 1),
                    &(seconds / 3600),
                    &format!("{:02}", seconds % 3600 / 60),
                ],
            ),
            trf(
                T::SummaryFirstUse,
                &[
                    &win::format_local(first),
                    &selector::group_thousands(run.total),
                ],
            ),
        ]);
        lines
    }

    /// Texto JSON del preset: preferencias + memoria con la sesión en curso incorporada.
    pub(super) fn preset_json(&mut self) -> String {
        let now = preset::now_unix();
        let session = self.shared.session_ledger();
        let run = self.active.run.run_ledger(&session);
        self.note_record(run.max_kps);
        let a = &mut self.active;
        a.saved = (run.total, run.max_kps);
        let preset = Preset {
            name: a.name.clone(),
            created_at: a.created_at,
            config: self.config.clone(),
            memory: a.run.memory_with(&self.config, &session, now),
        };
        preset::to_json(&preset, now)
    }

    /// Encola el guardado del preset (no bloquea). Devuelve un aviso si un guardado anterior
    /// falló o si el hilo de guardado tuvo que reiniciarse (cada aviso distinto, una sola vez).
    pub(super) fn persist(&mut self) -> Option<String> {
        self.quiet_start = false;
        self.enqueue_save();
        self.saver_error()
    }

    pub(super) fn enqueue_save(&mut self) {
        if self.press_live {
            // Modo por pulsación: todas las escrituras de este preset las compone el hilo de
            // guardado, en orden, a partir del contexto (así nunca se mezclan dos fuentes).
            let ctx = self.press_context();
            self.saver.set_context(Some(ctx), true);
        } else {
            let text = self.preset_json();
            self.saver.save(self.active.path.clone(), text);
        }
    }

    /// Comprueba el hilo de guardado y recoge su último error.
    pub(super) fn saver_error(&mut self) -> Option<String> {
        let mut notices = Vec::new();
        match self.saver.ensure_running() {
            Health::Running => {}
            Health::Restarted => {
                // El hilo nuevo vuelve a guardar el estado completo actual.
                self.enqueue_save();
                notices.push(tr(T::ErrSaverRestarted).to_owned());
            }
            Health::Unavailable => notices.push(tr(T::ErrSaverUnavailable).to_owned()),
        }
        notices.extend(self.saver.take_error());
        let notice = (!notices.is_empty()).then(|| notices.join("\n\n"))?;
        if self.last_error.as_ref() == Some(&notice) {
            return None;
        }
        self.last_error = Some(notice.clone());
        Some(notice)
    }

    /// Guarda y espera a que el archivo esté escrito (al cerrar o cambiar de preset).
    pub(super) fn save_now(&mut self) {
        // Inicio automático sin ninguna pulsación ni cambio: el archivo queda intacto.
        if self.quiet_start && self.run_ledger().total == 0 {
            self.saver.flush();
            return;
        }
        let _ = self.persist();
        self.saver.flush();
    }

    /// Guardado periódico: solo si hubo pulsaciones nuevas desde el último guardado.
    pub(super) fn periodic_save(&mut self) -> Option<String> {
        let run = self.run_ledger();
        if (run.total, run.max_kps) == self.active.saved {
            return self.saver_error();
        }
        self.persist()
    }

    /// Cierra la sesión del preset actual (guardándola) y abre otro.
    pub(super) fn load_preset(
        &mut self,
        selection: Selection,
        instance: SingleInstance,
    ) -> Option<String> {
        // El modo por pulsación se desactiva antes de cambiar de preset: ninguna pulsación en
        // vuelo puede escribirse en el archivo de otro preset. El último guardado del preset
        // anterior es un guardado normal y completo.
        if self.press_live {
            self.shared.press_autosave.store(false, Ordering::Release);
            self.press_live = false;
            self.saver.set_context(None, false);
        }
        // Retirar la sesión antes del último guardado: todo lo pulsado hasta aquí pertenece al
        // preset anterior y la sesión del nuevo empieza vacía.
        let taken = self.shared.take_session();
        self.active.run.commit(&taken);
        self.save_now();

        let Selection { path, loaded } = selection;
        let Preset {
            name,
            created_at,
            config,
            memory,
        } = loaded.preset;
        let now = preset::now_unix();
        // Al sustituir `active` se libera el bloqueo de instancia del preset anterior.
        self.active = Active {
            path,
            name,
            created_at,
            run: ProfileRun::new(memory, now),
            saved: (u64::MAX, 0),
            _instance: instance,
        };
        self.config = config;
        if let Some(capture) = &self.capture {
            capture.send(Command::CancelBind);
        }
        self.binding = None;
        self.drag = None;
        self.edit = false;
        let title = window_title(&self.active.name);
        // SAFETY: ventana propia; cadena terminada en NUL.
        unsafe { SetWindowTextW(self.hwnd, title.as_ptr()) };
        self.tray.set_preset(self.hwnd, &self.active.name);
        self.apply_window_style();
        if let Some((x, y, w, h)) = saved_geometry(&self.config) {
            // SAFETY: ventana propia.
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
        }
        self.register_hotkey();
        self.quiet_start = false;
        let notice = self.keys_changed();
        self.fx_preset_opened();
        // Preferencias de autoguardado y visualización del preset recién cargado.
        self.sync_runtime(true);
        notice.or_else(|| self.take_pending_notice())
    }

    /// Cambia el nombre del preset abierto. El archivo conserva su ruta (el bloqueo de instancia
    /// depende de ella); cambian el nombre guardado dentro y la carpeta de imágenes del perfil
    /// (`assets-for-presets\<Nombre>-Assets` y sus archivos `preset-<Nombre>…`).
    pub(super) fn rename_preset(&mut self, name: &str) -> Option<String> {
        let name = name.trim();
        if name.is_empty() || name == self.active.name {
            return None;
        }
        let old = std::mem::replace(&mut self.active.name, name.to_owned());
        let moved =
            crate::assets::rename_preset(&crate::assets::root_for(&self.presets_dir), &old, name);
        let title = window_title(&self.active.name);
        // SAFETY: ventana propia; cadena terminada en NUL.
        unsafe { SetWindowTextW(self.hwnd, title.as_ptr()) };
        self.tray.set_preset(self.hwnd, &self.active.name);
        self.fx_reload_media(true);
        let saved = self.persist();
        match moved {
            Ok(()) => saved,
            Err(e) => Some(trf(T::RenameAssetsError, &[&old, &e])),
        }
    }

    /// Borra la memoria histórica del preset actual (tras confirmarlo el usuario). Antes guarda
    /// una copia con fecha del archivo.
    pub(super) fn clear_memory(&mut self) -> Option<String> {
        self.save_now();
        if self.active.path.exists() {
            if let Err(e) = preset::dated_copy(&self.active.path, "cleared") {
                return Some(trf(T::ErrClearBackup, &[&e]));
            }
        }
        let _ = self.shared.take_session();
        self.active.run.clear(preset::now_unix());
        invalidate(self.hwnd);
        self.persist()
    }
}
