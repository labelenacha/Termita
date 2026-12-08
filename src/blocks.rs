//! Bloques de comandos (Hito 8): cada comando con su salida.
//!
//! La integración de fish ([`crate::session::FISH_INTEGRATION`]) abre un
//! hipervínculo OSC 8 (`termita-block:<n>`) justo antes de dibujar el prompt
//! y lo cierra al ejecutar el comando. Así las celdas del prompt y de la línea
//! de órdenes quedan marcadas en el propio grid de `alacritty_terminal`, y las
//! marcas se desplazan, se recortan con el historial y se reajustan al cambiar
//! el tamaño junto con el texto, sin llevar la cuenta de posiciones aparte.
//! El hipervínculo no se dibuja de ninguna forma especial.
//!
//! Este módulo solo contiene la lógica pura: a partir de las filas marcadas
//! (que lee [`crate::session::Session`]) reconstruye los bloques y decide a
//! cuál saltar.

use std::collections::HashMap;
use std::time::Duration;

/// Prefijo del URI del hipervínculo con el que fish marca cada bloque.
pub const BLOCK_URI: &str = "termita-block:";

/// Número de bloque contenido en el URI de un hipervínculo, si es una marca
/// de Termita.
pub fn block_from_uri(uri: &str) -> Option<u64> {
    uri.strip_prefix(BLOCK_URI)?.parse().ok()
}

/// Cómo terminó el comando de un bloque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finished {
    pub status: i32,
    pub duration: Duration,
}

impl Finished {
    pub fn success(&self) -> bool {
        self.status == 0
    }

    /// Resumen corto: `✓ 1,2 s` o `✗ 127 · 35 ms`.
    pub fn label(&self) -> String {
        let duration = format_duration(self.duration);
        if self.success() {
            format!("✓ {duration}")
        } else {
            format!("✗ {} · {duration}", self.status)
        }
    }
}

/// Duración legible: `35 ms`, `1,2 s`, `2 min 05 s`, `1 h 03 min`.
pub fn format_duration(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis < 1000 {
        return format!("{millis} ms");
    }
    let secs = duration.as_secs();
    if secs < 60 {
        let tenths = (millis % 1000) / 100;
        return format!("{secs},{tenths} s");
    }
    if secs < 3600 {
        return format!("{} min {:02} s", secs / 60, secs % 60);
    }
    format!("{} h {:02} min", secs / 3600, (secs % 3600) / 60)
}

/// Un bloque en el grid. Las filas son líneas de `alacritty_terminal`
/// (negativas en el historial) y los rangos son inclusivos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    /// Número de bloque que puso fish (crece con cada prompt).
    pub id: u64,
    /// Primera fila del prompt.
    pub start: i32,
    /// Última fila de la línea de órdenes.
    pub command_end: i32,
    /// Última fila del bloque (la anterior al siguiente prompt).
    pub end: i32,
    /// `None` mientras el comando corre o si el prompt no llegó a ejecutar
    /// nada (el bloque actual).
    pub finished: Option<Finished>,
}

impl Block {
    /// Filas de la salida del comando, si tiene alguna.
    pub fn output(&self) -> Option<(i32, i32)> {
        (self.command_end < self.end).then_some((self.command_end + 1, self.end))
    }
}

/// Reconstruye los bloques a partir de las filas marcadas, en orden de fila
/// ascendente: `(fila, bloque)`. `last_line` es la última fila con contenido
/// (la del cursor), donde termina el último bloque.
///
/// Los prompts que no ejecutaron nada (Ctrl+C, Intro en vacío) se descartan,
/// salvo el último, que es el prompt actual o el comando en curso.
pub fn build(
    marks: impl IntoIterator<Item = (i32, u64)>,
    last_line: i32,
    finished: &HashMap<u64, Finished>,
) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    for (line, id) in marks {
        match blocks.last_mut() {
            Some(block) if block.id == id => block.command_end = line,
            _ => blocks.push(Block {
                id,
                start: line,
                command_end: line,
                end: line,
                finished: finished.get(&id).copied(),
            }),
        }
    }

    let count = blocks.len();
    for i in 0..count {
        blocks[i].end = match blocks.get(i + 1) {
            Some(next) => next.start - 1,
            None => last_line.max(blocks[i].command_end),
        };
    }

    let mut kept: Vec<Block> = Vec::with_capacity(count);
    for (i, block) in blocks.into_iter().enumerate() {
        if block.finished.is_some() || i + 1 == count {
            kept.push(block);
        } else if let Some(previous) = kept.last_mut() {
            // Un prompt descartado pasa a formar parte del bloque anterior.
            previous.end = block.end;
        }
    }
    kept
}

/// Bloque que contiene la fila `line`.
pub fn at(blocks: &[Block], line: i32) -> Option<&Block> {
    blocks.iter().find(|b| (b.start..=b.end).contains(&line))
}

/// Bloque anterior al que hay que saltar: el anterior a `from` si se indica
/// (el bloque con el foco), o el último bloque terminado.
pub fn previous(blocks: &[Block], from: Option<u64>) -> Option<&Block> {
    match from.and_then(|id| blocks.iter().position(|b| b.id == id)) {
        Some(index) => blocks[..index].last(),
        None => blocks.iter().rev().find(|b| b.finished.is_some()),
    }
}

/// Bloque siguiente a `from`. `None` si no hay foco o es el último terminado
/// (al saltar más allá se vuelve al final de la salida).
pub fn next(blocks: &[Block], from: Option<u64>) -> Option<&Block> {
    let index = blocks.iter().position(|b| Some(b.id) == from)?;
    blocks[index + 1..].first().filter(|b| b.finished.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(status: i32, ms: u64) -> Finished {
        Finished {
            status,
            duration: Duration::from_millis(ms),
        }
    }

    #[test]
    fn lee_el_numero_del_uri() {
        assert_eq!(block_from_uri("termita-block:12"), Some(12));
        assert_eq!(block_from_uri("termita-block:x"), None);
        assert_eq!(block_from_uri("https://example.com"), None);
    }

    #[test]
    fn formatea_duraciones() {
        assert_eq!(format_duration(Duration::from_millis(35)), "35 ms");
        assert_eq!(format_duration(Duration::from_millis(1234)), "1,2 s");
        assert_eq!(format_duration(Duration::from_secs(125)), "2 min 05 s");
        assert_eq!(format_duration(Duration::from_secs(3780)), "1 h 03 min");
        assert_eq!(done(0, 35).label(), "✓ 35 ms");
        assert_eq!(done(127, 35).label(), "✗ 127 · 35 ms");
    }

    #[test]
    fn reconstruye_bloques_con_su_salida() {
        // Bloque 1: prompt en -10, salida -9..-6. Bloque 2: prompt y orden en
        // -5..-4 (orden partida en dos filas), salida -3..-1. Bloque 3: actual.
        let marks = [(-10, 1), (-5, 2), (-4, 2), (0, 3)];
        let finished = HashMap::from([(1, done(0, 10)), (2, done(1, 20))]);
        let blocks = build(marks, 0, &finished);
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0].output(), Some((-9, -6)));
        assert_eq!((blocks[1].start, blocks[1].command_end), (-5, -4));
        assert_eq!(blocks[1].output(), Some((-3, -1)));
        assert_eq!(blocks[1].finished, Some(done(1, 20)));
        assert_eq!(blocks[2].output(), None);
        assert_eq!(blocks[2].finished, None);
    }

    #[test]
    fn el_comando_en_curso_llega_hasta_el_cursor() {
        let blocks = build([(-2, 7)], 5, &HashMap::new());
        assert_eq!(blocks[0].output(), Some((-1, 5)));
    }

    #[test]
    fn descarta_prompts_que_no_ejecutaron_nada() {
        // El 2 se canceló con Ctrl+C: su fila se suma al bloque 1.
        let marks = [(0, 1), (3, 2), (4, 3), (6, 4)];
        let finished = HashMap::from([(1, done(0, 1)), (3, done(0, 1))]);
        let blocks = build(marks, 6, &finished);
        let ids: Vec<u64> = blocks.iter().map(|b| b.id).collect();
        assert_eq!(ids, vec![1, 3, 4]);
        assert_eq!(blocks[0].end, 3);
    }

    #[test]
    fn encuentra_el_bloque_de_una_fila() {
        let finished = HashMap::from([(1, done(0, 1))]);
        let blocks = build([(-3, 1), (2, 2)], 2, &finished);
        assert_eq!(at(&blocks, -4), None);
        assert_eq!(at(&blocks, -3).map(|b| b.id), Some(1));
        assert_eq!(at(&blocks, 1).map(|b| b.id), Some(1));
        assert_eq!(at(&blocks, 2).map(|b| b.id), Some(2));
        assert_eq!(at(&blocks, 3), None);
    }

    #[test]
    fn salta_entre_bloques() {
        let marks = [(0, 1), (2, 2), (4, 3), (6, 4)];
        let finished = HashMap::from([(1, done(0, 1)), (2, done(0, 1)), (3, done(0, 1))]);
        let blocks = build(marks, 6, &finished);

        // Sin foco, «anterior» va al último terminado y «siguiente» a ninguno.
        assert_eq!(previous(&blocks, None).map(|b| b.id), Some(3));
        assert_eq!(next(&blocks, None), None);
        assert_eq!(previous(&blocks, Some(3)).map(|b| b.id), Some(2));
        assert_eq!(previous(&blocks, Some(1)), None);
        assert_eq!(next(&blocks, Some(1)).map(|b| b.id), Some(2));
        // Tras el último terminado viene el prompt actual: se suelta el foco.
        assert_eq!(next(&blocks, Some(3)), None);
    }
}
