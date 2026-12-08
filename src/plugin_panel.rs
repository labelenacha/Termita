//! Panel lateral derecho con los plugins instalados.
//!
//! Se abre desde la entrada «Plugins» del menú de Termita. Cada plugin tiene
//! un interruptor para activarlo o desactivarlo; el cambio afecta a todas las
//! ventanas y se guarda en disco.

use iced::widget::text::Shaping;
use iced::widget::{button, column, container, row, scrollable, text, toggler};
use iced::{Alignment, Background, Border, Element, Fill, Length, window};

use crate::app::Message;
use crate::config::ColorScheme;
use crate::plugins::{Plugin, PluginStates};
use crate::sidebar::Palette;
use crate::terminal_view::color;

/// Ancho del panel en píxeles lógicos.
pub const WIDTH: f32 = 300.0;
const FONT_SIZE: f32 = 13.0;
const HEADER_HEIGHT: f32 = 30.0;

pub fn view<'a>(
    window: window::Id,
    states: &PluginStates,
    scheme: &ColorScheme,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme);

    let title = text("PLUGINS")
        .size(FONT_SIZE - 2.0)
        .color(color(palette.dim_text))
        .width(Fill);
    let close = button(
        text("×")
            .size(FONT_SIZE + 2.0)
            .shaping(Shaping::Advanced)
            .color(color(palette.dim_text)),
    )
    .padding([0, 7])
    .on_press(Message::TogglePluginPanel(window))
    .style(move |_theme, status| flat_button(status, palette));
    let header = container(row![title, close].align_y(Alignment::Center))
        .padding(iced::Padding::new(0.0).left(12).right(6))
        .height(HEADER_HEIGHT)
        .align_y(Alignment::Center);

    let cards = Plugin::ALL
        .into_iter()
        .map(|plugin| card(plugin, states.is_enabled(plugin), palette));
    let list = column![].extend(cards).spacing(6).padding([0, 8]);

    container(column![header, scrollable(list).width(Fill).height(Fill)])
        .width(Length::Fixed(WIDTH))
        .height(Fill)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(color(palette.background))),
            ..container::Style::default()
        })
        .into()
}

fn card<'a>(plugin: Plugin, enabled: bool, palette: Palette) -> Element<'a, Message> {
    let name = text(plugin.name())
        .size(FONT_SIZE)
        .color(color(if enabled {
            palette.text
        } else {
            palette.dim_text
        }))
        .font(iced::Font {
            weight: iced::font::Weight::Bold,
            ..iced::Font::default()
        })
        .width(Fill);
    let switch = toggler(enabled)
        .size(16)
        .on_toggle(move |on| Message::SetPluginEnabled(plugin, on))
        .style(move |_theme, status| toggler_style(status, palette));
    let description = text(plugin.description())
        .size(FONT_SIZE - 1.0)
        .color(color(palette.dim_text));

    let surface = palette.background.mix(palette.text, 0.05);
    container(
        column![
            row![name, switch].align_y(Alignment::Center).spacing(8),
            description,
        ]
        .spacing(4),
    )
    .width(Fill)
    .padding([8, 10])
    .style(move |_theme| container::Style {
        background: Some(Background::Color(color(surface))),
        border: Border {
            color: color(palette.text.mix(palette.background, 0.88)),
            width: 1.0,
            radius: 5.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn toggler_style(status: toggler::Status, palette: Palette) -> toggler::Style {
    let (is_on, hovered) = match status {
        toggler::Status::Active { is_toggled } | toggler::Status::Disabled { is_toggled } => {
            (is_toggled, false)
        }
        toggler::Status::Hovered { is_toggled } => (is_toggled, true),
    };
    let track = if is_on {
        palette.accent
    } else {
        palette.text.mix(palette.background, 0.75)
    };
    let track = if hovered {
        track.mix(palette.text, 0.15)
    } else {
        track
    };
    toggler::Style {
        background: Background::Color(color(track)),
        background_border_width: 0.0,
        background_border_color: iced::Color::TRANSPARENT,
        foreground: Background::Color(color(palette.text)),
        foreground_border_width: 0.0,
        foreground_border_color: iced::Color::TRANSPARENT,
        text_color: None,
        border_radius: None,
        padding_ratio: 0.1,
    }
}

fn flat_button(status: button::Status, palette: Palette) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => {
            Some(Background::Color(color(palette.hover)))
        }
        button::Status::Active | button::Status::Disabled => None,
    };
    button::Style {
        background,
        border: Border {
            radius: 3.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}
