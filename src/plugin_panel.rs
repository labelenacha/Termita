//! Panel lateral derecho con los plugins instalados.
//!
//! Se abre desde la entrada «Plugins» del menú de Termita. Tiene dos pestañas:
//! «Plugins», con un interruptor por plugin (el cambio afecta a todas las
//! ventanas y se guarda en disco), y «Temas», con la lista de temas del plugin
//! del mismo nombre; un clic aplica el tema a todas las ventanas. El plugin
//! «Fuentes» añade su propia pestaña, con las fuentes monoespaciadas
//! instaladas escritas en su propio estilo.

use iced::widget::text::Shaping;
use iced::widget::{Space, button, column, container, row, scrollable, text, toggler};
use iced::{Alignment, Background, Border, Element, Fill, Length, window};

use crate::app::Message;
use crate::config::{ColorScheme, Rgb};
use crate::fonts;
use crate::plugins::{Plugin, PluginStates};
use crate::sidebar::{Palette, row_style};
use crate::terminal_view::color;
use crate::themes::{ThemeEntry, ThemeId};

/// Ancho del panel en píxeles lógicos.
pub const WIDTH: f32 = 300.0;
const HEADER_HEIGHT: f32 = 30.0;

/// Pestañas del panel derecho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTab {
    Plugins,
    /// La aporta el plugin «Temas»; solo existe con él activo.
    Themes,
    /// La aporta el plugin «Fuentes»; solo existe con él activo.
    Fonts,
}

impl PanelTab {
    fn label(self) -> &'static str {
        match self {
            PanelTab::Plugins => "PLUGINS",
            PanelTab::Themes => "TEMAS",
            PanelTab::Fonts => "FUENTES",
        }
    }
}

/// Lo que muestra el panel.
pub struct PanelContent<'a> {
    pub tab: PanelTab,
    /// ¿Está activo el plugin «Temas» (y por tanto su pestaña)?
    pub themes_enabled: bool,
    pub states: &'a PluginStates,
    pub themes: &'a [ThemeEntry],
    pub active_theme: ThemeId,
    /// ¿Está activo el plugin «Fuentes» (y por tanto su pestaña)?
    pub fonts_enabled: bool,
    /// Familias monoespaciadas instaladas.
    pub fonts: &'a [String],
    /// Fuente elegida; `None` es la predeterminada.
    pub active_font: Option<&'a str>,
    /// Familia de la predeterminada (`[font]` de `config.toml`), si hay.
    pub default_font: Option<&'a str>,
}

pub fn view<'a>(
    window: window::Id,
    content: PanelContent<'a>,
    scheme: &ColorScheme,
    text_size: f32,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme, text_size);
    let PanelContent {
        tab,
        themes_enabled,
        states,
        themes,
        active_theme,
        fonts_enabled,
        fonts,
        active_font,
        default_font,
    } = content;

    let mut tabs = vec![PanelTab::Plugins];
    if themes_enabled {
        tabs.push(PanelTab::Themes);
    }
    if fonts_enabled {
        tabs.push(PanelTab::Fonts);
    }
    let tab_buttons = tabs
        .into_iter()
        .map(|candidate| tab_button(window, candidate, candidate == tab, palette));
    let mut header_row = row![]
        .extend(tab_buttons)
        .spacing(2)
        .align_y(Alignment::Center)
        .push(Space::new().width(Fill));
    if tab == PanelTab::Themes {
        header_row = header_row.push(
            button(
                text("⟳")
                    .size(palette.text_size)
                    .shaping(Shaping::Advanced)
                    .color(color(palette.dim_text)),
            )
            .padding([0, 7])
            .on_press(Message::RefreshThemes)
            .style(move |_theme, status| flat_button(status, palette)),
        );
    }
    let close = button(
        text("×")
            .size(palette.text_size + 2.0)
            .shaping(Shaping::Advanced)
            .color(color(palette.dim_text)),
    )
    .padding([0, 7])
    .on_press(Message::TogglePluginPanel(window))
    .style(move |_theme, status| flat_button(status, palette));
    let header = container(header_row.push(close))
        .padding(iced::Padding::new(0.0).left(6).right(6))
        .height(palette.scale(HEADER_HEIGHT))
        .align_y(Alignment::Center);

    let list: Element<'a, Message> = match tab {
        PanelTab::Plugins => {
            let cards = Plugin::ALL
                .into_iter()
                .map(|plugin| card(plugin, states.is_enabled(plugin), palette));
            column![].extend(cards).spacing(6).padding([0, 8]).into()
        }
        PanelTab::Themes => {
            let rows = themes
                .iter()
                .map(|entry| theme_row(entry, *entry.id() == active_theme, palette));
            column![].extend(rows).spacing(2).padding([0, 8]).into()
        }
        PanelTab::Fonts => font_list(fonts, active_font, default_font, palette),
    };

    container(column![header, scrollable(list).width(Fill).height(Fill)])
        .width(Length::Fixed(palette.scale(WIDTH)))
        .height(Fill)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(color(palette.background))),
            ..container::Style::default()
        })
        .into()
}

/// Pestaña de la cabecera; la activa va resaltada (como en el panel izquierdo).
fn tab_button<'a>(
    window: window::Id,
    tab: PanelTab,
    active: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let label = text(tab.label())
        .size(palette.text_size - 2.0)
        .color(color(if active {
            palette.text
        } else {
            palette.dim_text
        }))
        .font(iced::Font {
            weight: if active {
                iced::font::Weight::Bold
            } else {
                iced::font::Weight::Normal
            },
            ..iced::Font::default()
        });
    button(label)
        .padding([3, 7])
        .on_press(Message::PluginPanelTabSelected(window, tab))
        .style(move |_theme, status| row_style(status, active, palette))
        .into()
}

/// Texto de muestra de cada fuente: letras, cifras y los signos que más
/// cambian entre fuentes de programación (y sus ligaduras, si las tiene).
const FONT_SAMPLE: &str = "AaBbGg 0O1lI {}[] => != -> ~/";
/// Tamaño de la vista previa (algo mayor que el resto del panel).
const PREVIEW_EXTRA: f32 = 2.0;

/// Lista de fuentes: primero la predeterminada y después las instaladas.
fn font_list<'a>(
    fonts: &'a [String],
    active: Option<&'a str>,
    default_font: Option<&'a str>,
    palette: Palette,
) -> Element<'a, Message> {
    let default_origin = match default_font {
        Some(family) => format!("config.toml · {family}"),
        None => "config.toml · del sistema".to_owned(),
    };
    let default_row = font_row(
        "Predeterminada".to_owned(),
        default_origin,
        fonts::font_for(default_font),
        active.is_none(),
        Message::ApplyFont(None),
        palette,
    );
    let installed = fonts.iter().map(|family| {
        font_row(
            family.clone(),
            String::new(),
            fonts::font_for(Some(family)),
            active == Some(family.as_str()),
            Message::ApplyFont(Some(family.clone())),
            palette,
        )
    });
    let mut list = column![default_row].extend(installed).spacing(2);
    if fonts.is_empty() {
        list = list.push(
            container(
                text("No se encontraron fuentes monoespaciadas instaladas.")
                    .size(palette.text_size - 1.0)
                    .color(color(palette.dim_text)),
            )
            .padding([6, 8]),
        );
    }
    list.padding([0, 8]).into()
}

/// Fila de una fuente: su nombre y una muestra, ambos escritos con ella.
fn font_row<'a>(
    name: String,
    origin: String,
    font: iced::Font,
    active: bool,
    on_press: Message,
    palette: Palette,
) -> Element<'a, Message> {
    let name = text(name)
        .size(palette.text_size + PREVIEW_EXTRA)
        .shaping(Shaping::Advanced)
        .color(color(palette.text))
        .font(iced::Font {
            weight: if active {
                iced::font::Weight::Bold
            } else {
                iced::font::Weight::Normal
            },
            ..font
        })
        .width(Fill);
    let mut title = row![name].align_y(Alignment::Center).spacing(8);
    if !origin.is_empty() {
        title = title.push(
            text(origin)
                .size(palette.text_size - 2.0)
                .shaping(Shaping::Advanced)
                .color(color(palette.dim_text)),
        );
    }
    let sample = text(FONT_SAMPLE)
        .size(palette.text_size)
        .shaping(Shaping::Advanced)
        .font(font)
        .color(color(palette.dim_text));
    button(column![title, sample].spacing(3))
        .width(Fill)
        .padding([6, 8])
        .on_press(on_press)
        .style(move |_theme, status| row_style(status, active, palette))
        .into()
}

/// Lado de cada muestra de color de la tira.
const SWATCH: f32 = 14.0;

/// Fila de un tema: nombre, origen y tira de colores (fondo + ANSI 0–7).
/// Un archivo roto sale atenuado, con su error y sin poder aplicarse.
fn theme_row<'a>(entry: &ThemeEntry, active: bool, palette: Palette) -> Element<'a, Message> {
    let origin = match entry.id() {
        ThemeId::Builtin(_) => "incorporado".to_owned(),
        ThemeId::File(file_name) => file_name.clone(),
    };
    let name = text(entry.name().to_owned())
        .size(palette.text_size)
        .shaping(Shaping::Advanced)
        .color(color(match entry {
            ThemeEntry::Valid(_) => palette.text,
            ThemeEntry::Broken { .. } => palette.dim_text,
        }))
        .font(iced::Font {
            weight: if active {
                iced::font::Weight::Bold
            } else {
                iced::font::Weight::Normal
            },
            ..iced::Font::default()
        })
        .width(Fill);
    let origin = text(origin)
        .size(palette.text_size - 2.0)
        .shaping(Shaping::Advanced)
        .color(color(palette.dim_text));
    let title = row![name, origin].align_y(Alignment::Center).spacing(8);

    match entry {
        ThemeEntry::Valid(theme) => {
            let swatches = std::iter::once(theme.colors.background)
                .chain(theme.colors.normal)
                .map(|rgb| swatch(rgb, palette));
            let strip = row![].extend(swatches).spacing(2);
            button(column![title, strip].spacing(5))
                .width(Fill)
                .padding([6, 8])
                .on_press(Message::ApplyTheme(theme.id.clone()))
                .style(move |_theme, status| row_style(status, active, palette))
                .into()
        }
        ThemeEntry::Broken { error, .. } => {
            let error = text(error.clone())
                .size(palette.text_size - 2.0)
                .shaping(Shaping::Advanced)
                .color(color(palette.dim_text.mix(palette.background, 0.2)));
            container(column![title, error].spacing(4))
                .width(Fill)
                .padding([6, 8])
                .into()
        }
    }
}

fn swatch<'a>(rgb: Rgb, palette: Palette) -> Element<'a, Message> {
    container(Space::new())
        .width(SWATCH)
        .height(SWATCH)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(color(rgb))),
            border: Border {
                color: color(palette.text.mix(palette.background, 0.8)),
                width: 1.0,
                radius: 2.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn card<'a>(plugin: Plugin, enabled: bool, palette: Palette) -> Element<'a, Message> {
    let name = text(plugin.name())
        .size(palette.text_size)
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
        .size(palette.text_size - 1.0)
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

pub fn flat_button(status: button::Status, palette: Palette) -> button::Style {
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
