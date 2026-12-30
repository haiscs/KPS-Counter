//! Pestañas: grupos de entradas dentro de una misma instancia.
//!
//! Representación: `Config::keys` y `Config::lines` siguen siendo la lista plana de **todas** las
//! entradas y su distribución en líneas (la única fuente de verdad para la captura, el motor, la
//! memoria y el JSON). Cada pestaña ([`TabDef`]) posee un tramo consecutivo de `lines` líneas.
//!
//! Todas las operaciones siguen el mismo patrón: se obtienen los «bloques» (pestaña → líneas →
//! entradas), se modifican y se reconstruye la lista plana con [`Config::set_blocks`], que
//! descarta líneas vacías y recalcula cuántas líneas tiene cada pestaña. Así una entrada nunca
//! puede duplicarse ni perderse al moverla, y la deduplicación de toda la instancia
//! ([`Config::normalize_tabs`]) protege también frente a un JSON editado a mano.
//!
//! Mover una entrada a otra pestaña no toca sus estadísticas: se guardan por entrada, así que su
//! recuento la acompaña.

use crate::config::{default_tab_name, Config, TabDef};
use crate::engine::MAX_KEYS;
use crate::keys::KeyId;
use crate::layout::{self, Place, Span};
use std::ops::Range;

/// Máximo de pestañas por instancia.
pub const MAX_TABS: usize = 32;
/// Longitud máxima del nombre de una pestaña (en caracteres).
pub const MAX_TAB_NAME: usize = 40;

/// Qué hacer con las entradas de una pestaña que se elimina.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveTab {
    /// Moverlas (con sus estadísticas) a la pestaña de ese índice (índice antes de eliminar).
    MoveTo(usize),
    /// Dejar de monitorizarlas. Su recuento sigue en la memoria del preset.
    DropEntries,
}

type Blocks = Vec<Vec<Vec<KeyId>>>;

fn clean_name(name: &str) -> String {
    name.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TAB_NAME)
        .collect()
}

impl Config {
    /// Pestaña → líneas → entradas. Tolerante con datos incoherentes: las líneas que sobren
    /// pasan a la última pestaña.
    pub fn blocks(&self) -> Blocks {
        let lines = layout::split(&self.keys, &self.lines);
        let mut blocks: Blocks = vec![Vec::new(); self.tabs.len().max(1)];
        let mut it = lines.into_iter();
        for (t, tab) in self.tabs.iter().enumerate() {
            for _ in 0..tab.lines {
                match it.next() {
                    Some(line) => blocks[t].push(line),
                    None => break,
                }
            }
        }
        let last = blocks.len() - 1;
        blocks[last].extend(it);
        blocks
    }

    /// Reconstruye la lista plana desde los bloques (descarta líneas vacías). Cada entrada
    /// conserva su columna ([`Config::columns`]) y su tamaño ([`Config::spans`]); ver
    /// [`layout::fit`]. Devuelve las entradas que hubo que recolocar en la primera celda libre de
    /// su línea (columna repetida o fuera del ancho máximo), para poder avisar.
    pub fn set_blocks(&mut self, blocks: Blocks) -> Vec<KeyId> {
        let (mut keys, mut lines) = (Vec::new(), Vec::new());
        let (mut columns, mut spans) = (Vec::new(), Vec::new());
        let mut moved = Vec::new();
        // Pestaña por pestaña: cada una es una cuadrícula aparte.
        for (t, block) in blocks.into_iter().enumerate() {
            let (items, sizes) = layout::join(block);
            let wanted: Vec<Option<usize>> = items.iter().map(|&k| self.column_of(k)).collect();
            let sized: Vec<Span> = items.iter().map(|&k| self.span_of(k)).collect();
            let (items, cols, relocated) = layout::fit(&items, &sizes, &wanted, &sized);
            moved.extend(relocated);
            let sized: Vec<Span> = items.iter().map(|&k| self.span_of(k)).collect();
            // Sin solapes entre líneas y con la cuadrícula en su origen.
            let sized = layout::cap_heights(&sizes, &cols, &sized);
            let tab = layout::to_lines(&items, &layout::places(&sizes, &cols, &sized));
            if let Some(def) = self.tabs.get_mut(t) {
                def.lines = tab.sizes.len();
            }
            columns.extend(tab.items.iter().copied().zip(tab.cols));
            spans.extend(
                tab.items
                    .iter()
                    .copied()
                    .zip(tab.spans)
                    .filter(|(_, s)| !s.is_default()),
            );
            keys.extend(tab.items);
            lines.extend(tab.sizes);
        }
        self.keys = keys;
        self.lines = lines;
        self.columns = columns;
        self.spans = spans;
        moved
    }

    /// Entradas de la pestaña `t` y el sitio de cada una en su cuadrícula.
    pub fn view_places(&self, t: usize) -> (Vec<KeyId>, Vec<Place>) {
        let (keys, lines) = self.view(t);
        let places = layout::places(&lines, &self.view_cols(t), &self.view_spans(t));
        (keys, places)
    }

    /// Sustituye las entradas de la pestaña `t` por `keys`, cada una en su sitio.
    fn put_view(&mut self, t: usize, keys: &[KeyId], places: &[Place]) {
        let new = layout::to_lines(keys, places);
        self.columns.retain(|(k, _)| !keys.contains(k));
        self.spans.retain(|(k, _)| !keys.contains(k));
        self.columns
            .extend(new.items.iter().copied().zip(new.cols.iter().copied()));
        self.spans
            .extend(new.items.iter().copied().zip(new.spans.iter().copied()));
        let mut blocks = self.blocks();
        blocks[t] = layout::split(&new.items, &new.sizes);
        self.set_blocks(blocks);
    }

    /// Quita una entrada de su pestaña; las demás se quedan donde están (solo desaparece su fila
    /// si se queda vacía). Devuelve el sitio que ocupaba.
    fn take_out(&mut self, key: KeyId) -> Option<Place> {
        let t = self.tab_of(key)?;
        let (mut keys, mut places) = self.view_places(t);
        let i = keys.iter().position(|&k| k == key)?;
        keys.remove(i);
        let place = places.remove(i);
        self.put_view(t, &keys, &places);
        self.columns.retain(|&(k, _)| k != key);
        self.spans.retain(|&(k, _)| k != key);
        Some(place)
    }

    /// Añade una entrada de tamaño `w` × `h` detrás de la última de la última línea de `t`.
    fn append(&mut self, t: usize, key: KeyId, w: i32, h: i32) {
        let (mut keys, mut places) = self.view_places(t);
        places.push(layout::after_last(&places, w, h));
        keys.push(key);
        self.put_view(t, &keys, &places);
    }

    /// Tamaño de una entrada (una casilla si no está estirada).
    pub fn span_of(&self, key: KeyId) -> Span {
        self.spans
            .iter()
            .find(|&&(k, _)| k == key)
            .map_or_else(Span::default, |&(_, s)| s.clamped())
    }

    /// Tamaños de las entradas de la pestaña `t`, en el orden de [`Config::view`].
    pub fn view_spans(&self, t: usize) -> Vec<Span> {
        self.view(t).0.iter().map(|&k| self.span_of(k)).collect()
    }

    /// Columna guardada de una entrada (`None` si no tiene: va tras la anterior de su línea).
    pub fn column_of(&self, key: KeyId) -> Option<usize> {
        self.columns
            .iter()
            .find(|&&(k, _)| k == key)
            .map(|&(_, c)| c)
    }

    /// Columnas de las entradas de la pestaña `t`, en el orden de [`Config::view`].
    pub fn view_cols(&self, t: usize) -> Vec<usize> {
        let (keys, lines) = self.view(t);
        let wanted: Vec<Option<usize>> = keys.iter().map(|&k| self.column_of(k)).collect();
        let spans: Vec<Span> = keys.iter().map(|&k| self.span_of(k)).collect();
        layout::fit(&keys, &lines, &wanted, &spans).1
    }

    /// Coherencia de pestañas y entradas: al menos una pestaña, ids únicos y no nulos, nombres
    /// válidos, ninguna entrada repetida en toda la instancia y como mucho [`MAX_KEYS`].
    pub fn normalize_tabs(&mut self) {
        if self.tabs.is_empty() {
            self.tabs.push(TabDef {
                id: 1,
                name: default_tab_name(1),
                lines: self.lines.len(),
            });
        }
        self.tabs.truncate(MAX_TABS);
        let mut used: Vec<u32> = Vec::new();
        for i in 0..self.tabs.len() {
            if self.tabs[i].id == 0 || used.contains(&self.tabs[i].id) {
                let taken: Vec<u32> = used
                    .iter()
                    .copied()
                    .chain(self.tabs.iter().map(|t| t.id))
                    .collect();
                self.tabs[i].id = new_tab_id(&taken);
            }
            used.push(self.tabs[i].id);
            let name = clean_name(&self.tabs[i].name);
            self.tabs[i].name = if name.is_empty() {
                default_tab_name(i + 1)
            } else {
                name
            };
        }
        let mut seen: Vec<KeyId> = Vec::with_capacity(self.keys.len());
        let blocks: Blocks = self
            .blocks()
            .into_iter()
            .map(|block| {
                block
                    .into_iter()
                    .map(|line| {
                        line.into_iter()
                            .filter(|key| {
                                let keep = !seen.contains(key) && seen.len() < MAX_KEYS;
                                if keep {
                                    seen.push(*key);
                                }
                                keep
                            })
                            .collect()
                    })
                    .collect()
            })
            .collect();
        self.set_blocks(blocks);
        self.active_tab = self.active_tab.min(self.tabs.len() - 1);
    }

    /// Índices (en `keys`) de las entradas de la pestaña `t`.
    pub fn tab_key_range(&self, t: usize) -> Range<usize> {
        let mut start_line = 0;
        for tab in self.tabs.iter().take(t) {
            start_line += tab.lines;
        }
        let lines = self.tabs.get(t).map_or(0, |tab| tab.lines);
        let start: usize = self.lines.iter().take(start_line).sum();
        let len: usize = self.lines.iter().skip(start_line).take(lines).sum();
        let start = start.min(self.keys.len());
        start..(start + len).min(self.keys.len())
    }

    /// Entradas y líneas de la pestaña `t` (la distribución que se dibuja y se reorganiza).
    pub fn view(&self, t: usize) -> (Vec<KeyId>, Vec<usize>) {
        let block = self.blocks().into_iter().nth(t).unwrap_or_default();
        let lines = block.iter().map(Vec::len).collect();
        (block.into_iter().flatten().collect(), lines)
    }

    /// Sustituye la distribución de la pestaña `t` (p. ej. tras arrastrar o estirar una entrada):
    /// el sitio de cada entrada, incluido su tamaño. `keys` debe contener las mismas entradas que
    /// tenía la pestaña y no puede haber solapes; si no, no se cambia nada.
    pub fn set_view(&mut self, t: usize, keys: &[KeyId], places: &[Place]) -> bool {
        let mut a = self.view(t).0;
        let mut b = keys.to_vec();
        a.sort_unstable();
        b.sort_unstable();
        let new = layout::to_lines(keys, places);
        if a != b
            || places.len() != keys.len()
            || !layout::is_valid(&new.sizes, &new.cols, &new.spans)
        {
            return false;
        }
        self.put_view(t, keys, places);
        true
    }

    /// Pestaña de cada entrada de `keys` (id estable), en el mismo orden.
    pub fn key_tab_ids(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.keys.len());
        for (t, tab) in self.tabs.iter().enumerate() {
            out.extend(std::iter::repeat(tab.id).take(self.tab_key_range(t).len()));
        }
        out
    }

    /// Pulsaciones de cada pestaña (id, suma de sus entradas) a partir de totales por entrada.
    pub fn tab_presses(&self, per_key: &[(KeyId, u64)]) -> Vec<(u32, u64)> {
        (0..self.tabs.len())
            .map(|t| {
                let range = self.tab_key_range(t);
                let sum = self.keys[range]
                    .iter()
                    .map(|k| per_key.iter().find(|(x, _)| x == k).map_or(0, |&(_, n)| n))
                    .sum();
                (self.tabs[t].id, sum)
            })
            .collect()
    }

    /// Índice de la pestaña que contiene `key`.
    pub fn tab_of(&self, key: KeyId) -> Option<usize> {
        let i = self.keys.iter().position(|&k| k == key)?;
        (0..self.tabs.len()).find(|&t| self.tab_key_range(t).contains(&i))
    }

    /// Añade una entrada al final de la pestaña activa. `false` si ya está en **cualquier**
    /// pestaña de la instancia o se alcanzó el máximo.
    pub fn add_input(&mut self, key: KeyId) -> bool {
        let t = self.active_tab;
        self.add_input_to(t, key)
    }

    /// Añade una entrada al final de la última línea de la pestaña `t`, en la columna siguiente
    /// a la última usada de esa línea (ninguna otra entrada cambia de sitio).
    pub fn add_input_to(&mut self, t: usize, key: KeyId) -> bool {
        if self.keys.contains(&key) || self.keys.len() >= MAX_KEYS || t >= self.tabs.len() {
            return false;
        }
        let unit = layout::UNIT as i32;
        self.append(t, key, unit, unit);
        true
    }

    /// Añade una entrada a la pestaña activa en la posición (`x`, `y`) elegida, en cuartos (ver
    /// [`Place`]). Si pisaría a otra o queda fuera de la cuadrícula se añade al final, como
    /// [`Config::add_input`]. Ninguna otra entrada cambia de sitio.
    pub fn add_input_at(&mut self, key: KeyId, x: i32, y: i32) -> bool {
        let t = self.active_tab;
        if self.keys.contains(&key) || self.keys.len() >= MAX_KEYS || t >= self.tabs.len() {
            return false;
        }
        let (mut keys, mut places) = self.view_places(t);
        let new = Place::cell(x, y);
        let bottom = places.iter().map(Place::bottom).max().unwrap_or(0);
        let fits = x >= 0
            && new.right() <= layout::MAX_COLUMNS as i32
            && (0..=bottom).contains(&y)
            && !places.iter().any(|p| p.overlaps(&new));
        if !fits {
            return self.add_input(key);
        }
        keys.push(key);
        places.push(new);
        self.put_view(t, &keys, &places);
        true
    }

    /// Elimina la entrada `index` de `keys` (si su línea queda vacía, desaparece).
    pub fn remove_input(&mut self, index: usize) -> bool {
        match self.keys.get(index).copied() {
            Some(key) => self.remove_key(key),
            None => false,
        }
    }

    pub fn remove_key(&mut self, key: KeyId) -> bool {
        self.take_out(key).is_some()
    }

    /// Mueve una entrada a la pestaña `dst` (al final de su última línea). Es un traslado: la
    /// entrada deja de estar en la pestaña de origen y conserva sus estadísticas.
    pub fn move_key_to_tab(&mut self, key: KeyId, dst: usize) -> bool {
        if dst >= self.tabs.len() || self.tab_of(key) == Some(dst) {
            return false;
        }
        // En la pestaña de destino va tras la última entrada, no en su sitio anterior (que podría
        // estar ocupado).
        let Some(place) = self.take_out(key) else {
            return false;
        };
        self.append(dst, key, place.w, place.h);
        true
    }

    /// Crea una pestaña vacía al final. Devuelve su índice, o `None` si ya hay [`MAX_TABS`].
    ///
    /// `reserved` son ids que ya no tienen pestaña pero conservan datos (récord, historial o
    /// máximos de la sesión de una pestaña eliminada): la nueva no los reutiliza, para no
    /// heredar nada de otra.
    pub fn add_tab(&mut self, name: &str, reserved: &[u32]) -> Option<usize> {
        if self.tabs.len() >= MAX_TABS {
            return None;
        }
        let used: Vec<u32> = self
            .tabs
            .iter()
            .map(|t| t.id)
            .chain(reserved.iter().copied())
            .collect();
        let id = new_tab_id(&used);
        let name = clean_name(name);
        let name = if name.is_empty() {
            default_tab_name(self.tabs.len() + 1)
        } else {
            name
        };
        self.tabs.push(TabDef { id, name, lines: 0 });
        Some(self.tabs.len() - 1)
    }

    pub fn rename_tab(&mut self, t: usize, name: &str) -> bool {
        let name = clean_name(name);
        match self.tabs.get_mut(t) {
            Some(tab) if !name.is_empty() => {
                tab.name = name;
                true
            }
            _ => false,
        }
    }

    /// Elimina la pestaña `t` (nunca la última que queda).
    pub fn remove_tab(&mut self, t: usize, what: RemoveTab) -> bool {
        if t >= self.tabs.len() || self.tabs.len() == 1 {
            return false;
        }
        if let RemoveTab::MoveTo(dst) = what {
            if dst == t || dst >= self.tabs.len() {
                return false;
            }
        }
        if let RemoveTab::MoveTo(dst) = what {
            // Debajo de las que ya hay, con la misma disposición entre ellas.
            let (moved, from) = self.view_places(t);
            let (mut keys, mut places) = self.view_places(dst);
            let bottom = places.iter().map(Place::bottom).max().unwrap_or(0);
            keys.extend(moved);
            places.extend(from.iter().map(|p| Place {
                y: p.y + bottom,
                ..*p
            }));
            let mut blocks = self.blocks();
            blocks[t].clear();
            self.set_blocks(blocks);
            self.put_view(dst, &keys, &places);
        }
        let mut blocks = self.blocks();
        blocks.remove(t);
        let active_id = self.tabs[self.active_tab.min(self.tabs.len() - 1)].id;
        self.tabs.remove(t);
        self.set_blocks(blocks);
        self.active_tab = self
            .tabs
            .iter()
            .position(|tab| tab.id == active_id)
            .unwrap_or(t.saturating_sub(1).min(self.tabs.len() - 1));
        true
    }

    /// Mueve la pestaña `from` a la posición `to` (con sus entradas). La pestaña activa sigue
    /// siendo la misma.
    pub fn move_tab(&mut self, from: usize, to: usize) -> bool {
        let n = self.tabs.len();
        if from >= n || to >= n || from == to {
            return false;
        }
        let active_id = self.tabs[self.active_tab.min(n - 1)].id;
        let mut blocks = self.blocks();
        let block = blocks.remove(from);
        blocks.insert(to, block);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.set_blocks(blocks);
        self.active_tab = self
            .tabs
            .iter()
            .position(|t| t.id == active_id)
            .unwrap_or(0);
        true
    }
}

/// Id para una pestaña nueva, distinto de todos los de `used` y nunca 0: el siguiente al mayor
/// (los ids crecen y no se reutilizan) o, si el mayor ya es `u32::MAX`, el menor libre. Siempre
/// hay uno libre: `used` nunca tiene más de unas decenas de ids.
fn new_tab_id(used: &[u32]) -> u32 {
    let next = used.iter().copied().max().unwrap_or(0).checked_add(1);
    next.unwrap_or_else(|| (1..=u32::MAX).find(|id| !used.contains(id)).unwrap_or(1))
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    fn k(scan: u8) -> KeyId {
        KeyId::from_parts(scan, false, false)
    }

    fn sample() -> Config {
        // Pestaña 1: [Z X] [C V]; pestaña 2: [MB1 MB2]; pestaña 3: [A S D].
        let mb1 = KeyId::mouse_button(1).unwrap();
        let mb2 = KeyId::mouse_button(2).unwrap();
        let mut c = Config::default();
        c.keys = vec![
            k(0x2C),
            k(0x2D),
            k(0x2E),
            k(0x2F),
            mb1,
            mb2,
            k(0x1E),
            k(0x1F),
            k(0x20),
        ];
        c.lines = vec![2, 2, 2, 3];
        c.tabs = vec![
            TabDef {
                id: 1,
                name: "Teclas".into(),
                lines: 2,
            },
            TabDef {
                id: 2,
                name: "Ratón".into(),
                lines: 1,
            },
            TabDef {
                id: 3,
                name: "ASD".into(),
                lines: 1,
            },
        ];
        c.normalize();
        c
    }

    /// `set_view` con entradas de una casilla, a partir de líneas y columnas.
    fn set(c: &mut Config, t: usize, keys: &[KeyId], lines: &[usize], cols: &[usize]) -> bool {
        c.set_view(t, keys, &layout::places(lines, cols, &[]))
    }

    /// Estira una entrada como al arrastrar uno de sus lados.
    fn stretch(c: &mut Config, key: KeyId, side: layout::Side, amount: i32) -> bool {
        let t = c.tab_of(key).unwrap();
        let (keys, places) = c.view_places(t);
        let i = keys.iter().position(|&k| k == key).unwrap();
        let p = layout::stretch(&places, i, side, amount).unwrap();
        c.set_view(t, &keys, &p)
    }

    #[test]
    fn views_ranges_and_tab_ids() {
        let c = sample();
        assert_eq!(
            c.view(0),
            (vec![k(0x2C), k(0x2D), k(0x2E), k(0x2F)], vec![2, 2])
        );
        assert_eq!(c.view(1).1, vec![2]);
        assert_eq!(c.tab_key_range(2), 6..9);
        assert_eq!(c.key_tab_ids(), vec![1, 1, 1, 1, 2, 2, 3, 3, 3]);
        assert_eq!(c.tab_of(k(0x1F)), Some(2));
    }

    #[test]
    fn an_entry_can_never_appear_twice_in_an_instance() {
        let mut c = sample();
        let mb1 = KeyId::mouse_button(1).unwrap();
        c.active_tab = 0;
        assert!(!c.add_input(mb1), "MB1 ya está en la pestaña 2");
        assert!(!c.add_input_to(2, k(0x2C)), "Z ya está en la pestaña 1");
        // Duplicados introducidos en el JSON: se conserva la primera aparición.
        let mut d = sample();
        d.keys[7] = k(0x2C); // S → Z (repetida)
        d.normalize();
        assert_eq!(d.keys.iter().filter(|&&x| x == k(0x2C)).count(), 1);
        assert_eq!(d.view(2).0, vec![k(0x1E), k(0x20)]);
    }

    #[test]
    fn moving_an_entry_transfers_it_without_copies() {
        let mut c = sample();
        let mb2 = KeyId::mouse_button(2).unwrap();
        assert!(c.move_key_to_tab(mb2, 0));
        assert_eq!(c.keys.iter().filter(|&&x| x == mb2).count(), 1);
        assert_eq!(c.view(0).0.last(), Some(&mb2));
        assert_eq!(c.view(1).0, vec![KeyId::mouse_button(1).unwrap()]);
        assert!(!c.move_key_to_tab(mb2, 0), "ya está ahí");
        // Mover la única entrada de una pestaña la deja vacía, pero la pestaña sigue.
        let mb1 = KeyId::mouse_button(1).unwrap();
        assert!(c.move_key_to_tab(mb1, 2));
        assert_eq!(c.tabs.len(), 3);
        assert_eq!(c.tabs[1].lines, 0);
        assert!(c.view(1).0.is_empty());
        // Y una pestaña vacía puede volver a recibir entradas.
        assert!(c.move_key_to_tab(mb1, 1));
        assert_eq!(c.view(1), (vec![mb1], vec![1]));
        assert_eq!(c.keys.len(), 9);
    }

    #[test]
    fn create_rename_reorder_and_remove_tabs() {
        let mut c = sample();
        let t = c.add_tab("  Extra\u{7}  ", &[]).unwrap();
        assert_eq!(
            (c.tabs[t].name.as_str(), c.tabs[t].id, c.tabs[t].lines),
            ("Extra", 4, 0)
        );
        assert!(c.rename_tab(0, "osu!"));
        assert!(!c.rename_tab(0, "   "), "un nombre vacío no se acepta");
        c.active_tab = 1; // «Ratón»
        assert!(c.move_tab(1, 3));
        assert_eq!(
            c.tabs.iter().map(|t| t.id).collect::<Vec<_>>(),
            vec![1, 3, 4, 2]
        );
        assert_eq!(c.active_tab, 3, "la pestaña activa sigue siendo la misma");
        assert_eq!(c.view(3).0.len(), 2, "las entradas viajan con su pestaña");
        // Eliminar moviendo sus entradas a otra.
        assert!(c.remove_tab(3, RemoveTab::MoveTo(0)));
        assert_eq!(c.view(0).0.len(), 6);
        assert_eq!(c.keys.len(), 9);
        // Eliminar dejando de monitorizar sus entradas.
        assert!(c.remove_tab(1, RemoveTab::DropEntries));
        assert_eq!(c.keys.len(), 6);
        assert!(!c.remove_tab(0, RemoveTab::MoveTo(0)));
        assert!(c.remove_tab(1, RemoveTab::DropEntries)); // «Extra», vacía
        assert!(
            !c.remove_tab(0, RemoveTab::DropEntries),
            "la última pestaña no se elimina"
        );
        // Límite de pestañas.
        let mut d = Config::default();
        while d.add_tab("x", &[]).is_some() {}
        assert_eq!(d.tabs.len(), MAX_TABS);
    }

    #[test]
    fn new_tab_ids_never_overflow_or_repeat() {
        // Un preset puede traer el id más alto posible: la pestaña nueva toma el menor libre.
        let mut c = Config::default();
        c.tabs[0].id = u32::MAX;
        let t = c.add_tab("B", &[]).unwrap();
        assert_eq!(c.tabs[t].id, 1);
        let t = c.add_tab("C", &[2]).unwrap();
        assert_eq!(c.tabs[t].id, 3, "tampoco toma un id reservado");
        while c.add_tab("x", &[]).is_some() {}
        let mut ids: Vec<u32> = c.tabs.iter().map(|t| t.id).collect();
        assert!(!ids.contains(&0));
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), MAX_TABS, "ids únicos");

        // Duplicados y ceros junto al máximo al normalizar.
        let mut d = Config::default();
        d.tabs = ["A", "B", "C"]
            .iter()
            .zip([u32::MAX, u32::MAX, 0])
            .map(|(name, id)| TabDef {
                id,
                name: (*name).into(),
                lines: 0,
            })
            .collect();
        d.normalize_tabs();
        let ids: Vec<u32> = d.tabs.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![u32::MAX, 1, 2]);
    }

    #[test]
    fn a_new_tab_does_not_reuse_the_id_of_a_removed_one() {
        let mut c = sample();
        let last = c.tabs.len() - 1;
        let removed = c.tabs[last].id;
        assert!(c.remove_tab(last, RemoveTab::DropEntries));
        // Sin la reserva, el id del final se reutilizaría y la pestaña nueva heredaría su récord.
        let t = c.add_tab("Nueva", &[removed]).unwrap();
        assert_ne!(c.tabs[t].id, removed);
        assert_eq!(c.tabs[t].id, removed + 1);
    }

    #[test]
    fn set_view_only_accepts_the_same_entries() {
        let mut c = sample();
        let (mut keys, _) = c.view(2);
        keys.reverse();
        assert!(set(&mut c, 2, &keys, &[1, 2], &[0, 0, 4]));
        assert_eq!(c.view(2), (keys.clone(), vec![1, 2]));
        assert_eq!(c.tabs[2].lines, 2);
        assert!(
            !set(&mut c, 2, &[k(0x2C)], &[1], &[0]),
            "no puede robar entradas de otra pestaña"
        );
        assert_eq!(c.keys.len(), 9);
    }

    /// Fila 3 de la captura: Z X C, hueco, Num 1 Num 2 Num 3.
    fn with_gap() -> Config {
        let mut c = sample();
        let (keys, lines) = c.view(0); // [Z X] [C V]
        assert!(set(&mut c, 0, &keys, &lines, &[0, 4, 0, 16]));
        c
    }

    #[test]
    fn columns_survive_every_operation_and_nothing_compacts() {
        let mut c = with_gap();
        assert_eq!(
            c.view_cols(0),
            vec![0, 4, 0, 16],
            "V en la columna 4 (16 cuartos), con hueco"
        );
        // Añadir: la nueva va tras la última de la línea; ninguna otra se mueve.
        c.active_tab = 0;
        assert!(c.add_input(k(0x30)));
        assert_eq!(c.view_cols(0), vec![0, 4, 0, 16, 20]);
        // Quitar una entrada no desplaza a las demás.
        assert!(c.remove_key(k(0x2E))); // C
        assert_eq!(c.view_cols(0), vec![0, 4, 16, 20]);
        // Cambiar de pestaña, renombrar y reordenar pestañas: las columnas se conservan.
        assert!(c.rename_tab(0, "osu!"));
        assert!(c.move_tab(0, 2) && c.move_tab(2, 0));
        assert_eq!(c.view_cols(0), vec![0, 4, 16, 20]);
        // Normalizar (lo que ocurre al cargar) tampoco compacta.
        c.normalize();
        assert_eq!(c.view_cols(0), vec![0, 4, 16, 20]);
    }

    #[test]
    fn adding_at_a_chosen_cell_moves_nothing_else() {
        let mut c = with_gap();
        c.active_tab = 0;
        let before = c.view_cols(0);
        // Celda vacía (línea 2, columna 2): la nueva va ahí.
        assert!(c.add_input_at(k(0x30), 8, 4));
        let (keys, lines) = c.view(0);
        assert_eq!(lines, vec![2, 3]);
        assert_eq!(keys[3], k(0x30));
        assert_eq!(c.view_cols(0), vec![0, 4, 0, 8, 16]);
        assert_eq!(&before[..3], &c.view_cols(0)[..3]);
        // Celda ocupada: se añade al final, sin desplazar a nadie.
        assert!(c.add_input_at(k(0x31), 0, 0));
        assert_eq!(c.view_cols(0), vec![0, 4, 0, 8, 16, 20]);
        // Línea nueva al final, en la columna elegida.
        assert!(c.add_input_at(k(0x32), 12, 8));
        assert_eq!(c.view(0).1, vec![2, 4, 1]);
        assert_eq!(*c.view_cols(0).last().unwrap(), 12);
        // A media casilla de otra (pisaría a la de la columna 2): se añade al final.
        assert!(c.add_input_at(k(0x33), 6, 4));
        assert_eq!(c.view(0).1, vec![2, 4, 2]);
        // Repetida en otra pestaña: no se añade.
        assert!(!c.add_input_at(KeyId::mouse_button(1).unwrap(), 20, 0));
    }

    #[test]
    fn stretched_entries_keep_their_size_and_never_overlap() {
        use layout::Side;
        let mut c = with_gap(); // [Z X] [C · · · V]
        c.active_tab = 0;
        let x = k(0x2D);
        // X se ensancha hacia el hueco y luego también hacia abajo (C está en 0).
        assert!(stretch(&mut c, x, Side::Right, 2));
        assert_eq!(c.span_of(x), Span::new(6, 4));
        assert!(stretch(&mut c, x, Side::Bottom, 4));
        assert_eq!(c.span_of(x), Span::new(6, 8));
        assert_eq!(c.view_cols(0), vec![0, 4, 0, 16], "nadie más se mueve");
        // Al quitar la línea de abajo, X conserva el alto (no hay nadie debajo).
        assert!(c.remove_key(k(0x2E)) && c.remove_key(k(0x2F)));
        assert_eq!(c.view(0).1, vec![2]);
        assert_eq!(c.span_of(x), Span::new(6, 8));
        // Al lado de X, en la línea de abajo, sí se puede añadir; justo debajo de X no (va al
        // final de la última línea, como «Añadir»).
        assert!(c.add_input_at(k(0x31), 12, 4));
        assert!(c.add_input_at(k(0x32), 4, 4));
        let (keys, lines) = c.view(0);
        assert_eq!(lines, vec![2, 2]);
        assert_eq!(keys[3], k(0x32));
        assert_eq!(c.view_cols(0), vec![0, 4, 12, 16]);
        // Volver al tamaño normal lo quita de la lista.
        assert!(stretch(&mut c, x, Side::Right, -2));
        assert!(stretch(&mut c, x, Side::Bottom, -4));
        assert!(c.spans.iter().all(|&(k, _)| k != x));
    }

    #[test]
    fn removing_an_entry_leaves_the_others_where_they_are() {
        use layout::Side;
        let mut c = sample();
        c.active_tab = 0; // [Z X] [C V]
        let (z, x, cc, v) = (k(0x2C), k(0x2D), k(0x2E), k(0x2F));
        // V sube un cuarto por arriba: X, que estorba, pasa a la columna siguiente.
        assert!(stretch(&mut c, v, Side::Top, -1));
        let at = |c: &Config, key: KeyId| {
            let (keys, places) = c.view_places(0);
            let p = places[keys.iter().position(|&k| k == key).unwrap()];
            (p.x, p.y, p.w, p.h)
        };
        assert_eq!(at(&c, v), (4, 3, 4, 5));
        assert_eq!(at(&c, x), (8, 0, 4, 4));
        // Quitar C o X no mueve a V, aunque su fila se quede sin entradas que empiecen en ella.
        assert!(c.remove_key(cc));
        assert_eq!((at(&c, z), at(&c, v)), ((0, 0, 4, 4), (4, 3, 4, 5)));
        assert!(c.remove_key(x));
        assert_eq!(at(&c, v), (4, 3, 4, 5));
        // Y todo sobrevive a normalizar (lo que ocurre al cargar un perfil).
        c.normalize();
        assert_eq!(at(&c, v), (4, 3, 4, 5));
        // Al quitar también Z, la cuadrícula empieza en V.
        assert!(c.remove_key(z));
        assert_eq!(at(&c, v), (0, 0, 4, 5));
    }

    #[test]
    fn removing_a_tab_keeps_the_arrangement_of_its_entries() {
        use layout::Side;
        let mut c = sample();
        let (keys, _) = c.view(2); // A S D
        assert!(stretch(&mut c, keys[2], Side::Bottom, 2));
        assert!(c.remove_tab(2, RemoveTab::MoveTo(0)));
        let (all, places) = c.view_places(0);
        assert_eq!(all.len(), 7);
        for (i, key) in keys.iter().enumerate() {
            let p = places[all.iter().position(|k| k == key).unwrap()];
            assert_eq!((p.x, p.y), (4 * i as i32, 8), "debajo de las dos filas");
            assert_eq!(p.h, if i == 2 { 6 } else { 4 });
        }
    }

    #[test]
    fn an_entry_moved_to_another_tab_goes_after_its_last_entry() {
        let mut c = with_gap();
        let v = k(0x2F); // V, en la columna 4
        assert!(c.move_key_to_tab(v, 2)); // pestaña ASD (columnas 0, 1, 2)
        assert_eq!(c.view_cols(2), vec![0, 4, 8, 12]);
    }

    #[test]
    fn inconsistent_tab_data_is_repaired() {
        let mut c = sample();
        c.tabs[1].id = 1; // id repetido
        c.tabs[2].name = "  ".into();
        c.tabs[2].lines = 7; // más líneas de las que hay
        c.active_tab = 9;
        c.normalize();
        let ids: Vec<u32> = c.tabs.iter().map(|t| t.id).collect();
        assert_eq!(ids.len(), 3);
        assert!(ids[1] != 1 && ids[1] != ids[2]);
        assert!(!c.tabs[2].name.is_empty());
        assert_eq!(c.tabs.iter().map(|t| t.lines).sum::<usize>(), c.lines.len());
        assert_eq!(c.active_tab, 2);
        let mut e = Config::default();
        e.tabs.clear();
        e.normalize();
        assert_eq!((e.tabs.len(), e.tabs[0].lines), (1, 1));
    }
}
