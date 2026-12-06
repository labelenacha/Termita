//! Aplicación `iced`: estado de la ventana, mensajes, actualización y vista.
//!
//! Estructura pensada para los próximos hitos: la ventana contiene una
//! pestaña (en el Hito 2, una lista) y cada pestaña es dueña de su sesión.

use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use alacritty_terminal::term::TermMode;
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::mouse::ScrollDelta;
use iced::widget::{canvas, container, text};
use iced::{Element, Event, Fill, Font, Size, Subscription, Task, Theme, mouse};

use crate::config::Config;
use crate::input;
use crate::session::{Session, SessionEvent, SessionId, SessionOptions, TerminalSize};
use crate::terminal_view::{self, CellMetrics, TerminalView};

const APP_NAME: &str = "Termita";

/// Estado de la aplicación.
pub struct Termita {
    config: Config,
    metrics: CellMetrics,
    tab: Result<Tab, String>,
}

/// Una pestaña: una sesión y su título.
pub struct Tab {
    session: Session,
    title: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Session(SessionId, SessionEvent),
    KeyPressed {
        key: Key,
        modifiers: Modifiers,
        text: Option<String>,
    },
    Wheel(ScrollDelta),
    Resized(Size),
    Paste(Option<String>),
}

impl Termita {
    pub fn new(config: Config) -> Self {
        let font = match &config.font.family {
            // `Font` necesita un nombre `'static`; se reserva una sola vez al arrancar.
            Some(family) => Font::with_name(Box::leak(family.clone().into_boxed_str())),
            None => Font::MONOSPACE,
        };
        let metrics = CellMetrics::measure(font, config.font.size);

        let padding = config.window.padding * 2.0;
        let initial_size = TerminalSize::from_pixels(
            config.window.width - padding,
            config.window.height - padding,
            metrics.width,
            metrics.height,
        );
        let options = SessionOptions {
            scrollback: config.scrollback,
            working_directory: std::env::current_dir().ok(),
            ..SessionOptions::default()
        };

        let tab = Session::spawn(options, initial_size)
            .map(|session| Tab {
                session,
                title: None,
            })
            .map_err(|err| {
                tracing::error!("{err:#}");
                format!("No se pudo iniciar la shell: {err:#}")
            });

        Self {
            config,
            metrics,
            tab,
        }
    }

    pub fn title(&self) -> String {
        match &self.tab {
            Ok(Tab {
                title: Some(title), ..
            }) if !title.is_empty() => format!("{title} — {APP_NAME}"),
            _ => APP_NAME.to_owned(),
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let Ok(tab) = &mut self.tab else {
            return Task::none();
        };

        match message {
            Message::Session(id, event) if id == tab.session.id() => match event {
                // El redibujado ocurre automáticamente tras cada mensaje.
                SessionEvent::Wakeup | SessionEvent::Bell => {}
                SessionEvent::Title(title) => tab.title = Some(title),
                SessionEvent::ResetTitle => tab.title = None,
                SessionEvent::Exited => return iced::exit(),
            },
            Message::Session(..) => {}
            Message::KeyPressed {
                key,
                modifiers,
                text,
            } => return handle_key(tab, &key, modifiers, text.as_deref()),
            Message::Wheel(delta) => {
                let lines = match delta {
                    ScrollDelta::Lines { y, .. } => y * 3.0,
                    ScrollDelta::Pixels { y, .. } => y / self.metrics.height,
                };
                let lines = lines.round() as i32;
                if lines != 0 {
                    tab.session.scroll(lines);
                }
            }
            Message::Resized(size) => {
                let size = TerminalSize::from_pixels(
                    size.width,
                    size.height,
                    self.metrics.width,
                    self.metrics.height,
                );
                tab.session.resize(size);
            }
            Message::Paste(Some(text)) => {
                let bracketed = tab
                    .session
                    .term()
                    .lock()
                    .mode()
                    .contains(TermMode::BRACKETED_PASTE);
                tab.session.write(input::paste_bytes(&text, bracketed));
            }
            Message::Paste(None) => {}
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let background = terminal_view::color(self.config.colors.background);
        let foreground = terminal_view::color(self.config.colors.foreground);

        let content: Element<'_, Message> = match &self.tab {
            Ok(tab) => canvas(TerminalView {
                session: &tab.session,
                scheme: &self.config.colors,
                metrics: self.metrics,
                on_resize: Message::Resized,
            })
            .width(Fill)
            .height(Fill)
            .into(),
            Err(error) => text(error.as_str()).color(foreground).into(),
        };

        container(content)
            .width(Fill)
            .height(Fill)
            .padding(self.config.window.padding)
            .style(move |_theme| container::Style {
                background: Some(background.into()),
                ..container::Style::default()
            })
            .into()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let input = iced::event::listen_with(|event, _status, _window| match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                text,
                ..
            }) => Some(Message::KeyPressed {
                key,
                modifiers,
                text: text.map(|t| t.to_string()),
            }),
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => Some(Message::Wheel(delta)),
            _ => None,
        });

        let sessions = match &self.tab {
            Ok(tab) => Subscription::run_with(
                SessionEvents {
                    id: tab.session.id(),
                    receiver: tab.session.events_handle(),
                },
                session_stream,
            ),
            Err(_) => Subscription::none(),
        };

        Subscription::batch([input, sessions])
    }

    pub fn theme(&self) -> Theme {
        Theme::Dark
    }
}

/// Atajos de la aplicación y envío de teclas a la shell.
fn handle_key(tab: &mut Tab, key: &Key, modifiers: Modifiers, text: Option<&str>) -> Task<Message> {
    let page = tab.session.size().lines as i32;

    // Atajos propios de Termita.
    match key.as_ref() {
        Key::Character(c)
            if modifiers.control() && modifiers.shift() && c.eq_ignore_ascii_case("v") =>
        {
            return iced::clipboard::read().map(Message::Paste);
        }
        // Copiar necesita selección de texto, que llegará más adelante.
        Key::Character(c)
            if modifiers.control() && modifiers.shift() && c.eq_ignore_ascii_case("c") =>
        {
            return Task::none();
        }
        Key::Named(Named::PageUp) if modifiers.shift() => {
            tab.session.scroll(page);
            return Task::none();
        }
        Key::Named(Named::PageDown) if modifiers.shift() => {
            tab.session.scroll(-page);
            return Task::none();
        }
        _ => {}
    }

    let app_cursor = tab
        .session
        .term()
        .lock()
        .mode()
        .contains(TermMode::APP_CURSOR);
    if let Some(bytes) = input::key_to_bytes(key, modifiers, text, app_cursor) {
        tab.session.write(bytes);
    }
    Task::none()
}

/// Datos de la suscripción a los eventos de una sesión. Solo el `id` cuenta
/// para identificarla, así `iced` la mantiene viva mientras exista la sesión.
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
