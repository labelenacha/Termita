//! Traducción de teclas a los bytes que espera la shell (secuencias xterm).

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

/// Convierte una pulsación de tecla en bytes para el PTY.
///
/// - `text`: el texto que produce la tecla según el layout del teclado.
/// - `app_cursor`: modo "cursor de aplicación" (DECCKM), activado por
///   programas como `vim` o `less`, que cambia las secuencias de las flechas.
pub fn key_to_bytes(
    key: &Key,
    modifiers: Modifiers,
    text: Option<&str>,
    app_cursor: bool,
) -> Option<Vec<u8>> {
    match key.as_ref() {
        Key::Named(named) => named_key(named, modifiers, app_cursor),
        Key::Character(character) => {
            if modifiers.control()
                && let Some(byte) = control_byte(character)
            {
                return Some(with_alt(modifiers, vec![byte]));
            }
            let text = text.filter(|t| !t.is_empty()).unwrap_or(character);
            // Sin Ctrl, `text` ya refleja Shift y el layout del teclado.
            Some(with_alt(modifiers, text.as_bytes().to_vec()))
        }
        Key::Unidentified => text.map(|t| t.as_bytes().to_vec()),
    }
}

fn named_key(named: Named, modifiers: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    let modifier_code = modifier_code(modifiers);
    let bytes: Vec<u8> = match named {
        Named::Enter => with_alt(modifiers, b"\r".to_vec()),
        Named::Backspace if modifiers.control() => with_alt(modifiers, vec![0x08]),
        Named::Backspace => with_alt(modifiers, vec![0x7f]),
        Named::Tab if modifiers.shift() => b"\x1b[Z".to_vec(),
        Named::Tab => with_alt(modifiers, b"\t".to_vec()),
        Named::Escape => with_alt(modifiers, b"\x1b".to_vec()),
        Named::Space if modifiers.control() => vec![0],
        Named::Space => with_alt(modifiers, b" ".to_vec()),

        Named::ArrowUp => cursor_key(b'A', modifier_code, app_cursor),
        Named::ArrowDown => cursor_key(b'B', modifier_code, app_cursor),
        Named::ArrowRight => cursor_key(b'C', modifier_code, app_cursor),
        Named::ArrowLeft => cursor_key(b'D', modifier_code, app_cursor),
        Named::Home => cursor_key(b'H', modifier_code, app_cursor),
        Named::End => cursor_key(b'F', modifier_code, app_cursor),

        Named::Insert => tilde_key(2, modifier_code),
        Named::Delete => tilde_key(3, modifier_code),
        Named::PageUp => tilde_key(5, modifier_code),
        Named::PageDown => tilde_key(6, modifier_code),

        Named::F1 => ss3_key(b'P', modifier_code),
        Named::F2 => ss3_key(b'Q', modifier_code),
        Named::F3 => ss3_key(b'R', modifier_code),
        Named::F4 => ss3_key(b'S', modifier_code),
        Named::F5 => tilde_key(15, modifier_code),
        Named::F6 => tilde_key(17, modifier_code),
        Named::F7 => tilde_key(18, modifier_code),
        Named::F8 => tilde_key(19, modifier_code),
        Named::F9 => tilde_key(20, modifier_code),
        Named::F10 => tilde_key(21, modifier_code),
        Named::F11 => tilde_key(23, modifier_code),
        Named::F12 => tilde_key(24, modifier_code),

        _ => return None,
    };
    Some(bytes)
}

/// Código de modificadores de xterm: 1 + Shift(1) + Alt(2) + Ctrl(4).
/// Devuelve `None` si no hay modificadores.
fn modifier_code(modifiers: Modifiers) -> Option<u8> {
    let mut code = 1;
    if modifiers.shift() {
        code += 1;
    }
    if modifiers.alt() {
        code += 2;
    }
    if modifiers.control() {
        code += 4;
    }
    (code > 1).then_some(code)
}

/// Flechas, Inicio y Fin: `ESC [ X`, `ESC O X` (modo aplicación) o
/// `ESC [ 1 ; m X` (con modificadores).
fn cursor_key(letter: u8, modifier: Option<u8>, app_cursor: bool) -> Vec<u8> {
    match modifier {
        Some(m) => format!("\x1b[1;{m}{}", letter as char).into_bytes(),
        None if app_cursor => vec![0x1b, b'O', letter],
        None => vec![0x1b, b'[', letter],
    }
}

/// Teclas del tipo `ESC [ n ~` (Supr, RePág, F5…).
fn tilde_key(number: u8, modifier: Option<u8>) -> Vec<u8> {
    match modifier {
        Some(m) => format!("\x1b[{number};{m}~").into_bytes(),
        None => format!("\x1b[{number}~").into_bytes(),
    }
}

/// F1–F4: `ESC O X` o `ESC [ 1 ; m X` con modificadores.
fn ss3_key(letter: u8, modifier: Option<u8>) -> Vec<u8> {
    match modifier {
        Some(m) => format!("\x1b[1;{m}{}", letter as char).into_bytes(),
        None => vec![0x1b, b'O', letter],
    }
}

/// Byte de control para Ctrl + carácter (Ctrl+C → 0x03, Ctrl+[ → ESC…).
fn control_byte(character: &str) -> Option<u8> {
    let mut chars = character.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    match c.to_ascii_lowercase() {
        c @ 'a'..='z' => Some(c as u8 - b'a' + 1),
        '@' | '2' => Some(0x00),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '-' | '7' => Some(0x1f),
        '8' | '?' => Some(0x7f),
        _ => None,
    }
}

/// Alt como "meta": antepone ESC.
fn with_alt(modifiers: Modifiers, mut bytes: Vec<u8>) -> Vec<u8> {
    if modifiers.alt() {
        bytes.insert(0, 0x1b);
    }
    bytes
}

/// Prepara texto pegado. Con "bracketed paste" activo se envuelve para que la
/// shell sepa que es un pegado y no lo ejecute línea a línea.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        // Quitar las marcas de fin de pegado del propio texto evita que un
        // texto malicioso "se salga" del modo pegado.
        let clean = text.replace("\x1b[201~", "");
        format!("\x1b[200~{clean}\x1b[201~").into_bytes()
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

/// Botón de un reporte de ratón (protocolo xterm).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
}

/// Qué ocurrió con el ratón.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Motion,
}

/// Codificación de los reportes que pidió el programa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MouseEncoding {
    /// Modo SGR (1006): `ESC [ < b ; x ; y M/m`.
    pub sgr: bool,
    /// Modo UTF-8 (1005): coordenadas legadas codificadas en UTF-8.
    pub utf8: bool,
}

/// Reporte de ratón para el PTY (programas como `btop`, `htop` o `vim`).
///
/// `button` es `None` en un movimiento sin botón pulsado (modo 1003).
/// `column` y `row` empiezan en 0. Devuelve `None` si la posición no cabe en
/// la codificación legada.
pub fn mouse_report(
    button: Option<MouseButton>,
    action: MouseAction,
    column: usize,
    row: usize,
    modifiers: Modifiers,
    encoding: MouseEncoding,
) -> Option<Vec<u8>> {
    let mut code: u32 = match button {
        Some(MouseButton::Left) => 0,
        Some(MouseButton::Middle) => 1,
        Some(MouseButton::Right) => 2,
        Some(MouseButton::WheelUp) => 64,
        Some(MouseButton::WheelDown) => 65,
        None => 3,
    };
    // La codificación legada no dice qué botón se soltó.
    if action == MouseAction::Release && !encoding.sgr {
        code = 3;
    }
    if action == MouseAction::Motion {
        code += 32;
    }
    if modifiers.shift() {
        code += 4;
    }
    if modifiers.alt() {
        code += 8;
    }
    if modifiers.control() {
        code += 16;
    }

    if encoding.sgr {
        let end = if action == MouseAction::Release {
            'm'
        } else {
            'M'
        };
        return Some(format!("\x1b[<{code};{};{}{end}", column + 1, row + 1).into_bytes());
    }

    let mut bytes = b"\x1b[M".to_vec();
    bytes.push(u8::try_from(32 + code).ok()?);
    for position in [column, row] {
        let value = u32::try_from(position).ok()?.checked_add(33)?;
        if encoding.utf8 {
            // xterm limita las coordenadas UTF-8 a 2015 (+ 32).
            if value > 2047 {
                return None;
            }
            let c = char::from_u32(value)?;
            bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
        } else {
            bytes.push(u8::try_from(value).ok()?);
        }
    }
    Some(bytes)
}

/// Rueda en la pantalla alternativa sin reporte de ratón (modo 1007, activo
/// por defecto): se envían flechas, para que `less` o `man` se desplacen.
pub fn alternate_scroll(up: bool, lines: usize, app_cursor: bool) -> Vec<u8> {
    let arrow = cursor_key(if up { b'A' } else { b'B' }, None, app_cursor);
    arrow.repeat(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn character(c: &str) -> Key {
        Key::Character(c.into())
    }

    fn bytes(key: Key, modifiers: Modifiers, text: Option<&str>) -> Vec<u8> {
        key_to_bytes(&key, modifiers, text, false).unwrap()
    }

    #[test]
    fn texto_normal() {
        assert_eq!(bytes(character("a"), Modifiers::empty(), Some("a")), b"a");
        assert_eq!(bytes(character("a"), Modifiers::SHIFT, Some("A")), b"A");
        assert_eq!(
            bytes(character("ñ"), Modifiers::empty(), Some("ñ")),
            "ñ".as_bytes()
        );
    }

    #[test]
    fn teclas_especiales() {
        let none = Modifiers::empty();
        assert_eq!(bytes(Key::Named(Named::Enter), none, None), b"\r");
        assert_eq!(bytes(Key::Named(Named::Backspace), none, None), b"\x7f");
        assert_eq!(bytes(Key::Named(Named::Tab), none, None), b"\t");
        assert_eq!(
            bytes(Key::Named(Named::Tab), Modifiers::SHIFT, None),
            b"\x1b[Z"
        );
        assert_eq!(bytes(Key::Named(Named::Delete), none, None), b"\x1b[3~");
        assert_eq!(bytes(Key::Named(Named::F1), none, None), b"\x1bOP");
        assert_eq!(bytes(Key::Named(Named::F5), none, None), b"\x1b[15~");
        assert!(key_to_bytes(&Key::Named(Named::Shift), none, None, false).is_none());
    }

    #[test]
    fn combinaciones_con_control() {
        assert_eq!(bytes(character("c"), Modifiers::CTRL, None), [0x03]);
        assert_eq!(
            bytes(character("d"), Modifiers::CTRL, Some("\u{4}")),
            [0x04]
        );
        assert_eq!(bytes(character("["), Modifiers::CTRL, None), [0x1b]);
        assert_eq!(
            bytes(Key::Named(Named::Space), Modifiers::CTRL, None),
            [0x00]
        );
    }

    #[test]
    fn alt_antepone_escape() {
        assert_eq!(bytes(character("b"), Modifiers::ALT, Some("b")), b"\x1bb");
        assert_eq!(
            bytes(Key::Named(Named::Backspace), Modifiers::ALT, None),
            b"\x1b\x7f"
        );
    }

    #[test]
    fn flechas_segun_modo_y_modificadores() {
        let up = Key::Named(Named::ArrowUp);
        assert_eq!(
            key_to_bytes(&up, Modifiers::empty(), None, false).unwrap(),
            b"\x1b[A"
        );
        assert_eq!(
            key_to_bytes(&up, Modifiers::empty(), None, true).unwrap(),
            b"\x1bOA"
        );
        let left = Key::Named(Named::ArrowLeft);
        assert_eq!(
            key_to_bytes(&left, Modifiers::CTRL, None, false).unwrap(),
            b"\x1b[1;5D"
        );
        assert_eq!(
            key_to_bytes(&left, Modifiers::SHIFT, None, true).unwrap(),
            b"\x1b[1;2D"
        );
    }

    #[test]
    fn pegado() {
        assert_eq!(paste_bytes("ls\nls", false), b"ls\rls");
        assert_eq!(paste_bytes("ls\n", true), b"\x1b[200~ls\n\x1b[201~");
        assert_eq!(paste_bytes("a\x1b[201~b", true), b"\x1b[200~ab\x1b[201~");
    }

    const SGR: MouseEncoding = MouseEncoding {
        sgr: true,
        utf8: false,
    };
    const LEGACY: MouseEncoding = MouseEncoding {
        sgr: false,
        utf8: false,
    };

    fn report(
        button: Option<MouseButton>,
        action: MouseAction,
        column: usize,
        row: usize,
        modifiers: Modifiers,
        encoding: MouseEncoding,
    ) -> Option<Vec<u8>> {
        mouse_report(button, action, column, row, modifiers, encoding)
    }

    #[test]
    fn raton_sgr() {
        let left = Some(MouseButton::Left);
        let none = Modifiers::empty();
        assert_eq!(
            report(left, MouseAction::Press, 0, 0, none, SGR).unwrap(),
            b"\x1b[<0;1;1M"
        );
        assert_eq!(
            report(left, MouseAction::Release, 9, 4, none, SGR).unwrap(),
            b"\x1b[<0;10;5m"
        );
        assert_eq!(
            report(left, MouseAction::Motion, 2, 3, none, SGR).unwrap(),
            b"\x1b[<32;3;4M"
        );
        assert_eq!(
            report(None, MouseAction::Motion, 2, 3, none, SGR).unwrap(),
            b"\x1b[<35;3;4M"
        );
        assert_eq!(
            report(
                Some(MouseButton::WheelDown),
                MouseAction::Press,
                0,
                0,
                Modifiers::CTRL,
                SGR
            )
            .unwrap(),
            b"\x1b[<81;1;1M"
        );
        // Columnas grandes: SGR no tiene límite.
        assert_eq!(
            report(left, MouseAction::Press, 299, 0, none, SGR).unwrap(),
            b"\x1b[<0;300;1M"
        );
    }

    #[test]
    fn raton_legado() {
        let right = Some(MouseButton::Right);
        let none = Modifiers::empty();
        assert_eq!(
            report(right, MouseAction::Press, 0, 0, none, LEGACY).unwrap(),
            b"\x1b[M\x22\x21\x21"
        );
        // Al soltar se envía el botón 3 (sin indicar cuál).
        assert_eq!(
            report(right, MouseAction::Release, 1, 2, none, LEGACY).unwrap(),
            b"\x1b[M\x23\x22\x23"
        );
        // Fuera del rango de un byte no se puede codificar.
        assert_eq!(
            report(right, MouseAction::Press, 300, 0, none, LEGACY),
            None
        );
        let utf8 = MouseEncoding {
            sgr: false,
            utf8: true,
        };
        let bytes = report(right, MouseAction::Press, 300, 0, none, utf8).unwrap();
        assert_eq!(&bytes[..4], b"\x1b[M\x22");
        assert_eq!(std::str::from_utf8(&bytes[4..]).unwrap(), "\u{14d}!");
    }

    #[test]
    fn rueda_en_pantalla_alternativa() {
        assert_eq!(alternate_scroll(true, 2, false), b"\x1b[A\x1b[A");
        assert_eq!(alternate_scroll(false, 1, true), b"\x1bOB");
    }
}
