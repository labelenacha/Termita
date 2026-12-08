//! Panel lateral izquierdo de una ventana.
//!
//! Por ahora tiene una sola vista, la de carpetas: el árbol del proyecto en el
//! que está la pestaña activa. Clic en una carpeta: la selecciona y la expande
//! o colapsa. Clic en un archivo: lo selecciona. Clic derecho en una carpeta:
//! menú contextual (entrar en ella con `cd`). `↑` sube la raíz un nivel.

use iced::widget::canvas::{self, Frame, Geometry, Path, Program, Stroke};
use iced::widget::text::{Shaping, Wrapping};
use iced::widget::{Space, button, column, container, mouse_area, row, scrollable, text};
use iced::{
    Alignment, Background, Border, Element, Fill, Length, Point, Rectangle, Renderer, Size, Theme,
    mouse, window,
};

use crate::app::Message;
use crate::config::{ColorScheme, Rgb};
use std::path::Path as FsPath;

use crate::file_tree::{FileTree, Row};
use crate::terminal_view::color;

const FONT_SIZE: f32 = 13.0;
const HEADER_HEIGHT: f32 = 30.0;
/// Sangría por nivel del árbol.
const INDENT: f32 = 14.0;
/// Ancho reservado para el triángulo de las carpetas.
const CHEVRON_WIDTH: f32 = 14.0;
/// Ancho del menú contextual.
pub const MENU_WIDTH: f32 = 210.0;
/// Alto aproximado del menú contextual (para que no se salga de la ventana).
pub const MENU_HEIGHT: f32 = 36.0;

/// Colores del panel, derivados de la paleta del terminal.
#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Rgb,
    pub text: Rgb,
    pub dim_text: Rgb,
    pub hover: Rgb,
    pub selected: Rgb,
    /// Color del directorio de trabajo de la pestaña activa.
    pub accent: Rgb,
}

impl Palette {
    pub fn from_scheme(scheme: &ColorScheme) -> Self {
        let black = Rgb::new(0, 0, 0);
        let background = scheme.background.mix(black, 0.35);
        Self {
            background,
            text: scheme.foreground,
            dim_text: scheme.foreground.mix(background, 0.45),
            hover: scheme.foreground.mix(background, 0.9),
            selected: scheme.selection_background,
            accent: scheme.normal[4],
        }
    }
}

pub fn view<'a>(
    window: window::Id,
    tree: Option<&'a FileTree>,
    width: f32,
    scheme: &ColorScheme,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme);

    let title = text("CARPETAS")
        .size(FONT_SIZE - 2.0)
        .color(color(palette.dim_text))
        .width(Fill);
    let can_go_up = tree.is_some_and(FileTree::can_go_up);
    let up_icon = canvas::Canvas::new(UpIcon {
        color: if can_go_up {
            palette.dim_text
        } else {
            palette.dim_text.mix(palette.background, 0.6)
        },
    })
    .width(UP_ICON_SIZE.width)
    .height(UP_ICON_SIZE.height);
    // Mismo alto que el texto de `⟳`, para que los dos botones se igualen.
    let up = button(
        container(up_icon)
            .height(FONT_SIZE * 1.3)
            .align_y(Alignment::Center),
    )
    .padding([0, 6])
    .on_press_maybe(can_go_up.then_some(Message::TreeUp(window)))
    .style(move |_theme, status| row_style(status, false, palette));
    let refresh = button(
        text("⟳")
            .size(FONT_SIZE + 1.0)
            .shaping(Shaping::Advanced)
            .color(color(palette.dim_text)),
    )
    .padding([0, 6])
    .on_press(Message::TreeRefresh(window))
    .style(move |_theme, status| row_style(status, false, palette));
    let header = container(
        row![title, up, refresh]
            .spacing(2)
            .align_y(Alignment::Center),
    )
    .padding(iced::Padding::new(0.0).left(12).right(6))
    .height(HEADER_HEIGHT)
    .align_y(Alignment::Center);

    let body: Element<'a, Message> = match tree {
        Some(tree) => {
            let project = tree
                .root()
                .file_name()
                .map_or_else(
                    || tree.root().to_string_lossy(),
                    |name| name.to_string_lossy(),
                )
                .into_owned();
            let project = container(
                text(project)
                    .size(FONT_SIZE)
                    .color(color(palette.text))
                    .font(iced::Font {
                        weight: iced::font::Weight::Bold,
                        ..iced::Font::default()
                    })
                    .wrapping(Wrapping::None),
            )
            .padding([2, 12]);

            let rows = tree
                .rows()
                .into_iter()
                .map(|entry| row_view(window, tree, entry, palette));
            let list = column![project].extend(rows);
            scrollable(list).width(Fill).height(Fill).into()
        }
        None => container(
            text("Sin directorio de trabajo")
                .size(FONT_SIZE)
                .color(color(palette.dim_text)),
        )
        .padding([4, 12])
        .into(),
    };

    let panel = container(column![header, body])
        .width(Length::Fixed(width))
        .height(Fill)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(color(palette.background))),
            ..container::Style::default()
        });
    // La posición del puntero sirve para colocar el menú contextual.
    mouse_area(panel)
        .on_move(move |position| Message::SidebarCursor(window, position))
        .into()
}

fn row_view<'a>(
    window: window::Id,
    tree: &FileTree,
    row: Row<'a>,
    palette: Palette,
) -> Element<'a, Message> {
    let entry = row.entry;
    let is_cwd = entry.path == tree.cwd();
    let selected = tree.selected() == Some(entry.path.as_path());

    let chevron = match (entry.is_dir, row.expanded) {
        (true, true) => "▾",
        (true, false) => "▸",
        (false, _) => "",
    };
    let name_color = if is_cwd {
        palette.accent
    } else if entry.is_dir {
        palette.text
    } else {
        palette.dim_text
    };

    let content = row![
        Space::new().width(INDENT * row.depth as f32),
        text(chevron)
            .size(FONT_SIZE)
            .shaping(Shaping::Advanced)
            .color(color(palette.dim_text))
            .width(CHEVRON_WIDTH),
        text(entry.name.as_str())
            .size(FONT_SIZE)
            .color(color(name_color))
            .wrapping(Wrapping::None)
            .width(Fill),
    ]
    .align_y(Alignment::Center);

    let row = button(content)
        .width(Fill)
        .padding([2, 8])
        .on_press(Message::TreeClicked(window, entry.path.clone()))
        .style(move |_theme, status| row_style(status, selected, palette));
    if entry.is_dir {
        mouse_area(row)
            .on_right_press(Message::TreeContextMenu(window, entry.path.clone()))
            .into()
    } else {
        row.into()
    }
}

/// Menú contextual de una carpeta del árbol.
pub fn context_menu<'a>(
    window: window::Id,
    path: &FsPath,
    scheme: &ColorScheme,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme);
    let enter = button(
        text("Entrar en la carpeta")
            .size(FONT_SIZE)
            .color(color(palette.text)),
    )
    .width(Fill)
    .padding([5, 10])
    .on_press(Message::EnterDirectory(window, path.to_path_buf()))
    .style(move |_theme, status| row_style(status, false, palette));

    container(column![enter])
        .width(MENU_WIDTH)
        .padding(3)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(color(
                palette.background.mix(palette.text, 0.06),
            ))),
            border: Border {
                color: color(palette.text.mix(palette.background, 0.8)),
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

fn row_style(status: button::Status, selected: bool, palette: Palette) -> button::Style {
    let background = if selected {
        Some(palette.selected)
    } else {
        match status {
            button::Status::Hovered | button::Status::Pressed => Some(palette.hover),
            button::Status::Active | button::Status::Disabled => None,
        }
    };
    button::Style {
        background: background.map(|c| Background::Color(color(c))),
        border: Border {
            radius: 3.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// Icono del botón que abre y cierra el panel: una ventana con su columna
/// izquierda, rellena cuando el panel está abierto.
pub struct ToggleIcon {
    pub color: Rgb,
    pub open: bool,
}

/// Tamaño del icono en píxeles lógicos.
pub const ICON_SIZE: Size = Size::new(18.0, 14.0);

impl<M> Program<M> for ToggleIcon {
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
        let line = 1.5;
        let half = line / 2.0;
        let outer = Size::new(bounds.width - line, bounds.height - line);
        let column_width = (outer.width * 0.36).round();
        let stroke = Stroke::default()
            .with_color(color(self.color))
            .with_width(line);

        if self.open {
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(half, half),
                    Size::new(column_width, outer.height),
                    iced::border::left(2.5),
                ),
                color(self.color),
            );
        }
        frame.stroke(
            &Path::rounded_rectangle(Point::new(half, half), outer, 2.5.into()),
            stroke,
        );
        frame.stroke(
            &Path::line(
                Point::new(half + column_width, half),
                Point::new(half + column_width, half + outer.height),
            ),
            stroke,
        );
        vec![frame.into_geometry()]
    }
}

/// Flecha corta hacia arriba del botón que sube la raíz del árbol.
struct UpIcon {
    color: Rgb,
}

const UP_ICON_SIZE: Size = Size::new(9.0, 9.0);

impl<M> Program<M> for UpIcon {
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
        let line = 1.4;
        let top = Point::new(w / 2.0, line / 2.0);
        let arrow = Path::new(|path| {
            path.move_to(Point::new(line / 2.0, w / 2.0));
            path.line_to(top);
            path.line_to(Point::new(w - line / 2.0, w / 2.0));
            path.move_to(top);
            path.line_to(Point::new(w / 2.0, h - line / 2.0));
        });
        frame.stroke(
            &arrow,
            Stroke::default()
                .with_color(color(self.color))
                .with_width(line)
                .with_line_cap(canvas::LineCap::Round)
                .with_line_join(canvas::LineJoin::Round),
        );
        vec![frame.into_geometry()]
    }
}

/// Botón con el [`ToggleIcon`] para la barra de pestañas.
pub fn toggle_button<'a>(
    window: window::Id,
    open: bool,
    scheme: &ColorScheme,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme);
    let icon = canvas::Canvas::new(ToggleIcon {
        color: if open { palette.text } else { palette.dim_text },
        open,
    })
    .width(ICON_SIZE.width)
    .height(ICON_SIZE.height);

    button(icon)
        .padding([5, 8])
        .on_press(Message::ToggleSidebar(window))
        .style(move |_theme, status| row_style(status, false, palette))
        .into()
}
