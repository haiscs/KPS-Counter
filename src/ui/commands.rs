//! Menús y órdenes: menú contextual, menús de celda y de pestaña, asignación de teclas,
//! colores, idioma e instancias.

use super::*;

/// Clic derecho en modo «Organizar»: menú de la entrada bajo el cursor, o el menú general.
pub(super) fn show_cell_menu(hwnd: HWND, x: i32, y: i32) {
    let info = with_app(|app| {
        app.cell_at(x, y).map(|i| {
            // Índice en la lista completa de la instancia (los comandos usan ese índice).
            let flat = app.config.tab_key_range(app.config.active_tab).start + i;
            (
                flat,
                app.descriptions.get(i).cloned().unwrap_or_default(),
                app.config.keys.get(flat).is_some_and(|k| k.is_keyboard()),
                app.capture.is_some() && app.binding.is_none(),
            )
        })
    })
    .flatten();
    let (sx, sy) = cursor_pos();
    // Celda vacía de la cuadrícula: menú para añadir una entrada justo ahí.
    let empty = with_app(|app| {
        let cell = app.empty_cell_at(x, y);
        app.menu_cell = cell;
        cell.map(|_| app.capture.is_some() && app.binding.is_none())
    })
    .flatten();
    if info.is_none() {
        if let Some(can_bind) = empty {
            let menu = menu::build_empty_cell(can_bind);
            let cmd = track_menu(hwnd, &menu, sx, sy);
            drop(menu);
            if cmd > 0 {
                dispatch(hwnd, cmd);
            }
            return;
        }
    }
    match info {
        Some((i, label, is_key, can_bind)) => {
            let Some(menu) =
                with_app(|app| menu::build_cell(&app.config, &label, i, is_key, can_bind))
            else {
                return;
            };
            let cmd = track_menu(hwnd, &menu, sx, sy);
            drop(menu);
            if cmd > 0 {
                dispatch(hwnd, cmd);
            }
        }
        None => show_menu(hwnd, sx, sy),
    }
}

pub(super) fn show_menu(hwnd: HWND, x: i32, y: i32) {
    let Some(menu) = with_app(|app| {
        app.cancel_drag();
        // El idioma pudo cambiarse en otra instancia: se aplica antes de construir el menú.
        app.reload_language();
        app.build_menu()
    }) else {
        return;
    };
    let cmd = track_menu(hwnd, &menu, x, y);
    drop(menu);
    if cmd > 0 {
        dispatch(hwnd, cmd);
    }
}

/// Muestra un menú emergente (bucle modal: llamar sin el estado prestado) y devuelve el comando.
pub(super) fn track_menu(hwnd: HWND, menu: &PopupMenu, x: i32, y: i32) -> u32 {
    // SAFETY: menú y ventana válidos. SetForegroundWindow + WM_NULL es el procedimiento
    // documentado para que el menú se cierre al hacer clic fuera de él.
    unsafe {
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu.handle(),
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            x,
            y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        cmd.max(0) as u32
    }
}

pub(super) fn dispatch(hwnd: HWND, cmd: u32) {
    match cmd {
        CMD_EXIT => {
            // SAFETY: ventana propia; se destruye fuera de cualquier préstamo del estado.
            unsafe { DestroyWindow(hwnd) };
        }
        CMD_BG_COLOR | CMD_TEXT_COLOR | CMD_ACCENT_COLOR => pick_color(hwnd, cmd),
        CMD_SWITCH_PRESET => switch_preset(hwnd),
        CMD_OPEN_SETTINGS => settings::open(hwnd),
        CMD_HISTORY_WINDOW => history::open(hwnd),
        CMD_RENAME_PRESET => {
            let Some((current, dir)) =
                with_app(|app| (app.active.name.clone(), app.presets_dir.clone()))
            else {
                return;
            };
            let taken_by_other = move |name: &str| {
                name.trim().to_lowercase() != current.to_lowercase()
                    && preset::Catalog::scan(&dir).name_taken(name)
            };
            let Some(old) = with_app(|app| app.active.name.clone()) else {
                return;
            };
            let answer = prompt::ask_with(
                hwnd,
                tr(T::RenamePresetTitle),
                tr(T::RenamePresetLabel),
                &old,
                60,
                Box::new(move |name| {
                    if taken_by_other(name) {
                        Err(trf(T::SelNameTaken, &[&name]))
                    } else {
                        Ok(())
                    }
                }),
            );
            if let Some(name) = answer {
                let notice = with_app(|app| app.rename_preset(&name)).flatten();
                notify(hwnd, notice);
            }
        }
        CMD_TAP_CANCEL => {
            with_app(|app| app.fx_stop_tap());
        }
        CMD_TAP_TEST => {
            let Some(seconds) = with_app(|app| app.config.features.tapping.seconds) else {
                return;
            };
            let label = trf(
                T::TapDurationLabel,
                &[&crate::tapping::MIN_SECONDS, &crate::tapping::MAX_SECONDS],
            );
            let answer = prompt::ask_with(
                hwnd,
                tr(T::TapTitle),
                &label,
                &seconds.to_string(),
                3,
                Box::new(|text| {
                    crate::tapping::parse_seconds(text)
                        .map(|_| ())
                        .map_err(|_| {
                            trf(
                                T::TapDurationInvalid,
                                &[&crate::tapping::MIN_SECONDS, &crate::tapping::MAX_SECONDS],
                            )
                        })
                }),
            );
            if let Some(Ok(seconds)) = answer.map(|t| crate::tapping::parse_seconds(&t)) {
                with_app(|app| app.fx_start_tap(seconds));
            }
        }
        CMD_NEW_INSTANCE => {
            let notice = with_app(|app| app.open_new_instance()).flatten();
            notify(hwnd, notice);
        }
        CMD_TAB_NEW => {
            let Some(suggested) =
                with_app(|app| crate::config::default_tab_name(app.config.tabs.len() + 1))
            else {
                return;
            };
            if let Some(name) =
                prompt::ask(hwnd, tr(T::TabNewTitle), tr(T::TabNameLabel), &suggested)
            {
                let notice = with_app(|app| app.new_tab(&name)).flatten();
                notify(hwnd, notice);
            }
        }
        c if (CMD_TAB_RENAME_BASE..CMD_TAB_RENAME_BASE + crate::tabs::MAX_TABS as u32)
            .contains(&c) =>
        {
            let t = (c - CMD_TAB_RENAME_BASE) as usize;
            let Some(current) =
                with_app(|app| app.config.tabs.get(t).map(|x| x.name.clone())).flatten()
            else {
                return;
            };
            if let Some(name) =
                prompt::ask(hwnd, tr(T::TabRenameTitle), tr(T::TabNameLabel), &current)
            {
                let notice = with_app(|app| app.rename_tab(t, &name)).flatten();
                notify(hwnd, notice);
            }
        }
        c if (CMD_TAB_DELETE_BASE..CMD_TAB_DELETE_BASE + crate::tabs::MAX_TABS as u32)
            .contains(&c) =>
        {
            delete_tab(hwnd, (c - CMD_TAB_DELETE_BASE) as usize);
        }
        CMD_AUTOSAVE_INTERVAL => {
            // Campo numérico + unidad (diálogo modal, fuera de cualquier préstamo del estado).
            let Some(a) = with_app(|app| app.config.autosave) else {
                return;
            };
            if let Some((ms, unit)) = interval::ask(hwnd, a.interval_ms, a.unit) {
                let notice = with_app(|app| {
                    app.config.autosave.mode = AutosaveMode::Interval;
                    app.config.autosave.interval_ms = ms;
                    app.config.autosave.unit = unit;
                    app.option_changed()
                })
                .flatten();
                notify(hwnd, notice);
            }
        }
        CMD_AUTOSAVE_PER_PRESS => {
            if with_app(|app| app.config.autosave.mode == AutosaveMode::PerPress).unwrap_or(true) {
                return;
            }
            // Cuadro modal fuera de cualquier préstamo de la aplicación.
            let answer = win::ask(
                hwnd,
                tr(T::PerPressWarning),
                MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2,
            );
            if answer == IDOK {
                let notice = with_app(|app| {
                    app.config.autosave.mode = AutosaveMode::PerPress;
                    app.option_changed()
                })
                .flatten();
                notify(hwnd, notice);
            }
        }
        CMD_CLEAR_MEMORY => {
            let Some(name) = with_app(|app| app.active.name.clone()) else {
                return;
            };
            let answer = win::ask(
                hwnd,
                &trf(T::ClearMemoryConfirm, &[&name]),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
            );
            if answer == IDYES {
                let notice = with_app(|app| app.clear_memory()).flatten();
                notify(hwnd, notice);
            }
        }
        _ => {
            let notice = with_app(|app| app.command(cmd)).flatten();
            notify(hwnd, notice);
        }
    }
}

/// «Cambiar de preset…»: guarda el preset actual, muestra el selector y carga el elegido. La
/// memoria de cada preset queda en su propio archivo; nada se mezcla entre presets.
pub(super) fn switch_preset(hwnd: HWND) {
    let Some((dir, current)) = with_app(|app| {
        app.save_now();
        (app.presets_dir.clone(), app.active.path.clone())
    }) else {
        return;
    };
    let Some(selection) = selector::run(hwnd, &dir, Some(&current)) else {
        return;
    };
    if instance_id(&selection.path) == instance_id(&current) {
        return; // es el preset que ya está abierto
    }
    let instance = match SingleInstance::acquire(&instance_id(&selection.path)) {
        Ok(instance) => instance,
        Err(e) => {
            notify(hwnd, Some(lock_notice(e, &selection.loaded.preset.name)));
            return;
        }
    };
    let notice = with_app(|app| app.load_preset(selection, instance)).flatten();
    notify(hwnd, notice);
}

/// Menú de una pestaña (clic derecho sobre su cabecera).
pub(super) fn show_tab_menu(hwnd: HWND, t: usize) {
    let Some(menu) = with_app(|app| {
        app.cancel_drag();
        menu::build_tab(&app.config, t)
    }) else {
        return;
    };
    let (x, y) = cursor_pos();
    let cmd = track_menu(hwnd, &menu, x, y);
    drop(menu);
    if cmd > 0 {
        dispatch(hwnd, cmd);
    }
}

/// Eliminar una pestaña. Si tiene entradas, el usuario decide qué hacer con ellas (nunca se
/// eliminan en silencio): moverlas a otra pestaña con sus estadísticas, o dejar de monitorizarlas
/// (su recuento sigue en la memoria del perfil). Sin entradas, se pide confirmación.
pub(super) fn delete_tab(hwnd: HWND, t: usize) {
    let Some((name, count, other)) = with_app(|app| {
        let c = &app.config;
        let other = if t == 0 { 1 } else { 0 };
        (
            c.tabs.get(t).map(|x| x.name.clone()).unwrap_or_default(),
            c.tab_key_range(t).len(),
            c.tabs.get(other).map(|x| (other, x.name.clone())),
        )
    }) else {
        return;
    };
    let Some((other, other_name)) = other else {
        notify(hwnd, Some(tr(T::TabLastCannotDelete).to_owned()));
        return;
    };
    // Cuadros modales fuera de cualquier préstamo de la aplicación.
    let what = if count == 0 {
        let answer = win::ask(
            hwnd,
            &trf(T::TabDeleteEmptyConfirm, &[&name]),
            MB_OKCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2,
        );
        if answer != IDOK {
            return;
        }
        crate::tabs::RemoveTab::DropEntries
    } else {
        let answer = win::ask(
            hwnd,
            &trf(T::TabDeleteWithEntries, &[&name, &count, &other_name]),
            MB_YESNOCANCEL | MB_ICONWARNING | MB_DEFBUTTON3,
        );
        match answer {
            IDYES => crate::tabs::RemoveTab::MoveTo(other),
            IDNO => crate::tabs::RemoveTab::DropEntries,
            _ => return,
        }
    };
    let notice = with_app(|app| app.delete_tab(t, what)).flatten();
    notify(hwnd, notice);
}

pub(super) fn pick_color(hwnd: HWND, cmd: u32) {
    let Some((initial, mut custom)) = with_app(|app| (app.color(cmd), app.custom_colors)) else {
        return;
    };
    // SAFETY: CHOOSECOLORW es POD; `custom` (16 COLORREF) vive durante la llamada modal.
    let chosen = unsafe {
        let mut cc: CHOOSECOLORW = zeroed();
        cc.lStructSize = size_of::<CHOOSECOLORW>() as u32;
        cc.hwndOwner = hwnd;
        cc.rgbResult = render::colorref(initial);
        cc.lpCustColors = custom.as_mut_ptr();
        cc.Flags = CC_RGBINIT | CC_FULLOPEN;
        (ChooseColorW(&mut cc) != 0).then(|| render::rgb_from_colorref(cc.rgbResult))
    };
    let notice = with_app(|app| {
        app.custom_colors = custom;
        chosen.and_then(|c| app.set_color(cmd, c))
    })
    .flatten();
    notify(hwnd, notice);
}

impl App {
    /// «Abrir otra instancia»: inicia otro proceso de KPS Counter con el selector de perfiles,
    /// sin tocar esta instancia. Los perfiles abiertos aquí aparecen allí como «en uso».
    pub(super) fn open_new_instance(&mut self) -> Option<String> {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => return Some(trf(T::ErrNewInstance, &[&e])),
        };
        // Guardar antes: la otra instancia muestra en el selector los datos actuales.
        self.save_now();
        match std::process::Command::new(exe)
            .arg("--presets-dir")
            .arg(&self.presets_dir)
            .spawn()
        {
            Ok(_) => None,
            Err(e) => Some(trf(T::ErrNewInstance, &[&e])),
        }
    }

    /// Cambia el idioma de la interfaz y lo guarda en la configuración global.
    pub(super) fn set_language(&mut self, lang: crate::i18n::Lang) -> Option<String> {
        crate::i18n::set_lang(lang);
        let saved = crate::settings::update(&self.settings_path, |s| s.language = lang);
        self.bind_prompt = wide_no_nul(tr(T::BindPrompt));
        self.refresh_labels();
        self.refresh_hint();
        self.tray.set_preset(self.hwnd, &self.active.name);
        invalidate(self.hwnd);
        saved
            .err()
            .map(|e| trf(T::ErrSaveFailed, &[&self.settings_path.display(), &e]))
    }

    /// Aplica el idioma guardado por otra instancia (se consulta al abrir el menú).
    pub(super) fn reload_language(&mut self) {
        let lang = crate::settings::load(&self.settings_path).language;
        if lang != crate::i18n::lang() {
            crate::i18n::set_lang(lang);
            self.bind_prompt = wide_no_nul(tr(T::BindPrompt));
            self.refresh_labels();
            self.refresh_hint();
            self.tray.set_preset(self.hwnd, &self.active.name);
            invalidate(self.hwnd);
        }
    }

    pub(super) fn build_menu(&mut self) -> PopupMenu {
        let summary = self.memory_summary();
        let counts = win::mouse_button_counts();
        let mouse_info = match counts.as_slice() {
            [] => tr(T::MouseNone).to_owned(),
            [n] => trf(T::MouseOne, &[n]),
            list => trf(
                T::MouseMany,
                &[
                    &list.len(),
                    &list
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                ],
            ),
        };
        let all_descriptions: Vec<String> = self
            .config
            .keys
            .iter()
            .map(|&k| win::input_description(k))
            .collect();
        menu::build(&MenuState {
            config: &self.config,
            labels: &all_descriptions,
            edit: self.edit,
            mouse_info: &mouse_info,
            visible: self.is_visible(),
            binding: self.binding.is_some(),
            capture_ok: self.capture.is_some(),
            hotkey: &self.hotkey_label,
            hotkey_ok: self.hotkey_ok,
            preset_name: &self.active.name,
            memory_summary: &summary,
            tap_active: self.fx_tap_active(),
        })
    }

    pub(super) fn keys_changed(&mut self) -> Option<String> {
        self.config.normalize();
        self.ensure_room();
        self.refresh_labels();
        if let Some(capture) = &self.capture {
            capture.send(Command::SetInputs(
                self.config.keys.clone(),
                self.config.key_tab_ids(),
            ));
        }
        // La vista o el ámbito del KPS con decimales pueden haber cambiado (otra pestaña).
        self.sync_runtime(false);
        self.persist()
    }

    pub(super) fn begin_bind(&mut self, target: BindTarget) -> Option<String> {
        let Some(capture) = &self.capture else {
            return Some(tr(T::ErrCaptureInactive).to_owned());
        };
        let kind = if matches!(target, BindTarget::Hotkey | BindTarget::ResetHotkey) {
            BindKind::Hotkey
        } else {
            BindKind::Key
        };
        capture.send(Command::BeginBind(kind));
        if kind == BindKind::Hotkey {
            // Mientras se asigna un atajo, los atajos propios no deben quedarse la combinación
            // (ni ejecutar su acción): se vuelven a registrar al terminar.
            // SAFETY: atajos de la ventana propia; Unregister de un id no registrado no falla.
            unsafe {
                UnregisterHotKey(self.hwnd, HOTKEY_ID);
                UnregisterHotKey(self.hwnd, super::features::RESET_HOTKEY_ID);
            }
        }
        self.cancel_drag();
        self.binding = Some(target);
        if !self.is_visible() {
            self.set_visible(true);
        }
        invalidate(self.hwnd);
        None
    }

    pub(super) fn finish_bind(&mut self, result: Option<BindResult>) -> Option<String> {
        let target = self.binding.take()?;
        invalidate(self.hwnd);
        if matches!(target, BindTarget::Hotkey | BindTarget::ResetHotkey) {
            self.register_hotkey(); // también el de reinicio (ver `begin_bind`)
        }
        let r = result?; // cancelado con Esc
        let label = win::key_label(r.key);
        match target {
            BindTarget::AddKey => self.add_input(r.key, &label),
            BindTarget::AddKeyAt(line, col) => self.add_input_at(r.key, &label, line, col),
            BindTarget::ReplaceKey(i) => {
                if i >= self.config.keys.len() {
                    return None;
                }
                if self
                    .config
                    .keys
                    .iter()
                    .enumerate()
                    .any(|(j, &k)| j != i && k == r.key)
                {
                    return Some(trf(T::AlreadyInList, &[&label]));
                }
                self.config.keys[i] = r.key;
                self.keys_changed()
            }
            BindTarget::Hotkey => {
                let hotkey = crate::config::Hotkey {
                    vk: r.vk,
                    mods: r.mods,
                };
                if !hotkey.is_valid() {
                    return Some(tr(T::HotkeyInvalid).to_owned());
                }
                if self.config.features.reset_hotkey == Some(hotkey) {
                    let label = win::hotkey_label(hotkey);
                    return Some(trf(T::HotkeyIsReset, &[&label]));
                }
                let previous = self.config.hotkey;
                self.config.hotkey = hotkey;
                if !self.register_hotkey() {
                    let label = win::hotkey_label(hotkey);
                    self.config.hotkey = previous;
                    self.register_hotkey();
                    return Some(trf(T::HotkeyTaken, &[&label]));
                }
                self.persist()
            }
            BindTarget::ResetHotkey => {
                let hotkey = crate::config::Hotkey {
                    vk: r.vk,
                    mods: r.mods,
                };
                if !hotkey.is_valid() {
                    return Some(tr(T::HotkeyInvalid).to_owned());
                }
                let label = win::hotkey_label(hotkey);
                if hotkey == self.config.hotkey {
                    return Some(trf(T::HotkeyIsHide, &[&label]));
                }
                let previous = self.config.features.reset_hotkey;
                self.config.features.reset_hotkey = Some(hotkey);
                if !self.register_reset_hotkey() {
                    self.config.features.reset_hotkey = previous;
                    self.register_reset_hotkey();
                    return Some(trf(T::HotkeyTaken, &[&label]));
                }
                self.persist()
            }
        }
    }

    /// Añade una entrada (tecla, botón o rueda) al final de la última línea.
    pub(super) fn add_input(&mut self, key: KeyId, label: &str) -> Option<String> {
        // Una entrada solo puede estar una vez en toda la instancia (en cualquier pestaña).
        if let Some(t) = self.config.tab_of(key) {
            let tab = self.config.tabs[t].name.clone();
            return Some(trf(T::AlreadyInTab, &[&label, &tab]));
        }
        if !self.config.add_input(key) {
            return Some(trf(T::MaxEntries, &[&MAX_KEYS]));
        }
        self.keys_changed()
    }

    /// Añade una entrada en la celda elegida (línea, columna) de la pestaña visible; si entre
    /// tanto se ocupó, al final. Ninguna otra entrada cambia de sitio.
    pub(super) fn add_input_at(
        &mut self,
        key: KeyId,
        label: &str,
        line: usize,
        col: usize,
    ) -> Option<String> {
        if let Some(t) = self.config.tab_of(key) {
            let tab = self.config.tabs[t].name.clone();
            return Some(trf(T::AlreadyInTab, &[&label, &tab]));
        }
        if !self.config.add_input_at(key, line, col) {
            return Some(trf(T::MaxEntries, &[&MAX_KEYS]));
        }
        self.keys_changed()
    }

    pub(super) fn color(&self, cmd: u32) -> u32 {
        match cmd {
            CMD_BG_COLOR => self.config.background_color,
            CMD_TEXT_COLOR => self.config.text_color,
            _ => self.config.accent_color,
        }
    }

    pub(super) fn set_color(&mut self, cmd: u32, rgb: u32) -> Option<String> {
        match cmd {
            CMD_BG_COLOR => self.config.background_color = rgb,
            CMD_TEXT_COLOR => self.config.text_color = rgb,
            _ => self.config.accent_color = rgb,
        }
        invalidate(self.hwnd);
        self.persist()
    }

    /// Ejecuta un comando del menú. Devuelve un aviso para el usuario, si lo hay.
    pub(super) fn command(&mut self, cmd: u32) -> Option<String> {
        // Cualquier comando (menú, atajo, bandeja) termina un arrastre pendiente sin aplicarlo.
        self.cancel_drag();
        let cfg = &mut self.config;
        match cmd {
            CMD_TOGGLE_VISIBLE => {
                // Minimizada en la barra de tareas: el icono de la bandeja y el atajo la restauran.
                // SAFETY: ventana propia.
                if unsafe { IsIconic(self.hwnd) } != 0 {
                    unsafe { ShowWindow(self.hwnd, SW_RESTORE) };
                    return self.take_pending_notice();
                }
                let visible = !self.is_visible();
                self.set_visible(visible);
                // Avisos aplazados durante el inicio automático: se muestran al abrir la ventana.
                return if visible {
                    self.take_pending_notice()
                } else {
                    None
                };
            }
            CMD_AUTOSTART => return self.toggle_autostart(),
            CMD_ALWAYS_HIDE => {
                return crate::settings::update(&self.settings_path, |s| {
                    s.always_hide = !s.always_hide
                })
                .err()
                .map(|e| trf(T::ErrSaveFailed, &[&self.settings_path.display(), &e]));
            }
            c if (CMD_MINIMIZE_BASE..CMD_MINIMIZE_BASE + 3).contains(&c) => {
                let action = crate::settings::MinimizeAction::ALL[(c - CMD_MINIMIZE_BASE) as usize];
                return crate::settings::update(&self.settings_path, |s| s.minimize = action)
                    .err()
                    .map(|e| trf(T::ErrSaveFailed, &[&self.settings_path.display(), &e]));
            }
            c if (CMD_CLOSE_BASE..CMD_CLOSE_BASE + 3).contains(&c) => {
                let action = crate::settings::CloseAction::ALL[(c - CMD_CLOSE_BASE) as usize];
                return crate::settings::update(&self.settings_path, |s| s.close = action)
                    .err()
                    .map(|e| trf(T::ErrSaveFailed, &[&self.settings_path.display(), &e]));
            }
            CMD_AUTOSAVE_OFF => {
                cfg.autosave.mode = AutosaveMode::Off;
                return self.option_changed();
            }
            CMD_KPS_DECIMALS => {
                cfg.kps_display.decimals_enabled = !cfg.kps_display.decimals_enabled;
                return self.option_changed();
            }
            c if (CMD_KPS_DECIMALS_BASE + u32::from(crate::config::MIN_KPS_DECIMALS)
                ..=CMD_KPS_DECIMALS_BASE + u32::from(crate::config::MAX_KPS_DECIMALS))
                .contains(&c) =>
            {
                cfg.kps_display.decimals = (c - CMD_KPS_DECIMALS_BASE) as u8;
                return self.option_changed();
            }
            c if (CMD_ADD_MOUSE_BASE + 1..=CMD_ADD_MOUSE_BASE + 5).contains(&c) => {
                let key = KeyId::mouse_button((c - CMD_ADD_MOUSE_BASE) as u8)?;
                return self.add_input(key, &win::input_description(key));
            }
            c if (CMD_ADD_WHEEL_BASE + 1..=CMD_ADD_WHEEL_BASE + 4).contains(&c) => {
                let direction = Wheel::ALL[(c - CMD_ADD_WHEEL_BASE - 1) as usize];
                let key = KeyId::wheel(direction);
                return self.add_input(key, &win::input_description(key));
            }
            CMD_EDIT_LAYOUT => {
                let on = !self.edit;
                self.set_edit(on);
                return None;
            }
            CMD_LAYOUT_ROWS | CMD_LAYOUT_COLUMNS => {
                cfg.vertical = cmd == CMD_LAYOUT_COLUMNS;
                return self.layout_changed();
            }
            // El paso solo afecta a lo que se mueva o estire después: nada cambia de sitio.
            CMD_SPACING_FULL | CMD_SPACING_HALF | CMD_SPACING_QUARTER => {
                cfg.spacing = match cmd {
                    CMD_SPACING_HALF => layout::Spacing::Half,
                    CMD_SPACING_QUARTER => layout::Spacing::Quarter,
                    _ => layout::Spacing::Full,
                };
                return self.persist();
            }
            // Las opciones de distribución afectan a la pestaña visible.
            CMD_LAYOUT_ONE_LINE | CMD_LAYOUT_ONE_PER_LINE => {
                let t = cfg.active_tab;
                let (keys, _) = cfg.view(t);
                let lines = if cmd == CMD_LAYOUT_ONE_LINE {
                    vec![keys.len()]
                } else {
                    vec![1; keys.len()]
                };
                // Órdenes explícitas de redistribuir: las entradas quedan seguidas, sin huecos.
                let spans: Vec<layout::Span> = keys.iter().map(|&k| cfg.span_of(k)).collect();
                cfg.set_view(t, &keys, &lines, &layout::sequential_cols(&lines, &spans));
                return self.layout_changed();
            }
            c if (CMD_CELL_NEW_LINE_BASE..CMD_CELL_NEW_LINE_BASE + MAX_KEYS as u32)
                .contains(&c) =>
            {
                // Índice en la lista completa → posición dentro de la pestaña visible.
                let t = cfg.active_tab;
                let from = ((c - CMD_CELL_NEW_LINE_BASE) as usize)
                    .checked_sub(cfg.tab_key_range(t).start)?;
                let (view_keys, view_lines) = cfg.view(t);
                let view_cols = cfg.view_cols(t);
                let view_spans = cfg.view_spans(t);
                let (line, _) = layout::position(&view_lines, from)?;
                // La entrada baja a una línea nueva conservando su columna.
                let col = *view_cols.get(from)?;
                let (keys, lines, cols) = layout::apply(
                    &view_keys,
                    &view_lines,
                    &view_cols,
                    &view_spans,
                    from,
                    Target::NewLine { at: line + 1, col },
                )?;
                cfg.set_view(t, &keys, &lines, &cols);
                return self.keys_changed();
            }
            CMD_STATS_INDEPENDENT | CMD_STATS_SHARED => {
                cfg.stats_scope = if cmd == CMD_STATS_SHARED {
                    crate::config::StatsScope::Shared
                } else {
                    crate::config::StatsScope::Independent
                };
                self.sync_runtime(false);
                invalidate(self.hwnd);
                return self.persist();
            }
            c if (CMD_TAB_SELECT_BASE..CMD_TAB_SELECT_BASE + crate::tabs::MAX_TABS as u32)
                .contains(&c) =>
            {
                return self.select_tab((c - CMD_TAB_SELECT_BASE) as usize);
            }
            c if (CMD_TAB_LEFT_BASE..CMD_TAB_LEFT_BASE + crate::tabs::MAX_TABS as u32)
                .contains(&c) =>
            {
                let t = (c - CMD_TAB_LEFT_BASE) as usize;
                if t > 0 && cfg.move_tab(t, t - 1) {
                    return self.keys_changed();
                }
                return None;
            }
            c if (CMD_TAB_RIGHT_BASE..CMD_TAB_RIGHT_BASE + crate::tabs::MAX_TABS as u32)
                .contains(&c) =>
            {
                let t = (c - CMD_TAB_RIGHT_BASE) as usize;
                if cfg.move_tab(t, t + 1) {
                    return self.keys_changed();
                }
                return None;
            }
            c if (CMD_MOVE_TO_TAB_BASE
                ..CMD_MOVE_TO_TAB_BASE + (MAX_KEYS * crate::tabs::MAX_TABS) as u32)
                .contains(&c) =>
            {
                let n = (c - CMD_MOVE_TO_TAB_BASE) as usize;
                let (flat, dst) = (n / crate::tabs::MAX_TABS, n % crate::tabs::MAX_TABS);
                let key = *cfg.keys.get(flat)?;
                if cfg.move_key_to_tab(key, dst) {
                    return self.keys_changed();
                }
                return None;
            }
            c if (CMD_LANG_BASE..CMD_LANG_BASE + crate::i18n::Lang::ALL.len() as u32)
                .contains(&c) =>
            {
                return self.set_language(crate::i18n::Lang::ALL[(c - CMD_LANG_BASE) as usize]);
            }
            CMD_ADD_KEY => return self.begin_bind(BindTarget::AddKey),
            CMD_ADD_HERE => {
                let (line, col) = self.menu_cell.take()?;
                return self.begin_bind(BindTarget::AddKeyAt(line, col));
            }
            CMD_HOTKEY => return self.begin_bind(BindTarget::Hotkey),
            CMD_RESET_HOTKEY_BIND => return self.begin_bind(BindTarget::ResetHotkey),
            CMD_CANCEL_BIND => {
                if let Some(capture) = &self.capture {
                    capture.send(Command::CancelBind);
                }
                self.binding = None;
                invalidate(self.hwnd);
                return None;
            }
            CMD_RESET_KEYS => {
                cfg.reset_inputs();
                return self.keys_changed();
            }
            CMD_RESET_STATS => {
                // La sesión vuelve a cero, pero sus pulsaciones siguen en el histórico.
                let taken = self.shared.take_session();
                self.active.run.commit(&taken);
                invalidate(self.hwnd);
                return self.persist();
            }
            CMD_SHOW_HISTORY => cfg.show_session_stats = false,
            CMD_SHOW_SESSION => cfg.show_session_stats = true,
            CMD_RESET_CONFIG => {
                let window = cfg.window;
                *cfg = Config {
                    window,
                    ..Config::default()
                };
                self.apply_window_style();
                self.register_hotkey();
                self.sync_runtime(true);
                return self.keys_changed();
            }
            CMD_COMPACT => cfg.compact = !cfg.compact,
            CMD_BORDERLESS => cfg.borderless = !cfg.borderless,
            CMD_TOPMOST => cfg.always_on_top = !cfg.always_on_top,
            CMD_TRANSPARENT => cfg.transparent_background = !cfg.transparent_background,
            CMD_CLICK_THROUGH => cfg.click_through = !cfg.click_through,
            c if (CMD_OPACITY_BASE..CMD_OPACITY_BASE + OPACITY_STEPS.len() as u32).contains(&c) => {
                cfg.opacity = OPACITY_STEPS[(c - CMD_OPACITY_BASE) as usize];
            }
            c if (CMD_KEY_CHANGE_BASE..CMD_KEY_CHANGE_BASE + MAX_KEYS as u32).contains(&c) => {
                return self.begin_bind(BindTarget::ReplaceKey((c - CMD_KEY_CHANGE_BASE) as usize));
            }
            c if (CMD_KEY_REMOVE_BASE..CMD_KEY_REMOVE_BASE + MAX_KEYS as u32).contains(&c) => {
                let i = (c - CMD_KEY_REMOVE_BASE) as usize;
                if cfg.remove_input(i) {
                    return self.keys_changed();
                }
                return None;
            }
            _ => return None,
        }
        // Cambios de apariencia.
        let enabling_click_through = cmd == CMD_CLICK_THROUGH && self.config.click_through;
        self.apply_window_style();
        let saved = self.persist();
        if enabling_click_through && saved.is_none() {
            return Some(trf(T::ClickThroughNotice, &[&self.hotkey_label]));
        }
        saved
    }

    /// «Iniciar con Windows en modo oculto (Latest Config)»: lo decide siempre el usuario.
    pub(super) fn toggle_autostart(&mut self) -> Option<String> {
        use crate::startup::{self, State};
        let state = startup::state();
        let result = if state.is_on() {
            startup::disable().map(|()| tr(T::AutostartDisabled).to_owned())
        } else {
            let was_disabled = state == State::DisabledByWindows;
            startup::enable().map(|()| {
                let mut text = tr(T::AutostartEnabled).to_owned();
                if was_disabled {
                    text.push_str("\n\n");
                    text.push_str(tr(T::AutostartReenabled));
                }
                text
            })
        };
        Some(result.unwrap_or_else(|e| trf(T::ErrAutostart, &[&e])))
    }
}
