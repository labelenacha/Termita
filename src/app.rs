//! Aplicación `iced` multiventana: estado, mensajes, actualización y vista.
//!
//! Estructura: las sesiones viven en `sessions`, independientes de cualquier
//! ventana. El [`Workspace`] dice qué pestañas (sesiones) tiene cada ventana,
//! así que mover una pestaña a otra ventana no reinicia su shell.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use alacritty_terminal::term::TermMode;
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::mouse::{self, ScrollDelta};
use iced::widget::{canvas, column, container};
use iced::{Element, Event, Fill, Font, Point, Size, Subscription, Task, Theme, window};

use crate::config::Config;
use crate::input;
use crate::session::{Session, SessionEvent, SessionId, SessionOptions, TerminalSize};
use crate::tab_bar::{self, TabLabel};
use crate::terminal_view::{self, CellMetrics, SelectionEvent, TerminalView};
use crate::workspace::Workspace;

const APP_NAME: &str = "Termita";
const DEFAULT_TAB_TITLE: &str = "Terminal";

/// Estado de la aplicación.
pub struct Termita {
    config: Config,
    metrics: CellMetrics,
    /// Todas las sesiones abiertas, sea cual sea su ventana.
    sessions: HashMap<SessionId, Tab>,
    /// Qué pestañas tiene cada ventana y cuál está activa.
    workspace: Workspace<window::Id, SessionId>,
    /// Estado de interfaz de cada ventana.
    windows: HashMap<window::Id, WindowState>,
    /// Pestaña que se está arrastrando, si hay alguna.
    drag: Option<Drag>,
}

/// Una pestaña: una sesión y su título.
pub struct Tab {
    session: Session,
    title: Option<String>,
}

struct WindowState {
    /// Tamaño de la ventana en píxeles lógicos.
    size: Size,
    /// Tamaño en celdas del área del terminal (para crear pestañas nuevas).
    terminal: Option<TerminalSize>,
    /// Última posición conocida del cursor durante un arrastre.
    cursor: Option<Point>,
    cursor_left: bool,
}

impl WindowState {
    fn new(size: Size) -> Self {
        Self {
            size,
            terminal: None,
            cursor: None,
            cursor_left: false,
        }
    }

    /// ¿Está el cursor fuera de la ventana?
    fn cursor_outside(&self) -> bool {
        self.cursor_left
            || self.cursor.is_some_and(|p| {
                p.x < 0.0 || p.y < 0.0 || p.x > self.size.width || p.y > self.size.height
            })
    }
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    window: window::Id,
    tab: SessionId,
}

#[derive(Debug, Clone)]
pub enum Message {
    Session(SessionId, SessionEvent),
    KeyPressed {
        window: window::Id,
        key: Key,
        modifiers: Modifiers,
        text: Option<String>,
    },
    Wheel(window::Id, ScrollDelta),
    /// El área del terminal de una sesión cambió de tamaño.
    Resized(SessionId, Size),
    Paste(SessionId, Option<String>),
    /// Selección de texto con el ratón en una sesión.
    Select(SessionId, SelectionEvent),
    NewTab(window::Id),
    NewWindow(window::Id),
    CloseTab(SessionId),
    TabPressed(window::Id, SessionId),
    Detach(SessionId),
    CursorMoved(window::Id, Point),
    CursorLeft(window::Id),
    MouseReleased(window::Id),
    WindowResized(window::Id, Size),
    WindowClosed(window::Id),
}

impl Termita {
    /// Crea el estado y abre la primera ventana.
    pub fn boot(config: Config) -> (Self, Task<Message>) {
        let font = match &config.font.family {
            // `Font` necesita un nombre `'static`; se reserva una sola vez al arrancar.
            Some(family) => Font::with_name(Box::leak(family.clone().into_boxed_str())),
            None => Font::MONOSPACE,
        };
        let metrics = CellMetrics::measure(font, config.font.size);

        let mut app = Self {
            config,
            metrics,
            sessions: HashMap::new(),
            workspace: Workspace::default(),
            windows: HashMap::new(),
            drag: None,
        };

        let size = app.default_window_size();
        let task = match app.spawn_session(std::env::current_dir().ok(), None, size) {
            Some(session) => app.open_window(session, size),
            // Sin shell no hay nada que mostrar: el error ya está en el log.
            None => iced::exit(),
        };
        (app, task)
    }

    pub fn title(&self, window: window::Id) -> String {
        let title = self
            .workspace
            .active_tab(window)
            .and_then(|id| self.sessions.get(&id))
            .and_then(|tab| tab.title.as_deref())
            .filter(|title| !title.is_empty());
        match title {
            Some(title) => format!("{title} — {APP_NAME}"),
            None => APP_NAME.to_owned(),
        }
    }

    pub fn theme(&self, _window: window::Id) -> Theme {
        Theme::Dark
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Session(id, event) => {
                let Some(tab) = self.sessions.get_mut(&id) else {
                    return Task::none();
                };
                match event {
                    // El redibujado ocurre automáticamente tras cada mensaje.
                    SessionEvent::Wakeup | SessionEvent::Bell => {}
                    SessionEvent::Title(title) => tab.title = Some(title),
                    SessionEvent::ResetTitle => tab.title = None,
                    SessionEvent::Exited => return self.close_tab(id),
                }
            }
            Message::KeyPressed {
                window,
                key,
                modifiers,
                text,
            } => return self.handle_key(window, &key, modifiers, text.as_deref()),
            Message::Wheel(window, delta) => {
                let lines = match delta {
                    ScrollDelta::Lines { y, .. } => y * 3.0,
                    ScrollDelta::Pixels { y, .. } => y / self.metrics.height,
                };
                let lines = lines.round() as i32;
                if lines != 0
                    && let Some(tab) = self.active_tab(window)
                {
                    tab.session.scroll(lines);
                }
            }
            Message::Resized(id, size) => {
                let size = TerminalSize::from_pixels(
                    size.width,
                    size.height,
                    self.metrics.width,
                    self.metrics.height,
                );
                if let Some(tab) = self.sessions.get_mut(&id) {
                    tab.session.resize(size);
                }
                if let Some(state) = self
                    .workspace
                    .window_of(id)
                    .and_then(|window| self.windows.get_mut(&window))
                {
                    state.terminal = Some(size);
                }
            }
            Message::Paste(id, Some(text)) => {
                if let Some(tab) = self.sessions.get(&id) {
                    let bracketed = tab
                        .session
                        .term()
                        .lock()
                        .mode()
                        .contains(TermMode::BRACKETED_PASTE);
                    tab.session.write(input::paste_bytes(&text, bracketed));
                }
            }
            Message::Paste(_, None) => tracing::debug!("pegar: el portapapeles está vacío"),
            Message::Select(id, event) => {
                let Some(tab) = self.sessions.get(&id) else {
                    return Task::none();
                };
                match event {
                    SelectionEvent::Start(cell, kind) => tab.session.start_selection(cell, kind),
                    SelectionEvent::Update(cell) => tab.session.update_selection(cell),
                    SelectionEvent::Finish => match tab.session.selected_text() {
                        // Convención de Linux: lo seleccionado va también a la
                        // selección primaria (pegar con clic central en otras apps).
                        Some(text) => return iced::clipboard::write_primary(text),
                        None => tab.session.clear_selection(),
                    },
                }
            }
            Message::NewTab(window) => self.new_tab(window),
            Message::NewWindow(from) => {
                let size = self
                    .windows
                    .get(&from)
                    .map_or_else(|| self.default_window_size(), |w| w.size);
                let cwd = self.active_working_directory(from);
                if let Some(session) = self.spawn_session(cwd, None, size) {
                    return self.open_window(session, size);
                }
            }
            Message::CloseTab(id) => return self.close_tab(id),
            Message::TabPressed(window, id) => {
                self.workspace.select_tab(id);
                if let Some(state) = self.windows.get_mut(&window) {
                    state.cursor = None;
                    state.cursor_left = false;
                }
                self.drag = Some(Drag { window, tab: id });
            }
            Message::Detach(id) => return self.detach(id),
            Message::CursorMoved(window, position) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.cursor = Some(position);
                    state.cursor_left = false;
                }
            }
            Message::CursorLeft(window) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.cursor_left = true;
                }
            }
            Message::MouseReleased(window) => {
                if let Some(drag) = self.drag.take()
                    && drag.window == window
                    && self
                        .windows
                        .get(&window)
                        .is_some_and(WindowState::cursor_outside)
                {
                    return self.detach(drag.tab);
                }
            }
            Message::WindowResized(window, size) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.size = size;
                }
            }
            Message::WindowClosed(window) => {
                for id in self.workspace.remove_window(window) {
                    self.sessions.remove(&id);
                }
                self.windows.remove(&window);
                if self.workspace.is_empty() {
                    return iced::exit();
                }
            }
        }
        Task::none()
    }

    pub fn view(&self, window: window::Id) -> Element<'_, Message> {
        let background = terminal_view::color(self.config.colors.background);

        let Some(tabs) = self.workspace.window(window) else {
            return container(column![]).into();
        };

        let labels = tabs
            .tabs()
            .iter()
            .map(|id| TabLabel {
                id: *id,
                title: self
                    .sessions
                    .get(id)
                    .and_then(|tab| tab.title.clone())
                    .filter(|title| !title.is_empty())
                    .unwrap_or_else(|| DEFAULT_TAB_TITLE.to_owned()),
            })
            .collect();
        let bar = tab_bar::view(window, labels, tabs.active_index(), &self.config.colors);

        let terminal: Element<'_, Message> =
            match tabs.active().and_then(|id| self.sessions.get(&id)) {
                Some(tab) => canvas(TerminalView {
                    session: &tab.session,
                    scheme: &self.config.colors,
                    metrics: self.metrics,
                    on_resize: Message::Resized,
                    on_select: Message::Select,
                })
                .width(Fill)
                .height(Fill)
                .into(),
                None => column![].into(),
            };

        let terminal = container(terminal)
            .width(Fill)
            .height(Fill)
            .padding(self.config.window.padding)
            .style(move |_theme| container::Style {
                background: Some(background.into()),
                ..container::Style::default()
            });

        column![bar, terminal].into()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let input = iced::event::listen_with(|event, _status, window| match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                text,
                ..
            }) => Some(Message::KeyPressed {
                window,
                key,
                modifiers,
                text: text.map(|t| t.to_string()),
            }),
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                Some(Message::Wheel(window, delta))
            }
            Event::Window(window::Event::Resized(size)) => {
                Some(Message::WindowResized(window, size))
            }
            _ => None,
        });

        // El seguimiento del ratón solo hace falta mientras se arrastra una
        // pestaña; así no se procesa un mensaje por cada movimiento.
        let drag = if self.drag.is_some() {
            iced::event::listen_with(|event, _status, window| match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Message::CursorMoved(window, position))
                }
                Event::Mouse(mouse::Event::CursorLeft) => Some(Message::CursorLeft(window)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    Some(Message::MouseReleased(window))
                }
                _ => None,
            })
        } else {
            Subscription::none()
        };

        let sessions = self.sessions.values().map(|tab| {
            Subscription::run_with(
                SessionEvents {
                    id: tab.session.id(),
                    receiver: tab.session.events_handle(),
                },
                session_stream,
            )
        });

        Subscription::batch(
            [
                input,
                drag,
                window::close_events().map(Message::WindowClosed),
            ]
            .into_iter()
            .chain(sessions),
        )
    }

    // --- Acciones -----------------------------------------------------------

    /// Atajos de Termita; el resto de teclas va a la pestaña activa.
    fn handle_key(
        &mut self,
        window: window::Id,
        key: &Key,
        modifiers: Modifiers,
        text: Option<&str>,
    ) -> Task<Message> {
        let ctrl_shift = modifiers.control() && modifiers.shift();
        let active = self.workspace.active_tab(window);

        match key.as_ref() {
            Key::Character(c) if ctrl_shift => {
                let task = match c.to_ascii_lowercase().as_str() {
                    "t" => {
                        self.new_tab(window);
                        Some(Task::none())
                    }
                    "w" => Some(active.map_or_else(Task::none, |id| self.close_tab(id))),
                    "n" => Some(self.update(Message::NewWindow(window))),
                    "d" => Some(active.map_or_else(Task::none, |id| self.detach(id))),
                    "v" => Some(active.map_or_else(Task::none, |id| {
                        iced::clipboard::read().map(move |text| Message::Paste(id, text))
                    })),
                    "c" => Some(self.copy_selection(active)),
                    _ => None,
                };
                if let Some(task) = task {
                    return task;
                }
            }
            Key::Named(Named::Tab) if modifiers.control() => {
                self.workspace
                    .cycle(window, if modifiers.shift() { -1 } else { 1 });
                return Task::none();
            }
            Key::Named(Named::PageDown) if modifiers.control() => {
                self.workspace.cycle(window, 1);
                return Task::none();
            }
            Key::Named(Named::PageUp) if modifiers.control() => {
                self.workspace.cycle(window, -1);
                return Task::none();
            }
            Key::Character(c) if modifiers.alt() && !modifiers.control() => {
                if let Ok(digit @ 1..=9) = c.parse::<usize>() {
                    self.workspace.select(window, digit - 1);
                    return Task::none();
                }
            }
            _ => {}
        }

        let Some(tab) = self.active_tab(window) else {
            return Task::none();
        };
        let page = tab.session.size().lines as i32;
        match key.as_ref() {
            Key::Named(Named::PageUp) if modifiers.shift() => tab.session.scroll(page),
            Key::Named(Named::PageDown) if modifiers.shift() => tab.session.scroll(-page),
            _ => {
                let app_cursor = tab
                    .session
                    .term()
                    .lock()
                    .mode()
                    .contains(TermMode::APP_CURSOR);
                if let Some(bytes) = input::key_to_bytes(key, modifiers, text, app_cursor) {
                    // Escribir descarta la selección, como en la mayoría de terminales.
                    tab.session.clear_selection();
                    tab.session.write(bytes);
                }
            }
        }
        Task::none()
    }

    /// Copia al portapapeles el texto seleccionado en una pestaña.
    fn copy_selection(&self, tab: Option<SessionId>) -> Task<Message> {
        tab.and_then(|id| self.sessions.get(&id))
            .and_then(|tab| tab.session.selected_text())
            .map_or_else(Task::none, iced::clipboard::write)
    }

    fn new_tab(&mut self, window: window::Id) {
        let Some(state) = self.windows.get(&window) else {
            return;
        };
        let (size, terminal) = (state.size, state.terminal);
        let cwd = self.active_working_directory(window);
        if let Some(session) = self.spawn_session(cwd, terminal, size) {
            self.workspace.add_tab(window, session);
        }
    }

    fn close_tab(&mut self, id: SessionId) -> Task<Message> {
        // Al soltar la sesión se cierra el PTY y la shell recibe SIGHUP.
        self.sessions.remove(&id);
        if self.drag.is_some_and(|drag| drag.tab == id) {
            self.drag = None;
        }

        let Some(removed) = self.workspace.remove_tab(id) else {
            return Task::none();
        };
        if !removed.window_closed {
            return Task::none();
        }
        self.windows.remove(&removed.window);
        if self.workspace.is_empty() {
            iced::exit()
        } else {
            window::close(removed.window)
        }
    }

    /// Saca una pestaña a una ventana nueva del mismo tamaño, sin reiniciarla.
    fn detach(&mut self, id: SessionId) -> Task<Message> {
        if !self.workspace.can_detach(id) {
            return Task::none();
        }
        let size = self
            .workspace
            .window_of(id)
            .and_then(|window| self.windows.get(&window))
            .map_or_else(|| self.default_window_size(), |state| state.size);

        let (new_window, open) = window::open(self.window_settings(size));
        self.workspace.detach(id, new_window);
        self.windows.insert(new_window, WindowState::new(size));
        open.discard()
    }

    fn open_window(&mut self, session: SessionId, size: Size) -> Task<Message> {
        let (id, open) = window::open(self.window_settings(size));
        self.workspace.open_window(id, session);
        self.windows.insert(id, WindowState::new(size));
        open.discard()
    }

    /// Lanza una sesión nueva. Si no se conoce el tamaño en celdas, se estima
    /// a partir del tamaño de la ventana.
    fn spawn_session(
        &mut self,
        working_directory: Option<PathBuf>,
        terminal: Option<TerminalSize>,
        window_size: Size,
    ) -> Option<SessionId> {
        let size = terminal.unwrap_or_else(|| self.estimate_terminal_size(window_size));
        let options = SessionOptions {
            scrollback: self.config.scrollback,
            working_directory,
            ..SessionOptions::default()
        };
        match Session::spawn(options, size) {
            Ok(session) => {
                let id = session.id();
                self.sessions.insert(
                    id,
                    Tab {
                        session,
                        title: None,
                    },
                );
                Some(id)
            }
            Err(err) => {
                tracing::error!("no se pudo abrir una sesión: {err:#}");
                None
            }
        }
    }

    // --- Utilidades ---------------------------------------------------------

    fn active_tab(&mut self, window: window::Id) -> Option<&mut Tab> {
        let id = self.workspace.active_tab(window)?;
        self.sessions.get_mut(&id)
    }

    fn active_working_directory(&self, window: window::Id) -> Option<PathBuf> {
        self.workspace
            .active_tab(window)
            .and_then(|id| self.sessions.get(&id))
            .and_then(|tab| tab.session.working_directory())
            .or_else(|| std::env::current_dir().ok())
    }

    fn default_window_size(&self) -> Size {
        Size::new(self.config.window.width, self.config.window.height)
    }

    fn estimate_terminal_size(&self, window_size: Size) -> TerminalSize {
        let padding = self.config.window.padding * 2.0;
        TerminalSize::from_pixels(
            window_size.width - padding,
            window_size.height - padding - tab_bar::HEIGHT,
            self.metrics.width,
            self.metrics.height,
        )
    }

    fn window_settings(&self, size: Size) -> window::Settings {
        window::Settings {
            size,
            exit_on_close_request: true,
            platform_specific: window::settings::PlatformSpecific {
                application_id: "termita".to_owned(),
                ..window::settings::PlatformSpecific::default()
            },
            ..window::Settings::default()
        }
    }
}

/// Datos de la suscripción a los eventos de una sesión. Solo el `id` cuenta
/// para identificarla, así `iced` la mantiene viva mientras exista la sesión
/// (aunque la pestaña cambie de ventana).
struct SessionEvents {
    id: SessionId,
    receiver: Arc<Mutex<Option<UnboundedReceiver<SessionEvent>>>>,
}

impl Hash for SessionEvents {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

fn session_stream(data: &SessionEvents) -> impl futures::Stream<Item = Message> + use<> {
    let id = data.id;
    let receiver = data
        .receiver
        .lock()
        .ok()
        .and_then(|mut receiver| receiver.take());
    futures::stream::iter(receiver)
        .flatten()
        .map(move |event| Message::Session(id, event))
}
