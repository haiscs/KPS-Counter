//! Procedimiento de ventana: mensajes de Windows, ratón, zonas de la ventana y avisos.

use super::*;

pub(super) unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_null() {
                with_app(|app| app.paint(hdc));
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            invalidate(hwnd);
            0
        }
        WM_APP_UPDATE => {
            with_app(|app| {
                app.ui_notify.store(false, Ordering::Release);
                app.request_frame();
            });
            0
        }
        WM_TIMER if wparam == TIMER_DECAY => {
            // Temporizador de un solo uso: el siguiente se programa al pintar.
            KillTimer(hwnd, TIMER_DECAY);
            invalidate(hwnd);
            0
        }
        WM_TIMER if wparam == TIMER_FRAME => {
            KillTimer(hwnd, TIMER_FRAME);
            with_app(|app| app.frame_pending = false);
            invalidate(hwnd);
            0
        }
        WM_TIMER if wparam == TIMER_OFFSCREEN => {
            KillTimer(hwnd, TIMER_OFFSCREEN);
            OFFSCREEN_PENDING.store(false, Ordering::Release);
            with_app(|app| app.paint_offscreen());
            0
        }
        WM_TIMER if wparam == features::TIMER_FEATURES => {
            with_app(|app| app.fx_tick());
            0
        }
        WM_TIMER if wparam == features::TIMER_MEDIA => {
            KillTimer(hwnd, features::TIMER_MEDIA);
            with_app(|app| app.fx_media_tick());
            0
        }
        WM_TIMER if wparam == features::TIMER_AUTO => {
            with_app(|app| app.fx_auto_poll());
            0
        }
        updates::WM_APP_UPDATER => {
            updates::on_message(hwnd);
            0
        }
        features::WM_APP_AUTOSWITCH => {
            let notice = with_app(|app| app.fx_auto_result()).flatten();
            notify(hwnd, notice);
            0
        }
        WM_TIMER if wparam == TIMER_SAVE => {
            let notice = with_app(|app| app.periodic_save()).flatten();
            notify(hwnd, notice);
            0
        }
        WM_APP_TICK => {
            with_app(|app| {
                if let Some(p) = &app.precision {
                    p.pending.store(false, Ordering::Release);
                }
                app.request_frame();
            });
            0
        }
        WM_APP_AUTOSAVE => {
            let notice = with_app(|app| {
                app.autosave_pending.store(false, Ordering::Release);
                app.periodic_save()
            })
            .flatten();
            notify(hwnd, notice);
            0
        }
        // Cierre de sesión o apagado de Windows: el proceso terminará sin recibir WM_DESTROY.
        WM_ENDSESSION => {
            if wparam != 0 {
                with_app(|app| app.save_now());
            }
            0
        }
        WM_NCHITTEST => hit_test(hwnd, wparam, lparam),
        // --- Organizar entradas (arrastrar y soltar). Solo hay área de cliente (HTCLIENT) sobre
        // las entradas y en ese modo; el resto de la ventana sigue sirviendo para moverla.
        WM_SETCURSOR if (lparam & 0xFFFF) as u32 == HTCLIENT => {
            // Borde de una entrada: estirar (↔ / ↕); sobre la entrada: mover.
            let cursor = with_app(|app| {
                let (x, y) = client_cursor(app.hwnd);
                let edge = app.resize.as_ref().map(|r| r.edge);
                match edge.or_else(|| app.resize_edge_at(x, y).map(|(_, e)| e)) {
                    Some(e) if e.is_horizontal() => IDC_SIZEWE,
                    Some(_) => IDC_SIZENS,
                    None if app.cell_at(x, y).is_some() => IDC_SIZEALL,
                    None => IDC_ARROW,
                }
            })
            .unwrap_or(IDC_ARROW);
            SetCursor(LoadCursorW(null_mut(), cursor));
            1
        }
        WM_LBUTTONDOWN => {
            let (x, y) = client_point(lparam);
            // Un clic sobre el resultado de la prueba de tapping lo cierra.
            let tap_done = with_app(|app| {
                let done = app.shared.with_tap(|t| t.result().is_some()) == Some(true);
                if done {
                    app.fx_stop_tap();
                }
                done
            });
            if tap_done == Some(true) {
                return 0;
            }
            let started = with_app(|app| {
                app.begin_tab_press(x, y) || app.begin_resize(x, y) || app.begin_drag(x, y)
            })
            .unwrap_or(false);
            if started {
                SetCapture(hwnd);
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = client_point(lparam);
            if with_app(|app| app.update_tab_drag(x, y)).unwrap_or(false) {
                return 0;
            }
            if let Some(Some(edge)) = with_app(|app| app.update_resize(x, y)) {
                SetCursor(LoadCursorW(
                    null_mut(),
                    if edge.is_horizontal() {
                        IDC_SIZEWE
                    } else {
                        IDC_SIZENS
                    },
                ));
                return 0;
            }
            if let Some(Some(valid)) = with_app(|app| app.update_drag(x, y)) {
                SetCursor(LoadCursorW(
                    null_mut(),
                    if valid { IDC_SIZEALL } else { IDC_NO },
                ));
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = client_point(lparam);
            // El arrastre se retira del estado antes de liberar la captura, de modo que el
            // WM_CAPTURECHANGED resultante no lo cancela por segunda vez.
            let notice = with_app(|app| {
                if app.tab_drag.is_some() {
                    app.finish_tab_press(x, y)
                } else if app.resize.is_some() {
                    app.finish_resize(x, y)
                } else {
                    app.finish_drag(x, y)
                }
            })
            .flatten();
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            notify(hwnd, notice);
            0
        }
        // Captura perdida (Alt+Tab, otra ventana, un diálogo del sistema...): se cancela sin
        // cambiar nada.
        WM_CAPTURECHANGED => {
            with_app(|app| app.cancel_drag());
            0
        }
        WM_CANCELMODE => {
            with_app(|app| app.cancel_drag());
            if GetCapture() == hwnd {
                ReleaseCapture();
            }
            0
        }
        WM_RBUTTONDOWN => {
            // Clic derecho durante un arrastre: lo cancela (y no abre ningún menú).
            if with_app(|app| app.cancel_drag_by_click()).unwrap_or(false) && GetCapture() == hwnd {
                ReleaseCapture();
            }
            0
        }
        WM_RBUTTONUP => {
            if !with_app(|app| std::mem::take(&mut app.swallow_rbutton_up)).unwrap_or(false) {
                let (x, y) = client_point(lparam);
                match with_app(|app| app.tab_at(x, y)).flatten() {
                    Some(t) => show_tab_menu(hwnd, t),
                    None => show_cell_menu(hwnd, x, y),
                }
            }
            0
        }
        WM_KEYDOWN if wparam == VK_ESCAPE as usize => {
            let had_drag = with_app(|app| app.cancel_drag()).unwrap_or(false);
            if had_drag {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
            } else {
                with_app(|app| app.set_edit(false));
            }
            0
        }
        WM_NCLBUTTONDBLCLK => 0, // evita maximizar con doble clic
        // Toda la superficie es «barra de título» (HTCAPTION) para poder arrastrarla, así que el
        // clic derecho llega como mensaje no-cliente. Sin bordes (WS_POPUP, sin menú de sistema)
        // DefWindowProc no genera WM_CONTEXTMENU: se muestra el menú propio directamente.
        WM_NCRBUTTONDOWN if wparam == HTCAPTION as usize => 0,
        WM_NCRBUTTONUP if wparam == HTCAPTION as usize => {
            let (x, y) = cursor_pos();
            show_menu(hwnd, x, y);
            0
        }
        WM_CONTEXTMENU => {
            let (x, y) = if lparam == -1 {
                cursor_pos()
            } else {
                (
                    (lparam & 0xFFFF) as i16 as i32,
                    ((lparam >> 16) & 0xFFFF) as i16 as i32,
                )
            };
            show_menu(hwnd, x, y);
            0
        }
        WM_APP_TRAY => {
            match (lparam & 0xFFFF) as u32 {
                WM_LBUTTONUP => {
                    let notice = with_app(|app| app.command(CMD_TOGGLE_VISIBLE)).flatten();
                    notify(hwnd, notice);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    let (x, y) = cursor_pos();
                    show_menu(hwnd, x, y);
                }
                _ => {}
            }
            0
        }
        WM_APP_BIND => {
            let notice = with_app(|app| app.finish_bind(decode_bind(wparam, lparam))).flatten();
            if form::is_binding() {
                form::bound(notice); // pedida desde la ventana de entradas
            } else {
                notify(hwnd, notice);
            }
            0
        }
        WM_HOTKEY if wparam == features::RESET_HOTKEY_ID as usize => {
            let notice = with_app(|app| app.command(CMD_RESET_STATS)).flatten();
            notify(hwnd, notice);
            0
        }
        WM_HOTKEY if wparam == HOTKEY_ID as usize => {
            let notice = with_app(|app| app.command(CMD_TOGGLE_VISIBLE)).flatten();
            notify(hwnd, notice);
            0
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd).max(96);
            info.ptMinTrackSize = POINT {
                x: scale(130, dpi),
                y: scale(64, dpi),
            };
            0
        }
        WM_EXITSIZEMOVE => {
            let notice = with_app(|app| {
                app.remember_geometry();
                app.persist()
            })
            .flatten();
            notify(hwnd, notice);
            0
        }
        WM_DPICHANGED => {
            let r = &*(lparam as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            0
        }
        // Botones Minimizar y Cerrar (también Alt+F4 y «Cerrar ventana» de la barra de tareas):
        // según la preferencia, comportamiento normal, ocultar en segundo plano o preguntar.
        // WM_CLOSE directo (salir desde el menú, fin de sesión...) siempre cierra.
        WM_SYSCOMMAND if matches!(wparam as u32 & 0xFFF0, SC_MINIMIZE | SC_CLOSE) => {
            if window_button(hwnd, wparam as u32 & 0xFFF0 == SC_CLOSE) {
                0
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            with_app(|app| app.on_destroy());
            PostQuitMessage(0);
            0
        }
        m if m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            with_app(|app| app.tray.add(hwnd, WM_APP_TRAY, &app.active.name));
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Frecuencia de refresco del monitor de la ventana (Hz), si Windows la informa.
pub(super) fn monitor_refresh(hwnd: HWND) -> Option<u32> {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, VREFRESH};
    // SAFETY: DC de la ventana propia, liberado en el mismo bloque.
    unsafe {
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return None;
        }
        let hz = GetDeviceCaps(dc, VREFRESH as i32);
        ReleaseDC(hwnd, dc);
        (hz > 1).then_some(hz as u32)
    }
}

pub(super) fn cursor_pos() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: puntero a un POINT local.
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Posición del cursor en coordenadas de cliente.
pub(super) fn client_cursor(hwnd: HWND) -> (i32, i32) {
    let (x, y) = cursor_pos();
    let mut p = POINT { x, y };
    // SAFETY: ventana propia; puntero a un POINT local.
    unsafe { ScreenToClient(hwnd, &mut p) };
    (p.x, p.y)
}

/// Coordenadas de cliente de un mensaje de ratón (con signo: con captura pueden ser negativas).
pub(super) fn client_point(lparam: LPARAM) -> (i32, i32) {
    (
        (lparam & 0xFFFF) as i16 as i32,
        ((lparam >> 16) & 0xFFFF) as i16 as i32,
    )
}

/// Distancia mínima (configuración de Windows) antes de que un clic se convierta en arrastre.
pub(super) fn drag_threshold() -> (i32, i32) {
    // SAFETY: consultas sin punteros.
    unsafe {
        (
            GetSystemMetrics(SM_CXDRAG).max(2),
            GetSystemMetrics(SM_CYDRAG).max(2),
        )
    }
}

/// Muestra un aviso (fuera de cualquier préstamo del estado: MessageBoxW es modal).
pub(super) fn notify(hwnd: HWND, notice: Option<String>) {
    if let Some(text) = notice {
        win::message_box(hwnd, &text, MB_ICONINFORMATION);
    }
}

/// Toda la superficie sirve para arrastrar la ventana; sin bordes, los márgenes la redimensionan.
pub(super) fn hit_test(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: delegación estándar en el procedimiento por defecto y consultas sobre la ventana.
    unsafe {
        let hit = DefWindowProcW(hwnd, WM_NCHITTEST, wparam, lparam);
        if hit != HTCLIENT as LRESULT {
            return hit;
        }
        let x = (lparam & 0xFFFF) as i16 as i32;
        let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
        let mut client = POINT { x, y };
        ScreenToClient(hwnd, &mut client);
        // Las cabeceras de pestaña reciben clics siempre (cambiar de pestaña); las entradas,
        // solo en modo «Organizar». El resto de la superficie sigue moviendo la ventana.
        let (borderless, edit_zone) = with_app(|app| {
            (
                app.config.borderless,
                app.in_edit_zone(client.x, client.y)
                    || app.tab_at(client.x, client.y).is_some()
                    // El resultado de la prueba de tapping se cierra con un clic.
                    || app.shared.with_tap(|t| t.result().is_some()) == Some(true),
            )
        })
        .unwrap_or((false, false));

        let fallback = if edit_zone { HTCLIENT } else { HTCAPTION };
        if !borderless {
            return fallback as LRESULT;
        }
        let mut r: RECT = zeroed();
        GetWindowRect(hwnd, &mut r);
        let edge = scale(6, GetDpiForWindow(hwnd).max(96));
        let left = x < r.left + edge;
        let right = x >= r.right - edge;
        let top = y < r.top + edge;
        let bottom = y >= r.bottom - edge;
        let code = match (top, bottom, left, right) {
            (true, _, true, _) => HTTOPLEFT,
            (true, _, _, true) => HTTOPRIGHT,
            (_, true, true, _) => HTBOTTOMLEFT,
            (_, true, _, true) => HTBOTTOMRIGHT,
            (true, ..) => HTTOP,
            (_, true, ..) => HTBOTTOM,
            (_, _, true, _) => HTLEFT,
            (_, _, _, true) => HTRIGHT,
            _ => fallback,
        };
        code as LRESULT
    }
}

/// Botón Minimizar (`close == false`) o Cerrar pulsado. Devuelve `true` si ya se ha resuelto
/// (oculta en segundo plano o cancelada) y `false` si debe seguir el comportamiento normal de
/// Windows (minimizar a la barra de tareas o cerrar).
pub(super) fn window_button(hwnd: HWND, close: bool) -> bool {
    use crate::settings::{CloseAction, MinimizeAction};
    let Some((path, hotkey, hotkey_ok)) = with_app(|app| {
        (
            app.settings_path.clone(),
            app.hotkey_label.clone(),
            app.hotkey_ok,
        )
    }) else {
        return false;
    };
    let settings = crate::settings::load(&path);
    // 0 = comportamiento normal, 1 = ocultar en segundo plano.
    let choice = match (close, settings.minimize, settings.close) {
        // «Always hide» (predeterminado): ambos botones ocultan, como el atajo.
        _ if settings.always_hide => 1,
        (false, MinimizeAction::Minimize, _) | (true, _, CloseAction::Exit) => 0,
        (false, MinimizeAction::Hide, _) | (true, _, CloseAction::Hide) => 1,
        _ => {
            let (instruction, normal, normal_note) = if close {
                (T::AskCloseTitle, T::AskCloseExit, T::AskCloseExitNote)
            } else {
                (
                    T::AskMinimizeTitle,
                    T::AskMinimizeNormal,
                    T::AskMinimizeNormalNote,
                )
            };
            // Solo se menciona el atajo si esta instancia lo tiene registrado.
            let note = if hotkey_ok {
                trf(T::AskHideNote, &[&hotkey])
            } else {
                tr(T::AskHideNoteTrayOnly).to_string()
            };
            let hide = format!("{}\n{}", tr(T::AskHide), note);
            let normal = format!("{}\n{}", tr(normal), tr(normal_note));
            let Some((choice, remember)) = win::choose(
                hwnd,
                tr(instruction),
                tr(T::AskContent),
                [&normal, &hide],
                tr(T::AskRemember),
            ) else {
                return true; // cancelado: no se hace nada
            };
            if remember {
                let saved = crate::settings::update(&path, |s| {
                    if close {
                        s.close = [CloseAction::Exit, CloseAction::Hide][choice];
                    } else {
                        s.minimize = [MinimizeAction::Minimize, MinimizeAction::Hide][choice];
                    }
                });
                if let Err(e) = saved {
                    notify(hwnd, Some(trf(T::ErrSaveFailed, &[&path.display(), &e])));
                }
            }
            choice
        }
    };
    if choice == 1 {
        with_app(|app| app.set_visible(false));
        return true;
    }
    if close {
        // Cerrar de verdad: el mismo camino que «Salir» (guarda y libera el perfil).
        // SAFETY: ventana propia; se destruye fuera de cualquier préstamo del estado.
        unsafe { DestroyWindow(hwnd) };
        return true;
    }
    false
}
