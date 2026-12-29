//! Pestaña «Tienda» del panel derecho: una ficha por funcionalidad que se
//! puede instalar. Por ahora, los temas de Gogh con su asistente paso a paso.
//! El estado está en `store.rs`; aquí solo se dibuja.

use iced::widget::text::{Shaping, Wrapping};
use iced::widget::{Space, button, column, container, progress_bar, row, scrollable, text};
use iced::{Alignment, Background, Border, Element, Fill, window};

use crate::app::Message;
use crate::gogh::GoghTheme;
use crate::plugin_panel::{
    LINE_HEIGHT, card_style, flat_button, search_input, swatch_strip, visible_range,
};
use crate::sidebar::{Palette, row_style};
use crate::store::{Selection, Stage, Step, Store, StoreMessage, matching, variant_label};
use crate::terminal_view::color;

const ABOUT: &str = "Más de mil paletas de colores de la comunidad. Eliges cuáles quieres y \
                     aparecen en la pestaña «Temas».";
const DETAILS: &str = "Al instalar se descarga el catálogo (alrededor de 1 MB) desde \
                       github.com/Gogh-Co/Gogh. Los temas se guardan en \
                       ~/.config/termita/themes/gogh/.";

pub struct StoreContent<'a> {
    pub store: &'a Store,
    /// Temas de Gogh ya instalados.
    pub installed: usize,
    /// Desplazamiento y alto visible de la lista de temas.
    pub scroll: f32,
    pub height: f32,
}

/// Identificador del buscador de la tienda (para saber si tiene el foco).
pub fn search_id(window: window::Id) -> iced::widget::Id {
    iced::widget::Id::from(format!("store-search-{window}"))
}

pub fn view<'a>(
    window: window::Id,
    content: StoreContent<'a>,
    palette: Palette,
) -> Element<'a, Message> {
    let StoreContent {
        store,
        installed,
        scroll,
        height,
    } = content;
    match &store.stage {
        Stage::Choosing(selection) => choose(window, store, selection, scroll, height, palette),
        _ => scrollable(container(gogh_card(window, store, installed, palette)).padding([0, 8]))
            .width(Fill)
            .height(Fill)
            .into(),
    }
}

/// Ficha de los temas de Gogh: presentación, pasos y botones de cada etapa.
fn gogh_card<'a>(
    window: window::Id,
    store: &'a Store,
    installed: usize,
    palette: Palette,
) -> Element<'a, Message> {
    let send = move |message| Message::Store(window, message);
    let title = bold("Temas de Gogh", palette);
    let mut card = column![title].spacing(8);
    match &store.stage {
        Stage::Idle { error } => {
            card = card.push(note(ABOUT, palette)).push(note(DETAILS, palette));
            if let Some(error) = error {
                card = card.push(body(error, palette));
            }
            if installed > 0 {
                card = card.push(body(&installed_label(installed), palette));
            }
            card = card.push(if installed == 0 {
                row![action("Instalar", send(StoreMessage::Start), true, palette)]
            } else {
                row![
                    action(
                        "Cambiar o actualizar",
                        send(StoreMessage::Start),
                        true,
                        palette
                    ),
                    action("Desinstalar", send(StoreMessage::Uninstall), false, palette),
                ]
                .spacing(6)
            });
        }
        Stage::Done { installed } => {
            card = card
                .push(steps(store, palette))
                .push(body(&installed_label(*installed), palette))
                .push(
                    row![
                        action("Ver temas", send(StoreMessage::ShowThemes), true, palette),
                        action("Cerrar", send(StoreMessage::Cancel), false, palette),
                    ]
                    .spacing(6),
                );
        }
        Stage::Failed { error, .. } => {
            card = card
                .push(steps(store, palette))
                .push(body(&format!("No se pudo completar: {error}"), palette))
                .push(
                    row![
                        action("Reintentar", send(StoreMessage::Start), true, palette),
                        action("Cancelar", send(StoreMessage::Cancel), false, palette),
                    ]
                    .spacing(6),
                );
        }
        // Instalar son unos milisegundos y no se corta a medias.
        Stage::Installing(_) => card = card.push(steps(store, palette)),
        _ => {
            card = card.push(steps(store, palette)).push(action(
                "Cancelar",
                send(StoreMessage::Cancel),
                false,
                palette,
            ));
        }
    }
    container(card)
        .width(Fill)
        .padding([8, 10])
        .style(move |_theme| card_style(palette))
        .into()
}

/// Lista de pasos con el estado de cada uno.
fn steps<'a>(store: &Store, palette: Palette) -> Element<'a, Message> {
    let current = store.step();
    let failed = matches!(store.stage, Stage::Failed { .. });
    let mut list = column![].spacing(4);
    for (index, step) in Step::ALL.into_iter().enumerate() {
        // Al terminar no hay paso en curso: todos están hechos.
        let done = current.is_none_or(|current| step < current);
        let active = current == Some(step);
        let mark = match (done, active) {
            (true, _) => "✓",
            (_, true) if failed => "✗",
            (_, true) => "●",
            _ => "○",
        };
        let tone = if active {
            palette.text
        } else {
            palette.dim_text
        };
        let label = text(format!("{}. {}", index + 1, step.label()))
            .size(palette.text_size)
            .color(color(tone))
            .width(Fill);
        let mark = text(mark)
            .size(palette.text_size)
            .shaping(Shaping::Advanced)
            .color(color(if done || active {
                palette.accent
            } else {
                palette.dim_text
            }))
            .width(palette.scale(16.0));
        let mut line = row![mark, label].align_y(Alignment::Center);
        if let (true, Stage::Downloading { received, total }) = (active, &store.stage) {
            line = line.push(
                text(match total {
                    Some(total) => format!("{} de {}", megabytes(*received), megabytes(*total)),
                    None => megabytes(*received),
                })
                .size(palette.text_size - 2.0)
                .color(color(palette.dim_text)),
            );
            list = list.push(line);
            if let Some(total) = total {
                list = list.push(
                    progress_bar(0.0..=(*total).max(1) as f32, *received as f32)
                        .girth(4)
                        .style(move |_theme| progress_bar::Style {
                            background: Background::Color(color(palette.hover)),
                            bar: Background::Color(color(palette.accent)),
                            border: Border {
                                radius: 2.0.into(),
                                ..Border::default()
                            },
                        }),
                );
            }
        } else {
            list = list.push(line);
        }
    }
    list.into()
}

/// Paso «Elegir temas»: buscador, lista con casillas y botones.
fn choose<'a>(
    window: window::Id,
    store: &'a Store,
    selection: &'a Selection,
    scroll: f32,
    height: f32,
    palette: Palette,
) -> Element<'a, Message> {
    let send = move |message| Message::Store(window, message);
    let mut intro = column![
        bold("Temas de Gogh · paso 4 de 5", palette),
        note("Marca los temas que quieres instalar.", palette),
    ]
    .spacing(4);
    if selection.catalog.skipped > 0 {
        intro = intro.push(note(
            &format!(
                "Se omitieron {} mal formados en el catálogo.",
                selection.catalog.skipped
            ),
            palette,
        ));
    }
    let search = search_input(
        "Buscar: nombre, claro, oscuro…",
        &store.query,
        search_id(window),
        move |query| send(StoreMessage::QueryChanged(query)),
        palette,
    );
    let shown = matching(&selection.catalog, &store.query);
    let mark_row = row![
        text(format!("{} temas", shown.len()))
            .size(palette.text_size - 1.0)
            .color(color(palette.dim_text))
            .width(Fill),
        action("Todos", send(StoreMessage::MarkAll(true)), false, palette),
        action(
            "Ninguno",
            send(StoreMessage::MarkAll(false)),
            false,
            palette
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let row_height = theme_row_height(palette);
    let visible = visible_range(&vec![row_height; shown.len()], scroll, height);
    let rows = shown[visible.rows.clone()].iter().filter_map(|&index| {
        let theme = selection.catalog.themes.get(index)?;
        let marked = selection.marked.contains(&index);
        Some(theme_row(
            theme,
            marked,
            send(StoreMessage::Toggle(index)),
            row_height,
            palette,
        ))
    });
    let list = scrollable(
        column![
            Space::new().height(visible.above),
            column![].extend(rows),
            Space::new().height(visible.below),
        ]
        .padding([0, 8]),
    )
    .id(crate::plugin_panel::list_id(window))
    .on_scroll(move |viewport| Message::PanelScrolled(window, viewport.absolute_offset().y))
    .width(Fill)
    .height(Fill);

    let install = if selection.marked.is_empty() {
        button(label("Instalar", palette.dim_text, palette))
            .padding([4, 10])
            .style(move |_theme, status| flat_button(status, palette))
            .into()
    } else {
        action(
            &format!("Instalar {}", selection.marked.len()),
            send(StoreMessage::Install),
            true,
            palette,
        )
    };
    let footer = row![
        install,
        action("Cancelar", send(StoreMessage::Cancel), false, palette)
    ]
    .spacing(6);
    column![
        column![intro, search, mark_row].spacing(6).padding([2, 8]),
        list,
        container(footer).padding(8),
    ]
    .spacing(4)
    .into()
}

const ROW_PADDING: f32 = 5.0;
const ROW_SPACING: f32 = 4.0;

fn theme_row_height(palette: Palette) -> f32 {
    (palette.text_size * LINE_HEIGHT
        + ROW_SPACING
        + crate::plugin_panel::SWATCH
        + 2.0 * ROW_PADDING)
        .ceil()
}

fn theme_row<'a>(
    theme: &'a GoghTheme,
    marked: bool,
    on_press: Message,
    height: f32,
    palette: Palette,
) -> Element<'a, Message> {
    let check = container(
        text(if marked { "✓" } else { "" })
            .size(palette.text_size - 2.0)
            .shaping(Shaping::Advanced)
            .color(color(palette.background)),
    )
    .center(palette.scale(15.0))
    .style(move |_theme| container::Style {
        background: marked.then(|| Background::Color(color(palette.accent))),
        border: Border {
            color: color(if marked {
                palette.accent
            } else {
                palette.dim_text
            }),
            width: 1.0,
            radius: 3.0.into(),
        },
        ..container::Style::default()
    });
    let name = container(
        text(theme.name.as_str())
            .size(palette.text_size)
            .shaping(Shaping::Advanced)
            .wrapping(Wrapping::None)
            .color(color(palette.text)),
    )
    .width(Fill)
    .clip(true);
    let variant = text(variant_label(theme))
        .size(palette.text_size - 2.0)
        .color(color(palette.dim_text));
    let info = column![
        row![name, variant].spacing(8).align_y(Alignment::Center),
        swatch_strip(&theme.colors, palette),
    ]
    .spacing(ROW_SPACING);
    button(row![check, info].spacing(8).align_y(Alignment::Center))
        .width(Fill)
        .height(height)
        .padding([ROW_PADDING, 8.0])
        .on_press(on_press)
        .style(move |_theme, status| row_style(status, false, palette))
        .into()
}

/// Botón; el principal va relleno con el color de acento.
fn action<'a>(
    name: &str,
    on_press: Message,
    primary: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let tone = if primary {
        palette.background
    } else {
        palette.text
    };
    button(label(name, tone, palette))
        .padding([4, 10])
        .on_press(on_press)
        .style(move |_theme, status| {
            if !primary {
                let mut style = flat_button(status, palette);
                style.border.width = 1.0;
                style.border.color = color(palette.text.mix(palette.background, 0.75));
                return style;
            }
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let fill = palette
                .accent
                .mix(palette.text, if hovered { 0.2 } else { 0.0 });
            button::Style {
                background: Some(Background::Color(color(fill))),
                border: Border {
                    radius: 3.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .into()
}

fn label<'a>(name: &str, tone: crate::config::Rgb, palette: Palette) -> iced::widget::Text<'a> {
    text(name.to_owned())
        .size(palette.text_size)
        .color(color(tone))
        .wrapping(Wrapping::None)
}

fn bold<'a>(content: &'a str, palette: Palette) -> iced::widget::Text<'a> {
    text(content)
        .size(palette.text_size)
        .color(color(palette.text))
        .font(iced::Font {
            weight: iced::font::Weight::Bold,
            ..iced::Font::default()
        })
}

fn body<'a>(content: &str, palette: Palette) -> iced::widget::Text<'a> {
    text(content.to_owned())
        .size(palette.text_size)
        .shaping(Shaping::Advanced)
        .color(color(palette.text))
}

fn note<'a>(content: &str, palette: Palette) -> iced::widget::Text<'a> {
    text(content.to_owned())
        .size(palette.text_size - 1.0)
        .color(color(palette.dim_text))
}

/// «1 tema instalado», «3 temas instalados».
fn installed_label(count: usize) -> String {
    if count == 1 {
        "1 tema instalado".to_owned()
    } else {
        format!("{count} temas instalados")
    }
}

/// Tamaño en megabytes, con coma decimal.
fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6).replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textos_de_cantidades() {
        assert_eq!(installed_label(1), "1 tema instalado");
        assert_eq!(installed_label(12), "12 temas instalados");
        assert_eq!(megabytes(1_103_591), "1,1 MB");
    }
}
