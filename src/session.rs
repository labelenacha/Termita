//! Sesión de terminal: una shell corriendo en un PTY más el estado del
//! terminal (grid, cursor, colores) que mantiene `alacritty_terminal`.
//!
//! Este módulo no depende de `iced`: la sesión es independiente de la ventana
//! que la muestra, para poder moverla entre ventanas en el Hito 2. Se comunica
//! con la interfaz a través de un canal de [`SessionEvent`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use alacritty_terminal::event::{Event, EventListener, OnResize, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg, Notifier};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{self, Term};
use alacritty_terminal::tty;
use anyhow::{Context, Result};
use futures::channel::mpsc;

/// Identificador único de una sesión dentro del proceso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionId(u64);

impl SessionId {
    fn next() -> Self {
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
}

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

/// Opciones para lanzar una sesión.
#[derive(Debug, Clone, Default)]
pub struct SessionOptions {
    /// Programa y argumentos. `None` lanza la shell del usuario (`$SHELL`).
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
        })
    }

    pub fn id(&self) -> SessionId {
        self.id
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

    /// Envía bytes a la shell (teclado, pegado…).
    pub fn write(&self, bytes: impl Into<Vec<u8>>) {
        let bytes = bytes.into();
        if bytes.is_empty() {
            return;
        }
        // Al escribir, el usuario quiere ver el final de la salida.
        self.term.lock().scroll_display(Scroll::Bottom);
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

    /// Desplaza la vista por el historial (positivo = hacia arriba).
    pub fn scroll(&self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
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
}

impl EventListener for EventProxy {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => self.forward(SessionEvent::Wakeup),
            Event::Title(title) => self.forward(SessionEvent::Title(title)),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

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
