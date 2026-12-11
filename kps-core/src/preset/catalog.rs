//! Catálogo de la carpeta de perfiles (lista, búsqueda y detección de cambios).

use super::storage::{file_stem, load_file};
use super::{Preset, Source};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Coincidencia parcial sin distinguir mayúsculas y minúsculas.
pub fn matches_query(query: &str, text: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || text.to_lowercase().contains(&q)
}

type Stamp = (Option<SystemTime>, u64);

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub preset: Preset,
    pub source: Source,
    stamp: Stamp,
}

#[derive(Clone, Debug)]
pub struct Rejected {
    pub path: PathBuf,
    pub reason: String,
    stamp: Stamp,
}

/// Lista de presets de una carpeta. `refresh` solo vuelve a leer los archivos que cambiaron
/// (fecha de modificación o tamaño), así que puede llamarse periódicamente para detectar
/// archivos nuevos sin coste apreciable. No hay límite de presets.
#[derive(Debug, Default)]
pub struct Catalog {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub rejected: Vec<Rejected>,
}

impl Catalog {
    pub fn scan(dir: &Path) -> Catalog {
        let mut c = Catalog {
            dir: dir.to_owned(),
            ..Catalog::default()
        };
        c.refresh();
        c
    }

    /// Vuelve a leer la carpeta. Devuelve `true` si algo cambió.
    pub fn refresh(&mut self) -> bool {
        let mut files: Vec<(PathBuf, Stamp)> = Vec::new();
        if let Ok(read) = fs::read_dir(&self.dir) {
            for entry in read.flatten() {
                let path = entry.path();
                let is_json = path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"));
                let Ok(meta) = entry.metadata() else { continue };
                if is_json && meta.is_file() {
                    files.push((path, (meta.modified().ok(), meta.len())));
                }
            }
        }
        let unchanged = files.len() == self.entries.len() + self.rejected.len()
            && files.iter().all(|(p, st)| {
                self.entries.iter().any(|e| &e.path == p && e.stamp == *st)
                    || self.rejected.iter().any(|r| &r.path == p && r.stamp == *st)
            });
        if unchanged {
            return false;
        }
        let mut entries = Vec::new();
        let mut rejected = Vec::new();
        for (path, stamp) in files {
            if let Some(e) = self
                .entries
                .iter()
                .find(|e| e.path == path && e.stamp == stamp)
            {
                entries.push(e.clone());
                continue;
            }
            match load_file(&path) {
                Ok(l) => entries.push(Entry {
                    path,
                    preset: l.preset,
                    source: l.source,
                    stamp,
                }),
                Err(e) => rejected.push(Rejected {
                    path,
                    reason: e.to_string(),
                    stamp,
                }),
            }
        }
        // Más recientes primero; los nunca usados, por nombre.
        entries.sort_by(|a, b| {
            b.preset
                .memory
                .last_used_at
                .cmp(&a.preset.memory.last_used_at)
                .then_with(|| {
                    a.preset
                        .name
                        .to_lowercase()
                        .cmp(&b.preset.name.to_lowercase())
                })
        });
        self.entries = entries;
        self.rejected = rejected;
        true
    }

    /// Último preset utilizado.
    pub fn latest(&self) -> Option<&Entry> {
        self.entries
            .iter()
            .filter(|e| e.preset.memory.last_used_at.is_some())
            .max_by_key(|e| e.preset.memory.last_used_at)
    }

    /// Índices de las entradas cuyo nombre (o nombre de archivo) contiene `query`.
    pub fn search(&self, query: &str) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&i| {
                let e = &self.entries[i];
                matches_query(query, &e.preset.name) || matches_query(query, &file_stem(&e.path))
            })
            .collect()
    }

    pub fn name_taken(&self, name: &str) -> bool {
        let name = name.trim().to_lowercase();
        self.entries
            .iter()
            .any(|e| e.preset.name.to_lowercase() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::test_util::*;

    #[test]
    fn catalog_lists_searches_detects_new_files_and_latest() {
        let dir = temp_dir("catalog");
        let mut a = Preset::new("Geometry Dash", 1);
        a.memory.last_used_at = Some(500);
        let mut b = Preset::new("osu! Standard", 1);
        b.memory.last_used_at = Some(900);
        b.memory.total_presses = 42;
        create_preset(&dir, &a).unwrap();
        create_preset(&dir, &b).unwrap();
        fs::write(dir.join("roto.json"), "no es json").unwrap();
        fs::write(dir.join("notas.txt"), "ignorado").unwrap();

        let mut cat = Catalog::scan(&dir);
        assert_eq!(cat.entries.len(), 2);
        assert_eq!(cat.rejected.len(), 1);
        assert_eq!(cat.latest().unwrap().preset.name, "osu! Standard");
        assert_eq!(
            cat.entries[0].preset.name, "osu! Standard",
            "más reciente primero"
        );
        assert_eq!(cat.search("OSU").len(), 1);
        assert_eq!(cat.search("a").len(), 2);
        assert_eq!(cat.search("  dash ").len(), 1);
        assert_eq!(cat.search("").len(), 2);
        assert!(cat.search("zzz").is_empty());
        assert!(cat.name_taken("geometry dash"));
        assert!(!cat.refresh(), "sin cambios no se relee nada");

        // Un archivo nuevo aparece en la siguiente actualización; no hay límite de presets.
        for i in 0..60 {
            create_preset(&dir, &Preset::new(&format!("Extra {i}"), 1)).unwrap();
        }
        assert!(cat.refresh());
        assert_eq!(cat.entries.len(), 62);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn search_is_case_insensitive_and_partial() {
        assert!(matches_query("MANIA", "osu!mania 7K"));
        assert!(matches_query("ñ", "Configuración Ñandú"));
        assert!(!matches_query("taiko", "osu!mania"));
    }
}
