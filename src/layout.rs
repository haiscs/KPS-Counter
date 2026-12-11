//! Distribución visual de las entradas monitorizadas.
//!
//! Las entradas se organizan en **líneas**. Con orientación horizontal cada línea es una fila
//! (las líneas se apilan de arriba abajo); con orientación vertical cada línea es una columna (se
//! colocan de izquierda a derecha). Así se obtienen distribuciones horizontales (una línea),
//! verticales (una columna) o mixtas (varias filas o columnas de longitudes distintas).
//!
//! La distribución se guarda como la lista plana de entradas, el tamaño de cada línea y la
//! **columna** de cada entrada dentro de su línea. Las columnas de una
//! línea son estrictamente crecientes pero pueden dejar huecos: una entrada en la columna 4 se
//! dibuja en la columna 4 aunque las columnas 3 y anteriores estén vacías. Nada se compacta
//! automáticamente. El ancho de la cuadrícula es la mayor columna usada + 1.
//!
//! Este módulo no depende de Win32: la geometría, el cálculo del destino de un arrastre y la
//! operación de mover son funciones puras que se prueban de forma exhaustiva.
//!
//! Estabilidad del arrastrar y soltar:
//! - La geometría no cambia durante un arrastre: el destino se calcula siempre sobre la
//!   distribución original, así que la misma posición del cursor da siempre el mismo destino
//!   (sin oscilaciones ni saltos).
//! - [`apply`] no modifica nada: devuelve la distribución nueva, o `None` si el resultado sería
//!   idéntico (soltar en el mismo sitio) o el destino no es válido. El llamador solo la adopta al
//!   soltar; cancelar es simplemente no llamarla.
//! - Soltar sobre una celda vacía coloca ahí la entrada; sobre una celda ocupada, las dos
//!   entradas se intercambian. Ninguna otra entrada cambia de sitio.
//! - El resultado contiene exactamente las mismas entradas (se mueve una, nunca se duplica ni se
//!   pierde), ninguna celda con dos entradas y nunca líneas vacías.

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

/// Destino de una entrada arrastrada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Celda `col` de la línea `line`: si está vacía la entrada se coloca ahí; si la ocupa otra
    /// entrada, las dos se intercambian.
    Cell { line: usize, col: usize },
    /// Crear una línea nueva en la posición `at` (0 = antes de la primera), con la entrada en la
    /// columna `col`.
    NewLine { at: usize, col: usize },
}

/// Columnas máximas de la cuadrícula. Una entrada con una columna mayor (p. ej. en un archivo
/// editado a mano) se recoloca en la primera celda libre de su línea.
pub const MAX_COLUMNS: usize = 64;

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

/// Columnas consecutivas (0, 1, 2…) en cada línea: la distribución compacta de versiones
/// anteriores, sin huecos.
pub fn sequential_cols(sizes: &[usize]) -> Vec<usize> {
    sizes.iter().flat_map(|&n| 0..n).collect()
}

/// Ancho de la cuadrícula: mayor columna usada + 1 (0 sin entradas).
pub fn grid_width(cols: &[usize]) -> usize {
    cols.iter().max().map_or(0, |&c| c + 1)
}

/// `cols` si es coherente con `sizes` (una columna por entrada); si no, las columnas
/// consecutivas.
fn coherent_cols(sizes: &[usize], cols: &[usize]) -> Vec<usize> {
    if cols.len() == sizes.iter().sum::<usize>() {
        cols.to_vec()
    } else {
        sequential_cols(sizes)
    }
}

/// Hace coherentes las columnas de una distribución. `cols[i]` es la columna pedida para la
/// entrada `i`; `None` = justo después de la entrada anterior de su línea (p. ej. una entrada
/// recién añadida al final). Dentro de cada línea:
/// - las columnas válidas (menores que [`MAX_COLUMNS`] y no repetidas) se respetan tal cual,
///   con sus huecos: nada se compacta;
/// - una columna repetida o fuera del ancho máximo se sustituye por la **primera celda libre**
///   de la línea, y la entrada se devuelve en la lista de recolocadas (para avisar);
/// - las entradas quedan ordenadas por columna.
///
/// Devuelve (entradas, columnas, recolocadas). Ninguna entrada se pierde ni se duplica.
pub fn fit<T: Copy>(
    items: &[T],
    sizes: &[usize],
    cols: &[Option<usize>],
) -> (Vec<T>, Vec<usize>, Vec<T>) {
    let mut out_items = Vec::with_capacity(items.len());
    let mut out_cols = Vec::with_capacity(items.len());
    let mut moved = Vec::new();
    let mut start = 0;
    for line in split(items, sizes) {
        let wanted = |i: usize| cols.get(start + i).copied().flatten();
        let mut taken = vec![false; MAX_COLUMNS.max(line.len())];
        let mut assigned: Vec<Option<usize>> = vec![None; line.len()];
        for (i, slot) in assigned.iter_mut().enumerate() {
            if let Some(c) = wanted(i).filter(|&c| c < MAX_COLUMNS && !taken[c]) {
                taken[c] = true;
                *slot = Some(c);
            }
        }
        for i in 0..line.len() {
            if assigned[i].is_some() {
                continue;
            }
            let from = if wanted(i).is_none() {
                i.checked_sub(1)
                    .and_then(|p| assigned[p])
                    .map_or(0, |c| c + 1)
            } else {
                moved.push(line[i]);
                0
            };
            let c = (from..taken.len())
                .chain(0..from.min(taken.len()))
                .find(|&c| !taken[c])
                .expect("una línea tiene más celdas que entradas");
            taken[c] = true;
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

/// Mueve la entrada `from` (índice en la lista plana) al destino. Devuelve la distribución
/// resultante (entradas, tamaños, columnas), o `None` si no cambia nada o el destino no es
/// válido. No modifica los datos de entrada (operación transaccional). Solo cambian de sitio la
/// entrada movida y, si la celda de destino estaba ocupada, la entrada con la que se
/// intercambia; los huecos se respetan.
pub fn apply<T: Copy + PartialEq>(
    items: &[T],
    sizes: &[usize],
    cols: &[usize],
    from: usize,
    target: Target,
) -> Option<(Vec<T>, Vec<usize>, Vec<usize>)> {
    let cols = coherent_cols(sizes, cols);
    let pairs: Vec<(usize, T)> = cols.iter().copied().zip(items.iter().copied()).collect();
    let mut lines = split(&pairs, sizes);
    let original_sizes: Vec<usize> = lines.iter().map(Vec::len).collect();
    let (from_line, from_index) = position(&original_sizes, from)?;
    let (from_col, item) = lines[from_line].remove(from_index);
    match target {
        Target::Cell { line, col } => {
            if col >= MAX_COLUMNS || line >= lines.len() {
                return None;
            }
            if let Some(k) = lines[line].iter().position(|&(c, _)| c == col) {
                // Celda ocupada: intercambio (la otra entrada pasa a la celda de origen).
                let (_, other) = lines[line].remove(k);
                lines[from_line].push((from_col, other));
            }
            lines[line].push((col, item));
        }
        Target::NewLine { at, col } => {
            if at > lines.len() || col >= MAX_COLUMNS {
                return None;
            }
            lines.insert(at, vec![(col, item)]);
        }
    }
    for line in &mut lines {
        line.sort_by_key(|&(c, _)| c);
    }
    let (flat, new_sizes) = join(lines);
    let new_items: Vec<T> = flat.iter().map(|&(_, t)| t).collect();
    let new_cols: Vec<usize> = flat.iter().map(|&(c, _)| c).collect();
    if new_items == items && new_cols == cols && new_sizes == original_sizes {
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

/// Rectángulo de cada entrada, en el orden de la lista plana. Todas las celdas tienen el mismo
/// tamaño: el ancho de la cuadrícula es la mayor columna usada + 1, y cada entrada se dibuja en
/// su columna (los huecos quedan vacíos).
pub fn cells(area: Rect, gap: i32, sizes: &[usize], cols: &[usize], vertical: bool) -> Vec<Rect> {
    let area_t = if vertical { area.transposed() } else { area };
    let cols = coherent_cols(sizes, cols);
    let (band, band_step) = tracks(area_t.height(), sizes.len(), gap);
    let (cell, cell_step) = tracks(area_t.width(), grid_width(&cols), gap);
    let mut out = Vec::with_capacity(cols.len());
    let mut i = 0;
    for (line, &size) in sizes.iter().enumerate() {
        let top = area_t.top + line as i32 * band_step;
        for _ in 0..size {
            let left = area_t.left + cols[i] as i32 * cell_step;
            let r = Rect {
                left,
                top,
                right: left + cell,
                bottom: top + band,
            };
            out.push(if vertical { r.transposed() } else { r });
            i += 1;
        }
    }
    out
}

/// Índice (en la lista plana) de la celda bajo el punto.
pub fn cell_at(cells: &[Rect], x: i32, y: i32) -> Option<usize> {
    cells.iter().position(|c| c.contains(x, y))
}

/// Fracción de la altura de una línea, junto a cada borde, que crea una línea nueva al soltar.
const NEW_LINE_ZONE: f32 = 0.22;

/// Línea y columna de la cuadrícula bajo un punto (coordenadas ya transpuestas si es vertical):
/// (línea, desplazamiento dentro de la línea, columna). La columna es `ancho` (una columna
/// nueva) si el punto queda a la derecha de la última columna.
fn grid_pos(
    area_t: Rect,
    gap: i32,
    lines: usize,
    width: usize,
    along: i32,
    cross: i32,
) -> (usize, i32, usize) {
    let (_, band_step) = tracks(area_t.height(), lines, gap);
    let (cell, cell_step) = tracks(area_t.width(), width, gap);
    let rel = cross - area_t.top;
    let line = (rel.max(0) / band_step).min(lines as i32 - 1) as usize;
    let offset = rel - line as i32 * band_step; // puede caer en el hueco tras la línea
    let rel = along - area_t.left;
    let last_right = (width as i32 - 1) * cell_step + cell;
    let col = if rel >= last_right {
        width
    } else {
        ((rel.max(0) / cell_step) as usize).min(width - 1)
    };
    (line, offset, col)
}

/// Destino correspondiente a un punto, calculado sobre la distribución actual (que no cambia
/// durante el arrastre). `None` fuera del área (con un margen de `gap`): soltar ahí cancela.
///
/// - Cerca del borde superior o inferior de una fila (o del izquierdo o derecho de una columna):
///   línea nueva antes o después de ella, en la columna bajo el cursor.
/// - En el resto de la fila: la celda bajo el cursor (vacía u ocupada). Justo a la derecha de la
///   última columna: una columna nueva.
pub fn target_at(
    area: Rect,
    gap: i32,
    sizes: &[usize],
    cols: &[usize],
    vertical: bool,
    x: i32,
    y: i32,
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
    let (area_t, along, cross) = if vertical {
        (area.transposed(), y, x)
    } else {
        (area, x, y)
    };
    let cols = coherent_cols(sizes, cols);
    let width = grid_width(&cols).max(1);
    let (band, _) = tracks(area_t.height(), sizes.len(), gap);
    let (line, offset, col) = grid_pos(area_t, gap, sizes.len(), width, along, cross);
    let col = col.min(MAX_COLUMNS - 1);
    let zone = ((band as f32 * NEW_LINE_ZONE) as i32).max(3);
    if offset < zone {
        return Some(Target::NewLine { at: line, col });
    }
    if offset >= band - zone {
        return Some(Target::NewLine { at: line + 1, col });
    }
    Some(Target::Cell { line, col })
}

/// Marca del destino: (rectángulo, `true` si es el contorno de una celda). Para una celda de
/// la cuadrícula es la propia celda; para una línea nueva, una barra de grosor `thickness` entre
/// líneas; para una columna nueva, una barra a la derecha de la última columna.
pub fn indicator(
    area: Rect,
    gap: i32,
    sizes: &[usize],
    cols: &[usize],
    vertical: bool,
    target: Target,
    thickness: i32,
) -> (Rect, bool) {
    let area_t = if vertical { area.transposed() } else { area };
    let cols = coherent_cols(sizes, cols);
    let width = grid_width(&cols).max(1);
    let (band, band_step) = tracks(area_t.height(), sizes.len(), gap);
    let (cell, cell_step) = tracks(area_t.width(), width, gap);
    let half = thickness / 2;
    let (r, frame) = match target {
        Target::Cell { line, col } if col < width => {
            let left = area_t.left + col as i32 * cell_step;
            let top = area_t.top + line as i32 * band_step;
            (
                Rect {
                    left,
                    top,
                    right: left + cell,
                    bottom: top + band,
                },
                true,
            )
        }
        Target::Cell { line, .. } => {
            let x = (area_t.left + (width as i32 - 1) * cell_step + cell + gap / 2)
                .min(area_t.right + gap / 2);
            let top = area_t.top + line as i32 * band_step;
            (
                Rect {
                    left: x - half,
                    top,
                    right: x - half + thickness,
                    bottom: top + band,
                },
                false,
            )
        }
        Target::NewLine { at, .. } => {
            let y = area_t.top + at as i32 * band_step - gap / 2;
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
    const OSU_COLS: [usize; 20] = [
        0, 1, 2, 3, 4, 5, 6, //
        0, 1, 2, 3, 4, 5, 6, //
        0, 1, 2, 4, 5, 6,
    ];

    fn some(cols: &[usize]) -> Vec<Option<usize>> {
        cols.iter().map(|&c| Some(c)).collect()
    }

    /// Ninguna celda con dos entradas y columnas estrictamente crecientes en cada línea.
    fn assert_grid(sizes: &[usize], cols: &[usize]) {
        assert_eq!(cols.len(), sizes.iter().sum::<usize>());
        assert!(sizes.iter().all(|&s| s > 0), "sin líneas vacías");
        for line in split(cols, sizes) {
            assert!(line.windows(2).all(|w| w[0] < w[1]), "{line:?}");
            assert!(line.iter().all(|&c| c < MAX_COLUMNS));
        }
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
        assert_eq!(sequential_cols(&[2, 3]), vec![0, 1, 0, 1, 2]);
        assert_eq!(grid_width(&OSU_COLS), 7);
        assert_eq!(grid_width(&[]), 0);
    }

    #[test]
    fn fit_keeps_gaps_and_never_compacts() {
        let (items, cols, moved) = fit(&OSU, &OSU_SIZES, &some(&OSU_COLS));
        assert_eq!(
            (items.as_slice(), cols.as_slice()),
            (OSU.as_slice(), OSU_COLS.as_slice())
        );
        assert!(moved.is_empty());
        // Columnas desordenadas en el archivo: se respetan y la línea se ordena por columna.
        let (items, cols, _) = fit(&["B", "A"], &[2], &[Some(5), Some(1)]);
        assert_eq!((items, cols), (vec!["A", "B"], vec![1, 5]));
    }

    #[test]
    fn fit_places_new_entries_after_the_previous_one_without_moving_others() {
        // Entrada añadida al final de la última línea (sin columna): justo después de N3.
        let mut items = OSU.to_vec();
        items.push("NEW");
        let mut cols = some(&OSU_COLS);
        cols.push(None);
        let (out, out_cols, moved) = fit(&items, &[7, 7, 7], &cols);
        assert_eq!(&out_cols[..20], &OSU_COLS[..]);
        assert_eq!((out[20], out_cols[20]), ("NEW", 7));
        assert!(moved.is_empty());
        // Archivos anteriores (sin columnas): la distribución compacta de siempre.
        let (_, cols, _) = fit(&[1, 2, 3], &[2, 1], &[None, None, None]);
        assert_eq!(cols, vec![0, 1, 0]);
    }

    #[test]
    fn out_of_range_or_repeated_columns_go_to_the_first_free_cell() {
        // Z en la columna 2 y X repetida en la 2; C fuera del ancho máximo.
        let (items, cols, moved) = fit(
            &["Z", "X", "C", "V"],
            &[4],
            &[Some(2), Some(2), Some(MAX_COLUMNS + 5), Some(1)],
        );
        assert_eq!(moved, vec!["X", "C"], "se informa de las recolocadas");
        assert_eq!(items, vec!["X", "V", "Z", "C"]);
        assert_eq!(cols, vec![0, 1, 2, 3]);
        assert_grid(&[4], &cols);
    }

    #[test]
    fn example_num1_num2_num3_move_under_num4_num5_num6() {
        // La distribución compacta de la captura: Num 1 en la columna 4, debajo de K.
        let compact = sequential_cols(&OSU_SIZES);
        let mut items = OSU.to_vec();
        let mut cols = compact.clone();
        let sizes = OSU_SIZES.to_vec();
        // Arrastrar Num 3, Num 2 y Num 1 (en ese orden) a las columnas 7, 6 y 5 de la fila 3.
        for (name, col) in [("N3", 6), ("N2", 5), ("N1", 4)] {
            let from = items.iter().position(|&x| x == name).unwrap();
            let (i, s, c) =
                apply(&items, &sizes, &cols, from, Target::Cell { line: 2, col }).unwrap();
            assert_eq!(s, sizes, "ninguna línea cambia de tamaño");
            items = i;
            cols = c;
        }
        assert_eq!(items, OSU.to_vec());
        assert_eq!(cols, OSU_COLS.to_vec());
        // Las celdas de Num 1, 2 y 3 coinciden en horizontal con las de Num 4, 5 y 6.
        let c = cells(AREA, GAP, &sizes, &cols, false);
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
    fn moving_into_an_empty_cell_or_swapping_moves_nothing_else() {
        let (items, sizes, cols) = (OSU.to_vec(), OSU_SIZES.to_vec(), OSU_COLS.to_vec());
        // Z (índice 14) al hueco de la fila 3, columna 3.
        let (i, s, c) = apply(&items, &sizes, &cols, 14, Target::Cell { line: 2, col: 3 }).unwrap();
        assert_eq!(s, sizes);
        let at = |i: &[&str], c: &[usize], name: &str| {
            let k = i.iter().position(|&x| x == name).unwrap();
            (position(&sizes, k).unwrap().0, c[k])
        };
        assert_eq!(at(&i, &c, "Z"), (2, 3));
        for name in OSU.iter().filter(|&&n| n != "Z") {
            assert_eq!(
                at(&i, &c, name),
                at(&items, &cols, name),
                "{name} no se mueve"
            );
        }
        // Q (fila 1) sobre K (fila 2): se intercambian; las demás no se mueven.
        let (i, s, c) = apply(&items, &sizes, &cols, 0, Target::Cell { line: 1, col: 3 }).unwrap();
        assert_eq!(s, sizes);
        assert_eq!(at(&i, &c, "Q"), (1, 3));
        assert_eq!(at(&i, &c, "K"), (0, 0));
        for name in OSU.iter().filter(|&&n| n != "Q" && n != "K") {
            assert_eq!(
                at(&i, &c, name),
                at(&items, &cols, name),
                "{name} no se mueve"
            );
        }
        assert_grid(&s, &c);
    }

    #[test]
    fn new_lines_keep_the_column_and_emptied_lines_are_removed() {
        let items = ["Z", "X", "C"];
        // C a una línea nueva al final, en la columna 2 (debajo de donde estaba).
        let (i, s, c) = apply(
            &items,
            &[3],
            &[0, 1, 2],
            2,
            Target::NewLine { at: 1, col: 2 },
        )
        .unwrap();
        assert_eq!((i, s, c), (vec!["Z", "X", "C"], vec![2, 1], vec![0, 1, 2]));
        // La única entrada de una línea pasa a otra: la línea vacía desaparece.
        let (i, s, c) = apply(
            &items,
            &[1, 2],
            &[0, 0, 1],
            0,
            Target::Cell { line: 1, col: 3 },
        )
        .unwrap();
        assert_eq!((i, s, c), (vec!["X", "C", "Z"], vec![3], vec![0, 1, 3]));
    }

    #[test]
    fn dropping_in_place_changes_nothing() {
        let (items, sizes, cols) = (OSU.to_vec(), OSU_SIZES.to_vec(), OSU_COLS.to_vec());
        for from in 0..items.len() {
            let (line, _) = position(&sizes, from).unwrap();
            let col = cols[from];
            assert_eq!(
                apply(&items, &sizes, &cols, from, Target::Cell { line, col }),
                None
            );
        }
        // Una entrada sola en su línea a una línea nueva junto a sí misma: sin cambios.
        let one = [1, 2, 3, 4];
        assert_eq!(
            apply(
                &one,
                &[2, 1, 1],
                &[0, 1, 0, 0],
                2,
                Target::NewLine { at: 1, col: 0 }
            ),
            None
        );
        assert_eq!(
            apply(
                &one,
                &[2, 1, 1],
                &[0, 1, 0, 0],
                2,
                Target::NewLine { at: 2, col: 0 }
            ),
            None
        );
        // Destinos inválidos.
        assert_eq!(
            apply(
                &one,
                &[4],
                &[0, 1, 2, 3],
                9,
                Target::NewLine { at: 0, col: 0 }
            ),
            None
        );
        assert_eq!(
            apply(
                &one,
                &[4],
                &[0, 1, 2, 3],
                0,
                Target::Cell { line: 7, col: 0 }
            ),
            None
        );
        assert_eq!(
            apply(
                &one,
                &[4],
                &[0, 1, 2, 3],
                0,
                Target::NewLine { at: 9, col: 0 }
            ),
            None
        );
        assert_eq!(
            apply(
                &one,
                &[4],
                &[0, 1, 2, 3],
                0,
                Target::Cell {
                    line: 0,
                    col: MAX_COLUMNS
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
        let mut sizes = vec![32];
        let mut cols = sequential_cols(&sizes);
        let mut applied = 0;
        for _ in 0..20_000 {
            let from = rng.next(items.len());
            let col = rng.next(12);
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
                apply(&items, &sizes, &cols, from, target)
            {
                let mut sorted = new_items.clone();
                sorted.sort_unstable();
                assert_eq!(
                    sorted,
                    (0..32).collect::<Vec<_>>(),
                    "ni pérdidas ni duplicados"
                );
                assert_grid(&new_sizes, &new_cols);
                // La entrada movida está exactamente en la columna pedida.
                let moved = items[from];
                let at = new_items.iter().position(|&x| x == moved).unwrap();
                assert_eq!(new_cols[at], col);
                // Las entradas que no intervienen conservan su columna.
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
        assert!(applied > 10_000, "{applied}");
        assert!(sizes.len() > 1);
    }

    #[test]
    fn cells_fill_the_area_without_overlapping() {
        for vertical in [false, true] {
            for (sizes, cols) in [
                (vec![1], vec![0]),
                (vec![2], vec![0, 1]),
                (vec![4, 4, 3], sequential_cols(&[4, 4, 3])),
                (vec![1, 1, 1, 1], vec![0, 3, 1, 2]),
                (vec![32], sequential_cols(&[32])),
                (vec![7, 1], vec![0, 1, 2, 3, 4, 5, 6, 6]),
                (OSU_SIZES.to_vec(), OSU_COLS.to_vec()),
            ] {
                let c = cells(AREA, GAP, &sizes, &cols, vertical);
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
        let c = cells(AREA, GAP, &[2], &[0, 1], false);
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
        // Columnas incoherentes (p. ej. de otra pestaña): se dibuja la distribución compacta.
        assert_eq!(cells(AREA, GAP, &[2], &[5], false), c);
        // Vertical: una columna, las entradas se apilan.
        let c = cells(AREA, GAP, &[3], &[0, 1, 2], true);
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
        let c = cells(area, 7, &[1; 16], &[0; 16], false);
        assert!(c.iter().all(|r| r.height() >= 6), "{:?}", c[0]);
        assert!(c.last().unwrap().bottom <= 130);
    }

    #[test]
    fn targets_follow_the_cursor() {
        for vertical in [false, true] {
            let (sizes, cols) = (OSU_SIZES, OSU_COLS);
            let c = cells(AREA, GAP, &sizes, &cols, vertical);
            let t = |x: i32, y: i32| target_at(AREA, GAP, &sizes, &cols, vertical, x, y);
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
            // El hueco de la fila 3 (columna 3, entre C y Num 1) es una celda vacía válida.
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
            assert_eq!(t(x, y), Some(Target::Cell { line: 2, col: 3 }));
            // Justo a la derecha de la última columna: una columna nueva.
            let last = c[6];
            let (x, y) = if vertical {
                ((last.left + last.right) / 2, AREA.bottom + 1)
            } else {
                (AREA.right + 1, (last.top + last.bottom) / 2)
            };
            assert_eq!(t(x, y), Some(Target::Cell { line: 0, col: 7 }));
            // Fuera del área (más allá del margen): sin destino.
            assert_eq!(t(AREA.left - 50, AREA.top + 50), None);
            assert_eq!(t(AREA.right + 50, AREA.top + 50), None);
            assert_eq!(t(AREA.left + 50, AREA.bottom + 50), None);
        }
    }

    #[test]
    fn same_point_always_gives_same_target() {
        let sizes = [3, 3, 1];
        let cols = [0, 2, 4, 0, 1, 2, 3];
        for x in (AREA.left - 8..AREA.right + 8).step_by(7) {
            for y in (AREA.top - 8..AREA.bottom + 8).step_by(5) {
                let a = target_at(AREA, GAP, &sizes, &cols, false, x, y);
                let b = target_at(AREA, GAP, &sizes, &cols, false, x, y);
                assert_eq!(a, b);
                if let Some(target) = a {
                    // Todo destino calculado es aplicable o es «soltar en el mismo sitio».
                    for from in 0..7 {
                        let r = apply(&[0, 1, 2, 3, 4, 5, 6], &sizes, &cols, from, target);
                        if let Some((items, s, c)) = r {
                            assert_eq!(items.len(), 7);
                            assert_grid(&s, &c);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn indicator_marks_the_target_cell_or_line() {
        let (sizes, cols) = (OSU_SIZES, OSU_COLS);
        let c = cells(AREA, GAP, &sizes, &cols, false);
        // Celda ocupada (Num 1) y celda vacía (fila 3, columna 3): su propio rectángulo.
        assert_eq!(
            indicator(
                AREA,
                GAP,
                &sizes,
                &cols,
                false,
                Target::Cell { line: 2, col: 4 },
                4
            ),
            (c[17], true)
        );
        let (gap_cell, frame) = indicator(
            AREA,
            GAP,
            &sizes,
            &cols,
            false,
            Target::Cell { line: 2, col: 3 },
            4,
        );
        assert!(frame);
        assert_eq!((gap_cell.left, gap_cell.right), (c[10].left, c[10].right));
        assert_eq!((gap_cell.top, gap_cell.bottom), (c[16].top, c[16].bottom));
        // Columna nueva: barra a la derecha de la última columna.
        let (bar, frame) = indicator(
            AREA,
            GAP,
            &sizes,
            &cols,
            false,
            Target::Cell { line: 0, col: 7 },
            4,
        );
        assert!(!frame && bar.left >= c[6].right - 2, "{bar:?}");
        // Línea nueva: barra entre líneas, a todo lo ancho.
        let (bar, frame) = indicator(
            AREA,
            GAP,
            &sizes,
            &cols,
            false,
            Target::NewLine { at: 1, col: 0 },
            4,
        );
        assert!(!frame);
        assert!(
            bar.top < c[7].top && bar.bottom > c[0].bottom - 2,
            "{bar:?}"
        );
        assert_eq!((bar.left, bar.right), (AREA.left, AREA.right));
        let (bar, _) = indicator(
            AREA,
            GAP,
            &sizes,
            &cols,
            true,
            Target::NewLine { at: 3, col: 0 },
            4,
        );
        assert_eq!((bar.top, bar.bottom), (AREA.top, AREA.bottom));
        assert!(bar.left >= AREA.right - 4);
    }
}
