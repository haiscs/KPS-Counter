//! Organizar entradas y pestañas: geometría de las celdas, arrastrar y soltar, y pestañas.

use super::*;

impl App {
    // -----------------------------------------------------------------------------------------
    // Organizar entradas (arrastrar y soltar)
    // -----------------------------------------------------------------------------------------

    /// Zona de las entradas, separación y celdas: la misma geometría que dibuja el renderizador.
    pub(super) fn geometry(&self) -> (layout::Rect, i32, Vec<layout::Rect>) {
        let mut client: RECT = unsafe { zeroed() };
        // SAFETY: ventana propia; puntero a un RECT local.
        unsafe { GetClientRect(self.hwnd, &mut client) };
        let (area, gap) = render::keys_area(
            client.right,
            client.bottom,
            self.config.compact,
            self.tab_names.len(),
        );
        let cells = layout::cells(
            area,
            gap,
            &self.view_lines,
            &self.view_cols,
            &self.view_spans,
            self.config.vertical,
        );
        (area, gap, cells)
    }

    /// Paso actual al organizar, en cuartos de casilla.
    fn step(&self) -> usize {
        self.config.spacing.step()
    }

    /// Distribución actual de la pestaña visible.
    fn base(&self) -> Base {
        Base {
            keys: self.view_keys.clone(),
            places: layout::places(&self.view_lines, &self.view_cols, &self.view_spans),
            vertical: self.config.vertical,
        }
    }

    /// Borde de una entrada bajo el punto (para estirarla), en modo «Organizar». La zona va desde
    /// un poco dentro de la entrada hasta media separación fuera.
    pub(super) fn resize_edge_at(&self, x: i32, y: i32) -> Option<(usize, Edge)> {
        if !self.can_arrange() || self.drag.is_some() {
            return None;
        }
        let (_, gap, cells) = self.geometry();
        let outside = (gap / 2).max(2);
        // En celdas pequeñas la zona se estrecha: el centro siempre sirve para mover.
        let inside = |size: i32| (gap + 2).clamp(4, 10).min(size / 5).max(2);
        let near = |pos: i32, from: i32, to: i32| {
            let inside = inside(to - from);
            if pos >= to - inside && pos < to + outside {
                Some(true)
            } else if pos >= from - outside && pos < from + inside {
                Some(false)
            } else {
                None
            }
        };
        let mut best = None;
        for (i, c) in cells.iter().enumerate().take(self.view_keys.len()) {
            if (c.top..c.bottom).contains(&y) {
                if let Some(end) = near(x, c.left, c.right) {
                    return Some((i, if end { Edge::Right } else { Edge::Left }));
                }
            }
            if best.is_none() && (c.left..c.right).contains(&x) {
                best = near(y, c.top, c.bottom)
                    .map(|end| (i, if end { Edge::Bottom } else { Edge::Top }));
            }
        }
        best
    }

    /// Pulsación sobre el borde de una entrada: empieza a estirarla.
    pub(super) fn begin_resize(&mut self, x: i32, y: i32) -> bool {
        self.resize = None;
        let Some((index, edge)) = self.resize_edge_at(x, y) else {
            return false;
        };
        let (area, gap, _) = self.geometry();
        let quarter = layout::quarter_px(
            area,
            gap,
            &self.view_lines,
            &self.view_cols,
            &self.view_spans,
            self.config.vertical,
        );
        let base = self.base();
        self.drag = None;
        self.resize = Some(Resize {
            index,
            edge,
            grab: (x, y),
            quarter,
            result: base.places.clone(),
            base,
        });
        self.request_frame();
        true
    }

    /// Movimiento al estirar: tamaño provisional en pasos del paso elegido. Ni la ventana ni la
    /// escala cambian hasta soltar. Devuelve el borde (para el cursor) si hay un estirado.
    pub(super) fn update_resize(&mut self, x: i32, y: i32) -> Option<Edge> {
        let step = self.step() as i32;
        let r = self.resize.as_mut()?;
        let (delta, px) = if r.edge.is_horizontal() {
            (x - r.grab.0, r.quarter.0)
        } else {
            (y - r.grab.1, r.quarter.1)
        };
        let side = r.edge.side(r.base.vertical);
        let mut k = (delta as f32 / px.max(0.5) / step as f32).round() as i32;
        // Si no cabe en la cuadrícula máxima, el mayor tamaño que sí.
        let result = loop {
            match layout::stretch(&r.base.places, r.index, side, k * step) {
                Some(p) => break p,
                None if k == 0 => break r.base.places.clone(),
                None => k -= k.signum(),
            }
        };
        let edge = r.edge;
        if r.result != result {
            r.result = result;
            self.request_frame();
        }
        Some(edge)
    }

    /// Soltar el borde: aplica el tamaño nuevo y lo guarda una vez.
    pub(super) fn finish_resize(&mut self, x: i32, y: i32) -> Option<String> {
        self.update_resize(x, y);
        let r = self.resize.take()?;
        invalidate(self.hwnd);
        if r.result == r.base.places || self.base() != r.base {
            return None;
        }
        self.apply_places(&r.base, &r.result)
    }

    /// Adopta la distribución resultante de un gesto. Aquí (y no antes) puede crecer la ventana.
    fn apply_places(&mut self, base: &Base, result: &[layout::Place]) -> Option<String> {
        let t = self.config.active_tab;
        if !self.config.set_view(t, &base.keys, result) {
            return None;
        }
        self.keys_changed()
    }

    /// Hueco de la cuadrícula bajo el punto, en modo «Organizar»: (x, y) en cuartos. Sirve para
    /// añadir una entrada justo ahí.
    pub(super) fn empty_cell_at(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        if !self.can_arrange() || self.cell_at(x, y).is_some() {
            return None;
        }
        let (area, gap, _) = self.geometry();
        let lines = &self.view_lines;
        match layout::target_at(
            area,
            gap,
            lines,
            &self.view_cols,
            &self.view_spans,
            self.config.vertical,
            x,
            y,
            None,
            self.step(),
        )? {
            Target::At { x, y } => Some((x, y)),
            Target::Swap(_) | Target::NewLine { .. } => None,
        }
    }

    /// Cabeceras de las pestañas (misma geometría que se dibuja).
    pub(super) fn tab_rects(&self) -> Vec<layout::Rect> {
        let mut client: RECT = unsafe { zeroed() };
        // SAFETY: ventana propia; puntero a un RECT local.
        unsafe { GetClientRect(self.hwnd, &mut client) };
        render::tab_rects(
            client.right,
            client.bottom,
            self.config.compact,
            self.tab_names.len(),
        )
    }

    /// Pestaña bajo el punto (coordenadas de cliente).
    pub(super) fn tab_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.is_visible() || self.binding.is_some() {
            return None;
        }
        self.tab_rects().iter().position(|r| r.contains(x, y))
    }

    pub(super) fn can_arrange(&self) -> bool {
        self.edit && self.binding.is_none() && !self.view_keys.is_empty() && self.is_visible()
    }

    /// ¿Está el punto (coordenadas de cliente) en la zona de entradas, en modo organizar?
    pub(super) fn in_edit_zone(&self, x: i32, y: i32) -> bool {
        if !self.can_arrange() {
            return false;
        }
        let (area, gap, _) = self.geometry();
        let m = gap.max(2);
        layout::Rect {
            left: area.left - m,
            top: area.top - m,
            right: area.right + m,
            bottom: area.bottom + m,
        }
        .contains(x, y)
    }

    pub(super) fn cell_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.can_arrange() {
            return None;
        }
        let (_, _, cells) = self.geometry();
        layout::cell_at(&cells, x, y).filter(|&i| i < self.view_keys.len())
    }

    /// Pulsación sobre una entrada: arrastre pendiente (aún no activo).
    pub(super) fn begin_drag(&mut self, x: i32, y: i32) -> bool {
        self.drag = None;
        let Some(from) = self.cell_at(x, y) else {
            return false;
        };
        let (_, _, cells) = self.geometry();
        let offset = cells.get(from).map_or((0, 0), |c| {
            if self.config.vertical {
                (y - c.top, x - c.left)
            } else {
                (x - c.left, y - c.top)
            }
        });
        self.drag = Some(Drag {
            from,
            grab: (x, y),
            cursor: (x, y),
            active: false,
            target: None,
            result: None,
            base: self.base(),
            offset,
            tab_target: None,
        });
        true
    }

    /// Movimiento durante un arrastre. Devuelve `Some(destino válido)` si el arrastre está activo.
    /// No modifica la configuración ni escribe nada: solo recalcula el destino y repinta.
    pub(super) fn update_drag(&mut self, x: i32, y: i32) -> Option<bool> {
        let (area, gap, _) = self.geometry();
        let step = self.step();
        let active_tab = self.config.active_tab;
        let over_tab = self
            .tab_rects()
            .iter()
            .position(|r| r.contains(x, y))
            .filter(|&t| t != active_tab);
        let drag = self.drag.as_mut()?;
        drag.cursor = (x, y);
        if !drag.active {
            let (cx, cy) = drag_threshold();
            if (x - drag.grab.0).abs() < cx && (y - drag.grab.1).abs() < cy {
                return None;
            }
            drag.active = true;
        }
        // Sobre otra pestaña: soltar mueve la entrada a esa pestaña.
        drag.tab_target = over_tab;
        let target = if over_tab.is_some() {
            None
        } else {
            let grab = layout::Grab {
                from: drag.from,
                offset: drag.offset,
            };
            layout::target_at(
                area,
                gap,
                &self.view_lines,
                &self.view_cols,
                &self.view_spans,
                drag.base.vertical,
                x,
                y,
                Some(grab),
                step,
            )
        };
        if target != drag.target {
            drag.target = target;
            drag.result = target.and_then(|t| layout::move_to(&drag.base.places, drag.from, t));
        }
        let valid = drag.target.is_some() || drag.tab_target.is_some();
        self.request_frame();
        Some(valid)
    }

    /// Soltar: aplica el resultado (si lo hay) en una sola operación y lo guarda una vez.
    pub(super) fn finish_drag(&mut self, x: i32, y: i32) -> Option<String> {
        if self.drag.as_ref().is_some_and(|d| d.active) {
            self.update_drag(x, y);
        }
        let drag = self.drag.take()?;
        invalidate(self.hwnd);
        if !drag.active {
            return None; // fue un clic, no un arrastre
        }
        if self.base() != drag.base {
            return None; // la distribución cambió durante el arrastre: se descarta
        }
        if let Some(dst) = drag.tab_target {
            // Traslado a otra pestaña: la entrada (y sus estadísticas) pasan a esa pestaña.
            let key = *drag.base.keys.get(drag.from)?;
            if !self.config.move_key_to_tab(key, dst) {
                return None;
            }
            return self.keys_changed();
        }
        let result = drag.result?; // fuera de la zona o en el mismo sitio
        self.apply_places(&drag.base, &result)
    }

    // -----------------------------------------------------------------------------------------
    // Pestañas
    // -----------------------------------------------------------------------------------------

    /// Pulsación sobre la cabecera de una pestaña (un clic la activa al soltar).
    pub(super) fn begin_tab_press(&mut self, x: i32, y: i32) -> bool {
        let Some(from) = self.tab_at(x, y) else {
            return false;
        };
        self.drag = None;
        self.tab_drag = Some(TabDrag {
            from,
            grab: (x, y),
            active: false,
            to: None,
        });
        true
    }

    /// Movimiento con una cabecera pulsada: en modo «Organizar», arrastrarla la reordena.
    pub(super) fn update_tab_drag(&mut self, x: i32, y: i32) -> bool {
        let rects = self.tab_rects();
        let edit = self.edit;
        let Some(d) = self.tab_drag.as_mut() else {
            return false;
        };
        if !edit {
            return true;
        }
        if !d.active {
            let (cx, cy) = drag_threshold();
            if (x - d.grab.0).abs() < cx && (y - d.grab.1).abs() < cy {
                return true;
            }
            d.active = true;
        }
        // Posición de inserción: antes de la primera cabecera cuyo centro queda a la derecha.
        let slot = rects
            .iter()
            .take_while(|r| (r.left + r.right) / 2 < x)
            .count();
        let to = if slot > d.from { slot - 1 } else { slot };
        d.to = (to != d.from && to < rects.len()).then_some(to);
        self.request_frame();
        true
    }

    pub(super) fn finish_tab_press(&mut self, x: i32, y: i32) -> Option<String> {
        let d = self.tab_drag.take()?;
        invalidate(self.hwnd);
        if !d.active {
            return if self.tab_at(x, y) == Some(d.from) {
                self.select_tab(d.from)
            } else {
                None
            };
        }
        let to = d.to?;
        if !self.config.move_tab(d.from, to) {
            return None;
        }
        self.keys_changed()
    }

    pub(super) fn tab_drag_view(&self) -> Option<render::TabDragView> {
        let d = self.tab_drag.as_ref().filter(|d| d.active)?;
        let rects = self.tab_rects();
        let indicator = d.to.and_then(|to| {
            // Barra en el borde por el que entraría la pestaña.
            let r = rects.get(to)?;
            let x = if to > d.from { r.right + 1 } else { r.left - 2 };
            Some(RECT {
                left: x - 1,
                top: r.top,
                right: x + 2,
                bottom: r.bottom,
            })
        });
        Some(render::TabDragView {
            from: d.from,
            indicator,
        })
    }

    pub(super) fn select_tab(&mut self, t: usize) -> Option<String> {
        if t >= self.config.tabs.len() || t == self.config.active_tab {
            return None;
        }
        self.cancel_drag();
        self.config.active_tab = t;
        self.refresh_labels();
        self.sync_runtime(false);
        self.persist()
    }

    pub(super) fn new_tab(&mut self, name: &str) -> Option<String> {
        // Al pasar de una a dos pestañas, la primera hereda el récord y el historial del perfil:
        // hasta ahora toda la actividad era suya.
        if self.config.tabs.len() == 1 {
            let first = self.config.tabs[0].id;
            let m = &mut self.active.run.memory;
            if m.tab(first).is_none() && (m.max_kps > 0 || !m.history.is_empty()) {
                m.tabs.push(crate::preset::TabMemory {
                    id: first,
                    max_kps: m.max_kps,
                    max_kps_at: m.max_kps_at,
                    history: m.history.clone(),
                });
            }
        }
        // Ids de pestañas eliminadas que aún tienen récord o historial: no se reutilizan.
        let reserved = self.active.run.known_tab_ids(&self.shared.session_ledger());
        let t = self
            .config
            .add_tab(name, &reserved)
            .ok_or(())
            .map_err(|_| trf(T::TabLimit, &[&crate::tabs::MAX_TABS]));
        match t {
            Ok(t) => {
                self.config.active_tab = t;
                self.keys_changed()
            }
            Err(e) => Some(e),
        }
    }

    pub(super) fn rename_tab(&mut self, t: usize, name: &str) -> Option<String> {
        if !self.config.rename_tab(t, name) {
            return None;
        }
        self.keys_changed()
    }

    pub(super) fn delete_tab(&mut self, t: usize, what: crate::tabs::RemoveTab) -> Option<String> {
        self.cancel_drag();
        if !self.config.remove_tab(t, what) {
            return None;
        }
        self.keys_changed()
    }

    /// Cancela el arrastre en curso sin cambiar nada. Devuelve si había uno.
    pub(super) fn cancel_drag(&mut self) -> bool {
        let had = self.drag.take().is_some()
            | self.tab_drag.take().is_some()
            | self.resize.take().is_some();
        if had {
            invalidate(self.hwnd);
        }
        had
    }

    pub(super) fn cancel_drag_by_click(&mut self) -> bool {
        let had = self.cancel_drag();
        self.swallow_rbutton_up = had;
        had
    }

    pub(super) fn set_edit(&mut self, on: bool) {
        self.cancel_drag();
        if self.edit == on {
            return;
        }
        self.edit = on;
        if on && !self.is_visible() {
            self.set_visible(true);
        }
        // En modo organizar se desactiva temporalmente «ignorar clics».
        self.apply_window_style();
    }

    /// Marca de un sitio provisional sobre la distribución actual (ver [`layout::mark`]).
    fn place_mark(&self, place: layout::Place) -> (RECT, bool) {
        let (area, gap, _) = self.geometry();
        let (r, frame) = layout::mark(
            area,
            gap,
            &self.view_lines,
            &self.view_cols,
            &self.view_spans,
            self.config.vertical,
            place,
            gap.max(3),
        );
        (render::to_rect(r), frame)
    }

    /// Entradas (sin contar `who`) que cambiarían de sitio al soltar.
    fn displaced(&self, who: usize, base: &Base, result: &[layout::Place]) -> Vec<render::Moved> {
        let changed = base.places.iter().zip(result).enumerate();
        changed
            .filter(|&(i, (a, b))| i != who && a != b)
            .map(|(i, (_, &b))| {
                let (to, frame) = self.place_mark(b);
                render::Moved {
                    index: i,
                    to,
                    frame,
                }
            })
            .collect()
    }

    /// Estado visual del arrastre o estirado activo para el renderizador (sin el texto, que se
    /// toma prestado al construir la vista).
    pub(super) fn drag_view(&self) -> Option<DragView<'static>> {
        if let Some(r) = &self.resize {
            // La entrada con su tamaño nuevo, a la misma escala que antes.
            let p = *r.result.get(r.index)?;
            let (ghost, frame) = self.place_mark(p);
            let (w, h) = if r.base.vertical {
                (p.h, p.w)
            } else {
                (p.w, p.h)
            };
            return Some(DragView {
                from: r.index,
                ghost,
                indicator: Some(ghost),
                indicator_frame: frame,
                label: &[],
                size: wide_no_nul(&layout::size_text(w, h)),
                valid: true,
                tab_target: None,
                moved: self.displaced(r.index, &r.base, &r.result),
            });
        }
        let drag = self.drag.as_ref().filter(|d| d.active)?;
        let (area, gap, cells) = self.geometry();
        let cell = render::to_rect(*cells.get(drag.from)?);
        // Copia al 80 % alrededor del punto agarrado (que sigue bajo el cursor): deja ver la
        // barra de inserción y las entradas vecinas.
        let (gx, gy) = drag.grab;
        let (cx, cy) = drag.cursor;
        let shrink = |a: i32, origin: i32| origin + (a - origin) * 4 / 5;
        let ghost = RECT {
            left: shrink(cell.left, gx) + cx - gx,
            top: shrink(cell.top, gy) + cy - gy,
            right: shrink(cell.right, gx) + cx - gx,
            bottom: shrink(cell.bottom, gy) + cy - gy,
        };
        let mut moved = Vec::new();
        let (indicator, indicator_frame) = match (drag.target, &drag.result) {
            (Some(Target::NewLine { at, .. }), Some(_)) => {
                // Las de debajo bajan todas: basta con la barra.
                let bar = layout::line_mark(
                    area,
                    gap,
                    &self.view_lines,
                    &self.view_cols,
                    &self.view_spans,
                    drag.base.vertical,
                    at,
                    gap.max(3),
                );
                (Some(render::to_rect(bar)), false)
            }
            (Some(_), Some(result)) => {
                moved = self.displaced(drag.from, &drag.base, result);
                let (r, frame) = self.place_mark(*result.get(drag.from)?);
                (Some(r), frame)
            }
            _ => (None, false),
        };
        let tab_target = drag
            .tab_target
            .and_then(|t| self.tab_rects().get(t).copied())
            .map(render::to_rect);
        Some(DragView {
            from: drag.from,
            ghost,
            indicator,
            indicator_frame,
            label: &[],
            size: Vec::new(),
            valid: drag.target.is_some() || tab_target.is_some(),
            tab_target,
            moved,
        })
    }

    /// Cambio de distribución sin cambiar las entradas (orientación, líneas).
    pub(super) fn layout_changed(&mut self) -> Option<String> {
        self.config.normalize();
        self.ensure_room();
        invalidate(self.hwnd);
        self.persist()
    }

    /// Si la distribución deja las celdas por debajo del tamaño legible, agranda la ventana lo
    /// justo (sin salir del área de trabajo del monitor). Solo se llama al confirmar un cambio de
    /// distribución o de entradas, nunca durante un arrastre, y nunca reduce la ventana.
    pub(super) fn ensure_room(&mut self) {
        if self.config.keys.is_empty() || self.drag.is_some() || self.resize.is_some() {
            return;
        }
        // SAFETY: consultas y cambio de tamaño de la ventana propia con estructuras locales.
        unsafe {
            if !self.is_visible() || IsIconic(self.hwnd) != 0 || IsZoomed(self.hwnd) != 0 {
                return;
            }
            let dpi = GetDpiForWindow(self.hwnd).max(96);
            let (min_w, min_h) = (scale(MIN_CELL_W, dpi), scale(MIN_CELL_H, dpi));
            let cfg = &self.config;
            let (lines, cols, spans, tab_count) = (
                &self.view_lines,
                &self.view_cols,
                &self.view_spans,
                self.tab_names.len(),
            );
            // Tamaño de una casilla normal (las estiradas son mayores).
            let cell = |cw: i32, ch: i32| {
                let (area, gap) = render::keys_area(cw, ch, cfg.compact, tab_count);
                layout::unit_cell(area, gap, lines, cols, spans, cfg.vertical)
            };
            let mut client: RECT = zeroed();
            let mut window: RECT = zeroed();
            GetClientRect(self.hwnd, &mut client);
            GetWindowRect(self.hwnd, &mut window);
            let (cw0, ch0) = (client.right, client.bottom);
            let extra_w = (window.right - window.left) - cw0;
            let extra_h = (window.bottom - window.top) - ch0;
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            let monitor = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return;
            }
            let work = info.rcWork;
            let max_cw = (work.right - work.left) - extra_w;
            let max_ch = (work.bottom - work.top) - extra_h;
            let (mut cw, mut ch) = (cw0, ch0);
            for _ in 0..1000 {
                let (w, h) = cell(cw, ch);
                if h < min_h && ch < max_ch {
                    ch = (ch + 8).min(max_ch);
                } else if w < min_w && cw < max_cw {
                    cw = (cw + 8).min(max_cw);
                } else {
                    break;
                }
            }
            if (cw, ch) == (cw0, ch0) {
                return;
            }
            let (w, h) = (cw + extra_w, ch + extra_h);
            let x = window.left.min(work.right - w).max(work.left);
            let y = window.top.min(work.bottom - h).max(work.top);
            SetWindowPos(
                self.hwnd,
                null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.remember_geometry();
    }
}
