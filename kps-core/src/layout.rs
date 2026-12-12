//! Distribución visual de las entradas monitorizadas.
//!
//! Las entradas se organizan en **líneas**. Con orientación horizontal cada línea es una fila
//! (las líneas se apilan de arriba abajo); con orientación vertical cada línea es una columna (se
//! colocan de izquierda a derecha). Así se obtienen distribuciones horizontales (una línea),
//! verticales (una columna) o mixtas (varias filas o columnas de longitudes distintas).
//!
//! La distribución se guarda como la lista plana de entradas, el tamaño de cada línea, la
//! **posición** de cada entrada dentro de su línea y su **tamaño** ([`Span`]). Posiciones y
//! tamaños se miden en **cuartos de casilla** ([`UNIT`] = 4 cuartos por casilla), de modo que
//! una entrada puede colocarse a media casilla o a un cuarto de la anterior y estirarse a lo
//! largo de su línea (ancho) o hacia las líneas siguientes (alto) en pasos de 1/4. Las
//! posiciones de una línea son crecientes y pueden dejar huecos: nada se compacta
//! automáticamente. Ninguna entrada se solapa con otra (ni siquiera una entrada alta con las de
//! las líneas siguientes).
//!
//! Este módulo no depende de Win32: la geometría, el cálculo del destino de un arrastre y la
//! operación de mover son funciones puras que se prueban de forma exhaustiva.
//!
//! Estabilidad del arrastrar y soltar:
//! - La geometría no cambia durante un arrastre: el destino se calcula siempre sobre la
//!   distribución original, así que la misma posición del cursor da siempre el mismo destino
//!   (sin oscilaciones ni saltos).
//! - [`apply`] no modifica nada: devuelve la distribución nueva, o `None` si el resultado sería
//!   idéntico (soltar en el mismo sitio) o el destino no es válido (se solaparía con otra
//!   entrada). El llamador solo la adopta al soltar; cancelar es simplemente no llamarla.
//! - Soltar sobre un hueco coloca ahí la entrada; sobre otra entrada, las dos se intercambian
//!   (si caben). Ninguna otra entrada cambia de sitio.
//! - El resultado contiene exactamente las mismas entradas (se mueve una, nunca se duplica ni se
//!   pierde), sin solapes y nunca líneas vacías.

/// Rectángulo en píxeles (borde derecho e inferior excluidos).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    /// Rectángulo con los ejes intercambiados (para tratar columnas como filas).
    fn transposed(self) -> Rect {
        Rect {
            left: self.top,
            top: self.left,
            right: self.bottom,
            bottom: self.right,
        }
    }
}

/// Cuartos por casilla: unidad de posiciones y tamaños.
pub const UNIT: usize = 4;

/// Ancho máximo de la cuadrícula, en cuartos (64 casillas). Una entrada que no quepa (p. ej. en
/// un archivo editado a mano) se recoloca en el primer hueco libre de su línea.
pub const MAX_COLUMNS: usize = 64 * UNIT;

/// Ancho máximo de una entrada, en cuartos (8 casillas).
pub const MAX_SPAN_W: u8 = 8 * UNIT as u8;
/// Alto máximo de una entrada, en cuartos (4 líneas).
pub const MAX_SPAN_H: u8 = 4 * UNIT as u8;

/// Tamaño de una entrada en cuartos: `w` a lo largo de su línea y `h` hacia las líneas
/// siguientes. Nunca menor que una casilla (4 × 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub w: u8,
    pub h: u8,
}

impl Default for Span {
    fn default() -> Self {
        Span {
            w: UNIT as u8,
            h: UNIT as u8,
        }
    }
}

impl Span {
    /// Dentro de los límites (1 casilla … [`MAX_SPAN_W`] × [`MAX_SPAN_H`]).
    pub fn clamped(self) -> Span {
        Span {
            w: self.w.clamp(UNIT as u8, MAX_SPAN_W),
            h: self.h.clamp(UNIT as u8, MAX_SPAN_H),
        }
    }

    pub fn is_default(self) -> bool {
        self == Span::default()
    }
}

/// Paso con el que se colocan y estiran las entradas al organizar: casilla entera, media o un
/// cuarto. Solo afecta a lo que se mueve o estira después: cambiarlo no mueve nada.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Spacing {
    #[default]
    Full,
    Half,
    Quarter,
}

impl Spacing {
    /// Paso en cuartos.
    pub fn step(self) -> usize {
        match self {
            Spacing::Full => UNIT,
            Spacing::Half => UNIT / 2,
            Spacing::Quarter => 1,
        }
    }
}

/// Destino de una entrada arrastrada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Posición `col` (en cuartos) de la línea `line`: si el sitio está libre la entrada se
    /// coloca ahí; si otra entrada empieza justo ahí, las dos se intercambian.
    Cell { line: usize, col: usize },
    /// Crear una línea nueva en la posición `at` (0 = antes de la primera), con la entrada en la
    /// posición `col`.
    NewLine { at: usize, col: usize },
}

// ---------------------------------------------------------------------------------------------
// Representación
// ---------------------------------------------------------------------------------------------

/// Agrupa la lista plana en líneas. Tolerante con datos incoherentes (archivo editado a mano):
/// se ignoran tamaños 0, los tamaños que exceden las entradas restantes se recortan y las
/// entradas sobrantes se añaden a la última línea.
pub fn split<T: Copy>(items: &[T], sizes: &[usize]) -> Vec<Vec<T>> {
    let mut lines: Vec<Vec<T>> = Vec::new();
    let mut rest = items;
    for &size in sizes {
        if rest.is_empty() {
            break;
        }
        if size == 0 {
            continue;
        }
        let take = size.min(rest.len());
        lines.push(rest[..take].to_vec());
        rest = &rest[take..];
    }
    if !rest.is_empty() {
        match lines.last_mut() {
            Some(last) => last.extend_from_slice(rest),
            None => lines.push(rest.to_vec()),
        }
    }
    lines
}

/// Inverso de [`split`]: lista plana y tamaños, descartando líneas vacías.
pub fn join<T>(lines: Vec<Vec<T>>) -> (Vec<T>, Vec<usize>) {
    let mut items = Vec::new();
    let mut sizes = Vec::new();
    for line in lines {
        if !line.is_empty() {
            sizes.push(line.len());
            items.extend(line);
        }
    }
    (items, sizes)
}

/// Tamaños coherentes con `count` entradas (mismo criterio que [`split`]).
pub fn normalize_sizes(count: usize, sizes: &[usize]) -> Vec<usize> {
    let lines = split(&vec![(); count], sizes);
    lines.iter().map(Vec::len).collect()
}

/// (línea, posición) de la entrada `flat` de la lista plana.
pub fn position(sizes: &[usize], flat: usize) -> Option<(usize, usize)> {
    let mut start = 0;
    for (line, &size) in sizes.iter().enumerate() {
        if flat < start + size {
            return Some((line, flat - start));
        }
        start += size;
    }
    None
}

/// Tamaño de la entrada `i` (el predeterminado si falta).
fn span_at(spans: &[Span], i: usize) -> Span {
    spans.get(i).copied().unwrap_or_default().clamped()
}

/// Posiciones seguidas, sin huecos, en cada línea (cada entrada justo tras el final de la
/// anterior): la distribución compacta. Con tamaños predeterminados: 0, 4, 8…
pub fn sequential_cols(sizes: &[usize], spans: &[Span]) -> Vec<usize> {
    let mut out = Vec::with_capacity(sizes.iter().sum());
    let mut i = 0;
    for &n in sizes {
        let mut at = 0;
        for _ in 0..n {
            out.push(at);
            at += span_at(spans, i).w as usize;
            i += 1;
        }
    }
    out
}

/// Ancho de la cuadrícula en cuartos: el mayor final de entrada (0 sin entradas).
pub fn grid_width(cols: &[usize], spans: &[Span]) -> usize {
    cols.iter()
        .enumerate()
        .map(|(i, &c)| c + span_at(spans, i).w as usize)
        .max()
        .unwrap_or(0)
}

/// `cols` si es coherente con `sizes` (una posición por entrada); si no, las posiciones
/// seguidas.
fn coherent_cols(sizes: &[usize], cols: &[usize], spans: &[Span]) -> Vec<usize> {
    if cols.len() == sizes.iter().sum::<usize>() {
        cols.to_vec()
    } else {
        sequential_cols(sizes, spans)
    }
}

/// Hace coherentes las posiciones de una distribución. `cols[i]` es la posición pedida para la
/// entrada `i` (en cuartos) y `spans[i]` su tamaño; `None` = justo después de la entrada
/// anterior de su línea (p. ej. una entrada recién añadida al final). Dentro de cada línea:
/// - las posiciones válidas (que caben en [`MAX_COLUMNS`] y no pisan otra entrada) se respetan
///   tal cual, con sus huecos: nada se compacta;
/// - una posición que pisa otra entrada o no cabe se sustituye por el **primer hueco libre** de
///   la línea, y la entrada se devuelve en la lista de recolocadas (para avisar);
/// - las entradas quedan ordenadas por posición.
///
/// Devuelve (entradas, posiciones, recolocadas). Ninguna entrada se pierde ni se duplica. Los
/// solapes entre líneas (entradas altas) los resuelve [`cap_heights`].
pub fn fit<T: Copy>(
    items: &[T],
    sizes: &[usize],
    cols: &[Option<usize>],
    spans: &[Span],
) -> (Vec<T>, Vec<usize>, Vec<T>) {
    let mut out_items = Vec::with_capacity(items.len());
    let mut out_cols = Vec::with_capacity(items.len());
    let mut moved = Vec::new();
    let mut start = 0;
    for line in split(items, sizes) {
        let wanted = |i: usize| cols.get(start + i).copied().flatten();
        let width = |i: usize| span_at(spans, start + i).w as usize;
        // Siempre hay sitio: como mucho, todas las entradas seguidas.
        let total: usize = (0..line.len()).map(width).sum();
        let cap = MAX_COLUMNS.max(total) + MAX_SPAN_W as usize;
        let mut taken = vec![false; cap];
        let free = |taken: &[bool], c: usize, w: usize| {
            c + w <= taken.len() && !taken[c..c + w].iter().any(|&t| t)
        };
        let mut assigned: Vec<Option<usize>> = vec![None; line.len()];
        for (i, slot) in assigned.iter_mut().enumerate() {
            let w = width(i);
            if let Some(c) = wanted(i).filter(|&c| c + w <= MAX_COLUMNS && free(&taken, c, w)) {
                taken[c..c + w].iter_mut().for_each(|t| *t = true);
                *slot = Some(c);
            }
        }
        for i in 0..line.len() {
            if assigned[i].is_some() {
                continue;
            }
            let w = width(i);
            let from = if wanted(i).is_none() {
                i.checked_sub(1)
                    .and_then(|p| assigned[p].map(|c| c + width(p)))
                    .unwrap_or(0)
            } else {
                moved.push(line[i]);
                0
            };
            let c = (from..cap)
                .chain(0..from.min(cap))
                .find(|&c| free(&taken, c, w))
                .expect("una línea siempre tiene sitio para sus entradas");
            taken[c..c + w].iter_mut().for_each(|t| *t = true);
            assigned[i] = Some(c);
        }
        let mut pairs: Vec<(usize, T)> = assigned
            .into_iter()
            .flatten()
            .zip(line.iter().copied())
            .collect();
        pairs.sort_by_key(|&(c, _)| c);
        for (c, item) in pairs {
            out_cols.push(c);
            out_items.push(item);
        }
        start += line.len();
    }
    (out_items, out_cols, moved)
}

/// Alto efectivo de cada entrada: una entrada alta nunca invade una entrada de las líneas
/// siguientes (p. ej. si se elimina la línea que tenía debajo); en ese caso se recorta hasta
/// justo antes de ella. Nunca menos de una casilla.
pub fn cap_heights(sizes: &[usize], cols: &[usize], spans: &[Span]) -> Vec<Span> {
    let cols = coherent_cols(sizes, cols, spans);
    let n = cols.len();
    let line_of: Vec<usize> = sizes
        .iter()
        .enumerate()
        .flat_map(|(l, &s)| std::iter::repeat(l).take(s))
        .collect();
    (0..n)
        .map(|i| {
            let mut s = span_at(spans, i);
            let (l, a0, a1) = (line_of[i], cols[i], cols[i] + s.w as usize);
            for j in 0..n {
                let lj = line_of[j];
                let (b0, b1) = (cols[j], cols[j] + span_at(spans, j).w as usize);
                if lj > l && a0 < b1 && b0 < a1 {
                    let room = (lj - l) * UNIT;
                    if (s.h as usize) > room {
                        s.h = room as u8;
                    }
                }
            }
            s
        })
        .collect()
}

/// ¿Distribución sin solapes? Cada entrada ocupa, en cuartos, `[col, col + w)` a lo largo y
/// `[línea × 4, línea × 4 + h)` a lo ancho.
pub fn is_valid(sizes: &[usize], cols: &[usize], spans: &[Span]) -> bool {
    if cols.len() != sizes.iter().sum::<usize>() {
        return false;
    }
    let mut boxes = Vec::with_capacity(cols.len());
    let mut i = 0;
    for (l, &size) in sizes.iter().enumerate() {
        for _ in 0..size {
            let s = span_at(spans, i);
            let (c, w) = (cols[i], s.w as usize);
            boxes.push((c, c + w, l * UNIT, l * UNIT + s.h as usize));
            i += 1;
        }
    }
    for (k, a) in boxes.iter().enumerate() {
        for b in &boxes[k + 1..] {
            if a.0 < b.1 && b.0 < a.1 && a.2 < b.3 && b.2 < a.3 {
                return false;
            }
        }
    }
    true
}

/// ¿Puede la entrada `i` tener el tamaño `span` sin solaparse con ninguna otra?
pub fn can_resize(sizes: &[usize], cols: &[usize], spans: &[Span], i: usize, span: Span) -> bool {
    let cols = coherent_cols(sizes, cols, spans);
    if i >= cols.len() || span != span.clamped() || cols[i] + span.w as usize > MAX_COLUMNS {
        return false;
    }
    let mut spans: Vec<Span> = (0..cols.len()).map(|k| span_at(spans, k)).collect();
    spans[i] = span;
    is_valid(sizes, &cols, &spans)
}

/// Mueve la entrada `from` (índice en la lista plana) al destino. Devuelve la distribución
/// resultante (entradas, tamaños de línea, posiciones), o `None` si no cambia nada o el destino
/// no es válido (se solaparía con otra entrada). No modifica los datos de entrada (operación
/// transaccional). Solo cambian de sitio la entrada movida y, si en el destino empieza otra
/// entrada, la entrada con la que se intercambia; los huecos se respetan. Cada entrada conserva
/// su tamaño.
pub fn apply<T: Copy + PartialEq>(
    items: &[T],
    sizes: &[usize],
    cols: &[usize],
    spans: &[Span],
    from: usize,
    target: Target,
) -> Option<(Vec<T>, Vec<usize>, Vec<usize>)> {
    let cols = coherent_cols(sizes, cols, spans);
    let triples: Vec<(usize, Span, T)> = (0..items.len().min(cols.len()))
        .map(|i| (cols[i], span_at(spans, i), items[i]))
        .collect();
    let mut lines = split(&triples, sizes);
    let original_sizes: Vec<usize> = lines.iter().map(Vec::len).collect();
    let (from_line, from_index) = position(&original_sizes, from)?;
    let (from_col, span, item) = lines[from_line].remove(from_index);
    let fits = |col: usize| col + span.w as usize <= MAX_COLUMNS;
    match target {
        Target::Cell { line, col } => {
            if !fits(col) || line >= lines.len() {
                return None;
            }
            if let Some(k) = lines[line].iter().position(|&(c, _, _)| c == col) {
                // Otra entrada empieza justo ahí: intercambio (pasa a la posición de origen).
                let (_, other_span, other) = lines[line].remove(k);
                lines[from_line].push((from_col, other_span, other));
            }
            lines[line].push((col, span, item));
        }
        Target::NewLine { at, col } => {
            if at > lines.len() || !fits(col) {
                return None;
            }
            lines.insert(at, vec![(col, span, item)]);
        }
    }
    for line in &mut lines {
        line.sort_by_key(|&(c, _, _)| c);
    }
    let (flat, new_sizes) = join(lines);
    let new_items: Vec<T> = flat.iter().map(|&(_, _, t)| t).collect();
    let new_cols: Vec<usize> = flat.iter().map(|&(c, _, _)| c).collect();
    let new_spans: Vec<Span> = flat.iter().map(|&(_, s, _)| s).collect();
    if new_items == items && new_cols == cols && new_sizes == original_sizes {
        return None;
    }
    if !is_valid(&new_sizes, &new_cols, &new_spans) {
        return None;
    }
    Some((new_items, new_sizes, new_cols))
}

// ---------------------------------------------------------------------------------------------
// Geometría
// ---------------------------------------------------------------------------------------------

/// Reparte `length` píxeles en `n` tramos iguales separados por `gap`: (tamaño, paso). La
/// separación nunca supera el 20 % del espacio de cada tramo (con muchas líneas en poco
/// espacio, las celdas no se reducen a nada mientras los huecos conservan su tamaño) y, si no
/// hay sitio, se reduce hasta 0 antes que salirse del área.
fn tracks(length: i32, n: usize, gap: i32) -> (i32, i32) {
    let n = n.max(1) as i32;
    let gap = if n > 1 {
        gap.min(length / n / 5).min(((length - n) / (n - 1)).max(0))
    } else {
        gap
    };
    let size = ((length - gap * (n - 1)) / n).max(1);
    (size, size + gap)
}

/// Un eje de la cuadrícula: paso de una casilla (casilla + separación) y separación, en
/// píxeles. Con un número entero de casillas coincide exactamente con [`tracks`]; con fracciones
/// (una entrada que acaba a media casilla) se reparte igual, con decimales.
#[derive(Clone, Copy, Debug)]
struct Axis {
    start: i32,
    step: f32,
    gap: f32,
}

impl Axis {
    fn new(start: i32, length: i32, quarters: usize, gap: i32) -> Axis {
        let quarters = quarters.max(UNIT);
        if quarters % UNIT == 0 {
            let (size, step) = tracks(length, quarters / UNIT, gap);
            return Axis {
                start,
                step: step as f32,
                gap: (step - size) as f32,
            };
        }
        let n = quarters as f32 / UNIT as f32;
        let (length_f, gap_f) = (length as f32, gap as f32);
        let gap_f = gap_f
            .min(length_f / n / 5.0)
            .min(((length_f - n) / (n - 1.0)).max(0.0))
            .max(0.0)
            .floor();
        let step = ((length_f + gap_f) / n).max(1.0 + gap_f);
        Axis {
            start,
            step,
            gap: gap_f,
        }
    }

    /// Píxeles por cuarto.
    fn quarter(&self) -> f32 {
        self.step / UNIT as f32
    }

    /// Tramo [inicio, fin) de una entrada en la posición `q` con longitud `len` (en cuartos).
    /// Las entradas del mismo tamaño miden siempre lo mismo (el redondeo solo afecta a dónde
    /// empiezan).
    fn segment(&self, q: usize, len: usize) -> (i32, i32) {
        let a = (q as f32 * self.quarter()).round() as i32;
        let size = (len as f32 * self.quarter() - self.gap).round() as i32;
        (self.start + a, self.start + a + size.max(1))
    }

    /// Cuarto (con decimales) bajo una coordenada.
    fn at(&self, px: i32) -> f32 {
        (px - self.start) as f32 / self.quarter()
    }
}

/// Geometría completa (ya transpuesta si es vertical): eje a lo largo de las líneas y eje
/// entre líneas.
struct Grid {
    area_t: Rect,
    along: Axis,
    cross: Axis,
    cols: Vec<usize>,
    spans: Vec<Span>,
    line_of: Vec<usize>,
    lines: usize,
}

impl Grid {
    fn new(
        area: Rect,
        gap: i32,
        sizes: &[usize],
        cols: &[usize],
        spans: &[Span],
        vertical: bool,
    ) -> Grid {
        let area_t = if vertical { area.transposed() } else { area };
        let cols = coherent_cols(sizes, cols, spans);
        let spans = cap_heights(sizes, &cols, spans);
        let line_of: Vec<usize> = sizes
            .iter()
            .enumerate()
            .flat_map(|(l, &s)| std::iter::repeat(l).take(s))
            .collect();
        let width = grid_width(&cols, &spans).max(UNIT);
        let height = line_of
            .iter()
            .zip(&spans)
            .map(|(&l, s)| l * UNIT + s.h as usize)
            .max()
            .unwrap_or(0)
            .max(sizes.len() * UNIT)
            .max(UNIT);
        Grid {
            area_t,
            along: Axis::new(area_t.left, area_t.width(), width, gap),
            cross: Axis::new(area_t.top, area_t.height(), height, gap),
            cols,
            spans,
            line_of,
            lines: sizes.len(),
        }
    }

    /// Rectángulo (transpuesto) de una entrada de tamaño `span` en (`line`, `col`).
    fn rect_t(&self, line: usize, col: usize, span: Span) -> Rect {
        let (left, right) = self.along.segment(col, span.w as usize);
        let (top, bottom) = self.cross.segment(line * UNIT, span.h as usize);
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    fn rects_t(&self) -> Vec<Rect> {
        (0..self.cols.len())
            .map(|i| self.rect_t(self.line_of[i], self.cols[i], self.spans[i]))
            .collect()
    }

    /// Tamaño de una casilla de 1 × 1 (transpuesto).
    fn unit_t(&self) -> (i32, i32) {
        let r = self.rect_t(0, 0, Span::default());
        (r.width(), r.height())
    }
}

/// Rectángulo de cada entrada, en el orden de la lista plana. Una casilla de tamaño
/// predeterminado mide lo mismo en toda la cuadrícula; el ancho total es el mayor final de
/// entrada y el alto, el número de líneas (más lo que sobresalga una entrada alta de la última).
pub fn cells(
    area: Rect,
    gap: i32,
    sizes: &[usize],
    cols: &[usize],
    spans: &[Span],
    vertical: bool,
) -> Vec<Rect> {
    let g = Grid::new(area, gap, sizes, cols, spans, vertical);
    g.rects_t()
        .into_iter()
        .map(|r| if vertical { r.transposed() } else { r })
        .collect()
}

/// Ancho y alto en píxeles de una casilla de tamaño predeterminado (1 × 1): la referencia para
/// el tamaño del texto, aunque haya entradas estiradas.
pub fn unit_cell(
    area: Rect,
    gap: i32,
    sizes: &[usize],
    cols: &[usize],
    spans: &[Span],
    vertical: bool,
) -> (i32, i32) {
    let g = Grid::new(area, gap, sizes, cols, spans, vertical);
    let (w, h) = g.unit_t();
    if vertical {
        (h, w)
    } else {
        (w, h)
    }
}

/// Píxeles por cuarto a lo largo y entre líneas (para estirar con el ratón), en coordenadas de
/// pantalla: (horizontal, vertical).
pub fn quarter_px(
    area: Rect,
    gap: i32,
    sizes: &[usize],
    cols: &[usize],
    spans: &[Span],
    vertical: bool,
) -> (f32, f32) {
    let g = Grid::new(area, gap, sizes, cols, spans, vertical);
    let (a, c) = (g.along.quarter(), g.cross.quarter());
    if vertical {
        (c, a)
    } else {
        (a, c)
    }
}

/// Índice (en la lista plana) de la celda bajo el punto.
pub fn cell_at(cells: &[Rect], x: i32, y: i32) -> Option<usize> {
    cells.iter().position(|c| c.contains(x, y))
}

/// Fracción de la altura de una línea, junto a cada borde, que crea una línea nueva al soltar.
const NEW_LINE_ZONE: f32 = 0.22;

/// Entrada arrastrada, para calcular el destino: índice en la lista plana y distancia (en
/// píxeles, a lo largo de la línea) entre su borde inicial y el punto por el que se agarró.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grab {
    pub from: usize,
    pub offset: i32,
}

/// Destino correspondiente a un punto, calculado sobre la distribución actual (que no cambia
/// durante el arrastre). `None` fuera del área (con un margen de `gap`): soltar ahí cancela.
///
/// - Cerca del borde superior o inferior de una fila (o del izquierdo o derecho de una columna):
///   línea nueva antes o después de ella.
/// - Sobre otra entrada: su posición (soltar intercambia las dos).
/// - En un hueco: la posición más cercana, redondeada al paso `step` (en cuartos), donde
///   quedaría el borde inicial de la entrada arrastrada. Sin arrastre (añadir una entrada en un
///   hueco), la casilla queda centrada en el punto.
#[allow(clippy::too_many_arguments)]
pub fn target_at(
    area: Rect,
    gap: i32,
    sizes: &[usize],
    cols: &[usize],
    spans: &[Span],
    vertical: bool,
    x: i32,
    y: i32,
    grab: Option<Grab>,
    step: usize,
) -> Option<Target> {
    let margin = gap.max(2);
    let outer = Rect {
        left: area.left - margin,
        top: area.top - margin,
        right: area.right + margin,
        bottom: area.bottom + margin,
    };
    if !outer.contains(x, y) {
        return None;
    }
    if sizes.is_empty() {
        return Some(Target::NewLine { at: 0, col: 0 });
    }
    let (along, cross) = if vertical { (y, x) } else { (x, y) };
    let g = Grid::new(area, gap, sizes, cols, spans, vertical);
    let step = step.clamp(1, UNIT);
    let width = grab.map_or(UNIT, |gr| span_at(&g.spans, gr.from).w as usize);
    let offset = grab.map_or_else(|| g.unit_t().0 / 2, |gr| gr.offset);
    let q = g.along.at(along - offset);
    let mut col = ((q / step as f32).round().max(0.0) as usize * step).min(MAX_COLUMNS - width);
    // Línea bajo el punto (las líneas tienen todas el mismo paso).
    let band_step = g.cross.step;
    let band = (band_step - g.cross.gap).max(1.0);
    let rel = (cross - g.area_t.top) as f32;
    let line = ((rel.max(0.0) / band_step) as usize).min(g.lines - 1);
    let offset_in = rel - line as f32 * band_step; // puede caer en el hueco tras la línea
    let zone = (band * NEW_LINE_ZONE).max(3.0);
    if offset_in < zone {
        return Some(Target::NewLine { at: line, col });
    }
    if offset_in >= band - zone {
        return Some(Target::NewLine { at: line + 1, col });
    }
    let rects = g.rects_t();
    if let Some(i) = rects
        .iter()
        .position(|r| r.contains(along, cross))
        .filter(|&i| Some(i) != grab.map(|gr| gr.from))
    {
        return Some(Target::Cell {
            line: g.line_of[i],
            col: g.cols[i],
        });
    }
    if grab.is_none() {
        // Añadir en un hueco: si la casilla centrada pisaría la entrada vecina (el punto está en
        // la separación tras ella), va justo después.
        let end = (0..g.cols.len())
            .filter(|&i| g.line_of[i] == line)
            .map(|i| (g.cols[i], g.cols[i] + g.spans[i].w as usize))
            .filter(|&(a, b)| a < col + UNIT && col < b)
            .map(|(_, b)| b)
            .max();
        if let Some(end) = end {
            col = end.div_ceil(step) * step;
        }
    }
    Some(Target::Cell { line, col })
}

/// Marca del destino: (rectángulo, `true` si es el contorno de una celda). Para una posición de
/// la cuadrícula es el contorno que ocuparía la entrada (de tamaño `span`); para una línea nueva,
/// una barra de grosor `thickness` entre líneas.
#[allow(clippy::too_many_arguments)]
pub fn indicator(
    area: Rect,
    gap: i32,
    sizes: &[usize],
    cols: &[usize],
    spans: &[Span],
    vertical: bool,
    target: Target,
    span: Span,
    thickness: i32,
) -> (Rect, bool) {
    let g = Grid::new(area, gap, sizes, cols, spans, vertical);
    let area_t = g.area_t;
    let half = thickness / 2;
    let (r, frame) = match target {
        Target::Cell { line, col } => {
            let r = g.rect_t(line, col, span.clamped());
            (
                Rect {
                    left: r.left.min(area_t.right + gap),
                    right: r.right.min(area_t.right + gap),
                    top: r.top,
                    bottom: r.bottom.min(area_t.bottom + gap),
                },
                true,
            )
        }
        Target::NewLine { at, .. } => {
            let y = area_t.top + (at as f32 * g.cross.step).round() as i32 - gap / 2;
            let y = y.clamp(area_t.top - gap / 2, area_t.bottom + gap / 2);
            (
                Rect {
                    left: area_t.left,
                    top: y - half,
                    right: area_t.right,
                    bottom: y - half + thickness,
                },
                false,
            )
        }
    };
    (if vertical { r.transposed() } else { r }, frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        left: 10,
        top: 20,
        right: 410,
        bottom: 320,
    };
    const GAP: i32 = 6;

    /// La distribución de la captura del problema (7 columnas, hueco en la columna 3 de la fila 3).
    const OSU: [&str; 20] = [
        "Q", "W", "E", "R", "N7", "N8", "N9", //
        "S", "D", "J", "K", "N4", "N5", "N6", //
        "Z", "X", "C", "N1", "N2", "N3",
    ];
    const OSU_SIZES: [usize; 3] = [7, 7, 6];
    /// Columnas en casillas (se pasan a cuartos con [`q`]).
    const OSU_CELLS: [usize; 20] = [
        0, 1, 2, 3, 4, 5, 6, //
        0, 1, 2, 3, 4, 5, 6, //
        0, 1, 2, 4, 5, 6,
    ];

    /// Casillas → cuartos.
    fn q(cells: &[usize]) -> Vec<usize> {
        cells.iter().map(|&c| c * UNIT).collect()
    }

    fn osu_cols() -> Vec<usize> {
        q(&OSU_CELLS)
    }

    /// Tamaños predeterminados.
    fn d(n: usize) -> Vec<Span> {
        vec![Span::default(); n]
    }

    fn some(cols: &[usize]) -> Vec<Option<usize>> {
        cols.iter().map(|&c| Some(c)).collect()
    }

    fn sp(w: u8, h: u8) -> Span {
        Span { w, h }
    }

    /// Sin solapes, posiciones estrictamente crecientes en cada línea y sin líneas vacías.
    fn assert_grid(sizes: &[usize], cols: &[usize], spans: &[Span]) {
        assert_eq!(cols.len(), sizes.iter().sum::<usize>());
        assert!(sizes.iter().all(|&s| s > 0), "sin líneas vacías");
        for line in split(cols, sizes) {
            assert!(line.windows(2).all(|w| w[0] < w[1]), "{line:?}");
        }
        assert!(is_valid(sizes, cols, spans), "{sizes:?} {cols:?} {spans:?}");
    }

    #[test]
    fn split_and_join_are_tolerant_and_inverse() {
        let items = [1, 2, 3, 4, 5];
        assert_eq!(split(&items, &[2, 3]), vec![vec![1, 2], vec![3, 4, 5]]);
        assert_eq!(join(split(&items, &[2, 3])), (items.to_vec(), vec![2, 3]));
        // Tamaños incoherentes: sobrantes a la última línea, exceso recortado, ceros ignorados.
        assert_eq!(split(&items, &[2]), vec![vec![1, 2, 3, 4, 5]]);
        assert_eq!(
            split(&items, &[0, 1, 9, 4]),
            vec![vec![1], vec![2, 3, 4, 5]]
        );
        assert_eq!(split(&items, &[]), vec![vec![1, 2, 3, 4, 5]]);
        assert!(split::<i32>(&[], &[3]).is_empty());
        assert_eq!(
            join(vec![vec![], vec![1], vec![], vec![2]]),
            (vec![1, 2], vec![1, 1])
        );
        assert_eq!(normalize_sizes(5, &[2]), vec![5]);
        assert_eq!(normalize_sizes(0, &[2]), Vec::<usize>::new());
        assert_eq!(position(&[2, 3], 0), Some((0, 0)));
        assert_eq!(position(&[2, 3], 2), Some((1, 0)));
        assert_eq!(position(&[2, 3], 4), Some((1, 2)));
        assert_eq!(position(&[2, 3], 5), None);
        assert_eq!(sequential_cols(&[2, 3], &d(5)), vec![0, 4, 0, 4, 8]);
        // Con entradas estiradas, cada una empieza donde acaba la anterior.
        assert_eq!(
            sequential_cols(&[3], &[sp(6, 4), sp(4, 4), sp(7, 4)]),
            vec![0, 6, 10]
        );
        assert_eq!(grid_width(&osu_cols(), &d(20)), 7 * UNIT);
        assert_eq!(grid_width(&[0, 6], &[sp(6, 4), sp(5, 4)]), 11);
        assert_eq!(grid_width(&[], &[]), 0);
        assert_eq!(Spacing::Full.step(), 4);
        assert_eq!(Spacing::Half.step(), 2);
        assert_eq!(Spacing::Quarter.step(), 1);
        assert_eq!(sp(1, 99).clamped(), sp(4, MAX_SPAN_H));
    }

    #[test]
    fn fit_keeps_gaps_and_never_compacts() {
        let (items, cols, moved) = fit(&OSU, &OSU_SIZES, &some(&osu_cols()), &d(20));
        assert_eq!(
            (items.as_slice(), cols.as_slice()),
            (OSU.as_slice(), osu_cols().as_slice())
        );
        assert!(moved.is_empty());
        // Posiciones desordenadas en el archivo: se respetan y la línea se ordena.
        let (items, cols, _) = fit(&["B", "A"], &[2], &[Some(20), Some(4)], &d(2));
        assert_eq!((items, cols), (vec!["A", "B"], vec![4, 20]));
        // Medias casillas y cuartos se respetan tal cual.
        let (_, cols, moved) = fit(&[1, 2, 3], &[3], &[Some(0), Some(6), Some(11)], &d(3));
        assert_eq!((cols, moved), (vec![0, 6, 11], vec![]));
    }

    #[test]
    fn fit_places_new_entries_after_the_previous_one_without_moving_others() {
        // Entrada añadida al final de la última línea (sin posición): justo después de N3.
        let mut items = OSU.to_vec();
        items.push("NEW");
        let mut cols = some(&osu_cols());
        cols.push(None);
        let (out, out_cols, moved) = fit(&items, &[7, 7, 7], &cols, &d(21));
        assert_eq!(&out_cols[..20], &osu_cols()[..]);
        assert_eq!((out[20], out_cols[20]), ("NEW", 28));
        assert!(moved.is_empty());
        // Tras una entrada estirada (1,5 casillas), la nueva empieza donde acaba.
        let (_, cols, _) = fit(&[1, 2], &[2], &[Some(0), None], &[sp(6, 4), sp(4, 4)]);
        assert_eq!(cols, vec![0, 6]);
        // Archivos anteriores (sin posiciones): la distribución compacta de siempre.
        let (_, cols, _) = fit(&[1, 2, 3], &[2, 1], &[None, None, None], &d(3));
        assert_eq!(cols, vec![0, 4, 0]);
    }

    #[test]
    fn overlapping_or_out_of_range_positions_go_to_the_first_free_place() {
        // Z en la casilla 2 y X repetida en la 2; C fuera del ancho máximo.
        let (items, cols, moved) = fit(
            &["Z", "X", "C", "V"],
            &[4],
            &[Some(8), Some(8), Some(MAX_COLUMNS + 5), Some(4)],
            &d(4),
        );
        assert_eq!(moved, vec!["X", "C"], "se informa de las recolocadas");
        assert_eq!(items, vec!["X", "V", "Z", "C"]);
        assert_eq!(cols, vec![0, 4, 8, 12]);
        assert_grid(&[4], &cols, &d(4));
        // Una entrada que pisaría a otra estirada (de 0 a 6) va al primer hueco libre.
        let (items, cols, moved) = fit(
            &["A", "B"],
            &[2],
            &[Some(0), Some(4)],
            &[sp(6, 4), sp(4, 4)],
        );
        assert_eq!(
            (items, cols, moved),
            (vec!["A", "B"], vec![0, 6], vec!["B"])
        );
    }

    #[test]
    fn tall_entries_never_cover_the_next_lines() {
        // A ocupa dos líneas (alto 8); debajo, B está en otra columna y no estorba.
        let spans = [sp(4, 8), sp(4, 4), sp(4, 4)];
        let (sizes, cols) = ([2, 1], [0, 8, 4]);
        assert!(is_valid(&sizes, &cols, &spans));
        assert_eq!(cap_heights(&sizes, &cols, &spans), spans.to_vec());
        // Si la entrada de abajo se coloca bajo A, el alto de A se recorta a una línea.
        let cols = [0, 8, 2];
        assert!(!is_valid(&sizes, &cols, &spans));
        assert_eq!(cap_heights(&sizes, &cols, &spans)[0], sp(4, 4));
        // Con una línea vacía de por medio (líneas 0 y 2), el alto queda en dos líneas.
        let spans3 = [sp(4, 12), sp(4, 4), sp(4, 4)];
        assert_eq!(cap_heights(&[1, 1, 1], &[0, 8, 0], &spans3)[0], sp(4, 8));
    }

    #[test]
    fn half_and_quarter_positions_draw_between_cells() {
        // A en 0, B a media casilla (2) en la línea de abajo, C a un cuarto (5).
        let (sizes, cols, spans) = ([1, 1, 1], [0, 2, 5], d(3));
        let c = cells(AREA, GAP, &sizes, &cols, &spans, false);
        let unit = unit_cell(AREA, GAP, &sizes, &cols, &spans, false);
        for r in &c {
            assert_eq!(r.width(), unit.0, "todas miden una casilla");
        }
        let qpx = (c[0].width() + GAP) as f32 / 4.0;
        assert!(((c[1].left - c[0].left) as f32 - 2.0 * qpx).abs() <= 1.0);
        assert!(((c[2].left - c[0].left) as f32 - 5.0 * qpx).abs() <= 1.0);
        assert!(c
            .iter()
            .all(|r| r.left >= AREA.left && r.right <= AREA.right));
    }

    #[test]
    fn stretched_entries_cover_their_quarters_and_keep_the_unit_size() {
        // Space de 1,75 casillas tras Q; una tecla del teclado numérico de 2 líneas de alto.
        let sizes = [2, 1];
        let cols = [0, 4, 0];
        let spans = [sp(4, 4), sp(7, 8), sp(4, 4)];
        assert_grid(&sizes, &cols, &spans);
        let c = cells(AREA, GAP, &sizes, &cols, &spans, false);
        let (uw, uh) = unit_cell(AREA, GAP, &sizes, &cols, &spans, false);
        assert_eq!((c[0].width(), c[0].height()), (uw, uh));
        // Ancho: 1,75 casillas (con las separaciones que cubre).
        let expected_w = (7.0 * (uw + GAP) as f32 / 4.0 - GAP as f32).round() as i32;
        assert!((c[1].width() - expected_w).abs() <= 1, "{:?}", c[1]);
        // Alto: dos líneas, hasta el borde inferior de la línea de abajo.
        assert!((c[1].bottom - c[2].bottom).abs() <= 1);
        for (i, a) in c.iter().enumerate() {
            for b in &c[i + 1..] {
                let overlap =
                    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
                assert!(!overlap, "{a:?} {b:?}");
            }
        }
        // Vertical: los ejes se intercambian.
        let v = cells(AREA, GAP, &sizes, &cols, &spans, true);
        assert!((v[1].height() - c[1].width()).abs() > 0 || v[1].height() > v[0].height());
    }

    #[test]
    fn resizing_is_refused_when_it_would_overlap() {
        let sizes = [2, 1];
        let cols = [0, 4, 4];
        let spans = d(3);
        // A puede ensancharse hasta tocar a B, no más.
        assert!(can_resize(&sizes, &cols, &spans, 0, sp(4, 4)));
        assert!(!can_resize(&sizes, &cols, &spans, 0, sp(5, 4)));
        // B puede ensancharse libremente, pero no bajar sobre C (debajo de ella).
        assert!(can_resize(&sizes, &cols, &spans, 1, sp(7, 4)));
        assert!(!can_resize(&sizes, &cols, &spans, 1, sp(4, 5)));
        // A sí puede bajar (debajo no hay nada en sus columnas).
        assert!(can_resize(&sizes, &cols, &spans, 0, sp(4, 8)));
        // Fuera de los límites.
        assert!(!can_resize(&sizes, &cols, &spans, 1, sp(3, 4)));
        assert!(!can_resize(&sizes, &cols, &spans, 9, sp(4, 4)));
    }

    #[test]
    fn example_num1_num2_num3_move_under_num4_num5_num6() {
        // La distribución compacta de la captura: Num 1 en la columna 4, debajo de K.
        let compact = sequential_cols(&OSU_SIZES, &d(20));
        let mut items = OSU.to_vec();
        let mut cols = compact.clone();
        let sizes = OSU_SIZES.to_vec();
        // Arrastrar Num 3, Num 2 y Num 1 (en ese orden) a las columnas 7, 6 y 5 de la fila 3.
        for (name, col) in [("N3", 24), ("N2", 20), ("N1", 16)] {
            let from = items.iter().position(|&x| x == name).unwrap();
            let (i, s, c) = apply(
                &items,
                &sizes,
                &cols,
                &d(20),
                from,
                Target::Cell { line: 2, col },
            )
            .unwrap();
            assert_eq!(s, sizes, "ninguna línea cambia de tamaño");
            items = i;
            cols = c;
        }
        assert_eq!(items, OSU.to_vec());
        assert_eq!(cols, osu_cols());
        // Las celdas de Num 1, 2 y 3 coinciden en horizontal con las de Num 4, 5 y 6.
        let c = cells(AREA, GAP, &sizes, &cols, &d(20), false);
        for (upper, lower) in [(11, 17), (12, 18), (13, 19)] {
            assert_eq!(
                (c[upper].left, c[upper].right),
                (c[lower].left, c[lower].right)
            );
        }
        // Y la columna 3 de la fila 3 queda vacía: C está en la 2 y Num 1 en la 4.
        assert!(c[16].right < c[10].left + 1 && c[10].right < c[17].left);
    }

    #[test]
    fn moving_into_a_gap_or_swapping_moves_nothing_else() {
        let (items, sizes, cols) = (OSU.to_vec(), OSU_SIZES.to_vec(), osu_cols());
        let spans = d(20);
        // Z (índice 14) al hueco de la fila 3, columna 3.
        let (i, s, c) = apply(
            &items,
            &sizes,
            &cols,
            &spans,
            14,
            Target::Cell { line: 2, col: 12 },
        )
        .unwrap();
        assert_eq!(s, sizes);
        let at = |i: &[&str], c: &[usize], name: &str| {
            let k = i.iter().position(|&x| x == name).unwrap();
            (position(&sizes, k).unwrap().0, c[k])
        };
        assert_eq!(at(&i, &c, "Z"), (2, 12));
        for name in OSU.iter().filter(|&&n| n != "Z") {
            assert_eq!(
                at(&i, &c, name),
                at(&items, &cols, name),
                "{name} no se mueve"
            );
        }
        // Q (fila 1) sobre K (fila 2): se intercambian; las demás no se mueven.
        let (i, s, c) = apply(
            &items,
            &sizes,
            &cols,
            &spans,
            0,
            Target::Cell { line: 1, col: 12 },
        )
        .unwrap();
        assert_eq!(s, sizes);
        assert_eq!(at(&i, &c, "Q"), (1, 12));
        assert_eq!(at(&i, &c, "K"), (0, 0));
        for name in OSU.iter().filter(|&&n| n != "Q" && n != "K") {
            assert_eq!(
                at(&i, &c, name),
                at(&items, &cols, name),
                "{name} no se mueve"
            );
        }
        assert_grid(&s, &c, &spans);
        // Media casilla: Z dentro del hueco pero a mitad de la columna 3 no cabe (pisaría a
        // Num 1); a la columna 3 exacta sí.
        assert_eq!(
            apply(
                &items,
                &sizes,
                &cols,
                &spans,
                14,
                Target::Cell { line: 2, col: 14 }
            ),
            None
        );
    }

    #[test]
    fn half_steps_shift_a_row_like_a_real_keyboard() {
        // Fila de abajo desplazada media tecla: A en 2, S en 6.
        let items = ["Q", "W", "A", "S"];
        let sizes = [2, 2];
        let mut cols = vec![0, 4, 0, 4];
        let spans = d(4);
        for (from, col) in [(3, 6), (2, 2)] {
            let (i, s, c) = apply(
                &items,
                &sizes,
                &cols,
                &spans,
                from,
                Target::Cell { line: 1, col },
            )
            .unwrap();
            assert_eq!(
                (i.as_slice(), s.as_slice()),
                (items.as_slice(), sizes.as_slice())
            );
            cols = c;
        }
        assert_eq!(cols, vec![0, 4, 2, 6]);
        assert_grid(&sizes, &cols, &spans);
    }

    #[test]
    fn swapping_keeps_each_size_and_is_refused_when_it_does_not_fit() {
        // A ancha (8) y B normal en la misma fila; C normal debajo, en 0.
        let items = ["A", "B", "C"];
        let sizes = [2, 1];
        let cols = [0, 8, 0];
        let spans = [sp(8, 4), sp(4, 4), sp(4, 4)];
        // C sobre B: se intercambian, cada una con su tamaño.
        let (i, s, c) = apply(
            &items,
            &sizes,
            &cols,
            &spans,
            2,
            Target::Cell { line: 0, col: 8 },
        )
        .unwrap();
        assert_eq!((i, s, c), (vec!["A", "C", "B"], vec![2, 1], vec![0, 8, 0]));
        // B sobre A: A (ancho 8) no cabe en el sitio de B junto al borde... sí cabe (8..16).
        let r = apply(
            &items,
            &sizes,
            &cols,
            &spans,
            1,
            Target::Cell { line: 0, col: 0 },
        );
        assert_eq!(r, Some((vec!["B", "A", "C"], vec![2, 1], vec![0, 8, 0])));
        // Con A de dos líneas de alto: B puede pasar al hueco de arriba (no pisa a nadie), pero C
        // no puede ponerse debajo de A.
        let tall = [sp(4, 8), sp(4, 4), sp(4, 4)];
        assert!(apply(
            &items,
            &sizes,
            &[0, 8, 4],
            &tall,
            1,
            Target::Cell { line: 0, col: 4 }
        )
        .is_some());
        assert!(apply(
            &items,
            &sizes,
            &[0, 8, 4],
            &tall,
            2,
            Target::Cell { line: 1, col: 0 }
        )
        .is_none());
    }

    #[test]
    fn new_lines_keep_the_position_and_emptied_lines_are_removed() {
        let items = ["Z", "X", "C"];
        // C a una línea nueva al final, en la columna 2 (debajo de donde estaba).
        let (i, s, c) = apply(
            &items,
            &[3],
            &[0, 4, 8],
            &d(3),
            2,
            Target::NewLine { at: 1, col: 8 },
        )
        .unwrap();
        assert_eq!((i, s, c), (vec!["Z", "X", "C"], vec![2, 1], vec![0, 4, 8]));
        // La única entrada de una línea pasa a otra: la línea vacía desaparece.
        let (i, s, c) = apply(
            &items,
            &[1, 2],
            &[0, 0, 4],
            &d(3),
            0,
            Target::Cell { line: 1, col: 12 },
        )
        .unwrap();
        assert_eq!((i, s, c), (vec!["X", "C", "Z"], vec![3], vec![0, 4, 12]));
    }

    #[test]
    fn dropping_in_place_changes_nothing() {
        let (items, sizes, cols) = (OSU.to_vec(), OSU_SIZES.to_vec(), osu_cols());
        for from in 0..items.len() {
            let (line, _) = position(&sizes, from).unwrap();
            let col = cols[from];
            assert_eq!(
                apply(
                    &items,
                    &sizes,
                    &cols,
                    &d(20),
                    from,
                    Target::Cell { line, col }
                ),
                None
            );
        }
        let one = [1, 2, 3, 4];
        let c4 = [0, 4, 8, 12];
        let one_cols = [0, 4, 0, 0];
        // Una entrada sola en su línea a una línea nueva junto a sí misma: sin cambios.
        for at in [1, 2] {
            assert_eq!(
                apply(
                    &one,
                    &[2, 1, 1],
                    &one_cols,
                    &d(4),
                    2,
                    Target::NewLine { at, col: 0 }
                ),
                None
            );
        }
        // Destinos inválidos.
        assert_eq!(
            apply(&one, &[4], &c4, &d(4), 9, Target::NewLine { at: 0, col: 0 }),
            None
        );
        assert_eq!(
            apply(&one, &[4], &c4, &d(4), 0, Target::Cell { line: 7, col: 0 }),
            None
        );
        assert_eq!(
            apply(&one, &[4], &c4, &d(4), 0, Target::NewLine { at: 9, col: 0 }),
            None
        );
        assert_eq!(
            apply(
                &one,
                &[4],
                &c4,
                &d(4),
                0,
                Target::Cell {
                    line: 0,
                    col: MAX_COLUMNS - 3
                }
            ),
            None
        );
    }

    /// Generador congruencial lineal (sin dependencias).
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) as usize) % n.max(1)
        }
    }

    #[test]
    fn random_moves_never_lose_duplicate_or_overlap_entries() {
        let mut rng = Lcg(7);
        let mut items: Vec<u32> = (0..32).collect();
        // Algunas entradas estiradas a lo ancho y a lo alto.
        let span_of = |x: u32| match x % 7 {
            0 => sp(6, 4),
            3 => sp(4, 8),
            5 => sp(5, 6),
            _ => sp(4, 4),
        };
        let mut sizes = vec![32];
        let spans_for = |items: &[u32]| items.iter().map(|&x| span_of(x)).collect::<Vec<_>>();
        let mut cols = sequential_cols(&sizes, &spans_for(&items));
        let mut applied = 0;
        for _ in 0..20_000 {
            let spans = spans_for(&items);
            let from = rng.next(items.len());
            let col = rng.next(48);
            let target = if rng.next(4) == 0 {
                Target::NewLine {
                    at: rng.next(sizes.len() + 2),
                    col,
                }
            } else {
                Target::Cell {
                    line: rng.next(sizes.len() + 1),
                    col,
                }
            };
            if let Some((new_items, new_sizes, new_cols)) =
                apply(&items, &sizes, &cols, &spans, from, target)
            {
                let mut sorted = new_items.clone();
                sorted.sort_unstable();
                assert_eq!(
                    sorted,
                    (0..32).collect::<Vec<_>>(),
                    "ni pérdidas ni duplicados"
                );
                assert_grid(&new_sizes, &new_cols, &spans_for(&new_items));
                // La entrada movida está exactamente en la posición pedida.
                let moved = items[from];
                let at = new_items.iter().position(|&x| x == moved).unwrap();
                assert_eq!(new_cols[at], col);
                // Las entradas que no intervienen conservan su posición.
                let swapped = match target {
                    Target::Cell { line, col } => split(&items, &sizes).get(line).and_then(|l| {
                        let lc = &split(&cols, &sizes)[line];
                        lc.iter().position(|&c| c == col).map(|k| l[k])
                    }),
                    Target::NewLine { .. } => None,
                };
                for (k, &x) in items.iter().enumerate() {
                    if x != moved && Some(x) != swapped {
                        let j = new_items.iter().position(|&y| y == x).unwrap();
                        assert_eq!(new_cols[j], cols[k], "la entrada {x} no se mueve");
                    }
                }
                items = new_items;
                sizes = new_sizes;
                cols = new_cols;
                applied += 1;
            }
        }
        assert!(applied > 5_000, "{applied}");
        assert!(sizes.len() > 1);
    }

    #[test]
    fn cells_fill_the_area_without_overlapping() {
        for vertical in [false, true] {
            for (sizes, cols, spans) in [
                (vec![1], vec![0], d(1)),
                (vec![2], vec![0, 4], d(2)),
                (vec![4, 4, 3], sequential_cols(&[4, 4, 3], &d(11)), d(11)),
                (vec![1, 1, 1, 1], vec![0, 12, 4, 8], d(4)),
                (vec![32], sequential_cols(&[32], &d(32)), d(32)),
                (vec![7, 1], q(&[0, 1, 2, 3, 4, 5, 6, 6]), d(8)),
                (OSU_SIZES.to_vec(), osu_cols(), d(20)),
                (
                    vec![3, 2],
                    vec![0, 6, 10, 0, 11],
                    vec![sp(6, 4), sp(4, 8), sp(5, 4), sp(4, 4), sp(4, 4)],
                ),
            ] {
                let c = cells(AREA, GAP, &sizes, &cols, &spans, vertical);
                assert_eq!(c.len(), sizes.iter().sum::<usize>());
                for (i, a) in c.iter().enumerate() {
                    assert!(a.width() > 0 && a.height() > 0);
                    assert!(a.left >= AREA.left && a.right <= AREA.right, "{a:?}");
                    assert!(a.top >= AREA.top && a.bottom <= AREA.bottom, "{a:?}");
                    for b in &c[i + 1..] {
                        let overlap = a.left < b.right
                            && b.left < a.right
                            && a.top < b.bottom
                            && b.top < a.bottom;
                        assert!(!overlap, "{a:?} {b:?}");
                    }
                }
            }
        }
        // Una sola línea horizontal compacta = la disposición de versiones anteriores.
        let c = cells(AREA, GAP, &[2], &[0, 4], &d(2), false);
        assert_eq!(
            c[0],
            Rect {
                left: 10,
                top: 20,
                right: 207,
                bottom: 320
            }
        );
        assert_eq!(c[1].left, 213);
        // Posiciones incoherentes (p. ej. de otra pestaña): se dibuja la distribución compacta.
        assert_eq!(cells(AREA, GAP, &[2], &[5], &d(2), false), c);
        // Vertical: una columna, las entradas se apilan.
        let c = cells(AREA, GAP, &[3], &[0, 4, 8], &d(3), true);
        assert_eq!((c[0].left, c[0].right), (10, 410));
        assert!(c[1].top > c[0].bottom && c[2].top > c[1].bottom);
    }

    #[test]
    fn many_lines_in_little_space_keep_usable_cells() {
        // 16 filas en 130 px: con la separación fija (7 px) cada fila tendría 1 px.
        let area = Rect {
            left: 0,
            top: 0,
            right: 650,
            bottom: 130,
        };
        let c = cells(area, 7, &[1; 16], &[0; 16], &d(16), false);
        assert!(c.iter().all(|r| r.height() >= 6), "{:?}", c[0]);
        assert!(c.last().unwrap().bottom <= 130);
    }

    #[test]
    fn targets_follow_the_cursor() {
        for vertical in [false, true] {
            let (sizes, cols, spans) = (OSU_SIZES, osu_cols(), d(20));
            let c = cells(AREA, GAP, &sizes, &cols, &spans, vertical);
            let t = |x: i32, y: i32| {
                target_at(AREA, GAP, &sizes, &cols, &spans, vertical, x, y, None, 4)
            };
            for (flat, r) in c.iter().enumerate() {
                let (line, _) = position(&sizes, flat).unwrap();
                let col = cols[flat];
                let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                // Centro y extremos de la celda (a lo largo de la línea): esa misma celda.
                assert_eq!(t(cx, cy), Some(Target::Cell { line, col }));
                let (a, b) = if vertical {
                    ((cx, r.top + 1), (cx, r.bottom - 1))
                } else {
                    ((r.left + 1, cy), (r.right - 1, cy))
                };
                assert_eq!(t(a.0, a.1), Some(Target::Cell { line, col }));
                assert_eq!(t(b.0, b.1), Some(Target::Cell { line, col }));
                // Bordes de la línea: línea nueva antes / después, en la misma columna.
                let (edge_a, edge_b) = if vertical {
                    ((r.left + 1, cy), (r.right - 2, cy))
                } else {
                    ((cx, r.top + 1), (cx, r.bottom - 2))
                };
                assert_eq!(
                    t(edge_a.0, edge_a.1),
                    Some(Target::NewLine { at: line, col })
                );
                assert_eq!(
                    t(edge_b.0, edge_b.1),
                    Some(Target::NewLine { at: line + 1, col })
                );
            }
            // El hueco de la fila 3 (columna 3, entre C y Num 1) es una posición libre válida.
            let (c_cell, n1) = (c[16], c[17]);
            let (x, y) = if vertical {
                (
                    (c_cell.left + c_cell.right) / 2,
                    (c_cell.bottom + n1.top) / 2,
                )
            } else {
                (
                    (c_cell.right + n1.left) / 2,
                    (c_cell.top + c_cell.bottom) / 2,
                )
            };
            assert_eq!(t(x, y), Some(Target::Cell { line: 2, col: 12 }));
            // Justo a la derecha de la última columna: una columna nueva.
            let last = c[6];
            let (x, y) = if vertical {
                ((last.left + last.right) / 2, AREA.bottom + 1)
            } else {
                (AREA.right + 1, (last.top + last.bottom) / 2)
            };
            assert_eq!(t(x, y), Some(Target::Cell { line: 0, col: 28 }));
            // Fuera del área (más allá del margen): sin destino.
            assert_eq!(t(AREA.left - 50, AREA.top + 50), None);
            assert_eq!(t(AREA.right + 50, AREA.top + 50), None);
            assert_eq!(t(AREA.left + 50, AREA.bottom + 50), None);
        }
    }

    #[test]
    fn targets_snap_to_the_chosen_spacing() {
        // Una fila con A en 0 y un hueco amplio; se arrastra A agarrada por su borde izquierdo.
        let (sizes, cols, spans) = ([2], [0, 40], d(2));
        let c = cells(AREA, GAP, &sizes, &cols, &spans, false);
        let qpx = (c[0].width() + GAP) as f32 / 4.0;
        let y = (c[0].top + c[0].bottom) / 2;
        let grab = Some(Grab { from: 0, offset: 0 });
        let at = |quarters: f32, step: usize| {
            let x = AREA.left + (quarters * qpx).round() as i32;
            target_at(AREA, GAP, &sizes, &cols, &spans, false, x, y, grab, step)
        };
        assert_eq!(at(9.2, 4), Some(Target::Cell { line: 0, col: 8 }));
        assert_eq!(at(9.2, 2), Some(Target::Cell { line: 0, col: 10 }));
        assert_eq!(at(9.2, 1), Some(Target::Cell { line: 0, col: 9 }));
        assert_eq!(at(10.6, 1), Some(Target::Cell { line: 0, col: 11 }));
    }

    #[test]
    fn same_point_always_gives_same_target() {
        let sizes = [3, 3, 1];
        let cols = q(&[0, 2, 4, 0, 1, 2, 3]);
        for step in [1, 2, 4] {
            for x in (AREA.left - 8..AREA.right + 8).step_by(7) {
                for y in (AREA.top - 8..AREA.bottom + 8).step_by(5) {
                    let a = target_at(AREA, GAP, &sizes, &cols, &d(7), false, x, y, None, step);
                    let b = target_at(AREA, GAP, &sizes, &cols, &d(7), false, x, y, None, step);
                    assert_eq!(a, b);
                    if let Some(target) = a {
                        // Todo destino calculado es aplicable, no válido o «soltar en el sitio».
                        for from in 0..7 {
                            let r =
                                apply(&[0, 1, 2, 3, 4, 5, 6], &sizes, &cols, &d(7), from, target);
                            if let Some((items, s, c)) = r {
                                assert_eq!(items.len(), 7);
                                assert_grid(&s, &c, &d(7));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn indicator_marks_the_target_cell_or_line() {
        let (sizes, cols, spans) = (OSU_SIZES, osu_cols(), d(20));
        let c = cells(AREA, GAP, &sizes, &cols, &spans, false);
        let ind = |t: Target, span: Span, vertical: bool| {
            indicator(AREA, GAP, &sizes, &cols, &spans, vertical, t, span, 4)
        };
        // Celda ocupada (Num 1) y hueco (fila 3, columna 3): su propio rectángulo.
        assert_eq!(
            ind(Target::Cell { line: 2, col: 16 }, Span::default(), false),
            (c[17], true)
        );
        let (gap_cell, frame) = ind(Target::Cell { line: 2, col: 12 }, Span::default(), false);
        assert!(frame);
        assert_eq!((gap_cell.left, gap_cell.right), (c[10].left, c[10].right));
        assert_eq!((gap_cell.top, gap_cell.bottom), (c[16].top, c[16].bottom));
        // Una entrada estirada (1,5 casillas) marca su propio tamaño.
        let (wide, _) = ind(Target::Cell { line: 0, col: 0 }, sp(6, 4), false);
        assert!(
            wide.right > c[0].right && wide.right < c[1].right,
            "{wide:?}"
        );
        // Línea nueva: barra entre líneas, a todo lo ancho.
        let (bar, frame) = ind(Target::NewLine { at: 1, col: 0 }, Span::default(), false);
        assert!(!frame);
        assert!(
            bar.top < c[7].top && bar.bottom > c[0].bottom - 2,
            "{bar:?}"
        );
        assert_eq!((bar.left, bar.right), (AREA.left, AREA.right));
        let (bar, _) = ind(Target::NewLine { at: 3, col: 0 }, Span::default(), true);
        assert_eq!((bar.top, bar.bottom), (AREA.top, AREA.bottom));
        assert!(bar.left >= AREA.right - 4);
    }
}
