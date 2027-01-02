//! Barra de pestañas de una ventana.
//!
//! - Icono de la izquierda: abre o cierra el panel lateral (solo si el plugin
//!   de carpetas está activo).
//! - Clic en una pestaña: la activa. Arrastrarla por la barra la cambia de
//!   sitio; sobre el terminal la añade como panel, y fuera de la ventana la saca
//!   a una ventana nueva.
//! - Si no caben todas, la rueda y un deslizador las desplazan
//!   (`tab_strip.rs`); el `+` queda siempre a la vista.
//! - Clic derecho: saca la pestaña a una ventana nueva.
//! - Clic central o `×`: cierra la pestaña.
//! - `+`: abre una pestaña nueva.
//! - Hueco libre: arrastrarlo mueve la ventana; doble clic la maximiza.
//! - Flecha de la derecha: abre el menú de Termita (configuración,
//!   plugins, información). «Configuración» y «Plugins» abren su panel
//!   derecho; «Acerca de», un diálogo centrado (`about.rs`).
//! - Extremo derecho: minimizar, maximizar y cerrar (`window_frame.rs`), porque
//!   la ventana no lleva la decoración del sistema.
//!
//! El ancho de las pestañas y el alto de la barra son ajustes ([`TabSize`]).

use iced::widget::canvas::{self, Frame, Geometry, Path, Program, Stroke};
use iced::widget::text::Wrapping;
use iced::widget::{Space, button, column, container, mouse_area, row, stack, text};
use iced::{
    Alignment, Background, Border, Element, Fill, Length, Point, Rectangle, Renderer, Size, Theme,
    mouse, window,
};

use crate::app::Message;
use crate::config::{ColorScheme, Rgb};
use crate::motion;
use crate::reveal::{Anchor, Inner, reveal};
use crate::sidebar::{self, BASE_TEXT_SIZE};
use crate::tab_strip::{self, StripState, TAB_SPACING, TabStrip};
use crate::terminal_view::color;
use crate::translucency::Translucency;
use crate::window_frame;
use crate::workspace::TabId;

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
/// Margen de la barra: a la izquierda y entre la flecha del menú y los botones
/// de la ventana.
const BAR_PADDING: f32 = 4.0;
/// Hueco entre el botón del panel lateral y las pestañas.
const TOGGLE_GAP: f32 = 4.0;
/// Margen a cada lado de la flecha del menú.
const MENU_PADDING: f32 = 9.0;
/// Hueco para mover la ventana que queda aunque las pestañas llenen la barra.
const MIN_DRAG_WIDTH: f32 = 32.0;
/// Ancho del botón `+` con el texto a [`BASE_TEXT_SIZE`].
const NEW_TAB_WIDTH: f32 = 30.0;
/// Alto de la barra que queda libre encima de las pestañas.
const TAB_TOP: f32 = 4.0;

fn new_tab_width(text_size: f32) -> f32 {
    NEW_TAB_WIDTH * text_size / BASE_TEXT_SIZE
}

/// Sitio de la barra que ocupan unas pestañas de estos anchos. `width` es el
/// ancho del contenido de la ventana.
pub fn tab_strip(widths: Vec<f32>, has_sidebar: bool, size: TabSize, width: f32) -> TabStrip {
    let start = if has_sidebar {
        BAR_PADDING + sidebar::TOGGLE_WIDTH + TOGGLE_GAP + TAB_SPACING
    } else {
        BAR_PADDING
    };
    let end = width
        - window_frame::CONTROLS_WIDTH
        - BAR_PADDING
        - (DOWN_ICON_SIZE.width + MENU_PADDING * 2.0)
        - MIN_DRAG_WIDTH
        - (new_tab_width(size.text_size) + TAB_SPACING * 2.0);
    TabStrip {
        start,
        available: end - start,
        tab_width: size.width,
        widths,
    }
}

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
fn menu_width(text_size: f32) -> f32 {
    MENU_WIDTH * text_size / BASE_TEXT_SIZE
}

/// Color del marco de la ventana: el de la barra.
pub fn frame_color(scheme: &ColorScheme) -> Rgb {
    Palette::from_scheme(scheme, BASE_TEXT_SIZE).bar
}

/// Posición horizontal del menú de Termita: bajo la flecha, alineado con su
/// borde derecho. `right_edge` es donde termina la barra.
pub fn menu_x(right_edge: f32, text_size: f32) -> f32 {
    let right = right_edge - window_frame::CONTROLS_WIDTH - BAR_PADDING;
    (right - menu_width(text_size)).max(0.0)
}

/// Radio de las esquinas del terminal y de su unión con la pestaña activa.
const JOIN_RADIUS: f32 = 10.0;

/// Cómo se une el terminal con la pestaña activa, que queda justo encima. Todo
/// en píxeles desde el borde izquierdo del contenido de la ventana.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerminalJoin {
    /// Bordes de la pestaña activa.
    tab: (f32, f32),
    /// Bordes del terminal.
    terminal: (f32, f32),
    /// Radio de las esquinas inferiores de la pestaña, si asoman sobre un panel.
    tab_corners: (f32, f32),
    /// Radio de la curva entre la parte de la pestaña que asoma sobre un panel y
    /// el lado del terminal.
    fillet: (f32, f32),
    /// Radio de la curva que ensancha la pestaña hacia el terminal, a cada lado
    /// (0 si a ese lado no hay terminal debajo).
    flare: (f32, f32),
    /// Radio de las esquinas superiores del terminal.
    pub corners: (f32, f32),
}

impl TerminalJoin {
    /// `tab` son los bordes de la parte visible de la pestaña activa (`None` si el
    /// desplazamiento la deja fuera de la barra) y `terminal`, los del terminal.
    pub fn new(tab: Option<(f32, f32)>, terminal: (f32, f32)) -> Self {
        // En cada lado, el hueco entre la pestaña y el borde del terminal se
        // reparte: primero la curva y, con lo que quede, la esquina.
        let split = |gap: f32| {
            let flare = gap.clamp(0.0, JOIN_RADIUS);
            (flare, (gap - flare).clamp(0.0, JOIN_RADIUS))
        };
        // Si la pestaña no está sobre el terminal (cae sobre un panel), no hay
        // unión y las esquinas van enteras.
        const APART: (f32, f32) = (0.0, JOIN_RADIUS);
        let hidden = tab.is_none();
        let tab = tab.unwrap_or_default();
        let apart = hidden || tab.1 <= terminal.0 || tab.0 >= terminal.1;
        let side = |gap: f32| if apart { APART } else { split(gap) };
        // Hueco positivo: el terminal sobresale de la pestaña. Negativo: la
        // pestaña asoma sobre el panel, y se reparte igual al otro lado.
        let gaps = (tab.0 - terminal.0, terminal.1 - tab.1);
        let (left, right) = (side(gaps.0), side(gaps.1));
        let (over_left, over_right) = (side(-gaps.0), side(-gaps.1));
        Self {
            tab,
            terminal,
            fillet: (over_left.0, over_right.0),
            tab_corners: (over_left.1, over_right.1),
            flare: (left.0, right.0),
            corners: (left.1, right.1),
        }
    }
}

/// Rellena una esquina interior con una curva: `corner` es el vértice y el relleno
/// se extiende `radius` px en horizontal (hacia `dx`) y en vertical (hacia `dy`).
fn fill_corner(frame: &mut Frame, corner: Point, dx: f32, dy: f32, radius: f32, fill: Rgb) {
    if radius <= 0.0 {
        return;
    }
    // Un cuarto de círculo con una curva de Bézier.
    let handle = radius * (1.0 - 0.5523);
    let at = |x: f32, y: f32| Point::new(corner.x + dx * x, corner.y + dy * y);
    let path = Path::new(|path| {
        path.move_to(at(radius, 0.0));
        path.bezier_curve_to(at(handle, 0.0), at(0.0, handle), at(0.0, radius));
        // Se mete 1 px en la superficie vecina para no dejar junta.
        path.line_to(at(-1.0, radius));
        path.line_to(at(-1.0, 0.0));
        path.close();
    });
    frame.fill(&path, color(fill));
}

/// Dibuja en la barra las curvas que ensanchan la pestaña activa hacia el terminal.
struct Flares {
    join: TerminalJoin,
    color: Rgb,
}

impl<M> Program<M> for Flares {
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
        let TerminalJoin { tab, flare, .. } = self.join;
        for (edge, dx, radius) in [(tab.0, -1.0, flare.0), (tab.1, 1.0, flare.1)] {
            // El lienzo empieza tras el margen de la barra.
            let corner = Point::new(edge - BAR_PADDING, bounds.height);
            fill_corner(&mut frame, corner, dx, -1.0, radius, self.color);
        }
        vec![frame.into_geometry()]
    }
}

/// Capa sobre los paneles y el terminal con las curvas que unen este a una
/// pestaña que asoma por encima de un panel.
pub fn panel_fillets<'a>(join: TerminalJoin, scheme: &ColorScheme) -> Element<'a, Message> {
    canvas::Canvas::new(PanelFillets {
        join,
        color: scheme.background,
    })
    .width(Fill)
    .height(JOIN_RADIUS)
    .into()
}

struct PanelFillets {
    join: TerminalJoin,
    color: Rgb,
}

impl<M> Program<M> for PanelFillets {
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
        let TerminalJoin {
            terminal, fillet, ..
        } = self.join;
        for (edge, dx, radius) in [(terminal.0, -1.0, fillet.0), (terminal.1, 1.0, fillet.1)] {
            fill_corner(
                &mut frame,
                Point::new(edge, 0.0),
                dx,
                1.0,
                radius,
                self.color,
            );
        }
        vec![frame.into_geometry()]
    }
}

/// Lo que la barra necesita saber de cada pestaña.
pub struct TabLabel {
    /// `None` si ya no está en la ventana y solo queda su hueco cerrándose.
    pub id: Option<TabId>,
    pub title: String,
    /// Parte desplegada, de 0 a 1.
    pub progress: f32,
}

impl TabLabel {
    /// Ancho con el que se dibuja.
    pub fn width(&self, size: TabSize) -> f32 {
        motion::visible(size.width, self.progress)
    }
}

/// Cuánto se oscurece el fondo del terminal para pintar la barra.
const BAR_SHADE: f32 = 0.35;
/// Lo mismo para las pestañas en segundo plano.
const INACTIVE_SHADE: f32 = 0.27;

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
    /// Opacidad de la barra (el menú es siempre opaco).
    translucency: Translucency,
}

impl Palette {
    fn from_scheme(scheme: &ColorScheme, text_size: f32) -> Self {
        let black = Rgb::new(0, 0, 0);
        Self {
            bar: scheme.background.mix(black, BAR_SHADE),
            active: scheme.background,
            inactive: scheme.background.mix(black, INACTIVE_SHADE),
            text: scheme.foreground,
            dim_text: scheme.foreground.mix(scheme.background, 0.45),
            text_size,
            translucency: Translucency::OPAQUE,
        }
    }
}

/// Estado de la ventana que se refleja en la barra.
#[derive(Debug, Clone)]
pub struct BarState {
    /// Estado del panel lateral, o `None` si no hay ningún plugin de panel
    /// activo (carpetas, historial; entonces no se muestra su botón).
    pub sidebar_open: Option<bool>,
    pub menu_open: bool,
    pub maximized: bool,
    /// Radio de las esquinas de la ventana (0 = rectas).
    pub corner_radius: f32,
    pub translucency: Translucency,
    pub join: TerminalJoin,
    pub strip: StripState,
}

pub fn view<'a>(
    window: window::Id,
    tabs: Vec<TabLabel>,
    // Posición de la activa en `tabs`.
    active: Option<usize>,
    state: BarState,
    size: TabSize,
    scheme: &ColorScheme,
) -> Element<'a, Message> {
    let BarState {
        sidebar_open,
        menu_open,
        maximized,
        corner_radius,
        translucency,
        join,
        strip,
    } = state;
    let palette = Palette {
        translucency,
        ..Palette::from_scheme(scheme, size.text_size)
    };

    let mut bar = row![]
        .spacing(TAB_SPACING)
        .height(Fill)
        .align_y(Alignment::End);
    if let Some(open) = sidebar_open {
        bar = bar.push(
            container(sidebar::toggle_button(window, open, scheme))
                .height(Fill)
                .padding(iced::Padding::ZERO.right(TOGGLE_GAP))
                .align_y(Alignment::Center),
        );
    }
    let dragged = strip.dragged.map(|(index, _)| index);
    let ids: Vec<Option<TabId>> = tabs.iter().map(|tab| tab.id).collect();
    let tabs = tabs
        .into_iter()
        .enumerate()
        .map(|(index, tab)| {
            tab_view(
                tab,
                (Some(index) == active).then_some(join.tab_corners),
                dragged == Some(index),
                size,
                palette,
            )
        })
        .collect();
    bar = bar.push(tab_strip::strip(
        strip,
        size.height - TAB_TOP,
        color(palette.text),
        tabs,
        move |offset| Message::TabsScrolled(window, offset),
        move |index, position| {
            let id = ids.get(index).copied().flatten()?;
            Some(Message::TabPressed(window, id, position))
        },
    ));

    let new_tab = button(
        text("+")
            .size(palette.text_size + 3.0)
            .color(color(palette.dim_text))
            .width(Fill)
            .align_x(Alignment::Center),
    )
    .padding([2, 0])
    .width(new_tab_width(size.text_size))
    .on_press(Message::NewTab(window))
    .style(move |_theme, status| flat_button(status, palette));
    bar = bar
        .push(container(new_tab).height(Fill).align_y(Alignment::Center))
        .push(window_frame::drag_area(window, Fill));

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
    .padding([8.0, MENU_PADDING])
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

    let flares = canvas::Canvas::new(Flares {
        join,
        color: palette.active,
    })
    .width(Fill)
    .height(Fill);

    // Las pestañas ocupan el espacio libre; la flecha y los
    // botones de la ventana quedan siempre a la derecha.
    let content = row![
        container(stack![bar, flares])
            .width(Fill)
            .height(Fill)
            .clip(true),
        window_frame::drag_area(window, MIN_DRAG_WIDTH),
        container(menu)
            .height(Fill)
            .padding(iced::Padding::ZERO.right(BAR_PADDING))
            .align_y(Alignment::Center),
        window_frame::controls(window, maximized, scheme, palette.bar),
    ]
    .height(Fill);

    container(content)
        .width(Fill)
        .height(size.height)
        .padding(iced::Padding::ZERO.left(BAR_PADDING))
        .style(move |_theme| container::Style {
            background: palette
                .translucency
                .same(palette.bar)
                .map(Background::Color),
            border: Border {
                radius: iced::border::top(corner_radius),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn tab_view<'a>(
    tab: TabLabel,
    // Radio de sus esquinas inferiores si es la activa; `None` si no lo es.
    active: Option<(f32, f32)>,
    // Arrastrada pasa por encima de otras: se pinta opaca.
    dragged: bool,
    size: TabSize,
    palette: Palette,
) -> Element<'a, Message> {
    let is_active = active.is_some();
    let bottom = active.unwrap_or_default();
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
    .on_press_maybe(tab.id.map(Message::CloseTab))
    .style(move |_theme, status| flat_button(status, palette));

    let label = row![title, close]
        .spacing(6)
        .align_y(Alignment::Center)
        .height(Fill);

    // Mientras se pliega o despliega, el rótulo no se mueve: se recorta.
    let label = reveal(
        container(label).padding([0, 10]),
        Fill,
        Inner::Fixed(size.width),
        Anchor::Left,
    )
    .interactive(tab.id.is_some());
    let body = container(label)
        .width(Length::Fixed(tab.width(size)))
        .height(Length::Fixed(size.height - TAB_TOP))
        .style(move |_theme| container::Style {
            background: Some(Background::Color(if is_active {
                color(palette.active)
            } else if dragged {
                color(palette.inactive)
            } else {
                // Sobre la barra da el mismo color que `inactive`.
                palette.translucency.tint(
                    palette.inactive,
                    palette.active,
                    (BAR_SHADE - INACTIVE_SHADE) / BAR_SHADE,
                )
            })),
            border: Border {
                radius: iced::border::top(TAB_RADIUS)
                    .bottom_left(bottom.0)
                    .bottom_right(bottom.1),
                ..Border::default()
            },
            ..container::Style::default()
        });

    let Some(id) = tab.id else {
        return body.into();
    };
    // El botón izquierdo lo atiende la tira, que sabe dónde se pulsó.
    mouse_area(body)
        .on_middle_press(Message::CloseTab(id))
        .on_right_press(Message::Detach(id))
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
            // Sin sombra: iced la repinta sin recortar por software (ver `about.rs`).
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
    use super::*;

    const SIZE: TabSize = TabSize {
        width: 230.0,
        height: 32.0,
        text_size: 13.0,
    };
    const R: f32 = JOIN_RADIUS;

    /// Unión de la primera pestaña en una ventana de 944 px.
    fn join_first(has_sidebar: bool, terminal: (f32, f32)) -> TerminalJoin {
        let strip = tab_strip(vec![SIZE.width], has_sidebar, SIZE, 944.0);
        TerminalJoin::new(strip.visible(0.0, SIZE.width, 0.0), terminal)
    }

    #[test]
    fn la_pestana_se_une_al_terminal_por_los_dos_lados() {
        let join = join_first(true, (0.0, 944.0));
        assert_eq!(join.tab, (43.0, 273.0));
        assert_eq!(join.flare, (R, R));
        assert_eq!(join.corners, (R, R));
    }

    #[test]
    fn pegada_al_borde_la_esquina_cede_el_sitio_a_la_union() {
        let join = join_first(false, (0.0, 944.0));
        assert_eq!(join.flare, (BAR_PADDING, R));
        assert_eq!(join.corners, (0.0, R));
    }

    #[test]
    fn con_el_panel_abierto_depende_de_donde_caiga_la_pestana() {
        // A caballo entre el panel y el terminal: la curva va bajo la pestaña,
        // que redondea la esquina que asoma.
        let join = join_first(true, (260.0, 944.0));
        assert_eq!((join.flare.0, join.corners.0), (0.0, 0.0));
        assert_eq!((join.fillet, join.tab_corners), ((R, 0.0), (R, 0.0)));
        // Si asoma poco, la curva se ajusta a lo que hay.
        let join = join_first(true, (47.0, 944.0));
        assert_eq!((join.fillet.0, join.tab_corners.0), (4.0, 0.0));
        // Entera sobre el panel: el terminal conserva sus dos esquinas.
        let join = join_first(true, (300.0, 944.0));
        assert_eq!((join.flare, join.corners), ((0.0, 0.0), (R, R)));
        assert_eq!((join.fillet, join.tab_corners), ((0.0, 0.0), (R, R)));
    }

    #[test]
    fn una_pestana_que_no_cabe_se_recorta() {
        let strip = tab_strip(vec![SIZE.width; 9], true, SIZE, 944.0);
        // La cuarta asoma por la derecha hasta donde empieza el `+`.
        let tab = strip.visible(strip.left(3), SIZE.width, 0.0);
        let join = TerminalJoin::new(tab, (0.0, 944.0));
        assert_eq!(join.tab.1, strip.start + strip.available);
        assert_eq!(join.corners.1, R);
        // La última no se ve: el terminal conserva sus esquinas.
        let tab = strip.visible(strip.left(8), SIZE.width, 0.0);
        let join = TerminalJoin::new(tab, (0.0, 944.0));
        assert_eq!((join.flare, join.corners), ((0.0, 0.0), (R, R)));
    }

    #[test]
    fn recorta_titulos_largos() {
        assert_eq!(truncate("zsh", 10), "zsh");
        assert_eq!(truncate("0123456789", 10), "0123456789");
        assert_eq!(truncate("0123456789abc", 10), "012345678…");
        assert_eq!(truncate("ñañañañaña", 5), "ñaña…");
    }
}
