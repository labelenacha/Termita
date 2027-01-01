//! Panel lateral izquierdo de una ventana.
//!
//! Tiene una pestaña por cada plugin de panel activo: «Carpetas» (el árbol
//! del proyecto en el que está la pestaña activa) e «Historial» (los
//! comandos ejecutados, el más reciente arriba).
//!
//! En la vista de carpetas, clic en una carpeta: la selecciona y la expande
//! o colapsa. Clic en un archivo: lo selecciona. Clic derecho: menú
//! contextual (las acciones de [`TreeAction`] y, en una carpeta, entrar en ella
//! con `cd`). `↑` sube la raíz un nivel.

use iced::widget::canvas::{self, Frame, Geometry, Path, Program, Stroke};
use iced::widget::text::{Shaping, Wrapping};
use iced::widget::{Space, button, column, container, mouse_area, row, scrollable, text};
use iced::{
    Alignment, Background, Border, Element, Fill, Length, Point, Rectangle, Renderer, Size, Theme,
    mouse, window,
};

use crate::app::Message;
use crate::config::{ColorScheme, Rgb};
use std::path::{Path as FsPath, PathBuf};

use crate::file_tree::{FileTree, Row};
use crate::history::{Entry as HistoryEntry, History};
use crate::plugins::Plugin;
use crate::terminal_view::color;
use crate::translucency::Translucency;
use jiff::tz::TimeZone;

/// Tamaño de texto de la interfaz para el que están pensadas las medidas
/// fijas (cabeceras, menús, paneles); con otro tamaño se escalan.
pub const BASE_TEXT_SIZE: f32 = 13.0;
const HEADER_HEIGHT: f32 = 30.0;
/// Sangría por nivel del árbol.
const INDENT: f32 = 14.0;
/// Ancho reservado para el triángulo de las carpetas.
const CHEVRON_WIDTH: f32 = 14.0;
/// Entradas del historial que se pueden recorrer (las más recientes).
const HISTORY_ROWS: usize = 300;
/// Filas de más que se dibujan por encima y por debajo de las visibles.
const HISTORY_OVERSCAN: usize = 2;
/// Ancho del menú contextual.
pub const MENU_WIDTH: f32 = 230.0;
/// Alto aproximado de cada entrada del menú contextual y del marco que las
/// rodea (para que el menú no se salga de la ventana).
const MENU_ENTRY_HEIGHT: f32 = 27.0;
const MENU_FRAME_HEIGHT: f32 = 9.0;

/// Acciones del menú contextual de una entrada del árbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeAction {
    Open,
    OpenFolder,
    InsertPath,
    CopyName,
    CopyRelativePath,
    CopyAbsolutePath,
}

impl TreeAction {
    /// Las de un archivo.
    const FILE: &[TreeAction] = &[
        TreeAction::Open,
        TreeAction::OpenFolder,
        TreeAction::InsertPath,
        TreeAction::CopyName,
        TreeAction::CopyRelativePath,
        TreeAction::CopyAbsolutePath,
    ];

    /// Las de una carpeta, que además se puede abrir con la shell.
    const FOLDER: &[TreeAction] = &[
        TreeAction::CopyName,
        TreeAction::CopyRelativePath,
        TreeAction::CopyAbsolutePath,
    ];

    fn label(self) -> &'static str {
        match self {
            TreeAction::Open => "Abrir",
            TreeAction::OpenFolder => "Abrir su carpeta",
            TreeAction::InsertPath => "Escribir ruta en la terminal",
            TreeAction::CopyName => "Copiar nombre",
            TreeAction::CopyRelativePath => "Copiar ruta relativa",
            TreeAction::CopyAbsolutePath => "Copiar ruta absoluta",
        }
    }
}

/// Entrada del árbol sobre la que se abre un menú contextual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuTarget {
    Folder(PathBuf),
    File(PathBuf),
}

impl MenuTarget {
    pub fn path(&self) -> &FsPath {
        match self {
            MenuTarget::Folder(path) | MenuTarget::File(path) => path,
        }
    }

    /// Alto aproximado de su menú, sin escalar.
    pub fn menu_height(&self) -> f32 {
        let entries = match self {
            // La primera es «Entrar en la carpeta».
            MenuTarget::Folder(_) => 1 + TreeAction::FOLDER.len(),
            MenuTarget::File(_) => TreeAction::FILE.len(),
        };
        entries as f32 * MENU_ENTRY_HEIGHT + MENU_FRAME_HEIGHT
    }
}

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
    /// Tamaño del texto de la interfaz (ajuste del menú de configuración).
    pub text_size: f32,
    /// Opacidad del panel (los menús y diálogos son siempre opacos).
    pub translucency: Translucency,
}

impl Palette {
    pub fn from_scheme(scheme: &ColorScheme, text_size: f32) -> Self {
        let black = Rgb::new(0, 0, 0);
        let background = scheme.background.mix(black, 0.35);
        Self {
            background,
            text: scheme.foreground,
            dim_text: scheme.foreground.mix(background, 0.45),
            hover: scheme.foreground.mix(background, 0.9),
            selected: scheme.selection_background,
            accent: scheme.normal[4],
            text_size,
            translucency: Translucency::OPAQUE,
        }
    }

    pub fn with_translucency(self, translucency: Translucency) -> Self {
        Self {
            translucency,
            ..self
        }
    }

    /// Escala una medida pensada para [`BASE_TEXT_SIZE`] al tamaño actual.
    pub fn scale(&self, value: f32) -> f32 {
        value * self.text_size / BASE_TEXT_SIZE
    }
}

/// Pestañas del panel lateral. Cada una la aporta un plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Folders,
    History,
}

impl SidebarTab {
    pub const ALL: [SidebarTab; 2] = [SidebarTab::Folders, SidebarTab::History];

    /// Plugin que aporta la pestaña.
    pub fn plugin(self) -> Plugin {
        match self {
            SidebarTab::Folders => Plugin::Folders,
            SidebarTab::History => Plugin::History,
        }
    }

    fn label(self) -> &'static str {
        match self {
            SidebarTab::Folders => "CARPETAS",
            SidebarTab::History => "HISTORIAL",
        }
    }
}

/// Lo que muestra el panel: sus pestañas disponibles y el contenido de la activa.
pub struct SidebarContent<'a> {
    /// Pestañas de los plugins activos, en orden.
    pub tabs: Vec<SidebarTab>,
    pub active: SidebarTab,
    pub tree: Option<&'a FileTree>,
    pub history: Option<&'a History>,
    /// Resultado de la última exportación del historial en esta ventana:
    /// archivo creado o mensaje de error.
    pub history_export: Option<&'a Result<PathBuf, String>>,
    /// Desplazamiento vertical de la lista del historial y alto disponible,
    /// para dibujar solo las filas visibles.
    pub history_scroll: f32,
    pub history_height: f32,
}

pub fn view<'a>(
    window: window::Id,
    content: SidebarContent<'a>,
    width: f32,
    scheme: &ColorScheme,
    text_size: f32,
    // Radio de la esquina de la ventana que toca el panel.
    corner_radius: f32,
    translucency: Translucency,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme, text_size).with_translucency(translucency);
    let SidebarContent {
        tabs,
        active,
        tree,
        history,
        history_export,
        history_scroll,
        history_height,
    } = content;

    let tab_buttons = tabs
        .iter()
        .map(|tab| tab_button(window, *tab, *tab == active, palette));
    let mut header_row = row![]
        .extend(tab_buttons)
        .spacing(2)
        .align_y(Alignment::Center)
        .push(Space::new().width(Fill));
    if active == SidebarTab::Folders {
        header_row = header_row.extend(folder_actions(window, tree, palette));
    } else if active == SidebarTab::History {
        header_row = header_row.push(save_button(window, history, palette));
    }
    let header = container(header_row)
        .padding(iced::Padding::new(0.0).left(6).right(6))
        .height(palette.scale(HEADER_HEIGHT))
        .align_y(Alignment::Center);

    let body = match active {
        SidebarTab::Folders => folders_body(window, tree, palette),
        SidebarTab::History => history_body(
            window,
            history,
            history_export,
            (history_scroll, history_height),
            scheme,
            palette,
        ),
    };

    let panel = container(column![header, body])
        .width(Length::Fixed(width))
        .height(Fill)
        .style(move |_theme| container::Style {
            background: palette
                .translucency
                .same(palette.background)
                .map(Background::Color),
            border: Border {
                radius: iced::border::bottom_left(corner_radius),
                ..Border::default()
            },
            ..container::Style::default()
        });
    // La posición del puntero sirve para colocar el menú contextual.
    mouse_area(panel)
        .on_move(move |position| Message::SidebarCursor(window, position))
        .into()
}

/// Pestaña de la cabecera del panel; la activa va resaltada.
fn tab_button<'a>(
    window: window::Id,
    tab: SidebarTab,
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
        .on_press(Message::SidebarTabSelected(window, tab))
        .style(move |_theme, status| row_style(status, active, palette))
        .into()
}

/// Botones `↑` y `⟳` de la pestaña de carpetas.
fn folder_actions<'a>(
    window: window::Id,
    tree: Option<&FileTree>,
    palette: Palette,
) -> [Element<'a, Message>; 2] {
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
            .height(palette.text_size * 1.3)
            .align_y(Alignment::Center),
    )
    .padding([0, 6])
    .on_press_maybe(can_go_up.then_some(Message::TreeUp(window)))
    .style(move |_theme, status| row_style(status, false, palette));
    let refresh = button(
        text("⟳")
            .size(palette.text_size + 1.0)
            .shaping(Shaping::Advanced)
            .color(color(palette.dim_text)),
    )
    .padding([0, 6])
    .on_press(Message::TreeRefresh(window))
    .style(move |_theme, status| row_style(status, false, palette));
    [up.into(), refresh.into()]
}

fn folders_body<'a>(
    window: window::Id,
    tree: Option<&'a FileTree>,
    palette: Palette,
) -> Element<'a, Message> {
    let Some(tree) = tree else {
        return placeholder("Sin directorio de trabajo", palette);
    };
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
            .size(palette.text_size)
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

/// Botón con el disquete que exporta el historial a un archivo.
fn save_button<'a>(
    window: window::Id,
    history: Option<&History>,
    palette: Palette,
) -> Element<'a, Message> {
    let can_save = history.is_some_and(|history| !history.is_empty());
    let icon = canvas::Canvas::new(SaveIcon {
        color: if can_save {
            palette.dim_text
        } else {
            palette.dim_text.mix(palette.background, 0.6)
        },
    })
    .width(SAVE_ICON_SIZE.width)
    .height(SAVE_ICON_SIZE.height);
    button(
        container(icon)
            .height(palette.text_size * 1.3)
            .align_y(Alignment::Center),
    )
    .padding([0, 6])
    .on_press_maybe(can_save.then_some(Message::ExportHistory(window)))
    .style(move |_theme, status| row_style(status, false, palette))
    .into()
}

fn history_body<'a>(
    window: window::Id,
    history: Option<&'a History>,
    export: Option<&'a Result<PathBuf, String>>,
    (scroll, height): (f32, f32),
    scheme: &ColorScheme,
    palette: Palette,
) -> Element<'a, Message> {
    let Some(history) = history.filter(|history| !history.is_empty()) else {
        return placeholder("Aún no hay comandos", palette);
    };
    let ok = scheme.normal[2];
    let failed = scheme.normal[1];
    let tz = history.time_zone();
    // Con cientos de entradas, crear y dibujar todas las filas en cada
    // fotograma satura el hilo de la interfaz (sobre todo con el render por
    // software). Solo se crean las visibles; dos espaciadores mantienen el
    // alto total para que la barra de desplazamiento sea la real.
    let total = history.len().min(HISTORY_ROWS);
    let row_height = history_row_height(palette);
    let visible = visible_rows(total, row_height, scroll, height);
    let rows = history
        .newest_first()
        .skip(visible.start)
        .take(visible.len())
        .map(|entry| history_row(window, entry, tz, ok, failed, row_height, palette));
    let list = scrollable(
        column![
            Space::new().height(visible.start as f32 * row_height),
            column![].extend(rows),
            Space::new().height((total - visible.end) as f32 * row_height),
        ]
        .padding([0, 4]),
    )
    .on_scroll(move |viewport| Message::HistoryScrolled(window, viewport.absolute_offset().y))
    .width(Fill)
    .height(Fill);
    match export {
        Some(result) => {
            let (message, message_color) = match result {
                Ok(path) => (format!("Guardado en {}", path.display()), ok),
                Err(err) => (format!("No se pudo guardar: {err}"), failed),
            };
            let notice = container(
                text(message)
                    .size(palette.text_size - 2.0)
                    .color(color(message_color)),
            )
            .padding([2, 12]);
            column![notice, list].into()
        }
        None => list.into(),
    }
}

/// Margen vertical de cada fila del historial.
const HISTORY_ROW_PADDING: f32 = 3.0;

/// Alto fijo de una fila del historial: dos líneas de texto (comando y
/// fecha) con el alto de línea por defecto de `iced` (1,3) más el margen.
fn history_row_height(palette: Palette) -> f32 {
    let line = |size: f32| size * 1.3;
    (line(palette.text_size) + line(palette.text_size - 2.0) + 2.0 * HISTORY_ROW_PADDING).ceil()
}

/// Filas de una lista de `total` filas de alto `row_height` que se ven con
/// la lista desplazada `scroll` píxeles en un hueco de `height` píxeles,
/// más [`HISTORY_OVERSCAN`] por cada lado.
fn visible_rows(total: usize, row_height: f32, scroll: f32, height: f32) -> std::ops::Range<usize> {
    if row_height <= 0.0 {
        return 0..total;
    }
    let first = (scroll.max(0.0) / row_height).floor() as usize;
    let shown = (height.max(0.0) / row_height).ceil() as usize + 1;
    let start = first.saturating_sub(HISTORY_OVERSCAN).min(total);
    let end = (first + shown + HISTORY_OVERSCAN).min(total);
    start..end
}

/// Una entrada del historial: resultado, comando y, debajo, fecha y hora.
/// Se resalta al pasar el ratón; un clic escribe el comando en el terminal.
fn history_row<'a>(
    window: window::Id,
    entry: &'a HistoryEntry,
    tz: &TimeZone,
    ok: Rgb,
    failed: Rgb,
    height: f32,
    palette: Palette,
) -> Element<'a, Message> {
    let (mark, mark_color) = if entry.succeeded() {
        ("✓", ok)
    } else {
        ("✗", failed)
    };
    // Los comandos de varias líneas se muestran en una sola.
    let command = entry.command.replace('\n', " ⏎ ");
    let mut details = entry.local_time(tz);
    if !entry.succeeded() {
        details.push_str(&format!("  ·  código {}", entry.status));
    }
    let content = row![
        text(mark)
            .size(palette.text_size)
            .shaping(Shaping::Advanced)
            .color(color(mark_color))
            .width(CHEVRON_WIDTH + 2.0),
        column![
            text(command)
                .size(palette.text_size)
                .color(color(palette.text))
                .wrapping(Wrapping::None),
            text(details)
                .size(palette.text_size - 2.0)
                .color(color(palette.dim_text))
                .wrapping(Wrapping::None),
        ]
        .width(Fill),
    ]
    .align_y(Alignment::Start);
    button(content)
        .width(Fill)
        .height(height)
        .padding([HISTORY_ROW_PADDING, 8.0])
        .on_press(Message::InsertCommand(window, entry.command.clone()))
        .style(move |_theme, status| row_style(status, false, palette))
        .into()
}

fn placeholder<'a>(message: &'a str, palette: Palette) -> Element<'a, Message> {
    container(
        text(message)
            .size(palette.text_size)
            .color(color(palette.dim_text)),
    )
    .padding([4, 12])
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
            .size(palette.text_size)
            .shaping(Shaping::Advanced)
            .color(color(palette.dim_text))
            .width(CHEVRON_WIDTH),
        text(entry.name.as_str())
            .size(palette.text_size)
            .color(color(name_color))
            .wrapping(Wrapping::None)
            .width(Fill),
    ]
    .align_y(Alignment::Center);

    let clicked = Message::TreeClicked(window, entry.path.clone());
    if entry.is_dir {
        let row = button(content)
            .width(Fill)
            .padding([2, 8])
            .on_press(clicked)
            .style(move |_theme, status| row_style(status, selected, palette));
        mouse_area(row)
            .on_right_press(Message::TreeContextMenu(
                window,
                MenuTarget::Folder(entry.path.clone()),
            ))
            .into()
    } else {
        // El botón se traga los clics; el `mouse_area` de dentro los recibe
        // antes para ver el doble clic. El botón queda para el resaltado.
        let inner = mouse_area(container(content).padding([2, 8]))
            .on_press(clicked.clone())
            .on_double_click(Message::TreeFileDoubleClicked(window, entry.path.clone()))
            .on_right_press(Message::TreeContextMenu(
                window,
                MenuTarget::File(entry.path.clone()),
            ));
        button(inner)
            .width(Fill)
            .padding(0)
            .on_press(clicked)
            .style(move |_theme, status| row_style(status, selected, palette))
            .into()
    }
}

/// Menú contextual de una carpeta o un archivo del árbol.
pub fn context_menu<'a>(
    window: window::Id,
    target: &MenuTarget,
    scheme: &ColorScheme,
    text_size: f32,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme, text_size);
    let entry = |label: &'static str, message: Message| -> Element<'a, Message> {
        button(
            text(label)
                .size(palette.text_size)
                .color(color(palette.text))
                .wrapping(Wrapping::None),
        )
        .width(Fill)
        .padding([5, 10])
        .on_press(message)
        .style(move |_theme, status| row_style(status, false, palette))
        .into()
    };
    let actions = |path: &PathBuf, actions: &[TreeAction]| {
        column(actions.iter().map(|&action| {
            entry(
                action.label(),
                Message::TreeMenuAction(window, path.clone(), action),
            )
        }))
    };
    let entries = match target {
        MenuTarget::Folder(path) => column![
            entry(
                "Entrar en la carpeta",
                Message::EnterDirectory(window, path.clone()),
            ),
            actions(path, TreeAction::FOLDER),
        ],
        MenuTarget::File(path) => actions(path, TreeAction::FILE),
    };

    container(entries)
        .width(palette.scale(MENU_WIDTH))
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
            // Sin sombra: iced la repinta sin recortar por software (ver `about.rs`).
            ..container::Style::default()
        })
        .into()
}

pub fn row_style(status: button::Status, selected: bool, palette: Palette) -> button::Style {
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
/// Margen a cada lado del icono en su botón.
const TOGGLE_PADDING: f32 = 8.0;
/// Ancho del botón que abre o cierra el panel.
pub const TOGGLE_WIDTH: f32 = ICON_SIZE.width + TOGGLE_PADDING * 2.0;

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

const UP_ICON_SIZE: Size = Size::new(11.0, 11.0);
/// Aire entre la flecha y el borde de su `canvas`.
const UP_ICON_INSET: f32 = 1.0;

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
        // Por software, iced no cuenta el grosor de las líneas en la zona que
        // repinta, y la redondea a píxeles: sin este fondo y el aire alrededor,
        // la flecha deja restos al moverse con el borde del panel.
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), iced::Color::TRANSPARENT);
        frame.translate(iced::Vector::new(UP_ICON_INSET, UP_ICON_INSET));
        let w = bounds.width - UP_ICON_INSET * 2.0;
        let h = bounds.height - UP_ICON_INSET * 2.0;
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

/// Disquete del botón que exporta el historial: contorno con la esquina
/// superior derecha recortada, la ventanilla metálica arriba y la etiqueta
/// abajo.
struct SaveIcon {
    color: Rgb,
}

const SAVE_ICON_SIZE: Size = Size::new(11.0, 11.0);

impl<M> Program<M> for SaveIcon {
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
        let line = 1.2;
        let h = line / 2.0;
        let (w, ht) = (bounds.width, bounds.height);
        let corner = w * 0.25;
        let body = Path::new(|path| {
            path.move_to(Point::new(h, h));
            path.line_to(Point::new(w - h - corner, h));
            path.line_to(Point::new(w - h, h + corner));
            path.line_to(Point::new(w - h, ht - h));
            path.line_to(Point::new(h, ht - h));
            path.close();
        });
        let stroke = Stroke::default()
            .with_color(color(self.color))
            .with_width(line)
            .with_line_join(canvas::LineJoin::Round);
        frame.stroke(&body, stroke);
        // Ventanilla de arriba.
        frame.fill(
            &Path::rectangle(Point::new(w * 0.27, h), Size::new(w * 0.38, ht * 0.3)),
            color(self.color),
        );
        // Etiqueta de abajo.
        frame.stroke(
            &Path::rectangle(
                Point::new(w * 0.22, ht * 0.56),
                Size::new(w * 0.56, ht * 0.44 - h),
            ),
            stroke,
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
    // El icono no lleva texto: su tamaño no depende del de la interfaz.
    let palette = Palette::from_scheme(scheme, BASE_TEXT_SIZE);
    let icon = canvas::Canvas::new(ToggleIcon {
        color: if open { palette.text } else { palette.dim_text },
        open,
    })
    .width(ICON_SIZE.width)
    .height(ICON_SIZE.height);

    button(icon)
        .padding([5.0, TOGGLE_PADDING])
        .on_press(Message::ToggleSidebar(window))
        .style(move |_theme, status| row_style(status, false, palette))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_rows_at_the_top() {
        // 10 filas de 20 px caben en 200 px, más una parcial y el margen.
        assert_eq!(visible_rows(300, 20.0, 0.0, 200.0), 0..13);
    }

    #[test]
    fn visible_rows_scrolled() {
        // Desplazado 1000 px: la primera visible es la 50.
        assert_eq!(visible_rows(300, 20.0, 1000.0, 200.0), 48..63);
    }

    #[test]
    fn visible_rows_clamped_to_total() {
        assert_eq!(visible_rows(5, 20.0, 0.0, 1000.0), 0..5);
        assert_eq!(visible_rows(5, 20.0, 5000.0, 200.0), 5..5);
        assert_eq!(visible_rows(0, 20.0, 0.0, 200.0), 0..0);
    }

    #[test]
    fn visible_rows_ignores_negative_scroll() {
        assert_eq!(visible_rows(300, 20.0, -50.0, 40.0), 0..5);
    }
}
