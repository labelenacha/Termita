//! Enlaces en el texto del terminal (plugin `Links`), lógica pura.
//!
//! Se reconocen las URL escritas en el texto (`http://localhost:5173/`) y los
//! hipervínculos OSC 8 que emiten algunos programas. Con Ctrl, el enlace bajo
//! el puntero se subraya y un clic lo abre con `xdg-open`.

/// Esquemas que se reconocen en el texto y que se pueden abrir.
const SCHEMES: [&str; 5] = ["https://", "http://", "ftp://", "file://", "mailto:"];

/// Un enlace bajo el puntero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub uri: String,
    /// Tramos que ocupa en el grid: `(línea, primera columna, columna tras
    /// la última)`. Una URL larga partida en varias filas tiene varios.
    pub segments: Vec<(i32, usize, usize)>,
}

/// ¿Se puede abrir este URI? Evita lanzar esquemas raros (p. ej. las marcas
/// internas `termita-block:` de los bloques) desde un hipervínculo OSC 8.
pub fn is_openable(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    SCHEMES
        .iter()
        .any(|scheme| lower.starts_with(scheme) && lower.len() > scheme.len())
}

/// ¿Puede ir este carácter dentro de una URL escrita en el texto?
fn url_char(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_graphic() && !matches!(c, '<' | '>' | '"' | '\'' | '`' | '{' | '}' | '|' | '^')
    } else {
        // Letras y números de otros alfabetos (IDN, rutas con acentos), pero
        // no marcos ni símbolos de dibujo que suelen rodear las URL.
        c.is_alphanumeric()
    }
}

/// Rangos `[inicio, fin)` (índices de `chars`) de las URL de una línea.
pub fn find_urls(chars: &[char]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let Some(scheme) = scheme_at(chars, i) else {
            i += 1;
            continue;
        };
        // El esquema no puede ir pegado a una palabra («xhttp://»).
        if i > 0 && chars[i - 1].is_alphanumeric() {
            i += 1;
            continue;
        }
        let mut end = i + scheme;
        while end < chars.len() && url_char(chars[end]) {
            end += 1;
        }
        let end = trim_end(&chars[i..end]) + i;
        if end > i + scheme {
            found.push((i, end));
            i = end;
        } else {
            i += scheme;
        }
    }
    found
}

/// Rango de la URL que contiene el carácter `index`, si hay alguna.
pub fn url_at(chars: &[char], index: usize) -> Option<(usize, usize)> {
    find_urls(chars)
        .into_iter()
        .find(|&(start, end)| (start..end).contains(&index))
}

/// Longitud del esquema que empieza en `i`, sin distinguir mayúsculas.
fn scheme_at(chars: &[char], i: usize) -> Option<usize> {
    SCHEMES.iter().find_map(|scheme| {
        let len = scheme.len();
        let candidate = chars.get(i..i + len)?;
        candidate
            .iter()
            .zip(scheme.chars())
            .all(|(a, b)| a.eq_ignore_ascii_case(&b))
            .then_some(len)
    })
}

/// Quita del final la puntuación que suele cerrar la frase y no la URL
/// («ver http://a.es.», «(http://a.es)»). Devuelve la nueva longitud.
fn trim_end(url: &[char]) -> usize {
    let mut end = url.len();
    while end > 0 {
        let last = url[end - 1];
        let drop = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '*' => true,
            ')' => unbalanced(&url[..end], '(', ')'),
            ']' => unbalanced(&url[..end], '[', ']'),
            _ => false,
        };
        if !drop {
            break;
        }
        end -= 1;
    }
    end
}

/// ¿Hay más cierres que aperturas?
fn unbalanced(text: &[char], open: char, close: char) -> bool {
    let opens = text.iter().filter(|&&c| c == open).count();
    let closes = text.iter().filter(|&&c| c == close).count();
    closes > opens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        find_urls(&chars)
            .into_iter()
            .map(|(s, e)| chars[s..e].iter().collect())
            .collect()
    }

    #[test]
    fn salida_de_vite() {
        assert_eq!(
            urls("  ➜  Local:   http://localhost:5173/"),
            ["http://localhost:5173/"]
        );
        assert_eq!(
            urls("  ➜  Network: http://192.168.1.100:5173/  enp7s0"),
            ["http://192.168.1.100:5173/"]
        );
    }

    #[test]
    fn varias_y_con_consulta() {
        assert_eq!(
            urls("ver https://a.es/x?q=1&b=2#f y ftp://b.org/f"),
            ["https://a.es/x?q=1&b=2#f", "ftp://b.org/f"]
        );
    }

    #[test]
    fn puntuacion_final_y_parentesis() {
        assert_eq!(urls("ver http://a.es."), ["http://a.es"]);
        assert_eq!(urls("(http://a.es/x)"), ["http://a.es/x"]);
        assert_eq!(
            urls("https://es.wikipedia.org/wiki/Rust_(lenguaje)"),
            ["https://es.wikipedia.org/wiki/Rust_(lenguaje)"]
        );
        assert_eq!(urls("<http://a.es>"), ["http://a.es"]);
        assert_eq!(urls("'http://a.es'"), ["http://a.es"]);
    }

    #[test]
    fn sin_url() {
        assert!(urls("http:// nada").is_empty());
        assert!(urls("xhttp://a.es").is_empty());
        assert!(urls("ls -la").is_empty());
    }

    #[test]
    fn mayusculas_y_mailto() {
        assert_eq!(urls("HTTPS://A.ES"), ["HTTPS://A.ES"]);
        assert_eq!(urls("escribe a mailto:yo@a.es"), ["mailto:yo@a.es"]);
    }

    #[test]
    fn url_bajo_un_caracter() {
        let chars: Vec<char> = "a http://b.c d".chars().collect();
        assert_eq!(url_at(&chars, 0), None);
        assert_eq!(url_at(&chars, 2), Some((2, 12)));
        assert_eq!(url_at(&chars, 11), Some((2, 12)));
        assert_eq!(url_at(&chars, 12), None);
    }

    #[test]
    fn esquemas_que_se_abren() {
        assert!(is_openable("https://a.es"));
        assert!(is_openable("file:///home/x"));
        assert!(!is_openable("termita-block:3"));
        assert!(!is_openable("javascript:alert(1)"));
        assert!(!is_openable("http://"));
    }
}
