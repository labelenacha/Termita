//! Panel lateral derecho con los plugins instalados.
//!
//! Se abre desde la entrada «Plugins» del menú de Termita. Tiene dos pestañas:
//! «Plugins», con un interruptor por plugin (el cambio afecta a todas las
//! ventanas y se guarda en disco), y «Temas», con la lista de temas del plugin
//! del mismo nombre; un clic aplica el tema a todas las ventanas. El plugin
//! «Fuentes» añade su propia pestaña, con las fuentes monoespaciadas
//! instaladas escritas en su propio estilo, y «Estilos de bloques» la suya,
//! «Bloques», con una muestra de cada diseño de los bloques de comandos.
//! «Temas» lleva encima un buscador por nombre. «Tienda» la dibuja
//! `store_panel.rs`.

use std::ops::Range;

use iced::widget::text::Shaping;
use iced::widget::{
    Column, Space, button, column, container, row, scrollable, text, text_input, toggler,
};
use iced::{Alignment, Background, Border, Element, Fill, Length, window};

use crate::app::Message;
use crate::block_styles::{BlockShape, BlockStyle, BlockStyleEntry, BlockStyleId};
use crate::config::{ColorScheme, Rgb};
use crate::fonts;
use crate::plugins::{Plugin, PluginStates};
use crate::sidebar::{BASE_TEXT_SIZE, Palette, row_style};
use crate::store_panel::{self, StoreContent};
use crate::terminal_view::color;
use crate::themes::{self, ThemeEntry, ThemeId};
use crate::translucency::Translucency;

/// Ancho del panel en píxeles lógicos.
pub const WIDTH: f32 = 300.0;

/// Ancho del panel con un tamaño de texto dado.
pub fn width(text_size: f32) -> f32 {
    WIDTH * text_size / BASE_TEXT_SIZE
}

/// Pestañas del panel derecho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTab {
    Plugins,
    /// La aporta el plugin «Temas»; solo existe con él activo.
    Themes,
    /// La aporta el plugin «Fuentes»; solo existe con él activo.
    Fonts,
    /// La aporta el plugin «Estilos de bloques»; solo existe con él activo.
    BlockStyles,
    /// Tienda de plugins; siempre disponible.
    Store,
}

impl PanelTab {
    fn label(self) -> &'static str {
        match self {
            PanelTab::Plugins => "PLUGINS",
            PanelTab::Themes => "TEMAS",
            PanelTab::Fonts => "FUENTES",
            PanelTab::BlockStyles => "BLOQUES",
            PanelTab::Store => "TIENDA",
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
    /// Texto del buscador de temas.
    pub theme_query: &'a str,
    pub active_theme: ThemeId,
    /// ¿Está activo el plugin «Fuentes» (y por tanto su pestaña)?
    pub fonts_enabled: bool,
    /// Familias monoespaciadas instaladas.
    pub fonts: &'a [String],
    /// Fuente elegida; `None` es la predeterminada.
    pub active_font: Option<&'a str>,
    /// Familia de la predeterminada (`[font]` de `config.toml`), si hay.
    pub default_font: Option<&'a str>,
    /// ¿Está activo el plugin «Estilos de bloques» (y por tanto su pestaña)?
    pub block_styles_enabled: bool,
    pub block_styles: &'a [BlockStyleEntry],
    pub active_block_style: BlockStyleId,
    pub store: StoreContent<'a>,
}

pub fn view<'a>(
    window: window::Id,
    content: PanelContent<'a>,
    scheme: &ColorScheme,
    text_size: f32,
    // Radio de la esquina de la ventana que toca el panel.
    corner_radius: f32,
    translucency: Translucency,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme, text_size).with_translucency(translucency);
    let PanelContent {
        tab,
        themes_enabled,
        states,
        themes,
        theme_query,
        active_theme,
        fonts_enabled,
        fonts,
        active_font,
        default_font,
        block_styles_enabled,
        block_styles,
        active_block_style,
        store,
    } = content;

    let mut tabs = vec![PanelTab::Plugins];
    if themes_enabled {
        tabs.push(PanelTab::Themes);
    }
    if fonts_enabled {
        tabs.push(PanelTab::Fonts);
    }
    if block_styles_enabled {
        tabs.push(PanelTab::BlockStyles);
    }
    tabs.push(PanelTab::Store);
    let tab_buttons = tabs
        .into_iter()
        .map(|candidate| tab_button(window, candidate, candidate == tab, palette));
    // Si las pestañas no caben en una línea, pasan a la siguiente; los botones
    // de la derecha siempre se ven.
    let mut header_row = row![
        row![]
            .extend(tab_buttons)
            .spacing(2)
            .width(Fill)
            .wrap()
            .vertical_spacing(2)
    ]
    .align_y(Alignment::Start);
    let refresh = match tab {
        PanelTab::Themes => Some(Message::RefreshThemes),
        PanelTab::BlockStyles => Some(Message::RefreshBlockStyles),
        PanelTab::Plugins | PanelTab::Fonts | PanelTab::Store => None,
    };
    if let Some(refresh) = refresh {
        header_row = header_row.push(
            button(
                text("⟳")
                    .size(palette.text_size)
                    .shaping(Shaping::Advanced)
                    .color(color(palette.dim_text)),
            )
            .padding([0, 7])
            .on_press(refresh)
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
    let header =
        container(header_row.push(close)).padding(iced::Padding::new(5.0).left(6).right(6));

    let list: Element<'a, Message> = match tab {
        PanelTab::Plugins => {
            let cards = Plugin::ALL
                .into_iter()
                .map(|plugin| card(plugin, states.is_enabled(plugin), palette));
            column![].extend(cards).spacing(6).padding([0, 8]).into()
        }
        PanelTab::Themes => {
            let matches: Vec<&ThemeEntry> = themes
                .iter()
                .filter(|entry| themes::name_matches(entry.name(), theme_query))
                .collect();
            if matches.is_empty() {
                container(
                    text("Ningún tema coincide")
                        .size(palette.text_size)
                        .shaping(Shaping::Advanced)
                        .color(color(palette.dim_text)),
                )
                .padding([6, 16])
                .into()
            } else {
                // Con cientos de temas de la tienda, solo se crean las filas
                // visibles; dos espaciadores mantienen el alto total.
                let heights: Vec<f32> = matches
                    .iter()
                    .map(|entry| theme_row_height(entry, palette))
                    .collect();
                let visible = visible_range(&heights, store.scroll, store.height);
                let rows = matches[visible.rows.clone()]
                    .iter()
                    .zip(&heights[visible.rows])
                    .map(|(entry, height)| {
                        let active = *entry.id() == active_theme;
                        container(theme_row(entry, active, palette))
                            .height(*height)
                            .clip(true)
                            .into()
                    });
                column![
                    Space::new().height(visible.above),
                    column![].extend(rows),
                    Space::new().height(visible.below),
                ]
                .padding([0, 8])
                .into()
            }
        }
        PanelTab::Store => {
            return panel(
                column![header, store_panel::view(window, store, palette)],
                palette,
                corner_radius,
            );
        }
        PanelTab::Fonts => font_list(fonts, active_font, default_font, palette),
        PanelTab::BlockStyles => {
            let rows = block_styles.iter().map(|entry| {
                block_style_row(entry, *entry.id() == active_block_style, scheme, palette)
            });
            column![].extend(rows).spacing(2).padding([0, 8]).into()
        }
    };

    let search = (tab == PanelTab::Themes).then(|| theme_search(window, theme_query, palette));
    let list = scrollable(list)
        .id(list_id(window))
        .on_scroll(move |viewport| Message::PanelScrolled(window, viewport.absolute_offset().y))
        .width(Fill)
        .height(Fill);
    panel(column![header, search, list], palette, corner_radius)
}

/// Identificador de la lista desplazable del panel (para volver arriba).
pub fn list_id(window: window::Id) -> iced::widget::Id {
    iced::widget::Id::from(format!("plugin-panel-list-{window}"))
}

/// Filas de una lista que hay que crear, y el alto de las que quedan fuera.
#[derive(Debug, PartialEq)]
pub struct VisibleRows {
    pub rows: Range<usize>,
    pub above: f32,
    pub below: f32,
}

/// Filas, de los altos dados, que se ven con la lista desplazada `scroll`
/// píxeles en un hueco de `height`, más una por cada lado.
pub fn visible_range(heights: &[f32], scroll: f32, height: f32) -> VisibleRows {
    let total: f32 = heights.iter().sum();
    // Al filtrar, la lista puede ser más corta que el desplazamiento guardado.
    let top = scroll.min(total - height).max(0.0);
    let bottom = top + height.max(0.0);
    let mut start = None;
    let mut end = heights.len();
    let mut y = 0.0;
    for (index, row) in heights.iter().enumerate() {
        if start.is_none() && y + row > top {
            start = Some(index);
        }
        if y >= bottom {
            end = index;
            break;
        }
        y += row;
    }
    let start = start.unwrap_or(heights.len()).saturating_sub(1);
    let end = (end + 1).min(heights.len());
    VisibleRows {
        above: heights[..start].iter().sum(),
        below: heights[end..].iter().sum(),
        rows: start..end,
    }
}

/// Marco común de todas las pestañas del panel.
fn panel<'a>(
    content: Column<'a, Message>,
    palette: Palette,
    // Radio de la esquina de la ventana que toca el panel.
    corner_radius: f32,
) -> Element<'a, Message> {
    container(content)
        .width(Length::Fixed(width(palette.text_size)))
        .height(Fill)
        .style(move |_theme| container::Style {
            background: palette
                .translucency
                .same(palette.background)
                .map(Background::Color),
            border: Border {
                radius: iced::border::bottom_right(corner_radius),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// Identificador del buscador de temas de una ventana (para saber si tiene el
/// foco del teclado).
pub fn theme_search_id(window: window::Id) -> iced::widget::Id {
    iced::widget::Id::from(format!("theme-search-{window}"))
}

/// Buscador de la pestaña «Temas».
fn theme_search<'a>(window: window::Id, query: &str, palette: Palette) -> Element<'a, Message> {
    let input = search_input(
        "Buscar tema…",
        query,
        theme_search_id(window),
        move |query| Message::ThemeQueryChanged(window, query),
        palette,
    );
    container(input)
        .padding(iced::Padding::new(8.0).top(2))
        .into()
}

/// Campo de búsqueda con los colores del panel.
pub fn search_input<'a>(
    placeholder: &str,
    query: &str,
    id: iced::widget::Id,
    on_input: impl Fn(String) -> Message + 'a,
    palette: Palette,
) -> Element<'a, Message> {
    text_input(placeholder, query)
        .id(id)
        .on_input(on_input)
        .size(palette.text_size)
        .padding([4, 8])
        .style(move |_theme, status| text_input::Style {
            background: Background::Color(color(palette.hover)),
            border: Border {
                color: color(match status {
                    text_input::Status::Focused { .. } => palette.accent,
                    _ => palette.hover,
                }),
                width: 1.0,
                radius: 4.0.into(),
            },
            icon: color(palette.dim_text),
            placeholder: color(palette.dim_text),
            value: color(palette.text),
            selection: color(palette.selected),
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
pub const SWATCH: f32 = 14.0;
/// Alto de línea por defecto de `iced`, relativo al tamaño del texto.
pub const LINE_HEIGHT: f32 = 1.3;
/// Separación entre filas de la lista de temas.
const THEME_ROW_GAP: f32 = 2.0;

/// Alto fijo de la fila de un tema, con su separación. El error de un archivo
/// roto ocupa las líneas que necesite, estimadas por su longitud.
fn theme_row_height(entry: &ThemeEntry, palette: Palette) -> f32 {
    let title = palette.text_size * LINE_HEIGHT;
    let content = match entry {
        ThemeEntry::Valid(_) => 5.0 + SWATCH,
        ThemeEntry::Broken { error, .. } => {
            let size = palette.text_size - 2.0;
            let line = (palette.scale(WIDTH) - 32.0) / (size * 0.55);
            let lines = (error.chars().count() as f32 / line.max(1.0)).ceil() + 1.0;
            4.0 + lines * size * LINE_HEIGHT
        }
    };
    (title + content + 12.0 + THEME_ROW_GAP).ceil()
}

/// Tira de muestras de un tema: fondo y ANSI 0–7.
pub fn swatch_strip<'a>(colors: &ColorScheme, palette: Palette) -> Element<'a, Message> {
    let swatches = std::iter::once(colors.background)
        .chain(colors.normal)
        .map(|rgb| swatch(rgb, palette));
    row![].extend(swatches).spacing(2).into()
}

/// Fila de un tema: nombre, origen y tira de colores (fondo + ANSI 0–7).
/// Un archivo roto sale atenuado, con su error y sin poder aplicarse.
fn theme_row<'a>(entry: &ThemeEntry, active: bool, palette: Palette) -> Element<'a, Message> {
    let origin = match entry.id() {
        ThemeId::Builtin(_) => "incorporado".to_owned(),
        ThemeId::File(file_name) => file_name.clone(),
        ThemeId::Gogh(_) => "Gogh".to_owned(),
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
            let strip = swatch_strip(&theme.colors, palette);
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

/// Fila de un estilo de bloques: nombre, origen y una muestra dibujada con
/// el propio estilo (un bloque que salió bien y otro que falló). Un archivo
/// roto sale atenuado, con su error y sin poder aplicarse.
fn block_style_row<'a>(
    entry: &BlockStyleEntry,
    active: bool,
    scheme: &ColorScheme,
    palette: Palette,
) -> Element<'a, Message> {
    let origin = match entry.id() {
        BlockStyleId::Builtin(_) => "incorporado".to_owned(),
        BlockStyleId::File(file_name) => file_name.clone(),
    };
    let name = text(entry.name().to_owned())
        .size(palette.text_size)
        .shaping(Shaping::Advanced)
        .color(color(match entry {
            BlockStyleEntry::Valid(_) => palette.text,
            BlockStyleEntry::Broken { .. } => palette.dim_text,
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
        BlockStyleEntry::Valid(style) => {
            let preview = column![
                block_preview(style, scheme, true, "ls", "src  Cargo.toml", palette),
                block_preview(style, scheme, false, "cat nada", "No such file", palette),
            ]
            .spacing(if style.shape == BlockShape::Bubble {
                style.gap.max(3.0)
            } else {
                0.0
            });
            let background = color(scheme.background);
            let preview = container(preview)
                .width(Fill)
                .padding(4)
                .style(move |_theme| container::Style {
                    background: Some(Background::Color(background)),
                    border: Border {
                        radius: 3.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                });
            button(column![title, preview].spacing(5))
                .width(Fill)
                .padding([6, 8])
                .on_press(Message::ApplyBlockStyle(style.id.clone()))
                .style(move |_theme, status| row_style(status, active, palette))
                .into()
        }
        BlockStyleEntry::Broken { error, .. } => {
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

/// Un bloque de muestra (orden y una línea de salida) con el estilo dado.
fn block_preview<'a>(
    style: &BlockStyle,
    scheme: &ColorScheme,
    success: bool,
    command: &'static str,
    output: &'static str,
    palette: Palette,
) -> Element<'a, Message> {
    let status = style.status_color(scheme, Some(success));
    let size = palette.text_size - 2.0;
    let line = |content: String, rgb: Rgb| {
        text(content)
            .size(size)
            .shaping(Shaping::Advanced)
            .font(iced::Font::MONOSPACE)
            .color(color(rgb))
    };
    let mut first = row![line(format!("❯ {command}"), scheme.foreground)].width(Fill);
    if style.label {
        let label = if success {
            "✓ 12 ms"
        } else {
            "✗ 1 · 8 ms"
        };
        first = first.push(line(label.to_owned(), scheme.background.mix(status, 0.75)));
    }
    let body = column![
        first,
        line(
            output.to_owned(),
            scheme.foreground.mix(scheme.background, 0.3)
        )
    ];

    match style.shape {
        BlockShape::Bar => {
            let bar = container(Space::new())
                .width(style.border.max(1.0))
                // Dos líneas de texto (alto de línea de iced: 1,3 × tamaño).
                .height(size * 1.3 * 2.0)
                .style(move |_theme| container::Style {
                    background: Some(Background::Color(iced::Color {
                        a: 0.8,
                        ..color(status)
                    })),
                    ..container::Style::default()
                });
            row![bar, body].spacing(4).into()
        }
        BlockShape::Bubble => {
            let fill = iced::Color {
                a: style.fill,
                ..color(status)
            };
            let border = Border {
                color: iced::Color {
                    a: 0.8,
                    ..color(status)
                },
                width: style.border,
                radius: style.radius.into(),
            };
            container(body)
                .width(Fill)
                .padding([2.0, 4.0 + style.radius / 3.0])
                .style(move |_theme| container::Style {
                    background: Some(Background::Color(fill)),
                    border,
                    ..container::Style::default()
                })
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

    container(
        column![
            row![name, switch].align_y(Alignment::Center).spacing(8),
            description,
        ]
        .spacing(4),
    )
    .width(Fill)
    .padding([8, 10])
    .style(move |_theme| card_style(palette))
    .into()
}

/// Recuadro de las fichas del panel.
pub fn card_style(palette: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(palette.translucency.tint(
            palette.background.mix(palette.text, 0.05),
            palette.text,
            0.05,
        ))),
        border: Border {
            color: color(palette.text.mix(palette.background, 0.88)),
            width: 1.0,
            radius: 5.0.into(),
        },
        ..container::Style::default()
    }
}

pub fn toggler_style(status: toggler::Status, palette: Palette) -> toggler::Style {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_las_filas_visibles() {
        let visible = visible_range(&[10.0; 100], 200.0, 50.0);
        assert_eq!(visible.rows, 19..26);
        assert_eq!((visible.above, visible.below), (190.0, 740.0));
    }

    #[test]
    fn filas_de_alto_distinto() {
        let visible = visible_range(&[10.0, 100.0, 10.0, 10.0, 10.0], 50.0, 65.0);
        assert_eq!(visible.rows, 0..4);
        assert_eq!((visible.above, visible.below), (0.0, 10.0));
    }

    #[test]
    fn desplazamiento_mayor_que_la_lista_filtrada() {
        assert_eq!(visible_range(&[10.0; 3], 900.0, 50.0).rows, 0..3);
        assert_eq!(visible_range(&[10.0; 10], 900.0, 50.0).rows, 4..10);
        assert_eq!(visible_range(&[], 5.0, 50.0).rows, 0..0);
    }
}
