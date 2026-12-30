//! Distribución visual de las entradas monitorizadas.
//!
//! Las entradas se organizan en **líneas**. Con orientación horizontal cada línea es una fila
//! (las líneas se apilan de arriba abajo); con orientación vertical cada línea es una columna (se
//! colocan de izquierda a derecha). Así se obtienen distribuciones horizontales (una línea),
//! verticales (una columna) o mixtas (varias filas o columnas de longitudes distintas).
//!
//! La distribución se guarda como la lista plana de entradas, el tamaño de cada línea, la
//! **posición** de cada entrada dentro de su línea y su **tamaño** ([`Span`]). Todo se mide en
//! **cuartos de casilla** ([`UNIT`] = 4 cuartos por casilla). Una entrada puede empezar también
//! por debajo del inicio de su línea ([`Span::drop`]), de modo que en la práctica cada una ocupa
//! un rectángulo ([`Place`]) en cualquier cuarto de las dos direcciones. Puede haber huecos: nada
//! se compacta automáticamente. Ninguna entrada se solapa con otra.
//!
//! Las operaciones de organizar ([`move_to`], [`stretch`]) trabajan con esos rectángulos;
//! [`to_lines`] los devuelve a la forma en que se guardan.
//!
//! Este módulo no depende de Win32: la geometría, el cálculo del destino de un arrastre y la
//! operación de mover son funciones puras que se prueban de forma exhaustiva.
//!
//! Estabilidad del arrastrar y soltar:
//! - La geometría no cambia durante un arrastre: el destino se calcula siempre sobre la
//!   distribución original, así que la misma posición del cursor da siempre el mismo destino
//!   (sin oscilaciones ni saltos).
//! - [`move_to`] y [`stretch`] no modifican nada: devuelven la distribución nueva en las mismas
//!   coordenadas que la original (se puede dibujar encima sin que nada cambie de escala). El
//!   llamador solo la adopta al soltar; cancelar es simplemente no hacerlo.
//! - Soltar sobre un hueco coloca ahí la entrada; sobre otra entrada, las dos se intercambian.
//! - Una entrada que estorba no bloquea: pasa a la fila siguiente (o a la columna siguiente, si
//!   se estira en vertical), al hueco más cercano. Si no hay sitio en ninguna, se crea una nueva.
//!   Las demás no se mueven.
//! - Más allá del primer borde (a la izquierda o arriba) la cuadrícula crece por ese lado. Al
//!   revés, lo que queda vacío en un borde desaparece: la cuadrícula acaba donde acaban las
//!   entradas, por los cuatro lados.
//! - El resultado contiene exactamente las mismas entradas, sin solapes.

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
/// Alto máximo de la cuadrícula, en cuartos (63 casillas: cabe en [`Span::drop`]).
pub const MAX_ROWS: usize = 63 * UNIT;

/// Tamaño de una entrada en cuartos: `w` a lo largo de su línea y `h` hacia las líneas
/// siguientes, nunca menor que una casilla (4 × 4). `drop` es cuánto empieza por debajo del
/// inicio de su línea (0 = alineada con ella).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub w: u8,
    pub h: u8,
    pub drop: u8,
}

impl Default for Span {
    fn default() -> Self {
        Span {
            w: UNIT as u8,
            h: UNIT as u8,
            drop: 0,
        }
    }
}

impl Span {
    /// Tamaño alineado con el inicio de su línea.
    pub fn new(w: u8, h: u8) -> Span {
        Span { w, h, drop: 0 }
    }

    /// Dentro de los límites (1 casilla … [`MAX_SPAN_W`] × [`MAX_SPAN_H`]).
    pub fn clamped(self) -> Span {
        Span {
            w: self.w.clamp(UNIT as u8, MAX_SPAN_W),
            h: self.h.clamp(UNIT as u8, MAX_SPAN_H),
            drop: self.drop.min(MAX_ROWS as u8),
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

/// Sitio que ocupa una entrada en la cuadrícula, en cuartos: `x` a lo largo de las líneas e `y`
/// entre líneas. Durante un arrastre puede haber posiciones negativas (antes del primer borde).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Place {
    /// Una casilla normal.
    pub fn cell(x: i32, y: i32) -> Place {
        let u = UNIT as i32;
        Place { x, y, w: u, h: u }
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub fn overlaps(&self, o: &Place) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }

    fn transposed(self) -> Place {
        Place {
            x: self.y,
            y: self.x,
            w: self.h,
            h: self.w,
        }
    }
}

/// Destino de una entrada arrastrada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Esa posición. Si pisa a otras entradas, pasan a la línea siguiente.
    At { x: i32, y: i32 },
    /// Intercambio con esa entrada (índice en la lista plana).
    Swap(usize),
    /// Línea nueva que empieza en `at` (lo que hubiera desde ahí baja), con la entrada en `x`.
    NewLine { at: i32, x: i32 },
}

/// Lado por el que se estira una entrada, en el sentido de las líneas: `Left` y `Right` a lo
/// largo de la línea, `Top` y `Bottom` hacia las líneas anteriores y siguientes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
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

/// Sitio de cada entrada, en el orden de la lista plana.
pub fn places(sizes: &[usize], cols: &[usize], spans: &[Span]) -> Vec<Place> {
    let cols = coherent_cols(sizes, cols, spans);
    let mut out = Vec::with_capacity(cols.len());
    for (line, &size) in sizes.iter().enumerate() {
        for _ in 0..size {
            let i = out.len();
            let s = span_at(spans, i);
            out.push(Place {
                x: cols[i] as i32,
                y: (line * UNIT) as i32 + i32::from(s.drop),
                w: i32::from(s.w),
                h: i32::from(s.h),
            });
        }
    }
    out
}

/// Tamaños que se pueden dibujar sin solapes (para datos de un archivo editado a mano o de otra
/// distribución): una entrada alta que invadiría a otra de más abajo se recorta hasta justo antes
/// de ella, nunca a menos de una casilla. Si eso no basta, se alinean todas con su línea.
pub fn cap_heights(sizes: &[usize], cols: &[usize], spans: &[Span]) -> Vec<Span> {
    let cols = coherent_cols(sizes, cols, spans);
    let mut spans: Vec<Span> = (0..cols.len()).map(|i| span_at(spans, i)).collect();
    if let Some(ok) = trim_heights(sizes, &cols, &spans) {
        return ok;
    }
    spans.iter_mut().for_each(|s| s.drop = 0);
    trim_heights(sizes, &cols, &spans).unwrap_or(spans)
}

fn trim_heights(sizes: &[usize], cols: &[usize], spans: &[Span]) -> Option<Vec<Span>> {
    let p = places(sizes, cols, spans);
    let mut out = spans.to_vec();
    for (a, span) in p.iter().zip(&mut out) {
        let below = p.iter().filter(|b| b.y > a.y && a.overlaps(b));
        if let Some(room) = below.map(|b| b.y - a.y).min() {
            if room < UNIT as i32 {
                return None;
            }
            span.h = room as u8;
        }
    }
    is_valid(sizes, cols, &out).then_some(out)
}

/// ¿Hay entradas que se pisan?
fn any_overlap(p: &[Place]) -> bool {
    p.iter()
        .enumerate()
        .any(|(i, a)| p[i + 1..].iter().any(|b| a.overlaps(b)))
}

/// ¿Distribución sin solapes?
pub fn is_valid(sizes: &[usize], cols: &[usize], spans: &[Span]) -> bool {
    cols.len() == sizes.iter().sum::<usize>() && !any_overlap(&places(sizes, cols, spans))
}

/// Coloca la cuadrícula en su origen: empieza justo donde empieza la primera entrada en cada
/// sentido. Lo que quedara antes del borde izquierdo o superior la hace crecer por ese lado, y lo
/// que se queda vacío en ese borde desaparece (p. ej. al devolver a su tamaño una entrada que se
/// había estirado hacia la izquierda). También desaparecen las filas enteras vacías (una fila que
/// solo ocupa una entrada alta cuenta como ocupada). Los huecos entre entradas se respetan.
pub fn settle(p: &[Place]) -> Vec<Place> {
    let unit = UNIT as i32;
    let left = p.iter().map(|a| a.x).min().unwrap_or(0);
    let top = p.iter().map(|a| a.y).min().unwrap_or(0);
    let mut order: Vec<usize> = (0..p.len()).collect();
    order.sort_by_key(|&i| p[i].y);
    let mut out = p.to_vec();
    let (mut end, mut removed) = (top, top);
    for i in order {
        removed += (p[i].y - end).max(0) / unit * unit;
        end = end.max(p[i].bottom());
        out[i].x -= left;
        out[i].y -= removed;
    }
    out
}

/// Distribución tal como se guarda.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lines<T> {
    pub items: Vec<T>,
    pub sizes: Vec<usize>,
    pub cols: Vec<usize>,
    pub spans: Vec<Span>,
}

/// Inverso de [`places`]: agrupa las entradas en líneas (las que empiezan dentro de la misma
/// fila) y las ordena. Antes las lleva al origen ([`settle`]).
pub fn to_lines<T: Copy>(items: &[T], p: &[Place]) -> Lines<T> {
    let p = settle(p);
    let row = |i: usize| p[i].y / UNIT as i32;
    let mut order: Vec<usize> = (0..items.len().min(p.len())).collect();
    order.sort_by_key(|&i| (row(i), p[i].x));
    let mut out = Lines {
        items: Vec::new(),
        sizes: Vec::new(),
        cols: Vec::new(),
        spans: Vec::new(),
    };
    let mut last = None;
    for i in order {
        if last != Some(row(i)) {
            out.sizes.push(0);
            last = Some(row(i));
        }
        let line = out.sizes.len() - 1;
        out.sizes[line] += 1;
        out.items.push(items[i]);
        out.cols.push(p[i].x as usize);
        out.spans.push(
            Span {
                w: p[i].w.clamp(0, 255) as u8,
                h: p[i].h.clamp(0, 255) as u8,
                // Nunca negativo: hay como mucho una línea por fila.
                drop: (p[i].y - (line * UNIT) as i32).clamp(0, 255) as u8,
            }
            .clamped(),
        );
    }
    out
}

/// ¿Cabe `a` sin pisar a ninguna entrada (salvo `skip`)?
fn is_free(p: &[Place], skip: Option<usize>, a: &Place) -> bool {
    p.iter()
        .enumerate()
        .all(|(i, b)| Some(i) == skip || !a.overlaps(b))
}

/// Primer sitio libre para añadir una entrada de tamaño `w` × `h` detrás de la última de la
/// última línea (`p` en el orden de la lista plana). Ninguna otra se mueve.
pub fn after_last(p: &[Place], w: i32, h: i32) -> Place {
    let Some(last) = p.last() else {
        return Place { x: 0, y: 0, w, h };
    };
    let mut a = Place {
        x: last.right(),
        y: last.y,
        w,
        h,
    };
    while let Some(b) = p.iter().find(|b| a.overlaps(b)) {
        a.x = b.right();
    }
    if a.right() > MAX_COLUMNS as i32 {
        a.x = 0;
        a.y = p.iter().map(Place::bottom).max().unwrap_or(0);
    }
    a
}

/// Aparta de la entrada `fixed` a las que pisa: cada una pasa a la fila siguiente.
fn push_down(p: &mut [Place], fixed: usize) {
    let left = p.iter().map(|a| a.x).min().unwrap_or(0).min(0);
    let right = p.iter().map(Place::right).max().unwrap_or(0);
    let mut hit: Vec<usize> = (0..p.len())
        .filter(|&i| i != fixed && p[i].overlaps(&p[fixed]))
        .collect();
    hit.sort_by_key(|&i| (p[i].x, p[i].y));
    for k in hit {
        p[k] = next_row(p, k, left, right);
    }
}

/// Sitio de la entrada `k` en la fila siguiente a la suya: su misma columna o, si está ocupada,
/// el hueco más cercano sin ensanchar la cuadrícula. Si en esa fila no cabe, la siguiente; si no
/// queda ninguna, una nueva al final.
fn next_row(p: &[Place], k: usize, left: i32, right: i32) -> Place {
    let me = p[k];
    let others = || (0..p.len()).filter(|&i| i != k).map(|i| p[i]);
    let end = others().map(|a| a.bottom()).max().unwrap_or(0);
    // Filas que ya existen, y donde acaban las entradas (un hueco también puede empezar ahí).
    let mut rows: Vec<i32> = others()
        .flat_map(|a| [a.y, a.bottom()])
        .filter(|&y| y > me.y + UNIT as i32 / 2 && y < end)
        .collect();
    rows.sort_unstable();
    rows.dedup();
    for y in rows {
        let near = |x: i32| Place { x, y, ..me };
        let best = others()
            .filter(|a| a.y < y + me.h && y < a.bottom())
            .flat_map(|a| [a.right(), a.x - me.w])
            .chain([me.x])
            .filter(|&x| x >= left && x + me.w <= right)
            .filter(|&x| is_free(p, Some(k), &near(x)))
            .min_by_key(|&x| ((x - me.x).abs(), -x));
        if let Some(x) = best {
            return near(x);
        }
    }
    Place { y: end, ..me }
}

/// Como [`push_down`], pero hacia la columna siguiente.
fn push_right(p: &mut [Place], fixed: usize) {
    let mut t: Vec<Place> = p.iter().map(|a| a.transposed()).collect();
    push_down(&mut t, fixed);
    for (a, b) in p.iter_mut().zip(t) {
        *a = b.transposed();
    }
}

/// Tamaño en casillas para mostrarlo al estirar: «1¾ × 1».
pub fn size_text(w: i32, h: i32) -> String {
    let cells = |q: i32| {
        let part = ["", "¼", "½", "¾"][q.rem_euclid(UNIT as i32) as usize];
        format!("{}{part}", q.div_euclid(UNIT as i32))
    };
    format!("{} × {}", cells(w), cells(h))
}

/// La distribución, si es correcta y cabe en la cuadrícula máxima.
fn checked(p: Vec<Place>) -> Option<Vec<Place>> {
    let s = settle(&p);
    let fits = s
        .iter()
        .all(|a| a.right() <= MAX_COLUMNS as i32 && a.bottom() <= MAX_ROWS as i32);
    (fits && !any_overlap(&p)).then_some(p)
}

/// Mueve la entrada `from` al destino. Devuelve el sitio de cada entrada en las coordenadas de
/// `base` (sin llevar al origen), o `None` si no cambiaría nada o el destino no es posible.
pub fn move_to(base: &[Place], from: usize, target: Target) -> Option<Vec<Place>> {
    let mut p = base.to_vec();
    let me = *p.get(from)?;
    match target {
        Target::At { x, y } => (p[from].x, p[from].y) = (x, y),
        Target::Swap(i) => {
            let other = *p.get(i)?;
            (p[from].x, p[from].y) = (other.x, other.y);
            (p[i].x, p[i].y) = (me.x, me.y);
            if any_overlap(&p) {
                // De distinto tamaño y no caben una en el sitio de la otra: solo se aparta.
                p[i] = other;
            }
        }
        Target::NewLine { at, x } => {
            for (i, a) in p.iter_mut().enumerate() {
                if i != from && a.y >= at {
                    a.y += me.h;
                }
            }
            (p[from].x, p[from].y) = (x, at);
        }
    }
    push_down(&mut p, from);
    let p = checked(p)?;
    (settle(&p) != settle(base)).then_some(p)
}

/// Estira (o encoge) la entrada `i` llevando su lado `side` `amount` cuartos hacia la derecha o
/// hacia abajo (negativo: izquierda o arriba). El lado opuesto no se mueve. Lo que estorbe pasa a
/// la fila siguiente (estirando a lo largo) o a la columna siguiente (hacia otras líneas).
/// Mismas coordenadas que `base`; `None` si no cabe en la cuadrícula máxima.
pub fn stretch(base: &[Place], i: usize, side: Side, amount: i32) -> Option<Vec<Place>> {
    let mut p = base.to_vec();
    let me = *p.get(i)?;
    let unit = UNIT as i32;
    let w = |n: i32| n.clamp(unit, i32::from(MAX_SPAN_W));
    let h = |n: i32| n.clamp(unit, i32::from(MAX_SPAN_H));
    match side {
        Side::Right => p[i].w = w(me.w + amount),
        Side::Left => {
            p[i].w = w(me.w - amount);
            p[i].x = me.right() - p[i].w;
        }
        Side::Bottom => p[i].h = h(me.h + amount),
        Side::Top => {
            p[i].h = h(me.h - amount);
            p[i].y = me.bottom() - p[i].h;
        }
    }
    match side {
        Side::Left | Side::Right => push_down(&mut p, i),
        Side::Top | Side::Bottom => push_right(&mut p, i),
    }
    checked(p)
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
    fn segment(&self, q: i32, len: i32) -> (i32, i32) {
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
    places: Vec<Place>,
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
        let places = places(sizes, &cols, &cap_heights(sizes, &cols, spans));
        let width = places.iter().map(Place::right).max().unwrap_or(0) as usize;
        let height = places.iter().map(Place::bottom).max().unwrap_or(0) as usize;
        Grid {
            area_t,
            along: Axis::new(area_t.left, area_t.width(), width, gap),
            cross: Axis::new(area_t.top, area_t.height(), height, gap),
            places,
        }
    }

    /// Rectángulo (transpuesto) de un sitio, aunque quede fuera del área.
    fn rect_t(&self, p: Place) -> Rect {
        let (left, right) = self.along.segment(p.x, p.w);
        let (top, bottom) = self.cross.segment(p.y, p.h);
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    fn rects_t(&self) -> Vec<Rect> {
        self.places.iter().map(|&p| self.rect_t(p)).collect()
    }

    /// Tamaño de una casilla de 1 × 1 (transpuesto).
    fn unit_t(&self) -> (i32, i32) {
        let r = self.rect_t(Place::cell(0, 0));
        (r.width(), r.height())
    }
}

/// Rectángulo de cada entrada, en el orden de la lista plana. Una casilla de tamaño
/// predeterminado mide lo mismo en toda la cuadrícula; el ancho total es el mayor final de
/// entrada y el alto total, el mayor borde inferior.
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

/// Entrada arrastrada, para calcular el destino: índice en la lista plana y distancia en píxeles
/// (a lo largo de la línea, entre líneas) desde su esquina inicial hasta el punto por el que se
/// agarró.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grab {
    pub from: usize,
    pub offset: (i32, i32),
}

/// Alineación más usada (resto respecto a `step`): con una cuadrícula que creció 1/4 por la
/// izquierda, las casillas enteras siguen encajando con las que ya había.
fn alignment(values: impl Iterator<Item = i32>, step: i32) -> i32 {
    let mut count = [0u32; UNIT];
    for v in values {
        count[v.rem_euclid(step) as usize] += 1;
    }
    let best = count.iter().copied().max().unwrap_or(0);
    count.iter().position(|&n| n == best).unwrap_or(0) as i32
}

/// Múltiplo de `step` (más la alineación) más cercano.
fn snap(v: f32, step: i32, align: i32) -> i32 {
    ((v - align as f32) / step as f32).round() as i32 * step + align
}

/// Destino correspondiente a un punto, calculado sobre la distribución actual (que no cambia
/// durante el arrastre). `None` fuera del área: soltar ahí cancela. Al arrastrar, el área llega
/// hasta una casilla más allá de cada borde, para poder ampliar la cuadrícula por cualquier lado;
/// al añadir una entrada en un hueco (sin arrastre), solo hasta `gap`.
///
/// - Cerca del borde superior o inferior de una fila (o del izquierdo o derecho de una columna):
///   línea nueva antes o después de ella.
/// - Sobre otra entrada: intercambio.
/// - Si no: la posición más cercana, redondeada al paso `step` (en cuartos), donde quedaría la
///   esquina de la entrada arrastrada. Si pisa a una vecina por poco, se pega a ella. Sin
///   arrastre, la casilla queda centrada en el punto.
///
/// Con medio paso o un cuarto, un hueco donde la entrada cabe tal cual tiene prioridad sobre la
/// línea nueva y el intercambio: así se puede bajar o subir una fracción de casilla.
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
    let g = Grid::new(area, gap, sizes, cols, spans, vertical);
    let (along, cross) = if vertical { (y, x) } else { (x, y) };
    let (unit_w, unit_h) = g.unit_t();
    let near = gap.max(2);
    let (mx, my) = match grab {
        Some(_) => (unit_w.max(near), unit_h.max(near)),
        None => (near, near),
    };
    let outer = Rect {
        left: g.area_t.left - mx,
        top: g.area_t.top - my,
        right: g.area_t.right + mx,
        bottom: g.area_t.bottom + my,
    };
    if !outer.contains(along, cross) {
        return None;
    }
    if g.places.is_empty() {
        return Some(Target::NewLine { at: 0, x: 0 });
    }
    let unit = UNIT as i32;
    let step = step.clamp(1, UNIT) as i32;
    let from = grab.map(|gr| gr.from);
    let me = from
        .and_then(|i| g.places.get(i).copied())
        .unwrap_or(Place::cell(0, 0));
    let others = || {
        g.places
            .iter()
            .enumerate()
            .filter(|&(i, _)| Some(i) != from)
            .map(|(_, p)| *p)
    };
    let (ox, oy) = grab.map_or((unit_w / 2, unit_h / 2), |gr| gr.offset);
    let (raw_x, raw_y) = (g.along.at(along - ox), g.cross.at(cross - oy));
    let mut at = Place {
        x: snap(raw_x, step, alignment(others().map(|p| p.x), step)),
        y: snap(raw_y, step, alignment(others().map(|p| p.y), step)),
        ..me
    };
    // Las filas que ya existen atraen un poco: mover a lo largo de una fila con el pulso normal
    // no la desalinea un cuarto. Al añadir, siempre la fila más cercana.
    let pull = if grab.is_some() { 0.75 } else { 2.0 };
    if let Some(row) = g
        .places
        .iter()
        .map(|p| p.y)
        .filter(|&r| (raw_y - r as f32).abs() <= pull)
        .min_by(|&a, &b| {
            (raw_y - a as f32)
                .abs()
                .total_cmp(&(raw_y - b as f32).abs())
        })
    {
        at.y = row;
    }
    if grab.is_none() {
        (at.x, at.y) = (at.x.max(0), at.y.max(0));
    }
    let free = |p: &Place| is_free(&g.places, from, p);
    let here = Target::At { x: at.x, y: at.y };
    if step < unit && free(&at) {
        return Some(here);
    }

    // Línea nueva: cerca de un borde de fila que la entrada no tendría que partir.
    let zone = (unit_h as f32 * NEW_LINE_ZONE).max(3.0) as i32;
    let last = g.places.iter().map(Place::bottom).max().unwrap_or(0);
    let edge = g
        .places
        .iter()
        .map(|p| p.y)
        .chain([last])
        .filter(|&e| {
            let start = g.cross.segment(e, unit).0;
            let after = e == 0 || cross >= start - g.cross.gap as i32 - zone;
            let before = e == last || cross < start + zone;
            after && before
        })
        .filter(|&e| {
            others().all(|p| !(p.y < e && e < p.bottom() && at.x < p.right() && p.x < at.right()))
        })
        .min_by_key(|&e| (g.cross.segment(e, unit).0 - cross).abs());
    if let Some(e) = edge {
        return Some(Target::NewLine { at: e, x: at.x });
    }
    if let Some(i) = g
        .rects_t()
        .iter()
        .position(|r| r.contains(along, cross))
        .filter(|&i| Some(i) != from)
    {
        return Some(Target::Swap(i));
    }
    if free(&at) {
        return Some(here);
    }
    // Pisa a una vecina: justo antes o después de ella, si queda cerca de donde se apunta.
    let reach = if grab.is_some() { 3.0 } else { unit as f32 };
    let beside = others()
        .filter(|p| p.y < at.bottom() && at.y < p.bottom())
        .flat_map(|p| [p.right(), p.x - at.w])
        .filter(|&x| (x as f32 - raw_x).abs() <= reach && (grab.is_some() || x >= 0))
        .filter(|&x| free(&Place { x, ..at }))
        .min_by(|&a, &b| {
            (a as f32 - raw_x)
                .abs()
                .total_cmp(&(b as f32 - raw_x).abs())
        });
    Some(match beside {
        Some(x) => Target::At { x, y: at.y },
        None => here,
    })
}

/// Marca de un sitio de la cuadrícula: (rectángulo, `true` si es el contorno de la entrada). Lo
/// que se sale del área se recorta; si queda fuera (una fila o columna que aún no existe), es una
/// barra de grosor `thickness` en ese borde.
#[allow(clippy::too_many_arguments)]
pub fn mark(
    area: Rect,
    gap: i32,
    sizes: &[usize],
    cols: &[usize],
    spans: &[Span],
    vertical: bool,
    place: Place,
    thickness: i32,
) -> (Rect, bool) {
    let g = Grid::new(area, gap, sizes, cols, spans, vertical);
    let r = g.rect_t(place);
    let a = g.area_t;
    // Recorta un tramo a [lo, hi]; `false` si lo que queda es demasiado estrecho para verse.
    let clip = |from: i32, to: i32, lo: i32, hi: i32| {
        let (f, t) = (from.max(lo - gap), to.min(hi + gap));
        if t - f >= 3 * thickness {
            (f, t, true)
        } else if from < lo {
            (lo - gap, lo - gap + thickness, false)
        } else {
            (hi + gap - thickness, hi + gap, false)
        }
    };
    let (left, right, in_x) = clip(r.left, r.right, a.left, a.right);
    let (top, bottom, in_y) = clip(r.top, r.bottom, a.top, a.bottom);
    let r = Rect {
        left,
        top,
        right,
        bottom,
    };
    (if vertical { r.transposed() } else { r }, in_x && in_y)
}

/// Marca de una línea nueva que empieza en `at`: una barra de grosor `thickness`, de lado a lado.
#[allow(clippy::too_many_arguments)]
pub fn line_mark(
    area: Rect,
    gap: i32,
    sizes: &[usize],
    cols: &[usize],
    spans: &[Span],
    vertical: bool,
    at: i32,
    thickness: i32,
) -> Rect {
    let g = Grid::new(area, gap, sizes, cols, spans, vertical);
    let a = g.area_t;
    let y = g.cross.segment(at, UNIT as i32).0 - gap / 2;
    let y = y.clamp(a.top - gap / 2, a.bottom + gap / 2) - thickness / 2;
    let r = Rect {
        left: a.left,
        top: y,
        right: a.right,
        bottom: y + thickness,
    };
    if vertical {
        r.transposed()
    } else {
        r
    }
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
        Span::new(w, h)
    }

    /// Destino en líneas y columnas: más cómodo para cuadrículas alineadas.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Cell {
        Cell { line: usize, col: usize },
        NewLine { at: usize, col: usize },
    }

    /// Mueve una entrada y devuelve la distribución como se guarda. Soltar justo donde empieza
    /// otra entrada es soltar sobre ella.
    fn apply<T: Copy>(
        items: &[T],
        sizes: &[usize],
        cols: &[usize],
        spans: &[Span],
        from: usize,
        target: Cell,
    ) -> Option<(Vec<T>, Vec<usize>, Vec<usize>)> {
        let base = places(sizes, cols, spans);
        let unit = UNIT as i32;
        let target = match target {
            Cell::Cell { line, col } => {
                let (x, y) = (col as i32, line as i32 * unit);
                let there = |p: &Place| (p.x, p.y) == (x, y);
                match base.iter().position(there).filter(|&i| i != from) {
                    Some(i) => Target::Swap(i),
                    None => Target::At { x, y },
                }
            }
            Cell::NewLine { at, col } => Target::NewLine {
                at: at as i32 * unit,
                x: col as i32,
            },
        };
        let new = to_lines(items, &move_to(&base, from, target)?);
        assert_grid(&new.sizes, &new.cols, &new.spans);
        Some((new.items, new.sizes, new.cols))
    }

    /// [`super::target_at`] en líneas y columnas.
    #[allow(clippy::too_many_arguments)]
    fn target_at(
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
    ) -> Option<Cell> {
        let t = super::target_at(area, gap, sizes, cols, spans, vertical, x, y, grab, step)?;
        let base = places(sizes, cols, spans);
        let cell = |x: i32, y: i32| Cell::Cell {
            line: y as usize / UNIT,
            col: x as usize,
        };
        Some(match t {
            Target::At { x, y } => cell(x, y),
            Target::Swap(i) => cell(base[i].x, base[i].y),
            Target::NewLine { at, x } => Cell::NewLine {
                at: at as usize / UNIT,
                col: x as usize,
            },
        })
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
                Cell::Cell { line: 2, col },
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
            Cell::Cell { line: 2, col: 12 },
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
            Cell::Cell { line: 1, col: 12 },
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
        // Media casilla: Z a mitad de la columna 3 pisa a Num 1, que pasa a una fila nueva (no hay
        // ninguna debajo) en su misma columna.
        let (i, s, c) = apply(
            &items,
            &sizes,
            &cols,
            &spans,
            14,
            Cell::Cell { line: 2, col: 14 },
        )
        .unwrap();
        assert_eq!(s, vec![7, 7, 5, 1]);
        assert_eq!((i[19], c[19]), ("N1", 16));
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
                Cell::Cell { line: 1, col },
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
    fn swapping_keeps_each_size_and_makes_room_when_it_does_not_fit() {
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
            Cell::Cell { line: 0, col: 8 },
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
            Cell::Cell { line: 0, col: 0 },
        );
        assert_eq!(r, Some((vec!["B", "A", "C"], vec![2, 1], vec![0, 8, 0])));
        // Con A de dos líneas de alto: C, puesta bajo su primera línea, la aparta
        // a la fila siguiente, a su lado.
        let tall = [sp(4, 8), sp(4, 4), sp(4, 4)];
        let r = apply(
            &items,
            &sizes,
            &[0, 8, 4],
            &tall,
            2,
            Cell::Cell { line: 1, col: 0 },
        );
        assert_eq!(r, Some((vec!["B", "C", "A"], vec![1, 2], vec![8, 0, 4])));
        // B (1 casilla) sobre A (2) en una fila donde A no cabe en el sitio de B.
        let r = apply(
            &["B", "K", "A"],
            &[3],
            &[0, 4, 8],
            &[sp(4, 4), sp(4, 4), sp(8, 4)],
            0,
            Cell::Cell { line: 0, col: 8 },
        );
        assert_eq!(
            r,
            Some((vec!["K", "B", "A"], vec![2, 1], vec![0, 4, 4])),
            "A no cabe en el sitio de B: baja a la fila siguiente (y la columna de B, vacía, se quita)"
        );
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
            Cell::NewLine { at: 1, col: 8 },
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
            Cell::Cell { line: 1, col: 12 },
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
                    Cell::Cell { line, col }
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
                    Cell::NewLine { at, col: 0 }
                ),
                None
            );
        }
        // Destinos inválidos.
        assert_eq!(
            apply(&one, &[4], &c4, &d(4), 9, Cell::NewLine { at: 0, col: 0 }),
            None
        );
        let far = MAX_COLUMNS - 3;
        assert_eq!(
            apply(&one, &[4], &c4, &d(4), 1, Cell::Cell { line: 0, col: far }),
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

    /// Comprueba una distribución recién calculada (en coordenadas de `base`).
    fn check(base: &[Place], new: &[Place], who: usize, pushed_by: &str) {
        assert_eq!(base.len(), new.len());
        assert!(!any_overlap(new), "{pushed_by}: {new:?}");
        for (i, (a, b)) in base.iter().zip(new).enumerate() {
            if i != who {
                assert_eq!(
                    (a.w, a.h),
                    (b.w, b.h),
                    "{pushed_by}: solo cambia de tamaño una"
                );
            }
        }
        // Guardar y volver a leer da lo mismo, llevado al origen.
        let ids: Vec<usize> = (0..new.len()).collect();
        let l = to_lines(&ids, new);
        assert_grid(&l.sizes, &l.cols, &l.spans);
        let back = places(&l.sizes, &l.cols, &l.spans);
        let settled = settle(new);
        for (k, &i) in l.items.iter().enumerate() {
            assert_eq!(back[k], settled[i]);
        }
        assert_eq!(cap_heights(&l.sizes, &l.cols, &l.spans), l.spans);
        let (_, cols, moved) = fit(&l.items, &l.sizes, &some(&l.cols), &l.spans);
        assert_eq!((cols, moved), (l.cols, vec![]));
    }

    #[test]
    fn random_moves_and_stretches_never_lose_or_overlap_entries() {
        let mut rng = Lcg(7);
        let mut p: Vec<Place> = (0..32)
            .map(|i| Place::cell(4 * (i % 8), 4 * (i / 8)))
            .collect();
        let (mut moved, mut stretched, mut pushed) = (0, 0, 0);
        for n in 0..20_000 {
            let i = rng.next(p.len());
            let (x, y) = (rng.next(48) as i32 - 6, rng.next(28) as i32 - 6);
            if n % 2 == 0 {
                let target = match rng.next(6) {
                    0 => Target::NewLine { at: y.max(0), x },
                    1 => Target::Swap(rng.next(p.len())),
                    _ => Target::At { x, y },
                };
                let Some(new) = move_to(&p, i, target) else {
                    continue;
                };
                check(&p, &new, i, "mover");
                assert_eq!((p[i].w, p[i].h), (new[i].w, new[i].h));
                if let Target::At { x, y } = target {
                    assert_eq!((new[i].x, new[i].y), (x, y));
                    // Solo se mueven las que estorbaban.
                    for k in (0..p.len()).filter(|&k| k != i) {
                        assert_eq!(new[k] != p[k], p[k].overlaps(&new[i]), "entrada {k}");
                    }
                }
                p = settle(&new);
                assert_eq!(p.iter().map(|a| a.x).min(), Some(0), "sin columnas vacías");
                assert_eq!(p.iter().map(|a| a.y).min(), Some(0), "sin filas vacías");
                moved += 1;
            } else {
                let sides = [Side::Left, Side::Right, Side::Top, Side::Bottom];
                let side = sides[rng.next(4)];
                let amount = rng.next(13) as i32 - 6;
                let Some(new) = stretch(&p, i, side, amount) else {
                    continue;
                };
                check(&p, &new, i, "estirar");
                // El lado opuesto no se mueve.
                let (a, b) = (p[i], new[i]);
                match side {
                    Side::Left => assert_eq!((a.right(), a.y, a.h), (b.right(), b.y, b.h)),
                    Side::Right => assert_eq!((a.x, a.y, a.h), (b.x, b.y, b.h)),
                    Side::Top => assert_eq!((a.bottom(), a.x, a.w), (b.bottom(), b.x, b.w)),
                    Side::Bottom => assert_eq!((a.y, a.x, a.w), (b.y, b.x, b.w)),
                }
                for k in (0..p.len()).filter(|&k| k != i) {
                    assert_eq!(new[k] != p[k], p[k].overlaps(&new[i]), "entrada {k}");
                    pushed += usize::from(new[k] != p[k]);
                }
                p = settle(&new);
                assert_eq!(p.iter().map(|a| a.x).min(), Some(0), "sin columnas vacías");
                assert_eq!(p.iter().map(|a| a.y).min(), Some(0), "sin filas vacías");
                stretched += 1;
            }
        }
        assert!(moved > 5_000 && stretched > 5_000, "{moved} {stretched}");
        assert!(pushed > 500, "{pushed}");
    }

    #[test]
    fn sizes_are_shown_in_cells() {
        assert_eq!(size_text(7, 4), "1¾ × 1");
        assert_eq!(size_text(10, 5), "2½ × 1¼");
    }

    #[test]
    fn stretching_works_from_the_four_sides() {
        // Una tecla sola en el centro de un hueco: crece hacia cada lado sin mover el opuesto.
        let base = [Place::cell(0, 0), Place::cell(12, 8), Place::cell(24, 16)];
        let at = |side: Side, amount: i32| {
            let p = stretch(&base, 1, side, amount).unwrap();
            assert_eq!((p[0], p[2]), (base[0], base[2]), "nadie estorba");
            (p[1].x, p[1].y, p[1].w, p[1].h)
        };
        assert_eq!(at(Side::Right, 3), (12, 8, 7, 4));
        assert_eq!(at(Side::Left, -3), (9, 8, 7, 4));
        assert_eq!(at(Side::Bottom, 2), (12, 8, 4, 6));
        assert_eq!(at(Side::Top, -2), (12, 6, 4, 6));
        // Nunca menos de una casilla ni más del máximo.
        assert_eq!(at(Side::Left, 9), (12, 8, 4, 4));
        assert_eq!(at(Side::Top, 9), (12, 8, 4, 4));
        assert_eq!(at(Side::Right, 99).2, i32::from(MAX_SPAN_W));
    }

    #[test]
    fn stretching_past_the_first_edge_grows_the_grid_on_that_side() {
        // Q W / A S: Q se estira un cuarto a la izquierda y todo lo demás conserva su sitio
        // respecto a ella (la cuadrícula gana un cuarto por la izquierda).
        let base = places(&[2, 2], &[0, 4, 0, 4], &d(4));
        let p = stretch(&base, 0, Side::Left, -1).unwrap();
        assert_eq!(
            p[0].x, -1,
            "en coordenadas de antes: se dibuja sin cambiar de escala"
        );
        let l = to_lines(&["Q", "W", "A", "S"], &p);
        assert_eq!((l.sizes, l.cols), (vec![2, 2], vec![0, 5, 1, 5]));
        assert_eq!(l.spans[0], sp(5, 4));
        // Hacia arriba, media casilla: las demás empiezan media casilla más abajo.
        let p = stretch(&base, 0, Side::Top, -2).unwrap();
        let l = to_lines(&["Q", "W", "A", "S"], &p);
        assert_eq!(l.items, vec!["Q", "W", "A", "S"]);
        assert_eq!(l.spans[0], sp(4, 6));
        assert_eq!(
            l.spans[1],
            Span {
                w: 4,
                h: 4,
                drop: 2
            }
        );
        assert_eq!(
            l.spans[2],
            Span {
                w: 4,
                h: 4,
                drop: 2
            }
        );
        // Mover más allá del borde izquierdo o superior, igual.
        let p = move_to(&base, 3, Target::At { x: -4, y: 4 }).unwrap();
        let l = to_lines(&["Q", "W", "A", "S"], &p);
        assert_eq!(
            (l.items, l.cols),
            (vec!["Q", "W", "S", "A"], vec![4, 8, 0, 4])
        );
        let p = move_to(&base, 3, Target::At { x: 4, y: -4 }).unwrap();
        let l = to_lines(&["Q", "W", "A", "S"], &p);
        assert_eq!(
            (l.items, l.sizes),
            (vec!["S", "Q", "W", "A"], vec![1, 2, 1])
        );
    }

    #[test]
    fn shrinking_back_removes_the_space_that_stretching_created() {
        // Q W · E / · A S (A desplazada media casilla): estirar cualquiera hacia fuera por
        // cualquier lado, soltar, y devolverla a su tamaño por el mismo lado deja todo como estaba.
        let base = places(&[3, 2], &[0, 4, 12, 2, 6], &d(5));
        let release = |p: &[Place]| settle(p);
        for i in 0..base.len() {
            for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
                for amount in 1..=16 {
                    let out = if matches!(side, Side::Left | Side::Top) {
                        -amount
                    } else {
                        amount
                    };
                    let p = stretch(&base, i, side, out).unwrap();
                    if (0..base.len()).any(|k| k != i && p[k] != base[k]) {
                        continue; // apartó a otra: esa ya no vuelve sola
                    }
                    let p = release(&p);
                    let grown = p[i].w - base[i].w + p[i].h - base[i].h;
                    let back = if out < 0 { grown } else { -grown };
                    let p = release(&stretch(&p, i, side, back).unwrap());
                    assert_eq!(p, base, "entrada {i}, {side:?} {amount}");
                }
            }
        }
        // Una distribución guardada con columnas vacías a la izquierda empieza en la primera
        // entrada; las distancias entre ellas (y los huecos) se conservan.
        let l = to_lines(
            &["Q", "W", "N7", "A", "Z"],
            &places(&[3, 1, 1], &[15, 19, 40, 16, 17], &d(5)),
        );
        assert_eq!((l.sizes, l.cols), (vec![3, 1, 1], vec![0, 4, 25, 1, 2]));
    }

    #[test]
    fn an_entry_in_the_way_goes_to_the_next_row_or_column() {
        // Q W E · / A · · ·
        let names = ["Q", "W", "E", "A"];
        let base = places(&[3, 1], &[0, 4, 8, 0], &d(4));
        let line = |p: &[Place]| {
            let l = to_lines(&names, p);
            (l.items, l.sizes, l.cols)
        };
        // Q hacia la derecha: W pasa a la fila de abajo, en su misma columna.
        let p = stretch(&base, 0, Side::Right, 1).unwrap();
        assert_eq!((p[1].x, p[1].y), (4, 4));
        assert_eq!(p[2], base[2], "E no estorba");
        // Dos casillas: E también; su columna de abajo está libre.
        let p = stretch(&base, 0, Side::Right, 8).unwrap();
        assert_eq!(
            line(&p),
            (vec!["Q", "A", "W", "E"], vec![1, 3], vec![0, 0, 4, 8])
        );
        // E hacia la izquierda: igual, por el otro lado.
        let p = stretch(&base, 2, Side::Left, -2).unwrap();
        assert_eq!((p[1].x, p[1].y), (4, 4));
        // Al volver atrás en el mismo gesto, W recupera su sitio (se calcula desde el original).
        assert_eq!(stretch(&base, 0, Side::Right, 0).unwrap(), base);
        // Con el sitio de abajo ocupado, el hueco más cercano de esa fila.
        let full = places(&[3, 2], &[0, 4, 8, 0, 4], &d(5));
        let p = stretch(&full, 0, Side::Right, 1).unwrap();
        assert_eq!((p[1].x, p[1].y), (8, 4));
        // Sin sitio en ninguna fila, una nueva al final.
        let full = places(&[3, 3], &[0, 4, 8, 0, 4, 8], &d(6));
        let p = stretch(&full, 0, Side::Right, 1).unwrap();
        assert_eq!((p[1].x, p[1].y), (4, 8));
        // En vertical: Q hacia abajo aparta a A a la columna siguiente…
        let p = stretch(&base, 0, Side::Bottom, 1).unwrap();
        assert_eq!((p[3].x, p[3].y), (4, 4));
        // …y A hacia arriba aparta a Q; las columnas de W y E tienen sitio debajo de ellas.
        let p = stretch(&base, 3, Side::Top, -1).unwrap();
        assert_eq!((p[0].x, p[0].y), (4, 4));
        // Una entrada ancha que sube aparta a las de encima a los huecos más cercanos de su derecha.
        let rows = places(
            &[3, 1],
            &[0, 4, 8, 0],
            &[sp(4, 4), sp(4, 4), sp(4, 4), sp(12, 4)],
        );
        let p = stretch(&rows, 3, Side::Top, -1).unwrap();
        let at: Vec<_> = p[..3].iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(at, vec![(12, 0), (12, 4), (16, 0)]);
        // Sin sitio en ninguna columna, una nueva al final.
        let p = stretch(&full, 0, Side::Bottom, 1).unwrap();
        assert_eq!((p[3].x, p[3].y), (12, 4));
    }

    #[test]
    fn dragging_reaches_every_side_and_fractions_of_a_row() {
        let (sizes, cols, spans) = ([3, 2], [0, 4, 8, 0, 4], d(5));
        let c = cells(AREA, GAP, &sizes, &cols, &spans, false);
        let (w, h) = (c[0].width(), c[0].height());
        // Se arrastra S (índice 4), agarrada por su centro.
        let grab = Some(Grab {
            from: 4,
            offset: (w / 2, h / 2),
        });
        let (qx, qy) = ((w + GAP) as f32 / 4.0, (h + GAP) as f32 / 4.0);
        // Punto que deja su esquina en (x, y) cuartos.
        let at = |x: f32, y: f32, step: usize| {
            let px = AREA.left + w / 2 + (x * qx).round() as i32;
            let py = AREA.top + h / 2 + (y * qy).round() as i32;
            super::target_at(AREA, GAP, &sizes, &cols, &spans, false, px, py, grab, step)
        };
        // Un cuarto y media casilla hacia abajo y hacia arriba en el hueco de la derecha.
        assert_eq!(at(8.0, 5.0, 1), Some(Target::At { x: 8, y: 5 }));
        assert_eq!(at(8.0, 6.1, 2), Some(Target::At { x: 8, y: 6 }));
        // Un pequeño desvío no la saca de la fila.
        assert_eq!(at(8.0, 4.6, 1), Some(Target::At { x: 8, y: 4 }));
        assert_eq!(at(9.1, 3.5, 1), Some(Target::At { x: 9, y: 4 }));
        // Antes del borde izquierdo: libre si no hay nadie en esa fila.
        let grab_a = |x: f32, y: f32, step: usize| {
            let g = Some(Grab {
                from: 3,
                offset: (w / 2, h / 2),
            });
            let px = AREA.left + w / 2 + (x * qx).round() as i32;
            let py = AREA.top + h / 2 + (y * qy).round() as i32;
            super::target_at(AREA, GAP, &sizes, &cols, &spans, false, px, py, g, step)
        };
        assert_eq!(grab_a(-1.0, 4.0, 1), Some(Target::At { x: -1, y: 4 }));
        assert_eq!(grab_a(-4.0, 4.0, 4), Some(Target::At { x: -4, y: 4 }));
        // Por encima de la primera fila y por debajo de la última: fila nueva con paso entero.
        assert_eq!(at(4.0, -3.0, 4), Some(Target::NewLine { at: 0, x: 4 }));
        assert_eq!(at(4.0, 7.5, 4), Some(Target::NewLine { at: 8, x: 4 }));
        // Con pasos de 1/4, justo la fracción pedida.
        assert_eq!(at(4.0, -5.0, 1), Some(Target::At { x: 4, y: -5 }));
        // Encima de otra: intercambio. Muy lejos: nada.
        assert_eq!(at(0.0, 0.0, 1), Some(Target::Swap(0)));
        assert_eq!(at(-12.0, 0.0, 1), None);
    }

    #[test]
    fn whole_cells_stay_aligned_after_growing_by_a_quarter() {
        // La cuadrícula creció un cuarto por la izquierda: las demás empiezan en 1, 5, 9…
        let (sizes, cols) = ([3, 2], [0, 5, 9, 1, 5]);
        let mut spans = d(5);
        spans[0] = sp(5, 4);
        let c = cells(AREA, GAP, &sizes, &cols, &spans, false);
        let grab = Some(Grab {
            from: 4,
            offset: (c[4].width() / 2, c[4].height() / 2),
        });
        let (x, y) = ((c[2].left + c[2].right) / 2, (c[4].top + c[4].bottom) / 2);
        let t = super::target_at(AREA, GAP, &sizes, &cols, &spans, false, x, y, grab, 4);
        assert_eq!(t, Some(Target::At { x: 9, y: 4 }), "debajo de la de arriba");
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
                assert_eq!(t(cx, cy), Some(Cell::Cell { line, col }));
                let (a, b) = if vertical {
                    ((cx, r.top + 1), (cx, r.bottom - 1))
                } else {
                    ((r.left + 1, cy), (r.right - 1, cy))
                };
                assert_eq!(t(a.0, a.1), Some(Cell::Cell { line, col }));
                assert_eq!(t(b.0, b.1), Some(Cell::Cell { line, col }));
                // Bordes de la línea: línea nueva antes / después, en la misma columna.
                let (edge_a, edge_b) = if vertical {
                    ((r.left + 1, cy), (r.right - 2, cy))
                } else {
                    ((cx, r.top + 1), (cx, r.bottom - 2))
                };
                assert_eq!(t(edge_a.0, edge_a.1), Some(Cell::NewLine { at: line, col }));
                assert_eq!(
                    t(edge_b.0, edge_b.1),
                    Some(Cell::NewLine { at: line + 1, col })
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
            assert_eq!(t(x, y), Some(Cell::Cell { line: 2, col: 12 }));
            // Justo a la derecha de la última columna: una columna nueva.
            let last = c[6];
            let (x, y) = if vertical {
                ((last.left + last.right) / 2, AREA.bottom + 1)
            } else {
                (AREA.right + 1, (last.top + last.bottom) / 2)
            };
            assert_eq!(t(x, y), Some(Cell::Cell { line: 0, col: 28 }));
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
        let grab = Some(Grab {
            from: 0,
            offset: (0, c[0].height() / 2),
        });
        let at = |quarters: f32, step: usize| {
            let x = AREA.left + (quarters * qpx).round() as i32;
            target_at(AREA, GAP, &sizes, &cols, &spans, false, x, y, grab, step)
        };
        assert_eq!(at(9.2, 4), Some(Cell::Cell { line: 0, col: 8 }));
        assert_eq!(at(9.2, 2), Some(Cell::Cell { line: 0, col: 10 }));
        assert_eq!(at(9.2, 1), Some(Cell::Cell { line: 0, col: 9 }));
        assert_eq!(at(10.6, 1), Some(Cell::Cell { line: 0, col: 11 }));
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
    fn marks_show_the_target_even_outside_the_area() {
        let (sizes, cols, spans) = (OSU_SIZES, osu_cols(), d(20));
        let c = cells(AREA, GAP, &sizes, &cols, &spans, false);
        let mark = |x: i32, y: i32, w: i32, vertical: bool| {
            let place = Place {
                w,
                ..Place::cell(x, y)
            };
            super::mark(AREA, GAP, &sizes, &cols, &spans, vertical, place, 4)
        };
        // Celda ocupada (Num 1) y hueco (fila 3, columna 3): su propio rectángulo.
        assert_eq!(mark(16, 8, 4, false), (c[17], true));
        let (gap_cell, frame) = mark(12, 8, 4, false);
        assert!(frame);
        assert_eq!((gap_cell.left, gap_cell.right), (c[10].left, c[10].right));
        assert_eq!((gap_cell.top, gap_cell.bottom), (c[16].top, c[16].bottom));
        // Una entrada estirada (1,5 casillas) marca su propio tamaño.
        let (wide, _) = mark(0, 0, 6, false);
        assert!(
            wide.right > c[0].right && wide.right < c[1].right,
            "{wide:?}"
        );
        // Una fila o columna que aún no existe: una barra en ese borde, sin salirse.
        for (x, y) in [(-4, 4), (28, 4), (4, -4), (4, 12)] {
            for vertical in [false, true] {
                let (bar, frame) = mark(x, y, 4, vertical);
                assert!(!frame, "{x},{y}");
                assert_eq!(bar.width().min(bar.height()), 4, "{bar:?}");
                assert!(bar.left >= AREA.left - GAP && bar.right <= AREA.right + GAP);
                assert!(bar.top >= AREA.top - GAP && bar.bottom <= AREA.bottom + GAP);
            }
        }
        // Línea nueva: barra entre líneas, a todo lo ancho.
        let line = |at: i32, v: bool| line_mark(AREA, GAP, &sizes, &cols, &spans, v, at, 4);
        let bar = line(4, false);
        assert!(
            bar.top < c[7].top && bar.bottom > c[0].bottom - 2,
            "{bar:?}"
        );
        assert_eq!((bar.left, bar.right), (AREA.left, AREA.right));
        let bar = line(12, true);
        assert_eq!((bar.top, bar.bottom), (AREA.top, AREA.bottom));
        assert!(bar.left >= AREA.right - 4);
    }
}
