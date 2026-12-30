//! Ventana «Overall settings» de las entradas: todas las teclas, botones y sentidos de la rueda
//! de la instancia en una lista con desplazamiento, con lo que antes ocupaba el menú *Entradas*
//! (que con muchas teclas no cabía en la pantalla).
//!
//! Se abre desde *Entradas* y desde la ventana de configuración. Usa las mismas órdenes que los
//! menús; los cambios se aplican al momento. Al asignar una tecla, la ventana sigue abierta: la
//! pulsación llega por el hilo de captura y el formulario ignora el teclado mientras tanto.

use super::form::{self, spec, Event, Kind};
use super::*;
use crate::mouse::RAW_INPUT_BUTTONS;

const ID_COUNT: usize = 1000;
const ID_ADD_KEY: usize = 1001;
const ID_MOUSE: usize = 1002;
const ID_ADD_MOUSE: usize = 1003;
const ID_CHANGE: usize = 1004;
const ID_TAB: usize = 1005;
const ID_REMOVE: usize = 1006;
const ID_RESET: usize = 1007;
const ID_STATUS: usize = 1008;

/// Botones y sentidos de la rueda que se pueden añadir, con la orden de menú de cada uno.
fn mouse_inputs() -> Vec<(u32, KeyId)> {
    (1..=RAW_INPUT_BUTTONS)
        .filter_map(|n| Some((CMD_ADD_MOUSE_BASE + u32::from(n), KeyId::mouse_button(n)?)))
        .chain(
            Wheel::ALL
                .into_iter()
                .map(|w| (CMD_ADD_WHEEL_BASE + w as u32, KeyId::wheel(w))),
        )
        .collect()
}

fn keys() -> Vec<KeyId> {
    with_app(|app| app.config.keys.clone()).unwrap_or_default()
}

/// «1. KEY: Q»; con varias pestañas, también el nombre de la suya.
fn rows(cfg: &Config) -> Vec<String> {
    cfg.keys
        .iter()
        .enumerate()
        .map(|(i, &k)| {
            let row = format!("{}. {}", i + 1, win::input_description(k));
            match cfg.tab_of(k).and_then(|t| cfg.tabs.get(t)) {
                Some(tab) if cfg.tabs.len() >= 2 => format!("{row}  —  {}", tab.name),
                _ => row,
            }
        })
        .collect()
}

/// Entrada que queda seleccionada tras un cambio: la que se acaba de añadir o asignar; si no hay
/// ninguna nueva, la misma de antes; si se quitó, la que ocupa su lugar.
fn selection_after(before: &[KeyId], after: &[KeyId], selected: Option<usize>) -> Option<usize> {
    let last = after.len().checked_sub(1)?;
    let is_new = |k: &KeyId| !before.contains(k);
    // Con más de una nueva (restablecer) no hay una entrada concreta que señalar.
    if after.iter().filter(|k| is_new(k)).count() == 1 {
        return after.iter().position(is_new);
    }
    let i = selected?;
    let same = before
        .get(i)
        .and_then(|k| after.iter().position(|a| a == k));
    Some(same.unwrap_or(i.min(last)))
}

/// Pone todos los controles según el estado real.
fn refresh(ctx: &mut form::Ctx, selected: Option<usize>) {
    let Some((cfg, binding, capture)) = with_app(|app| {
        (
            app.config.clone(),
            app.binding.is_some(),
            app.capture.is_some(),
        )
    }) else {
        return;
    };
    ctx.set_list(&rows(&cfg));
    ctx.select(selected);
    ctx.set_text(ID_COUNT, &trf(T::EntCount, &[&cfg.keys.len(), &MAX_KEYS]));
    let status = if binding { tr(T::BindPrompt) } else { "" };
    ctx.set_text(ID_STATUS, status);

    let idle = !binding;
    let room = idle && cfg.keys.len() < MAX_KEYS;
    ctx.enable(ID_ADD_KEY, room && capture);
    ctx.enable(ID_MOUSE, idle);
    ctx.enable(ID_ADD_MOUSE, room);
    ctx.enable(ID_RESET, idle);

    let key = selected.and_then(|i| cfg.keys.get(i).copied());
    // Un botón o la rueda no se «cambia» por una tecla: se quita y se añade otro.
    ctx.enable(
        ID_CHANGE,
        idle && capture && key.is_some_and(|k| k.is_keyboard()),
    );
    ctx.enable(ID_REMOVE, idle && key.is_some());
    let names: Vec<String> = cfg.tabs.iter().map(|t| t.name.clone()).collect();
    let tab = key.and_then(|k| cfg.tab_of(k)).unwrap_or(usize::MAX);
    ctx.fill_combo(ID_TAB, &names, tab);
    ctx.enable(ID_TAB, idle && key.is_some() && names.len() >= 2);
}

/// Ejecuta una orden de menú y actualiza la ventana.
fn run_command(ctx: &mut form::Ctx, cmd: u32) {
    let (before, selected) = (keys(), ctx.selected());
    let notice = with_app(|app| app.command(cmd)).flatten();
    refresh(ctx, selection_after(&before, &keys(), selected));
    notify(ctx.hwnd, notice);
}

/// Empieza a esperar una tecla (añadir o cambiar). El resultado llega como `Event::Bound`.
fn begin_bind(ctx: &mut form::Ctx, cmd: u32) {
    ctx.capture_keyboard();
    run_command(ctx, cmd);
    if with_app(|app| app.binding.is_none()).unwrap_or(true) {
        ctx.release_keyboard(); // no se pudo empezar (captura inactiva)
    }
}

/// Termina una asignación de tecla pendiente sin cambiar nada.
fn cancel_bind() {
    with_app(|app| {
        if app.binding.is_some() {
            app.command(CMD_CANCEL_BIND);
        }
    });
}

/// Abre la ventana (modal respecto a `owner`: la ventana del contador o la de configuración).
pub(super) fn open(owner: HWND) {
    cancel_bind();
    let x = 330;
    let w = 218;
    let specs = vec![
        spec(Kind::Bold, tr(T::EntAdd), (x, 12, w, 18), 1100),
        spec(Kind::Button, tr(T::MenuAddKey), (x, 32, w, 26), ID_ADD_KEY),
        spec(Kind::Combo, "", (x, 66, w, 260), ID_MOUSE),
        spec(
            Kind::Button,
            tr(T::EntAddMouse),
            (x, 94, w, 26),
            ID_ADD_MOUSE,
        ),
        spec(Kind::Bold, tr(T::EntSelected), (x, 138, w, 18), 1101),
        spec(
            Kind::Button,
            tr(T::MenuChangeKey),
            (x, 158, w, 26),
            ID_CHANGE,
        ),
        spec(Kind::Button, tr(T::MenuRemove), (x, 190, w, 26), ID_REMOVE),
        spec(Kind::Label, tr(T::EntTab), (x, 226, w, 18), 1102),
        spec(Kind::Combo, "", (x, 246, w, 260), ID_TAB),
        spec(Kind::Bold, "", (x, 290, w, 36), ID_STATUS),
        spec(Kind::Label, "", (12, 402, 306, 18), ID_COUNT),
        spec(Kind::Button, tr(T::EntReset), (12, 426, 240, 28), ID_RESET),
    ];
    // Entradas y selección al empezar a asignar una tecla.
    let mut pending: (Vec<KeyId>, Option<usize>) = (Vec::new(), None);
    form::run(
        owner,
        tr(T::EntTitle),
        (560, 464),
        (12, 12, 306, 386),
        specs,
        move |ctx, event| match event {
            Event::Init => {
                let names: Vec<String> = mouse_inputs()
                    .iter()
                    .map(|(_, k)| k.mouse_description().unwrap_or_default())
                    .collect();
                ctx.fill_combo(ID_MOUSE, &names, 0);
                refresh(ctx, (!keys().is_empty()).then_some(0));
            }
            Event::Select(i) => refresh(ctx, i),
            Event::Click(ID_ADD_KEY) => {
                pending = (keys(), ctx.selected());
                begin_bind(ctx, CMD_ADD_KEY);
            }
            Event::Click(ID_CHANGE) => {
                if let Some(i) = ctx.selected() {
                    pending = (keys(), Some(i));
                    begin_bind(ctx, CMD_KEY_CHANGE_BASE + i as u32);
                }
            }
            Event::Bound(notice) => {
                refresh(ctx, selection_after(&pending.0, &keys(), pending.1));
                notify(ctx.hwnd, notice);
            }
            Event::Click(ID_ADD_MOUSE) => {
                let choice = ctx.combo_selected(ID_MOUSE);
                if let Some((cmd, _)) = choice.and_then(|i| mouse_inputs().into_iter().nth(i)) {
                    run_command(ctx, cmd);
                }
            }
            Event::Click(ID_REMOVE) => {
                if let Some(i) = ctx.selected() {
                    run_command(ctx, CMD_KEY_REMOVE_BASE + i as u32);
                }
            }
            Event::Pick(ID_TAB, t) => {
                if let Some(i) = ctx.selected() {
                    let n = i * crate::tabs::MAX_TABS + t;
                    run_command(ctx, CMD_MOVE_TO_TAB_BASE + n as u32);
                }
            }
            Event::Click(ID_RESET) => {
                // Quita todas las entradas de golpe: aquí se pide confirmación.
                let answer = win::ask(
                    ctx.hwnd,
                    tr(T::EntResetConfirm),
                    MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
                );
                if answer == IDYES {
                    run_command(ctx, CMD_RESET_KEYS);
                }
            }
            _ => {}
        },
    );
    cancel_bind(); // cerrada mientras esperaba una tecla
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(code: u16) -> KeyId {
        KeyId::from_code(code).unwrap()
    }

    #[test]
    fn selection_follows_the_change() {
        let (a, b, c, d) = (k(0x10), k(0x11), k(0x12), k(0x13));
        // Añadida: se selecciona la nueva.
        assert_eq!(selection_after(&[a, b], &[a, b, c], Some(0)), Some(2));
        // Cambiada: la misma posición, con la tecla nueva.
        assert_eq!(selection_after(&[a, b, c], &[a, d, c], Some(1)), Some(1));
        // Movida a otra pestaña: se sigue a la entrada.
        assert_eq!(selection_after(&[a, b, c], &[b, c, a], Some(0)), Some(2));
        // Quitada: la que ocupa su lugar, o la última.
        assert_eq!(selection_after(&[a, b, c], &[a, c], Some(1)), Some(1));
        assert_eq!(selection_after(&[a, b, c], &[a, b], Some(2)), Some(1));
        assert_eq!(selection_after(&[a], &[], Some(0)), None);
        // Sin cambios (tecla repetida o Esc): igual que antes.
        assert_eq!(selection_after(&[a, b], &[a, b], Some(1)), Some(1));
        assert_eq!(selection_after(&[a, b], &[a, b], None), None);
    }

    #[test]
    fn every_mouse_input_has_its_menu_command() {
        let all = mouse_inputs();
        assert_eq!(all.len(), usize::from(RAW_INPUT_BUTTONS) + Wheel::ALL.len());
        assert!(all.iter().all(|(_, k)| k.mouse_description().is_some()));
        assert_eq!(all[0].0, CMD_ADD_MOUSE_BASE + 1);
        assert_eq!(
            all[usize::from(RAW_INPUT_BUTTONS)].0,
            CMD_ADD_WHEEL_BASE + 1
        );
    }
}
