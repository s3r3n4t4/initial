//! Idiomas de la app. El texto en español que está en el código es también su clave en la tabla.
mod table;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    Es,
    En,
    Pt,
    Zh,
    De,
    Fr,
}

impl Lang {
    pub const ALL: [Lang; 6] = [Lang::Es, Lang::En, Lang::Pt, Lang::Zh, Lang::De, Lang::Fr];

    /// Su nombre en su propio idioma: así lo encuentra quien no entiende el que está puesto.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Es => "Español",
            Lang::En => "English",
            Lang::Pt => "Português",
            Lang::Zh => "中文",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
        }
    }

    /// El que corresponde a un idioma de Windows. Inglés si la app no lo tiene.
    pub fn of_windows(id: u16) -> Lang {
        match id & 0x3ff {
            0x0a => Lang::Es,
            0x16 => Lang::Pt,
            0x04 => Lang::Zh,
            0x07 => Lang::De,
            0x0c => Lang::Fr,
            _ => Lang::En,
        }
    }
}

#[cfg(not(test))]
static NOW: AtomicU8 = AtomicU8::new(0);
// En las pruebas cada hilo tiene el suyo, porque corren a la vez.
#[cfg(test)]
thread_local!(static NOW: AtomicU8 = const { AtomicU8::new(0) });

pub fn set(l: Lang) {
    #[cfg(not(test))]
    NOW.store(l as u8, Ordering::Relaxed);
    #[cfg(test)]
    NOW.with(|n| n.store(l as u8, Ordering::Relaxed));
}

pub fn now() -> Lang {
    #[cfg(not(test))]
    let i = NOW.load(Ordering::Relaxed);
    #[cfg(test)]
    let i = NOW.with(|n| n.load(Ordering::Relaxed));
    Lang::ALL[i as usize]
}

type Row = [&'static str; 6];

fn rows() -> &'static HashMap<&'static str, &'static Row> {
    static ROWS: OnceLock<HashMap<&'static str, &'static Row>> = OnceLock::new();
    ROWS.get_or_init(|| table::TABLE.iter().map(|r| (r[0], r)).collect())
}

/// El texto en el idioma actual. Si le falta la traducción, queda en español.
pub fn tr(es: &'static str) -> &'static str {
    match now() {
        Lang::Es => es,
        l => rows().get(es).map_or(es, |r| r[l as usize]),
    }
}

/// Pone cada valor en su lugar: `{0}`, `{1}`… El orden puede cambiar de un idioma a otro.
pub fn fill(text: &str, values: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(text.len() + 24);
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let end = rest[i..].find('}').map_or(rest.len(), |e| i + e);
        if let Some(v) = rest[i + 1..end].parse().ok().and_then(|n: usize| values.get(n)) {
            out.push_str(&v.to_string());
        }
        rest = rest.get(end + 1..).unwrap_or("");
    }
    out + rest
}

/// Texto en el idioma actual. Con valores, los pone en su lugar.
#[macro_export]
macro_rules! t {
    ($s:literal) => { $crate::lang::tr($s) };
    ($s:literal, $($v:expr),+ $(,)?) => { $crate::lang::fill($crate::lang::tr($s), &[$(&$v as &dyn std::fmt::Display),+]) };
}

/// Marca un texto que se traduce después, donde se usa.
#[macro_export]
macro_rules! later {
    ($s:literal) => { $s };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Todos los textos marcados en el código, leídos de los archivos.
    fn used() -> BTreeSet<String> {
        fn walk(dir: &std::path::Path, out: &mut BTreeSet<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten() {
                let p = f.path();
                if p.is_dir() {
                    if p.file_name().unwrap() != "lang" {
                        walk(&p, out);
                    }
                    continue;
                }
                let code = std::fs::read_to_string(&p).unwrap();
                for tag in ["t!(\"", "later!(\""] {
                    for (i, _) in code.match_indices(tag) {
                        // Que no sea el final de otra macro, como `format!`.
                        if code[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                            continue;
                        }
                        let s = &code[i + tag.len() - 1..];
                        let mut end = 1;
                        while s.as_bytes()[end] != b'"' {
                            end += if s.as_bytes()[end] == b'\\' { 2 } else { 1 };
                        }
                        out.insert(serde_json::from_str(&s[..=end]).unwrap());
                    }
                }
            }
        }
        let mut out = BTreeSet::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
        out
    }

    fn holes(s: &str) -> BTreeSet<&str> {
        s.match_indices('{').map(|(i, _)| &s[i..=i + s[i..].find('}').unwrap()]).collect()
    }

    #[test]
    fn every_text_is_translated_and_none_is_left_over() {
        let used = used();
        assert!(used.len() > 250, "{}", used.len());
        let have: BTreeSet<String> = table::TABLE.iter().map(|r| r[0].to_string()).collect();
        assert_eq!(have.len(), table::TABLE.len(), "hay textos repetidos en la tabla");
        let missing: Vec<_> = used.difference(&have).collect();
        assert!(missing.is_empty(), "faltan: {missing:#?}");
        let extra: Vec<_> = have.difference(&used).collect();
        assert!(extra.is_empty(), "sobran: {extra:#?}");
    }

    #[test]
    fn translations_keep_their_values_and_shape() {
        for r in table::TABLE {
            for (l, s) in Lang::ALL.iter().zip(r) {
                assert!(!s.is_empty(), "{l:?}: {}", r[0]);
                assert_eq!(holes(s), holes(r[0]), "{l:?}: {}", r[0]);
                assert_eq!(s.matches('\n').count(), r[0].matches('\n').count(), "{l:?}: {}", r[0]);
                assert_eq!(s.starts_with(' '), r[0].starts_with(' ') && !s.is_empty(), "{l:?}: {}", r[0]);
            }
        }
    }

    #[test]
    fn values_can_change_their_order() {
        assert_eq!(fill("{1} de {0}, {0}", &[&"a", &2]), "2 de a, a");
        assert_eq!(fill("sin nada", &[]), "sin nada");
        // Un nombre con llaves no se interpreta.
        assert_eq!(fill("<{0}>", &[&"{0}"]), "<{0}>");
    }

    #[test]
    fn windows_languages_map_to_ours() {
        assert_eq!([0x080a, 0x0409, 0x0416, 0x0804, 0x0c07, 0x0c0c, 0x0411].map(Lang::of_windows), [Lang::Es, Lang::En, Lang::Pt, Lang::Zh, Lang::De, Lang::Fr, Lang::En]);
    }
}
