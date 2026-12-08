//! Fuentes del terminal (plugin «Fuentes»).
//!
//! La lista sale de las fuentes del sistema que ya carga `iced` para dibujar
//! texto, así que cualquier familia de la lista se puede usar de verdad. Solo
//! se ofrecen las monoespaciadas: una proporcional rompería la cuadrícula.

use std::collections::{BTreeSet, HashSet};
use std::sync::{LazyLock, Mutex};

use iced::Font;

/// Caracteres que una fuente debe tener para servir como fuente del terminal.
/// Descarta las que se declaran monoespaciadas pero solo traen símbolos
/// (emojis, glifos de Powerline…).
const REQUIRED_CHARS: [char; 4] = ['A', 'z', '0', '~'];

/// Familias monoespaciadas instaladas, ordenadas sin distinguir mayúsculas.
pub fn system_monospace_families() -> Vec<String> {
    use iced::advanced::graphics::text::{cosmic_text::fontdb, font_system};

    let mut font_system = match font_system().write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let raw = font_system.raw();
    let faces: Vec<(String, bool, fontdb::ID)> = raw
        .db()
        .faces()
        .filter_map(|face| {
            face.families
                .first()
                .map(|(family, _)| (family.clone(), face.monospaced, face.id))
        })
        .collect();
    monospace_families(
        faces
            .iter()
            .map(|(family, monospaced, id)| (family.as_str(), *monospaced, *id)),
        |id| {
            raw.get_font(id, fontdb::Weight::NORMAL)
                .is_some_and(|font| {
                    let charmap = font.as_swash().charmap();
                    REQUIRED_CHARS.iter().all(|&ch| charmap.map(ch) != 0)
                })
        },
    )
}

/// Se queda con las familias que tienen alguna cara monoespaciada con texto
/// (`has_text`, que solo se consulta para esas caras), sin repetir y
/// ordenadas alfabéticamente sin distinguir mayúsculas.
pub fn monospace_families<'a, Id>(
    faces: impl Iterator<Item = (&'a str, bool, Id)>,
    mut has_text: impl FnMut(Id) -> bool,
) -> Vec<String> {
    let mut accepted: BTreeSet<&str> = BTreeSet::new();
    for (family, monospaced, id) in faces {
        if monospaced && !family.trim().is_empty() && !accepted.contains(family) && has_text(id) {
            accepted.insert(family);
        }
    }
    let mut families: Vec<String> = accepted.into_iter().map(str::to_owned).collect();
    families.sort_by_key(|family| family.to_lowercase());
    families
}

/// `Font` de `iced` para una familia. `iced` pide un nombre `'static`: cada
/// nombre se reserva una sola vez y se reutiliza, así que la memoria que se
/// queda está acotada por el número de familias distintas usadas.
pub fn font_for(family: Option<&str>) -> Font {
    match family {
        Some(family) => Font::with_name(intern(family)),
        None => Font::MONOSPACE,
    }
}

fn intern(name: &str) -> &'static str {
    static NAMES: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Mutex::default);
    let mut names = match NAMES.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(known) = names.get(name) {
        return known;
    }
    let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.insert(leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_monoespaciadas_sin_repetir_y_ordenadas() {
        let faces = [
            ("Fira Code", true, 1),
            ("DejaVu Sans", false, 2),
            ("dejaVu Sans Mono", true, 3),
            ("Fira Code", true, 4),
            ("Noto Serif", false, 5),
            ("  ", true, 6),
        ];
        assert_eq!(
            monospace_families(faces.into_iter(), |_| true),
            vec!["dejaVu Sans Mono".to_owned(), "Fira Code".to_owned()]
        );
    }

    #[test]
    fn familia_con_alguna_cara_monoespaciada() {
        let faces = [("Mixta", false, 1), ("Mixta", true, 2)];
        assert_eq!(
            monospace_families(faces.into_iter(), |_| true),
            vec!["Mixta"]
        );
    }

    #[test]
    fn descarta_las_que_no_tienen_texto() {
        let faces = [("Emoji", true, 1), ("Mono", true, 2), ("Símbolos", true, 3)];
        let mut consulted = Vec::new();
        let families = monospace_families(faces.into_iter(), |id| {
            consulted.push(id);
            id == 2
        });
        assert_eq!(families, vec!["Mono"]);
        assert_eq!(consulted, vec![1, 2, 3]);
    }

    #[test]
    fn no_consulta_las_proporcionales_ni_repetidas() {
        let faces = [("Sans", false, 1), ("Mono", true, 2), ("Mono", true, 3)];
        let mut consulted = Vec::new();
        monospace_families(faces.into_iter(), |id| {
            consulted.push(id);
            true
        });
        assert_eq!(consulted, vec![2]);
    }

    #[test]
    fn el_nombre_se_reserva_una_vez() {
        let a = intern("Prueba Mono");
        let b = intern(&String::from("Prueba Mono"));
        assert!(std::ptr::eq(a, b));
    }

    #[test]
    fn sin_familia_es_la_monoespaciada_del_sistema() {
        assert_eq!(font_for(None), Font::MONOSPACE);
        assert_eq!(font_for(Some("X Mono")), Font::with_name("X Mono"));
    }
}
