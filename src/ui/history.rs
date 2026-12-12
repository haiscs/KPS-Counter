//! Ventana «Historial»: gráficas de la memoria del perfil (evolución del récord, pulsaciones por
//! día, pruebas de tapping) y exportación a CSV (sesiones, totales por tecla, tapping).
//!
//! Ventana modal con controles nativos (lista desplegable y botones) y la gráfica dibujada con
//! GDI en su propio `WM_PAINT`. Los datos son una copia tomada al abrirla (memoria del perfil +
//! la sesión en curso); no modifica nada.

use super::*;
use crate::history;
use crate::preset::Memory;
use std::cell::Cell;
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, GetSysColor,
    LineTo, MoveToEx, Rectangle, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, COLOR_BTNFACE, COLOR_GRAYTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
    FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HDC, HFONT, OUT_DEFAULT_PRECIS, PS_SOLID,
    TRANSPARENT,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetSaveFileNameW, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;

const CLASS_NAME: &str = "KPSCounterHistory";
const WIDTH: i32 = 640;
const HEIGHT: i32 = 440;
const ID_CLOSE: usize = 2;
const ID_KIND: usize = 10;
const ID_CSV_SESSIONS: usize = 11;
const ID_CSV_KEYS: usize = 12;
const ID_CSV_TAPS: usize = 13;
/// Zona de la gráfica (a 96 ppp).
const GRAPH: (i32, i32, i32, i32) = (14, 70, 612, 300);

struct State {
    memory: Memory,
    labels: Vec<(KeyId, String)>,
    preset: String,
    accent: u32,
    kind: usize,
    utc_offset: i64,
    dpi: i32,
    fonts: (HFONT, HFONT),
    done: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static OPEN: Cell<HWND> = const { Cell::new(null_mut()) };
}

/// Diferencia entre la hora local y la UTC (segundos), para agrupar por día local.
fn utc_offset() -> i64 {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    let (mut l, mut u): (SYSTEMTIME, SYSTEMTIME) = unsafe { (zeroed(), zeroed()) };
    // SAFETY: estructuras locales.
    unsafe {
        GetSystemTime(&mut u);
        GetLocalTime(&mut l);
    }
    let secs = |t: &SYSTEMTIME| i64::from(t.wHour) * 3600 + i64::from(t.wMinute) * 60;
    let mut day = i64::from(l.wDay) - i64::from(u.wDay);
    // Cambio de mes entre las dos fechas: la diferencia real es de un día como mucho.
    if day > 1 {
        day = -1;
    } else if day < -1 {
        day = 1;
    }
    let off = day * 86_400 + secs(&l) - secs(&u);
    // Las zonas horarias van en cuartos de hora.
    (off as f64 / 900.0).round() as i64 * 900
}

pub(super) fn open(owner: HWND) {
    let existing = OPEN.with(Cell::get);
    if !existing.is_null() {
        // SAFETY: ventana propia todavía abierta.
        unsafe { SetForegroundWindow(existing) };
        return;
    }
    let Some((memory, labels, preset, accent)) = with_app(|app| {
        let now = preset::now_unix();
        let session = app.shared.session_ledger();
        let memory = app.active.run.memory_with(&app.config, &session, now);
        let labels = memory
            .per_key
            .iter()
            .map(|&(k, _)| (k, win::input_description(k)))
            .collect();
        (
            memory,
            labels,
            app.active.name.clone(),
            app.config.accent_color,
        )
    }) else {
        return;
    };
    let class = wide(CLASS_NAME);
    let title = wide(&format!(
        "{} — {}",
        win::APP_NAME,
        trf(T::HistTitle, &[&preset])
    ));
    // SAFETY: registro de clase, creación de ventanas y bucle modal con estructuras y cadenas
    // válidas durante las llamadas, en el hilo de la interfaz.
    unsafe {
        let hinstance = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as usize as HBRUSH,
            lpszClassName: class.as_ptr(),
            hIcon: tray::app_icon(32).unwrap_or(null_mut()),
            ..zeroed()
        };
        if RegisterClassExW(&wc) == 0 && GetLastError() != 1410 {
            return;
        }
        let dpi = GetDpiForWindow(owner).max(96) as i32;
        let s = |v: i32| v * dpi / 96;
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
        let mut wr = RECT {
            left: 0,
            top: 0,
            right: s(WIDTH),
            bottom: s(HEIGHT),
        };
        AdjustWindowRectEx(&mut wr, style, 0, WS_EX_DLGMODALFRAME);
        let (w, h) = (wr.right - wr.left, wr.bottom - wr.top);
        let mut r: RECT = zeroed();
        GetWindowRect(owner, &mut r);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut mi);
        let work = mi.rcWork;
        let x = ((r.left + r.right) / 2 - w / 2).clamp(work.left, (work.right - w).max(work.left));
        let y = ((r.top + r.bottom) / 2 - h / 2).clamp(work.top, (work.bottom - h).max(work.top));
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            class.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            owner,
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let face = wide("Segoe UI");
        let font = |px: i32, weight: u32| -> HFONT {
            CreateFontW(
                -s(px),
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH as u32) | (FF_DONTCARE as u32),
                face.as_ptr(),
            )
        };
        let fonts = (font(12, FW_NORMAL), font(13, FW_SEMIBOLD));
        let make = |cls: &str, text: &str, style: u32, rect: (i32, i32, i32, i32), id: usize| {
            let (c, t) = (wide(cls), wide(text));
            let hw = CreateWindowExW(
                0,
                c.as_ptr(),
                t.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                s(rect.0),
                s(rect.1),
                s(rect.2),
                s(rect.3),
                hwnd,
                id as HMENU,
                hinstance,
                null(),
            );
            SendMessageW(hw, WM_SETFONT, fonts.0 as usize, 1);
            hw
        };
        make("STATIC", tr(T::HistGraph), 0, (14, 16, 60, 20), usize::MAX);
        let kind = make(
            "COMBOBOX",
            "",
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            (76, 12, 260, 200),
            ID_KIND,
        );
        for item in [T::HistRecord, T::HistPerDay, T::HistTaps] {
            let w = wide(tr(item));
            SendMessageW(kind, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
        }
        SendMessageW(kind, CB_SETCURSEL, 0, 0);
        let bottom = HEIGHT - 40;
        make(
            "STATIC",
            tr(T::HistExport),
            0,
            (14, bottom + 6, 84, 20),
            usize::MAX,
        );
        make(
            "BUTTON",
            tr(T::HistCsvSessions),
            WS_TABSTOP,
            (100, bottom, 120, 28),
            ID_CSV_SESSIONS,
        );
        make(
            "BUTTON",
            tr(T::HistCsvKeys),
            WS_TABSTOP,
            (226, bottom, 120, 28),
            ID_CSV_KEYS,
        );
        make(
            "BUTTON",
            tr(T::HistCsvTaps),
            WS_TABSTOP,
            (352, bottom, 120, 28),
            ID_CSV_TAPS,
        );
        make(
            "BUTTON",
            tr(T::SetClose),
            WS_TABSTOP,
            (WIDTH - 110, bottom, 96, 28),
            ID_CLOSE,
        );
        STATE.with(|st| {
            *st.borrow_mut() = Some(State {
                memory,
                labels,
                preset,
                accent,
                kind: 0,
                utc_offset: utc_offset(),
                dpi,
                fonts,
                done: false,
            })
        });
        OPEN.with(|o| o.set(hwnd));
        EnableWindow(owner, 0);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        let mut msg: MSG = zeroed();
        while !STATE.with(|st| st.borrow().as_ref().map_or(true, |s| s.done)) {
            let r = GetMessageW(&mut msg, null_mut(), 0, 0);
            if r == 0 {
                PostQuitMessage(msg.wParam as i32);
                break;
            }
            if r == -1 {
                break;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        EnableWindow(owner, 1);
        DestroyWindow(hwnd);
        SetForegroundWindow(owner);
        OPEN.with(|o| o.set(null_mut()));
        if let Some(state) = STATE.with(|st| st.borrow_mut().take()) {
            DeleteObject(state.fonts.0);
            DeleteObject(state.fonts.1);
        }
    }
}

/// Serie de una gráfica: valores, etiqueta del primer y último punto y unidad.
struct Series {
    values: Vec<f64>,
    second: Vec<f64>,
    first_label: String,
    last_label: String,
    bars: bool,
    summary: String,
    empty: bool,
}

fn date_of(secs: i64, offset: i64) -> String {
    history::day_label((secs + offset).div_euclid(86_400))
}

fn series(s: &State) -> Series {
    let m = &s.memory;
    match s.kind {
        0 => {
            let p = history::record_progression(&m.history);
            Series {
                values: p.iter().map(|&(_, v)| f64::from(v)).collect(),
                second: Vec::new(),
                first_label: p
                    .first()
                    .map(|&(t, _)| date_of(t, s.utc_offset))
                    .unwrap_or_default(),
                last_label: p
                    .last()
                    .map(|&(t, _)| date_of(t, s.utc_offset))
                    .unwrap_or_default(),
                bars: false,
                summary: trf(T::HistRecordSummary, &[&m.max_kps, &m.history.len()]),
                empty: p.is_empty(),
            }
        }
        1 => {
            let d = history::presses_per_day(&m.history, s.utc_offset);
            let best = d.iter().map(|&(_, n)| n).max().unwrap_or(0);
            Series {
                values: d.iter().map(|&(_, n)| n as f64).collect(),
                second: Vec::new(),
                first_label: d
                    .first()
                    .map(|&(day, _)| history::day_label(day))
                    .unwrap_or_default(),
                last_label: d
                    .last()
                    .map(|&(day, _)| history::day_label(day))
                    .unwrap_or_default(),
                bars: true,
                summary: trf(T::HistPerDaySummary, &[&d.len(), &best, &m.total_presses]),
                empty: d.is_empty(),
            }
        }
        _ => {
            let t = &m.taps;
            let best = t.iter().map(|r| r.avg_kps()).fold(0.0, f64::max);
            Series {
                values: t.iter().map(|r| r.avg_kps()).collect(),
                second: t.iter().map(|r| f64::from(r.max_kps)).collect(),
                first_label: t
                    .first()
                    .map(|r| date_of(r.at, s.utc_offset))
                    .unwrap_or_default(),
                last_label: t
                    .last()
                    .map(|r| date_of(r.at, s.utc_offset))
                    .unwrap_or_default(),
                bars: false,
                summary: trf(T::HistTapsSummary, &[&t.len(), &format!("{best:.2}")]),
                empty: t.is_empty(),
            }
        }
    }
}

/// Valor «redondo» para la escala (1, 2, 5 × 10ⁿ) mayor o igual que `v`.
fn nice_max(v: f64) -> f64 {
    if v <= 0.0 {
        return 5.0;
    }
    let p = 10f64.powf(v.log10().floor());
    for k in [1.0, 2.0, 5.0, 10.0] {
        if k * p >= v {
            return k * p;
        }
    }
    10.0 * p
}

fn text(dc: HDC, font: HFONT, color: u32, r: RECT, flags: u32, s: &str) {
    let w = wide_no_nul(s);
    let mut r = r;
    // SAFETY: DC válido; se restaura la fuente.
    unsafe {
        let old = SelectObject(dc, font);
        SetTextColor(dc, color);
        DrawTextW(dc, w.as_ptr(), w.len() as i32, &mut r, flags);
        SelectObject(dc, old);
    }
}

fn paint(dc: HDC, s: &State) {
    let sc = |v: i32| v * s.dpi / 96;
    let data = series(s);
    // SAFETY: colores del sistema; DC válido.
    let (fg, grey, window) = unsafe {
        (
            GetSysColor(COLOR_WINDOWTEXT),
            GetSysColor(COLOR_GRAYTEXT),
            GetSysColor(COLOR_WINDOW),
        )
    };
    let accent = render::colorref(s.accent);
    // Resumen.
    text(
        dc,
        s.fonts.1,
        fg,
        RECT {
            left: sc(14),
            top: sc(42),
            right: sc(WIDTH - 14),
            bottom: sc(64),
        },
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        &data.summary,
    );
    let area = RECT {
        left: sc(GRAPH.0),
        top: sc(GRAPH.1),
        right: sc(GRAPH.0 + GRAPH.2),
        bottom: sc(GRAPH.1 + GRAPH.3),
    };
    // SAFETY: objetos GDI propios, liberados al terminar; DC válido.
    unsafe {
        let bg = CreateSolidBrush(window);
        FillRect(dc, &area, bg);
        DeleteObject(bg);
        let frame = CreatePen(PS_SOLID, 1, grey);
        let old_pen = SelectObject(dc, frame);
        let old_brush = SelectObject(dc, windows_sys::Win32::Graphics::Gdi::GetStockObject(5)); // NULL_BRUSH
        Rectangle(dc, area.left, area.top, area.right, area.bottom);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(frame);
        SetBkMode(dc, TRANSPARENT as i32);
    }
    if data.empty {
        text(
            dc,
            s.fonts.0,
            grey,
            area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            tr(T::HistEmpty),
        );
        return;
    }
    let top = data
        .values
        .iter()
        .chain(data.second.iter())
        .copied()
        .fold(0.0, f64::max);
    let max = nice_max(top);
    let plot = RECT {
        left: area.left + sc(56),
        top: area.top + sc(12),
        right: area.right - sc(14),
        bottom: area.bottom - sc(26),
    };
    // Escala vertical: 0, mitad y máximo, con líneas guía.
    for (j, frac) in [0.0, 0.5, 1.0].iter().enumerate() {
        let y = plot.bottom - ((plot.bottom - plot.top) as f64 * frac) as i32;
        let value = max * frac;
        let label = if max >= 10.0 {
            format!("{value:.0}")
        } else {
            format!("{value:.1}")
        };
        text(
            dc,
            s.fonts.0,
            grey,
            RECT {
                left: area.left + sc(4),
                top: y - sc(9),
                right: plot.left - sc(6),
                bottom: y + sc(9),
            },
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
            &label,
        );
        if j > 0 {
            // SAFETY: lápiz propio liberado al terminar.
            unsafe {
                let pen = CreatePen(2 /* PS_DOT */, 1, grey);
                let old = SelectObject(dc, pen);
                MoveToEx(dc, plot.left, y, null_mut());
                LineTo(dc, plot.right, y);
                SelectObject(dc, old);
                DeleteObject(pen);
            }
        }
    }
    // Fechas del primer y el último punto.
    let label_rect = RECT {
        left: plot.left,
        top: plot.bottom + sc(4),
        right: plot.right,
        bottom: area.bottom - sc(2),
    };
    text(
        dc,
        s.fonts.0,
        grey,
        label_rect,
        DT_LEFT | DT_SINGLELINE,
        &data.first_label,
    );
    if data.values.len() > 1 {
        text(
            dc,
            s.fonts.0,
            grey,
            label_rect,
            DT_RIGHT | DT_SINGLELINE,
            &data.last_label,
        );
    }
    let n = data.values.len();
    let (pw, ph) = (
        (plot.right - plot.left) as f64,
        (plot.bottom - plot.top) as f64,
    );
    let y_of = |v: f64| plot.bottom - (v / max * ph).round() as i32;
    if data.bars {
        let slot = pw / n as f64;
        let bar = (slot * 0.7).max(1.0);
        // SAFETY: pincel propio liberado al terminar.
        unsafe {
            let brush = CreateSolidBrush(accent);
            for (i, &v) in data.values.iter().enumerate() {
                let x = plot.left as f64 + slot * i as f64 + (slot - bar) / 2.0;
                let r = RECT {
                    left: x as i32,
                    top: y_of(v),
                    right: ((x + bar) as i32).max(x as i32 + 1),
                    bottom: plot.bottom,
                };
                FillRect(dc, &r, brush);
            }
            DeleteObject(brush);
        }
        return;
    }
    let x_of = |i: usize| {
        if n <= 1 {
            plot.left + (plot.right - plot.left) / 2
        } else {
            plot.left + (pw * i as f64 / (n - 1) as f64).round() as i32
        }
    };
    let line = |values: &[f64], color: u32, width: i32| {
        // SAFETY: lápiz propio liberado al terminar.
        unsafe {
            let pen = CreatePen(PS_SOLID, width, color);
            let old = SelectObject(dc, pen);
            for (i, &v) in values.iter().enumerate() {
                if i == 0 {
                    MoveToEx(dc, x_of(i), y_of(v), null_mut());
                } else {
                    LineTo(dc, x_of(i), y_of(v));
                }
            }
            if values.len() == 1 {
                // Un solo punto: una marca corta para que se vea.
                LineTo(dc, x_of(0) + 1, y_of(values[0]));
            }
            SelectObject(dc, old);
            DeleteObject(pen);
        }
    };
    if !data.second.is_empty() {
        line(&data.second, grey, sc(1));
    }
    line(&data.values, accent, sc(2));
    if !data.second.is_empty() {
        // Leyenda: KPS medio (acento) y máximo (gris).
        text(
            dc,
            s.fonts.0,
            fg,
            RECT {
                left: plot.left,
                top: area.top + sc(2),
                right: plot.right,
                bottom: area.top + sc(16),
            },
            DT_RIGHT | DT_SINGLELINE,
            tr(T::HistTapsLegend),
        );
    }
    let _ = fg;
}

/// Pide dónde guardar y escribe el CSV. Devuelve el aviso para el usuario.
fn export(hwnd: HWND, which: usize) -> Option<String> {
    let (content, suffix) = STATE.with(|st| {
        let st = st.borrow();
        let s = st.as_ref()?;
        let labels = &s.labels;
        let label = |k: KeyId| {
            labels
                .iter()
                .find(|(key, _)| *key == k)
                .map_or_else(|| k.id_string(), |(_, l)| l.clone())
        };
        Some(match which {
            ID_CSV_SESSIONS => (history::sessions_csv(&s.memory), "sessions"),
            ID_CSV_KEYS => (history::keys_csv(&s.memory, label), "keys"),
            _ => (history::taps_csv(&s.memory), "tapping"),
        })
        .map(|(c, x)| {
            (
                c,
                format!("{}-{x}.csv", crate::assets::safe_name(&s.preset)),
            )
        })
    })?;
    let mut file = [0u16; 1024];
    let initial = wide_no_nul(&suffix);
    file[..initial.len().min(1000)].copy_from_slice(&initial[..initial.len().min(1000)]);
    let filter: Vec<u16> = "CSV (*.csv)\0*.csv\0\0".encode_utf16().collect();
    let ext = wide("csv");
    // SAFETY: estructura inicializada; búferes vivos durante la llamada modal.
    let ok = unsafe {
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = hwnd;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrDefExt = ext.as_ptr();
        ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST;
        GetSaveFileNameW(&mut ofn) != 0
    };
    if !ok {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    let path = PathBuf::from(String::from_utf16_lossy(&file[..len]));
    // BOM UTF-8: Excel abre bien los acentos.
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(content.as_bytes());
    Some(match std::fs::write(&path, bytes) {
        Ok(()) => trf(T::HistExported, &[&path.display()]),
        Err(e) => trf(T::HistExportError, &[&path.display(), &e]),
    })
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            if !dc.is_null() {
                STATE.with(|st| {
                    if let Ok(st) = st.try_borrow() {
                        if let Some(s) = st.as_ref() {
                            paint(dc, s);
                        }
                    }
                });
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_COMMAND => {
            let (id, code) = (wparam & 0xFFFF, (wparam >> 16) & 0xFFFF);
            match id {
                ID_CLOSE => STATE.with(|st| {
                    if let Some(s) = st.borrow_mut().as_mut() {
                        s.done = true;
                    }
                }),
                ID_KIND if code == 1 => {
                    let sel = SendMessageW(lparam as HWND, CB_GETCURSEL, 0, 0);
                    STATE.with(|st| {
                        if let Some(s) = st.borrow_mut().as_mut() {
                            s.kind = usize::try_from(sel).unwrap_or(0);
                        }
                    });
                    InvalidateRect(hwnd, null(), 1);
                }
                ID_CSV_SESSIONS | ID_CSV_KEYS | ID_CSV_TAPS if code == 0 => {
                    if let Some(notice) = export(hwnd, id) {
                        win::message_box(hwnd, &notice, MB_ICONINFORMATION);
                    }
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            STATE.with(|st| {
                if let Some(s) = st.borrow_mut().as_mut() {
                    s.done = true;
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_is_round() {
        assert_eq!(nice_max(0.0), 5.0);
        assert_eq!(nice_max(7.0), 10.0);
        assert_eq!(nice_max(12.0), 20.0);
        assert_eq!(nice_max(41.0), 50.0);
        assert_eq!(nice_max(100.0), 100.0);
    }
}
