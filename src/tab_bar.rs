//! Barra de pestañas de una ventana.
//!
//! - Icono de la izquierda: abre o cierra el panel lateral (solo si el plugin
//!   de carpetas está activo).
//! - Clic en una pestaña: la activa. Mantener pulsado y soltar fuera de la
//!   ventana: la saca a una ventana nueva.
//! - Clic derecho: saca la pestaña a una ventana nueva.
//! - Clic central o `×`: cierra la pestaña.
//! - `+`: abre una pestaña nueva.
//! - Flecha del extremo derecho: abre el menú de Termita (configuración,
//!   plugins, información). «Configuración» y «Plugins» abren su panel
//!   derecho; «Acerca de» todavía no hace nada.
//!
//! El ancho de las pestañas y el alto de la barra son ajustes ([`TabSize`]).

use iced::widget::canvas::{self, Frame, Geometry, Path, Program, Stroke};
use iced::widget::text::Wrapping;
use iced::widget::{Space, button, column, container, mouse_area, row, text};
use iced::{
    Alignment, Background, Border, Element, Fill, Length, Point, Rectangle, Renderer, Size, Theme,
    mouse, window,
};

use crate::app::Message;
use crate::config::{ColorScheme, Rgb};
use crate::session::SessionId;
use crate::sidebar::{self, BASE_TEXT_SIZE};
use crate::terminal_view::color;

/// Tamaño de las pestañas, en píxeles lógicos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabSize {
    /// Ancho de cada pestaña.
    pub width: f32,
    /// Alto de la barra.
    pub height: f32,
    /// Tamaño del texto de la interfaz.
    pub text_size: f32,
}

/// Caracteres del título por cada píxel de ancho de pestaña con el texto a
/// [`BASE_TEXT_SIZE`] (26 en 230 px, lo justo para un título recortado y el `×`).
const TITLE_CHARS_PER_PIXEL: f32 = 26.0 / 230.0;
/// Radio de las esquinas superiores de cada pestaña.
const TAB_RADIUS: f32 = 9.0;
/// Ancho del menú de Termita.
const MENU_WIDTH: f32 = 200.0;
/// Margen horizontal de la barra (el menú se alinea con él).
pub const BAR_PADDING: f32 = 4.0;

/// Entradas del menú de Termita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Settings,
    Plugins,
    About,
}

impl MenuItem {
    pub const ALL: [MenuItem; 3] = [MenuItem::Settings, MenuItem::Plugins, MenuItem::About];

    pub fn label(self) -> &'static str {
        match self {
            MenuItem::Settings => "Configuración",
            MenuItem::Plugins => "Plugins",
            MenuItem::About => "Acerca de Termita",
        }
    }
}

/// Ancho del menú de Termita con un tamaño de texto dado.
pub fn menu_width(text_size: f32) -> f32 {
    MENU_WIDTH * text_size / BASE_TEXT_SIZE
}

/// Lo que la barra necesita saber de cada pestaña.
pub struct TabLabel {
    pub id: SessionId,
    pub title: String,
}

/// Colores de la barra, derivados de la paleta del terminal.
#[derive(Clone, Copy)]
struct Palette {
    bar: Rgb,
    active: Rgb,
    /// Fondo de las pestañas en segundo plano.
    inactive: Rgb,
    text: Rgb,
    dim_text: Rgb,
    /// Tamaño del texto de la interfaz.
    text_size: f32,
}

impl Palette {
    fn from_scheme(scheme: &ColorScheme, text_size: f32) -> Self {
        let black = Rgb::new(0, 0, 0);
        Self {
            bar: scheme.background.mix(black, 0.35),
            active: scheme.background,
            inactive: scheme.background.mix(black, 0.27),
            text: scheme.foreground,
            dim_text: scheme.foreground.mix(scheme.background, 0.45),
            text_size,
        }
    }
}

pub fn view<'a>(
    window: window::Id,
    tabs: Vec<TabLabel>,
    active: usize,
    // Estado del panel lateral, o `None` si no hay ningún plugin de panel
    // activo (carpetas, historial; entonces no se muestra su botón).
    sidebar_open: Option<bool>,
    menu_open: bool,
    size: TabSize,
    scheme: &ColorScheme,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme, size.text_size);

    let mut bar = row![].spacing(1).height(Fill).align_y(Alignment::End);
    if let Some(open) = sidebar_open {
        bar = bar.push(
            container(sidebar::toggle_button(window, open, scheme))
                .height(Fill)
                .padding(iced::Padding::ZERO.right(4))
                .align_y(Alignment::Center),
        );
    }
    for (index, tab) in tabs.into_iter().enumerate() {
        bar = bar.push(tab_view(window, tab, index == active, size, palette));
    }

    let new_tab = button(
        text("+")
            .size(palette.text_size + 3.0)
            .color(color(palette.dim_text)),
    )
    .padding([2, 10])
    .on_press(Message::NewTab(window))
    .style(move |_theme, status| flat_button(status, palette));
    bar = bar.push(container(new_tab).height(Fill).align_y(Alignment::Center));

    let menu = button(
        canvas::Canvas::new(DownIcon {
            color: if menu_open {
                palette.text
            } else {
                palette.dim_text
            },
        })
        .width(DOWN_ICON_SIZE.width)
        .height(DOWN_ICON_SIZE.height),
    )
    .padding([8, 9])
    .on_press(Message::ToggleAppMenu(window))
    .style(move |_theme, status| {
        // Mientras el menú está abierto, la flecha se ve pulsada.
        let status = if menu_open {
            button::Status::Hovered
        } else {
            status
        };
        flat_button(status, palette)
    });

    // Las pestañas ocupan el espacio libre; la flecha queda siempre a la derecha.
    let content = row![
        container(bar).width(Fill).height(Fill).clip(true),
        container(menu).height(Fill).align_y(Alignment::Center),
    ]
    .spacing(4)
    .height(Fill);

    container(content)
        .width(Fill)
        .height(size.height)
        .padding([0.0, BAR_PADDING])
        .style(move |_theme| container::Style {
            background: Some(Background::Color(color(palette.bar))),
            ..container::Style::default()
        })
        .into()
}

fn tab_view<'a>(
    window: window::Id,
    tab: TabLabel,
    is_active: bool,
    size: TabSize,
    palette: Palette,
) -> Element<'a, Message> {
    let text_color = if is_active {
        palette.text
    } else {
        palette.dim_text
    };

    // Caben menos caracteres cuanto mayor es el texto.
    let chars = size.width * TITLE_CHARS_PER_PIXEL * BASE_TEXT_SIZE / size.text_size;
    let max_chars = (chars as usize).max(4);
    let title = text(truncate(&tab.title, max_chars))
        .size(palette.text_size)
        .color(color(text_color))
        .wrapping(Wrapping::None)
        .width(Fill);

    let close = button(
        text("×")
            .size(palette.text_size + 1.0)
            .color(color(text_color)),
    )
    .padding([0, 6])
    .on_press(Message::CloseTab(tab.id))
    .style(move |_theme, status| flat_button(status, palette));

    let label = row![title, close]
        .spacing(6)
        .align_y(Alignment::Center)
        .height(Fill);

    let body = container(label)
        .padding([0, 10])
        .width(Length::Fixed(size.width))
        .height(Length::Fixed(size.height - 4.0))
        .style(move |_theme| container::Style {
            background: Some(Background::Color(color(if is_active {
                palette.active
            } else {
                palette.inactive
            }))),
            border: Border {
                radius: iced::border::top(TAB_RADIUS),
                ..Border::default()
            },
            ..container::Style::default()
        });

    mouse_area(body)
        .on_press(Message::TabPressed(window, tab.id))
        .on_middle_press(Message::CloseTab(tab.id))
        .on_right_press(Message::Detach(tab.id))
        .interaction(mouse::Interaction::Pointer)
        .into()
}

/// Menú de Termita que se despliega bajo la flecha de la barra.
pub fn app_menu<'a>(
    window: window::Id,
    scheme: &ColorScheme,
    text_size: f32,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme, text_size);
    let surface = palette.bar.mix(palette.text, 0.06);
    let mut items = column![].spacing(1);
    for item in MenuItem::ALL {
        if item == MenuItem::About {
            // Separa la información del resto de entradas.
            items = items.push(
                container(Space::new().width(Fill).height(1))
                    .padding([3, 6])
                    .style(move |_theme| container::Style {
                        background: Some(Background::Color(color(palette.text.mix(surface, 0.85)))),
                        ..container::Style::default()
                    }),
            );
        }
        items = items.push(
            button(
                text(item.label())
                    .size(palette.text_size)
                    .color(color(palette.text)),
            )
            .width(Fill)
            .padding([5, 10])
            .on_press(Message::AppMenuSelected(window, item))
            .style(move |_theme, status| flat_button(status, palette)),
        );
    }

    container(items)
        .width(menu_width(text_size))
        .padding(3)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(color(surface))),
            border: Border {
                color: color(palette.text.mix(palette.bar, 0.8)),
                width: 1.0,
                radius: 5.0.into(),
            },
            shadow: iced::Shadow {
                color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: iced::Vector::new(0.0, 3.0),
                blur_radius: 10.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// Flecha hacia abajo del botón del menú.
struct DownIcon {
    color: Rgb,
}

const DOWN_ICON_SIZE: Size = Size::new(10.0, 6.0);

impl<M> Program<M> for DownIcon {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let line = 1.5;
        let half = line / 2.0;
        let chevron = Path::new(|path| {
            path.move_to(Point::new(half, half));
            path.line_to(Point::new(w / 2.0, h - half));
            path.line_to(Point::new(w - half, half));
        });
        frame.stroke(
            &chevron,
            Stroke::default()
                .with_color(color(self.color))
                .with_width(line)
                .with_line_cap(canvas::LineCap::Round)
                .with_line_join(canvas::LineJoin::Round),
        );
        vec![frame.into_geometry()]
    }
}

fn flat_button(status: button::Status, palette: Palette) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => {
            Some(Background::Color(color(palette.text.mix(palette.bar, 0.8))))
        }
        button::Status::Active | button::Status::Disabled => None,
    };
    button::Style {
        background,
        border: Border {
            radius: 4.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// Recorta un título a `max` caracteres, añadiendo "…" si hace falta.
pub fn truncate(title: &str, max: usize) -> String {
    if title.chars().count() <= max {
        return title.to_owned();
    }
    let mut short: String = title.chars().take(max.saturating_sub(1)).collect();
    short.push('…');
    short
}

#[cfg(test)]
mod tests {
    use super::truncate;

    #[test]
    fn recorta_titulos_largos() {
        assert_eq!(truncate("zsh", 10), "zsh");
        assert_eq!(truncate("0123456789", 10), "0123456789");
        assert_eq!(truncate("0123456789abc", 10), "012345678…");
        assert_eq!(truncate("ñañañañaña", 5), "ñaña…");
    }
}
