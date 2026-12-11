//! Localización de la interfaz (inglés y español).
//!
//! Todos los textos visibles están en el catálogo de abajo ([`T`]): cada mensaje es una variante
//! con su texto en cada idioma. Si falta una traducción el proyecto no compila. Los textos con
//! datos usan marcadores `{0}`, `{1}`… que [`trf`] sustituye (la prueba `placeholders_match`
//! comprueba que todos los idiomas usan los mismos).
//!
//! Para añadir un idioma: una variante en [`Lang`] (con su código y su nombre nativo) y una
//! columna más en cada entrada del catálogo (la macro exige que estén todas).
//!
//! El idioma activo es global al proceso (un atómico): cambiarlo se refleja en el siguiente
//! repintado o apertura de menú, sin reiniciar. Los datos del usuario (nombres de perfiles y de
//! pestañas) nunca se traducen.

use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    /// Idioma predeterminado.
    #[default]
    En,
    Es,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Es];

    /// Código guardado en `settings.json`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
        }
    }

    pub fn parse(code: &str) -> Option<Lang> {
        Lang::ALL
            .into_iter()
            .find(|l| l.code().eq_ignore_ascii_case(code.trim()))
    }

    /// Nombre del idioma en ese mismo idioma (para el menú de idiomas).
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(lang: Lang) {
    let index = Lang::ALL.iter().position(|&l| l == lang).unwrap_or(0);
    CURRENT.store(index as u8, Ordering::Release);
}

pub fn lang() -> Lang {
    Lang::ALL
        .get(CURRENT.load(Ordering::Acquire) as usize)
        .copied()
        .unwrap_or_default()
}

/// Texto de un mensaje en el idioma activo.
pub fn tr(t: T) -> &'static str {
    t.text_in(lang())
}

/// Texto con datos: sustituye `{0}`, `{1}`… por los argumentos.
pub fn trf(t: T, args: &[&dyn Display]) -> String {
    fill(tr(t), args)
}

fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after
            .find('}')
            .and_then(|end| after[..end].parse::<usize>().ok().map(|i| (i, end)))
        {
            Some((i, end)) => {
                if let Some(arg) = args.get(i) {
                    out.push_str(&arg.to_string());
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

macro_rules! catalog {
    ($($id:ident => $en:expr, $es:expr;)*) => {
        /// Mensajes de la interfaz.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum T { $($id),* }

        impl T {
            pub const ALL: &'static [T] = &[$(T::$id),*];

            pub fn text_in(self, lang: Lang) -> &'static str {
                match lang {
                    Lang::En => match self { $(T::$id => $en),* },
                    Lang::Es => match self { $(T::$id => $es),* },
                }
            }
        }
    };
}

include!("i18n_catalog.rs");

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(s: &str) -> Vec<usize> {
        let mut v: Vec<usize> = (0..10)
            .filter(|i| s.contains(&format!("{{{i}}}")))
            .collect();
        v.sort_unstable();
        v
    }

    #[test]
    fn every_message_is_translated_with_the_same_placeholders() {
        for &t in T::ALL {
            let en = t.text_in(Lang::En);
            for lang in Lang::ALL {
                let text = t.text_in(lang);
                assert!(!text.trim().is_empty(), "{t:?} vacío en {lang:?}");
                assert_eq!(
                    placeholders(text),
                    placeholders(en),
                    "{t:?}: marcadores distintos en {lang:?}"
                );
            }
        }
    }

    #[test]
    fn language_codes_and_switching() {
        assert_eq!(Lang::default(), Lang::En, "el inglés es el predeterminado");
        assert_eq!(Lang::parse("ES"), Some(Lang::Es));
        assert_eq!(Lang::parse("en"), Some(Lang::En));
        assert_eq!(Lang::parse("fr"), None);
        assert_eq!(fill("{0} de {1} ({0})", &[&3, &"x"]), "3 de x (3)");
        assert_eq!(fill("sin {marcas} {9}", &[&1]), "sin {marcas} ");
    }
}
