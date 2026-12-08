//! Barra de pestañas de una ventana.
//!
//! - Icono de la izquierda: abre o cierra el panel lateral.
//! - Clic en una pestaña: la activa. Mantener pulsado y soltar fuera de la
//!   ventana: la saca a una ventana nueva.
//! - Clic derecho: saca la pestaña a una ventana nueva.
//! - Clic central o `×`: cierra la pestaña.
//! - `+`: abre una pestaña nueva.

use iced::widget::text::Wrapping;
use iced::widget::{button, container, mouse_area, row, text};
use iced::{Alignment, Background, Border, Element, Fill, Length, mouse, window};

use crate::app::Message;
use crate::config::{ColorScheme, Rgb};
use crate::session::SessionId;
use crate::sidebar;
use crate::terminal_view::color;

/// Alto de la barra de pestañas en píxeles lógicos.
pub const HEIGHT: f32 = 32.0;
/// Ancho de cada pestaña: lo justo para un título recortado y el `×`.
const TAB_WIDTH: f32 = 230.0;
const MAX_TITLE_CHARS: usize = 26;
const FONT_SIZE: f32 = 13.0;
/// Radio de las esquinas superiores de cada pestaña.
const TAB_RADIUS: f32 = 9.0;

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
}

impl Palette {
    fn from_scheme(scheme: &ColorScheme) -> Self {
        let black = Rgb::new(0, 0, 0);
        Self {
            bar: scheme.background.mix(black, 0.35),
            active: scheme.background,
            inactive: scheme.background.mix(black, 0.27),
            text: scheme.foreground,
            dim_text: scheme.foreground.mix(scheme.background, 0.45),
        }
    }
}

pub fn view<'a>(
    window: window::Id,
    tabs: Vec<TabLabel>,
    active: usize,
    sidebar_open: bool,
    scheme: &ColorScheme,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme);

    let toggle = container(sidebar::toggle_button(window, sidebar_open, scheme))
        .height(Fill)
        .padding(iced::Padding::ZERO.right(4))
        .align_y(Alignment::Center);
    let mut bar = row![toggle].spacing(1).height(Fill).align_y(Alignment::End);
    for (index, tab) in tabs.into_iter().enumerate() {
        bar = bar.push(tab_view(window, tab, index == active, palette));
    }

    let new_tab = button(
        text("+")
            .size(FONT_SIZE + 3.0)
            .color(color(palette.dim_text)),
    )
    .padding([2, 10])
    .on_press(Message::NewTab(window))
    .style(move |_theme, status| flat_button(status, palette));
    bar = bar.push(container(new_tab).height(Fill).align_y(Alignment::Center));

    container(bar)
        .width(Fill)
        .height(HEIGHT)
        .padding([0, 4])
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
    palette: Palette,
) -> Element<'a, Message> {
    let text_color = if is_active {
        palette.text
    } else {
        palette.dim_text
    };

    let title = text(truncate(&tab.title, MAX_TITLE_CHARS))
        .size(FONT_SIZE)
        .color(color(text_color))
        .wrapping(Wrapping::None)
        .width(Fill);

    let close = button(text("×").size(FONT_SIZE + 1.0).color(color(text_color)))
        .padding([0, 6])
        .on_press(Message::CloseTab(tab.id))
        .style(move |_theme, status| flat_button(status, palette));

    let label = row![title, close]
        .spacing(6)
        .align_y(Alignment::Center)
        .height(Fill);

    let body = container(label)
        .padding([0, 10])
        .width(Length::Fixed(TAB_WIDTH))
        .height(Length::Fixed(HEIGHT - 4.0))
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
