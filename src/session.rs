//! Sesión de terminal: una shell corriendo en un PTY más el estado del
//! terminal (grid, cursor, colores) que mantiene `alacritty_terminal`.
//!
//! Este módulo no depende de `iced`: la sesión es independiente de la ventana
//! que la muestra, para poder moverla entre ventanas en el Hito 2. Se comunica
//! con la interfaz a través de un canal de [`SessionEvent`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use alacritty_terminal::event::{Event, EventListener, OnResize, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg, Notifier};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{self, Term, TermMode};
use alacritty_terminal::tty;
use anyhow::{Context, Result};
use futures::channel::mpsc;

use crate::blocks::{self, Block, Finished};
use crate::links::{self, Link};

/// Identificador único de una sesión dentro del proceso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionId(u64);

impl SessionId {
    pub fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// Eventos que la sesión envía a la interfaz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// Hay contenido nuevo que dibujar.
    Wakeup,
    /// La aplicación del terminal pidió cambiar el título.
    Title(String),
    /// La aplicación del terminal pidió restaurar el título por defecto.
    ResetTitle,
    /// Campana (`\a`).
    Bell,
    /// La shell terminó.
    Exited,
    /// La shell terminó de ejecutar un comando (ver [`FISH_INTEGRATION`]).
    CommandFinished { command: String, status: i32 },
}

/// Prefijo de la secuencia de título con la que fish avisa del fin de un comando.
const COMMAND_MARK: &str = "termita-cmd;";

/// Código fish que Termita carga con `--init-command`:
///
/// - Antes de cada prompt abre un hipervínculo OSC 8 `termita-block:<n>` que
///   se cierra al ejecutar el comando: marca en el grid el prompt y la línea
///   de órdenes de cada bloque (ver [`crate::blocks`]).
/// - Tras cada comando emite un título especial (`OSC 2`) con el estado de
///   salida, la duración en ms, el número de bloque y el comando codificado
///   como URL. `alacritty_terminal` lo entrega como un cambio de título;
///   [`EventProxy`] lo intercepta y nunca llega a mostrarse (fish pone su
///   título de verdad justo después, al dibujar el prompt).
pub const FISH_INTEGRATION: &str = "set -g __termita_block 0; \
function __termita_prompt --on-event fish_prompt; \
set -g __termita_block (math $__termita_block + 1); \
printf '\\e]8;id=termita-%s;termita-block:%s\\a' $__termita_block $__termita_block; \
end; \
function __termita_preexec --on-event fish_preexec; \
printf '\\e]8;;\\a'; \
end; \
function __termita_postexec --on-event fish_postexec; \
set -l s $status; \
printf '\\e]8;;\\a\\e]2;termita-cmd;%s;%s;%s;%s\\a' $s $CMD_DURATION $__termita_block \
(string escape --style=url -- $argv[1]); \
end";

/// Máximo de estados de bloques que se recuerdan por sesión.
const MAX_FINISHED: usize = 4096;

/// Tamaño del terminal en celdas y en píxeles por celda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSize {
    pub columns: u16,
    pub lines: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl TerminalSize {
    /// Calcula cuántas celdas caben en un área de `width`×`height` píxeles.
    pub fn from_pixels(width: f32, height: f32, cell_width: f32, cell_height: f32) -> Self {
        let cells = |space: f32, cell: f32| {
            if cell > 0.0 {
                (space / cell).floor().clamp(1.0, u16::MAX as f32) as u16
            } else {
                1
            }
        };
        Self {
            columns: cells(width, cell_width),
            lines: cells(height, cell_height),
            cell_width: cell_width.round() as u16,
            cell_height: cell_height.round() as u16,
        }
    }

    fn window_size(self) -> WindowSize {
        WindowSize {
            num_lines: self.lines,
            num_cols: self.columns,
            cell_width: self.cell_width,
            cell_height: self.cell_height,
        }
    }
}

impl Dimensions for TerminalSize {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        self.lines as usize
    }

    fn columns(&self) -> usize {
        self.columns as usize
    }
}

/// Tipo de selección según el número de clics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionKind {
    /// Un clic y arrastrar: carácter a carácter.
    Simple,
    /// Doble clic: palabras completas.
    Word,
    /// Triple clic: líneas completas.
    Line,
}

/// Una celda en coordenadas de pantalla (fila 0 = primera fila visible).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportCell {
    pub column: usize,
    pub row: usize,
    /// Mitad de la celda (izquierda o derecha) donde está el puntero.
    pub side: Side,
}

/// Opciones para lanzar una sesión.
#[derive(Debug, Clone, Default)]
pub struct SessionOptions {
    /// Programa y argumentos. `None` lanza `$SHELL` (Termita pasa siempre `fish`).
    pub shell: Option<(String, Vec<String>)>,
    pub working_directory: Option<PathBuf>,
    pub scrollback: usize,
}

/// Una shell corriendo en un PTY.
pub struct Session {
    id: SessionId,
    /// PID del proceso de la shell.
    pid: u32,
    term: Arc<FairMutex<Term<EventProxy>>>,
    notifier: Notifier,
    size: TerminalSize,
    /// Tamaño compartido con el [`EventProxy`] para contestar consultas de tamaño.
    reported_size: Arc<Mutex<WindowSize>>,
    events: Arc<Mutex<Option<mpsc::UnboundedReceiver<SessionEvent>>>>,
    /// Cómo terminó cada bloque, por número (lo rellena el [`EventProxy`]).
    finished: Arc<Mutex<HashMap<u64, Finished>>>,
    /// Bloque al que se saltó por última vez, resaltado en la vista.
    focused_block: Mutex<Option<u64>>,
    /// Teclas que la app ha enviado al PTY (no cuenta el pegado).
    keystrokes: AtomicU64,
}

impl Session {
    /// Lanza la shell y empieza a leer su salida en un hilo propio.
    pub fn spawn(options: SessionOptions, size: TerminalSize) -> Result<Self> {
        let id = SessionId::next();
        let (sender, receiver) = mpsc::unbounded();

        let proxy = EventProxy {
            events: sender,
            pty: Arc::new(OnceLock::new()),
            size: Arc::new(Mutex::new(size.window_size())),
            finished: Arc::new(Mutex::new(HashMap::new())),
        };

        let term_config = term::Config {
            scrolling_history: options.scrollback,
            ..term::Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(term_config, &size, proxy.clone())));

        let pty_options = tty::Options {
            shell: options
                .shell
                .map(|(program, args)| tty::Shell::new(program, args)),
            working_directory: options.working_directory,
            drain_on_exit: true,
            env: HashMap::from([
                ("TERM".to_owned(), "xterm-256color".to_owned()),
                ("COLORTERM".to_owned(), "truecolor".to_owned()),
                ("TERM_PROGRAM".to_owned(), "termita".to_owned()),
            ]),
        };
        let pty = tty::new(&pty_options, size.window_size(), id.0)
            .context("no se pudo crear el PTY ni lanzar la shell")?;
        let pid = pty.child().id();

        let event_loop = EventLoop::new(term.clone(), proxy.clone(), pty, true, false)
            .context("no se pudo crear el bucle de eventos del PTY")?;
        let channel = event_loop.channel();
        // Ignorar el error es correcto: el `OnceLock` es nuevo y está vacío.
        let _ = proxy.pty.set(channel.clone());
        event_loop.spawn();

        Ok(Self {
            id,
            pid,
            term,
            notifier: Notifier(channel),
            size,
            reported_size: proxy.size,
            events: Arc::new(Mutex::new(Some(receiver))),
            finished: proxy.finished,
            focused_block: Mutex::new(None),
            keystrokes: AtomicU64::new(0),
        })
    }

    pub fn id(&self) -> SessionId {
        self.id
    }

    /// ¿Está la shell en primer plano, esperando órdenes? Es falso mientras
    /// corre otro programa en el terminal (un editor, un `less`…).
    pub fn shell_in_foreground(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            std::fs::read_to_string(format!("/proc/{}/stat", self.pid))
                .ok()
                .and_then(|stat| foreground_group(&stat))
                .is_some_and(|group| group == self.pid)
        }
        #[cfg(not(target_os = "linux"))]
        {
            true
        }
    }

    /// Hace que la shell entre en `dir`, como si se escribiera `cd` a mano.
    /// Lo que hubiera escrito en la línea se descarta. No hace nada (y
    /// devuelve `false`) si la shell no está en primer plano.
    pub fn change_directory(&self, dir: &Path) -> bool {
        if !self.shell_in_foreground() {
            return false;
        }
        self.clear_selection();
        self.write(cd_command(dir));
        true
    }

    /// Escribe `command` en la línea de la shell, sin ejecutarlo, para que el
    /// usuario lo revise y pulse Enter. Sustituye lo que hubiera escrito. Se
    /// envía como pegado (con bracketed paste si la shell lo pidió), así los
    /// comandos de varias líneas no se ejecutan a medias. No hace nada (y
    /// devuelve `false`) si la shell no está en primer plano.
    pub fn insert_command(&self, command: &str) -> bool {
        if !self.shell_in_foreground() {
            return false;
        }
        self.clear_selection();
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        let mut bytes = b"\x05\x15".to_vec();
        bytes.extend(crate::input::paste_bytes(command, bracketed));
        self.write(bytes);
        true
    }

    /// Escribe `path`, citado y seguido de un espacio, donde esté el cursor de
    /// la shell, sin ejecutar nada ni borrar lo escrito. No hace nada (y
    /// devuelve `false`) si la shell no está en primer plano.
    pub fn insert_path(&self, path: &Path) -> bool {
        if !self.shell_in_foreground() {
            return false;
        }
        self.clear_selection();
        let mut quoted = shell_quote(path.as_os_str().as_encoded_bytes());
        quoted.push(b' ');
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        self.write(crate::input::paste_bytes(
            &String::from_utf8_lossy(&quoted),
            bracketed,
        ));
        true
    }

    /// Directorio de trabajo actual de la shell, si se puede averiguar.
    pub fn working_directory(&self) -> Option<PathBuf> {
        #[cfg(target_os = "linux")]
        {
            std::fs::read_link(format!("/proc/{}/cwd", self.pid)).ok()
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }

    pub fn size(&self) -> TerminalSize {
        self.size
    }

    /// Estado del terminal, para dibujarlo o consultarlo.
    pub fn term(&self) -> &Arc<FairMutex<Term<EventProxy>>> {
        &self.term
    }

    /// Toma el receptor de eventos. Solo devuelve `Some` la primera vez.
    #[cfg(test)]
    pub fn take_events(&self) -> Option<mpsc::UnboundedReceiver<SessionEvent>> {
        self.events.lock().ok().and_then(|mut events| events.take())
    }

    /// Referencia compartida al receptor de eventos (para suscripciones).
    pub fn events_handle(&self) -> Arc<Mutex<Option<mpsc::UnboundedReceiver<SessionEvent>>>> {
        self.events.clone()
    }

    /// Anota una tecla enviada a la shell (la vista la usa para las partículas).
    pub fn note_keystroke(&self) {
        self.keystrokes.fetch_add(1, Ordering::Relaxed);
    }

    pub fn keystrokes(&self) -> u64 {
        self.keystrokes.load(Ordering::Relaxed)
    }

    /// Envía bytes a la shell (teclado, pegado…).
    pub fn write(&self, bytes: impl Into<Vec<u8>>) {
        let bytes = bytes.into();
        if bytes.is_empty() {
            return;
        }
        // Al escribir, el usuario quiere ver el final de la salida.
        self.term.lock().scroll_display(Scroll::Bottom);
        self.set_focused_block(None);
        let _ = self.notifier.0.send(Msg::Input(bytes.into()));
    }

    /// Cambia el tamaño del terminal y avisa a la shell.
    pub fn resize(&mut self, size: TerminalSize) {
        if size == self.size {
            return;
        }
        self.size = size;
        self.term.lock().resize(size);
        if let Ok(mut reported) = self.reported_size.lock() {
            *reported = size.window_size();
        }
        self.notifier.on_resize(size.window_size());
    }

    /// Empieza una selección en una celda visible.
    pub fn start_selection(&self, cell: ViewportCell, kind: SelectionKind) {
        let mut term = self.term.lock();
        let point = viewport_to_grid(&term, cell);
        let ty = match kind {
            SelectionKind::Simple => SelectionType::Simple,
            SelectionKind::Word => SelectionType::Semantic,
            SelectionKind::Line => SelectionType::Lines,
        };
        term.selection = Some(Selection::new(ty, point, cell.side));
    }

    /// Extiende la selección en curso hasta una celda visible.
    pub fn update_selection(&self, cell: ViewportCell) {
        let mut term = self.term.lock();
        let point = viewport_to_grid(&term, cell);
        if let Some(selection) = term.selection.as_mut() {
            selection.update(point, cell.side);
        }
    }

    pub fn clear_selection(&self) {
        self.term.lock().selection = None;
    }

    /// Texto seleccionado, si hay una selección no vacía.
    pub fn selected_text(&self) -> Option<String> {
        self.term
            .lock()
            .selection_to_string()
            .filter(|text| !text.is_empty())
    }

    /// Enlace bajo una celda visible: un hipervínculo OSC 8 o una URL
    /// escrita en el texto (aunque ocupe varias filas por el ajuste de línea).
    pub fn link_at(&self, cell: ViewportCell) -> Option<Link> {
        let term = self.term.lock();
        link_at(&term, viewport_to_grid(&term, cell))
    }

    /// Desplaza la vista por el historial (positivo = hacia arriba).
    pub fn scroll(&self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
    }

    /// Bloques de comandos de todo el grid (historial incluido), en orden.
    #[cfg(test)]
    pub fn blocks(&self) -> Vec<Block> {
        let term = self.term.lock();
        self.blocks_in(&term)
    }

    fn blocks_in<T>(&self, term: &Term<T>) -> Vec<Block> {
        let marks = (term.topmost_line().0..=term.bottommost_line().0)
            .filter_map(|line| row_block(term, Line(line)).map(|id| (line, id)));
        let last_line = term.grid().cursor.point.line.0;
        match self.finished.lock() {
            Ok(finished) => blocks::build(marks, last_line, &finished),
            Err(_) => blocks::build(marks, last_line, &HashMap::new()),
        }
    }

    /// Cómo terminó el bloque `id`, si ya terminó.
    pub fn block_status(&self, id: u64) -> Option<Finished> {
        self.finished.lock().ok()?.get(&id).copied()
    }

    /// Bloque con el foco (el último al que se saltó).
    pub fn focused_block(&self) -> Option<u64> {
        self.focused_block.lock().ok().and_then(|focused| *focused)
    }

    fn set_focused_block(&self, id: Option<u64>) {
        if let Ok(mut focused) = self.focused_block.lock() {
            *focused = id;
        }
    }

    /// Salta al bloque anterior (`forward = false`) o siguiente y lo deja
    /// arriba del todo en la vista. Pasado el último bloque terminado se
    /// suelta el foco y se vuelve al final de la salida.
    pub fn jump_to_block(&self, forward: bool) {
        let mut term = self.term.lock();
        let blocks = self.blocks_in(&term);
        let from = self.focused_block();
        let target = if forward {
            blocks::next(&blocks, from)
        } else {
            blocks::previous(&blocks, from).or_else(|| {
                // Ya en el primero: se queda donde está.
                from.and_then(|id| blocks.iter().find(|b| b.id == id))
            })
        };
        match target {
            Some(block) => {
                let top = -(term.grid().display_offset() as i32);
                term.scroll_display(Scroll::Delta(top - block.start));
                self.set_focused_block(Some(block.id));
            }
            None => {
                term.scroll_display(Scroll::Bottom);
                self.set_focused_block(None);
            }
        }
    }

    /// Clic en la fila visible `row`: da el foco a su bloque si ya terminó, o
    /// lo quita si ese bloque ya lo tenía o la fila no es de un bloque
    /// terminado (el prompt actual, el comando en curso). No desplaza la vista.
    pub fn click_block(&self, row: usize) {
        let term = self.term.lock();
        let line = viewport_to_grid(
            &term,
            ViewportCell {
                column: 0,
                row,
                side: Side::Left,
            },
        )
        .line
        .0;
        let blocks = self.blocks_in(&term);
        let clicked = blocks::at(&blocks, line)
            .filter(|b| b.finished.is_some())
            .map(|b| b.id);
        let focused = if clicked == self.focused_block() {
            None
        } else {
            clicked
        };
        self.set_focused_block(focused);
    }

    /// Texto de la salida del bloque con el foco o, sin foco, del último
    /// bloque terminado. Sin las líneas vacías del final.
    pub fn block_output(&self) -> Option<String> {
        let term = self.term.lock();
        let blocks = self.blocks_in(&term);
        let block = match self.focused_block() {
            Some(id) => blocks.iter().find(|b| b.id == id),
            None => blocks.iter().rev().find(|b| b.finished.is_some()),
        }?;
        let (first, last) = block.output()?;
        let last_column = Column(term.columns().saturating_sub(1));
        let text = term.bounds_to_string(
            Point::new(Line(first), Column(0)),
            Point::new(Line(last), last_column),
        );
        let text = text.trim_end();
        (!text.is_empty()).then(|| text.to_owned())
    }

    /// Texto visible en pantalla, una línea por fila (sin espacios finales).
    #[cfg(test)]
    pub fn visible_text(&self) -> String {
        let term = self.term.lock();
        let columns = term.columns();
        let mut lines = vec![String::new(); term.screen_lines()];
        let offset = term.grid().display_offset() as i32;
        for indexed in term.grid().display_iter() {
            let row = indexed.point.line.0 + offset;
            if let Some(line) = usize::try_from(row).ok().and_then(|row| lines.get_mut(row))
                && indexed.point.column.0 < columns
            {
                line.push(indexed.cell.c);
            }
        }
        lines
            .iter()
            .map(|line| line.trim_end())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Bloque cuya marca (hipervínculo de [`FISH_INTEGRATION`]) aparece en la
/// fila `line`, si hay alguna.
pub fn row_block<T>(term: &Term<T>, line: Line) -> Option<u64> {
    let row = &term.grid()[line];
    (0..term.columns()).find_map(|column| {
        let cell = &row[Column(column)];
        cell.extra.as_ref()?;
        blocks::block_from_uri(cell.hyperlink()?.uri())
    })
}

/// Enlace en un punto del grid (ver [`Session::link_at`]).
fn link_at<T>(term: &Term<T>, point: Point) -> Option<Link> {
    let grid = term.grid();
    let columns = term.columns();
    if columns == 0 {
        return None;
    }
    // Hipervínculo OSC 8: las celdas vecinas de la fila con el mismo enlace.
    if let Some(link) = grid[point].hyperlink() {
        if !links::is_openable(link.uri()) {
            return None;
        }
        let row = &grid[point.line];
        let same = |column: usize| row[Column(column)].hyperlink().as_ref() == Some(&link);
        let mut start = point.column.0;
        while start > 0 && same(start - 1) {
            start -= 1;
        }
        let mut end = point.column.0 + 1;
        while end < columns && same(end) {
            end += 1;
        }
        return Some(Link {
            uri: link.uri().to_owned(),
            segments: vec![(point.line.0, start, end)],
        });
    }

    // Línea lógica: las filas unidas por el ajuste de línea (WRAPLINE en la
    // última celda de la fila anterior).
    let wraps = |line: Line| {
        grid[line][Column(columns - 1)]
            .flags
            .contains(Flags::WRAPLINE)
    };
    let top = grid.topmost_line();
    let bottom = grid.bottommost_line();
    let mut first = point.line;
    while first > top && wraps(first - 1) {
        first -= 1;
    }
    let mut last = point.line;
    while last < bottom && wraps(last) {
        last += 1;
    }

    let mut chars = Vec::new();
    let mut cells = Vec::new();
    let mut target = None;
    for line in first.0..=last.0 {
        let row = &grid[Line(line)];
        for column in 0..columns {
            let cell = &row[Column(column)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                // El espaciador de un carácter ancho cuenta como ese carácter.
                if Line(line) == point.line && column == point.column.0 {
                    target = chars.len().checked_sub(1);
                }
                continue;
            }
            if Line(line) == point.line && column == point.column.0 {
                target = Some(chars.len());
            }
            chars.push(cell.c);
            cells.push((line, column));
        }
    }
    let (start, end) = links::url_at(&chars, target?)?;

    let mut segments: Vec<(i32, usize, usize)> = Vec::new();
    for &(line, column) in &cells[start..end] {
        let wide = grid[Line(line)][Column(column)]
            .flags
            .contains(Flags::WIDE_CHAR);
        let next = column + if wide { 2 } else { 1 };
        match segments.last_mut() {
            Some(segment) if segment.0 == line => segment.2 = next,
            _ => segments.push((line, column, next)),
        }
    }
    Some(Link {
        uri: chars[start..end].iter().collect(),
        segments,
    })
}

/// Convierte una celda visible en un punto del grid, teniendo en cuenta el
/// desplazamiento por el historial y limitándola al tamaño del terminal.
fn viewport_to_grid<T>(term: &Term<T>, cell: ViewportCell) -> Point {
    let last_column = term.columns().saturating_sub(1);
    let last_row = term.screen_lines().saturating_sub(1);
    let row = cell.row.min(last_row) as i32;
    let offset = term.grid().display_offset() as i32;
    Point::new(Line(row - offset), Column(cell.column.min(last_column)))
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.notifier.0.send(Msg::Shutdown);
    }
}

/// Recibe los eventos de `alacritty_terminal` (desde el hilo del PTY).
///
/// Las peticiones que solo necesitan una respuesta a la shell (p. ej. el
/// reporte de atributos del dispositivo) se contestan aquí mismo; el resto se
/// reenvía a la interfaz como [`SessionEvent`].
#[derive(Clone)]
pub struct EventProxy {
    events: mpsc::UnboundedSender<SessionEvent>,
    pty: Arc<OnceLock<EventLoopSender>>,
    size: Arc<Mutex<WindowSize>>,
    finished: Arc<Mutex<HashMap<u64, Finished>>>,
}

impl EventProxy {
    fn reply(&self, text: String) {
        if let Some(pty) = self.pty.get() {
            let _ = pty.send(Msg::Input(text.into_bytes().into()));
        }
    }

    fn forward(&self, event: SessionEvent) {
        let _ = self.events.unbounded_send(event);
    }

    fn command_finished(&self, mark: CommandMark) {
        if let Ok(mut finished) = self.finished.lock() {
            if finished.len() >= MAX_FINISHED {
                // Los bloques más viejos ya habrán salido del historial.
                let oldest = mark.block.saturating_sub(MAX_FINISHED as u64 / 2);
                finished.retain(|&id, _| id >= oldest);
            }
            finished.insert(
                mark.block,
                Finished {
                    status: mark.status,
                    duration: mark.duration,
                },
            );
        }
        self.forward(SessionEvent::CommandFinished {
            command: mark.command,
            status: mark.status,
        });
    }
}

impl EventListener for EventProxy {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => self.forward(SessionEvent::Wakeup),
            Event::Title(title) => match parse_command_mark(&title) {
                Some(mark) => self.command_finished(mark),
                None if title.starts_with(COMMAND_MARK) => {}
                None => self.forward(SessionEvent::Title(title)),
            },
            Event::ResetTitle => self.forward(SessionEvent::ResetTitle),
            Event::Bell => self.forward(SessionEvent::Bell),
            Event::Exit | Event::ChildExit(_) => self.forward(SessionEvent::Exited),
            Event::PtyWrite(text) => self.reply(text),
            Event::TextAreaSizeRequest(format) => {
                if let Ok(size) = self.size.lock() {
                    self.reply(format(*size));
                }
            }
            // Portapapeles (OSC 52), consultas de color, forma del ratón y
            // parpadeo del cursor: fuera del alcance del Hito 1.
            Event::ClipboardStore(..)
            | Event::ClipboardLoad(..)
            | Event::ColorRequest(..)
            | Event::MouseCursorDirty
            | Event::CursorBlinkingChange => {}
        }
    }
}

/// Fin de un comando, según el título especial de [`FISH_INTEGRATION`].
#[derive(Debug, Clone, PartialEq, Eq)]
struct CommandMark {
    status: i32,
    duration: Duration,
    block: u64,
    command: String,
}

/// Interpreta `termita-cmd;<estado>;<ms>;<bloque>;<comando codificado como URL>`.
fn parse_command_mark(title: &str) -> Option<CommandMark> {
    let mut fields = title.strip_prefix(COMMAND_MARK)?.splitn(4, ';');
    let status = fields.next()?.trim().parse().ok()?;
    let millis: u64 = fields.next()?.trim().parse().ok()?;
    let block = fields.next()?.trim().parse().ok()?;
    let command = percent_decode(fields.next()?.trim())?;
    let command = command.trim();
    (!command.is_empty()).then(|| CommandMark {
        status,
        duration: Duration::from_millis(millis),
        block,
        command: command.to_owned(),
    })
}

/// Decodifica `%XX` (UTF-8). Devuelve `None` si la secuencia es inválida.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Bytes para que la shell entre en `dir`: `Ctrl+E Ctrl+U` vacía la línea
/// actual (bash, zsh y fish) y luego `cd -- '<dir>'` con Intro.
fn cd_command(dir: &Path) -> Vec<u8> {
    let mut bytes = b"\x05\x15cd -- ".to_vec();
    bytes.extend(shell_quote(dir.as_os_str().as_encoded_bytes()));
    bytes.push(b'\r');
    bytes
}

/// Cita un argumento entre comillas simples para la shell (`'` → `'\''`).
fn shell_quote(arg: &[u8]) -> Vec<u8> {
    let mut quoted = Vec::with_capacity(arg.len() + 2);
    quoted.push(b'\'');
    for &byte in arg {
        if byte == b'\'' {
            quoted.extend_from_slice(b"'\\''");
        } else {
            quoted.push(byte);
        }
    }
    quoted.push(b'\'');
    quoted
}

/// Grupo de procesos en primer plano del terminal (campo `tpgid`) según el
/// contenido de `/proc/<pid>/stat`. El nombre del programa va entre
/// paréntesis y puede contener espacios, así que se cuenta desde el último `)`.
fn foreground_group(stat: &str) -> Option<u32> {
    let (_, rest) = stat.rsplit_once(')')?;
    // Tras el nombre: estado, ppid, pgrp, sesión, tty, tpgid.
    rest.split_whitespace().nth(5)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn cuenta_las_pulsaciones() {
        let options = SessionOptions {
            shell: Some(("sh".into(), vec![])),
            ..SessionOptions::default()
        };
        let session = Session::spawn(options, size()).unwrap();
        assert_eq!(session.keystrokes(), 0);
        session.note_keystroke();
        session.note_keystroke();
        assert_eq!(session.keystrokes(), 2);
    }

    #[test]
    fn cita_rutas_para_la_shell() {
        assert_eq!(shell_quote(b"/tmp/a b"), b"'/tmp/a b'");
        assert_eq!(shell_quote(b"it's"), b"'it'\\''s'");
        assert_eq!(shell_quote(b"$HOME;rm"), b"'$HOME;rm'");
        assert_eq!(
            cd_command(Path::new("/tmp/mi carpeta")),
            b"\x05\x15cd -- '/tmp/mi carpeta'\r"
        );
    }

    #[test]
    fn interpreta_la_marca_de_comando() {
        assert_eq!(
            parse_command_mark("termita-cmd;0;12;3;echo%20hola%3B%20ls%20%7C%20wc"),
            Some(CommandMark {
                status: 0,
                duration: Duration::from_millis(12),
                block: 3,
                command: "echo hola; ls | wc".to_owned(),
            })
        );
        let mark = parse_command_mark("termita-cmd;127;0;1;%C3%B1%0Afoo").unwrap();
        assert_eq!((mark.status, mark.command.as_str()), (127, "ñ\nfoo"));
        assert_eq!(parse_command_mark("termita-cmd;1;0;1;"), None);
        assert_eq!(parse_command_mark("termita-cmd;x;0;1;ls"), None);
        assert_eq!(parse_command_mark("termita-cmd;0;0;x;ls"), None);
        assert_eq!(parse_command_mark("termita-cmd;0;0;1;%zz"), None);
        assert_eq!(parse_command_mark("~/proyecto"), None);
    }

    #[test]
    fn fish_avisa_de_cada_comando() {
        if std::process::Command::new("fish")
            .arg("--version")
            .output()
            .is_err()
        {
            return; // Sin fish no se puede probar la integración.
        }
        let options = SessionOptions {
            shell: Some((
                "fish".into(),
                vec![
                    "--no-config".into(),
                    "--init-command".into(),
                    FISH_INTEGRATION.into(),
                ],
            )),
            ..SessionOptions::default()
        };
        let session = Session::spawn(options, size()).unwrap();
        let mut events = session.take_events().unwrap();
        session.write("true\r");
        session.write("false\r");
        session.write("echo 'a b'\r");

        let mut seen = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        while seen.len() < 3 && Instant::now() < deadline {
            match events.try_recv() {
                Ok(SessionEvent::CommandFinished { command, status }) => {
                    seen.push((command, status));
                }
                Ok(SessionEvent::Title(title)) => assert!(!title.starts_with(COMMAND_MARK)),
                Ok(_) | Err(mpsc::TryRecvError::Empty) => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(mpsc::TryRecvError::Closed) => break,
            }
        }
        assert_eq!(
            seen,
            vec![
                ("true".to_owned(), 0),
                ("false".to_owned(), 1),
                ("echo 'a b'".to_owned(), 0),
            ]
        );
    }

    #[test]
    fn fish_marca_los_bloques_de_comandos() {
        if std::process::Command::new("fish")
            .arg("--version")
            .output()
            .is_err()
        {
            return; // Sin fish no se puede probar la integración.
        }
        let options = SessionOptions {
            shell: Some((
                "fish".into(),
                vec![
                    "--no-config".into(),
                    "--init-command".into(),
                    FISH_INTEGRATION.into(),
                ],
            )),
            scrollback: 100,
            ..SessionOptions::default()
        };
        let session = Session::spawn(options, size()).unwrap();
        session.write("echo uno; echo dos\r");
        session.write("false\r");

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut blocks = session.blocks();
        while (blocks.len() < 3 || blocks[1].finished.is_none()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
            blocks = session.blocks();
        }
        assert_eq!(blocks.len(), 3, "{blocks:?}\n{}", session.visible_text());
        assert_eq!(blocks[0].finished.map(|f| f.status), Some(0));
        assert_eq!(blocks[1].finished.map(|f| f.status), Some(1));
        assert_eq!(blocks[1].output(), None);
        assert_eq!(blocks[2].finished, None);

        // Sin foco se copia la salida del último bloque terminado (vacía);
        // saltando hacia atrás se llega al primero.
        assert_eq!(session.block_output(), None);
        session.jump_to_block(false);
        session.jump_to_block(false);
        assert_eq!(session.focused_block(), Some(blocks[0].id));
        assert_eq!(session.block_output().as_deref(), Some("uno\ndos"));
        session.jump_to_block(true);
        session.jump_to_block(true);
        assert_eq!(session.focused_block(), None);

        // Clic en la salida del primero: lo selecciona; otro clic lo suelta.
        // En el prompt actual no selecciona nada.
        let row = (blocks[0].command_end + 1) as usize;
        session.click_block(row);
        assert_eq!(session.focused_block(), Some(blocks[0].id));
        session.click_block(row);
        assert_eq!(session.focused_block(), None);
        session.click_block(blocks[2].start as usize);
        assert_eq!(session.focused_block(), None);
    }

    #[test]
    fn lee_el_grupo_en_primer_plano() {
        let stat = "1234 (zsh) S 1 1234 1234 34817 1234 4194304 0 0";
        assert_eq!(foreground_group(stat), Some(1234));
        let raro = "99 (mi (prog) x) S 1 99 99 34817 4321 0";
        assert_eq!(foreground_group(raro), Some(4321));
        assert_eq!(foreground_group("basura"), None);
    }

    fn size() -> TerminalSize {
        TerminalSize {
            columns: 40,
            lines: 10,
            cell_width: 8,
            cell_height: 16,
        }
    }

    fn wait_for(session: &Session, needle: &str) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if session.visible_text().contains(needle) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn calcula_celdas_desde_pixeles() {
        let size = TerminalSize::from_pixels(800.0, 480.0, 10.0, 20.0);
        assert_eq!((size.columns, size.lines), (80, 24));
        let tiny = TerminalSize::from_pixels(3.0, 3.0, 10.0, 20.0);
        assert_eq!((tiny.columns, tiny.lines), (1, 1));
    }

    #[test]
    fn ejecuta_un_comando_y_muestra_su_salida() {
        let options = SessionOptions {
            shell: Some((
                "/bin/sh".into(),
                vec!["-c".into(), "echo hola termita".into()],
            )),
            ..SessionOptions::default()
        };
        let session = Session::spawn(options, size()).unwrap();
        assert!(
            wait_for(&session, "hola termita"),
            "{}",
            session.visible_text()
        );
    }

    #[test]
    fn la_entrada_llega_a_la_shell() {
        let options = SessionOptions {
            shell: Some(("/bin/sh".into(), vec![])),
            ..SessionOptions::default()
        };
        let session = Session::spawn(options, size()).unwrap();
        session.write("echo $((6 * 7))\n");
        assert!(wait_for(&session, "42"), "{}", session.visible_text());
    }

    fn cell(column: usize, row: usize, side: Side) -> ViewportCell {
        ViewportCell { column, row, side }
    }

    /// Lanza una shell que imprime `printf_arg` y espera a ver `needle`.
    fn session_printing(printf_arg: &str, needle: &str) -> Session {
        let options = SessionOptions {
            shell: Some((
                "/bin/sh".into(),
                vec!["-c".into(), format!("printf '{printf_arg}'; sleep 5")],
            )),
            ..SessionOptions::default()
        };
        let session = Session::spawn(options, size()).unwrap();
        assert!(wait_for(&session, needle), "{}", session.visible_text());
        session
    }

    fn session_showing(text: &str) -> Session {
        session_printing(text, text)
    }

    #[test]
    fn seleccion_simple_por_arrastre() {
        let session = session_showing("hola mundo termita");
        assert_eq!(session.selected_text(), None);

        session.start_selection(cell(5, 0, Side::Left), SelectionKind::Simple);
        session.update_selection(cell(9, 0, Side::Right));
        assert_eq!(session.selected_text().as_deref(), Some("mundo"));

        session.clear_selection();
        assert_eq!(session.selected_text(), None);
    }

    #[test]
    fn doble_clic_selecciona_la_palabra() {
        let session = session_showing("hola mundo termita");
        session.start_selection(cell(12, 0, Side::Left), SelectionKind::Word);
        assert_eq!(session.selected_text().as_deref(), Some("termita"));
    }

    #[test]
    fn triple_clic_selecciona_la_linea_y_se_extiende_por_filas() {
        let session = session_printing("primera linea\\r\\nsegunda linea", "segunda linea");
        session.start_selection(cell(3, 0, Side::Left), SelectionKind::Line);
        assert_eq!(session.selected_text().as_deref(), Some("primera linea\n"));

        session.update_selection(cell(0, 1, Side::Left));
        assert_eq!(
            session.selected_text().as_deref(),
            Some("primera linea\nsegunda linea\n")
        );
    }

    #[test]
    fn la_seleccion_se_limita_al_terminal() {
        let session = session_showing("abc");
        session.start_selection(cell(0, 0, Side::Left), SelectionKind::Simple);
        // Arrastrar mucho más allá del borde no debe fallar.
        session.update_selection(cell(500, 500, Side::Right));
        assert!(session.selected_text().unwrap().starts_with("abc"));
    }

    #[test]
    fn entra_en_un_directorio_solo_con_la_shell_en_primer_plano() {
        let base = std::env::temp_dir().canonicalize().unwrap();
        let dir = base.join(format!("termita cd 'prueba' {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let options = SessionOptions {
            shell: Some(("bash".into(), vec!["--norc".into(), "--noprofile".into()])),
            working_directory: Some(base),
            ..SessionOptions::default()
        };
        let session = Session::spawn(options, size()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !session.shell_in_foreground() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }

        // Lo escrito a medias en la línea se descarta.
        session.write("echo basura");
        assert!(session.change_directory(&dir));
        let deadline = Instant::now() + Duration::from_secs(5);
        while session.working_directory().as_ref() != Some(&dir) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(session.working_directory(), Some(dir.clone()));

        // Con otro programa en primer plano no se escribe nada.
        session.write("sleep 5\n");
        let deadline = Instant::now() + Duration::from_secs(5);
        while session.shell_in_foreground() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!session.change_directory(Path::new("/")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn conoce_el_directorio_de_trabajo_de_la_shell() {
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let options = SessionOptions {
            shell: Some(("/bin/sh".into(), vec![])),
            working_directory: Some(dir.clone()),
            ..SessionOptions::default()
        };
        let session = Session::spawn(options, size()).unwrap();
        assert_eq!(session.working_directory(), Some(dir));
    }

    #[test]
    fn avisa_cuando_la_shell_termina() {
        let options = SessionOptions {
            shell: Some(("/bin/sh".into(), vec!["-c".into(), "exit 0".into()])),
            ..SessionOptions::default()
        };
        let session = Session::spawn(options, size()).unwrap();
        let mut events = session.take_events().unwrap();
        assert!(session.take_events().is_none());

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match events.try_recv() {
                Ok(SessionEvent::Exited) => break,
                Ok(_) | Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Closed) => {
                    panic!("el canal se cerró sin evento de salida")
                }
            }
            assert!(Instant::now() < deadline, "no llegó el evento de salida");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
