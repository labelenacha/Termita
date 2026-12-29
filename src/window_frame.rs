//! Marco propio de la ventana, que se abre sin la decoración del sistema.
//!
//! - [`controls`]: botones de minimizar, maximizar/restaurar y cerrar, en el
//!   extremo derecho de la barra de pestañas.
//! - [`drag_area`]: hueco de la barra desde el que se mueve la ventana; con
//!   doble clic se maximiza o se restaura.
//! - [`rounded_corners_supported`]: si la ventana puede ser transparente, y así
//!   tener las esquinas redondeadas.
//! - [`resize_edges`]: franja invisible en los bordes que redimensiona la
//!   ventana (desactivada mientras está maximizada).

use iced::advanced::mouse::{Click, click};
use iced::widget::canvas::{self, Action, Canvas, Frame, Geometry, Path, Program, Stroke};
use iced::widget::{button, container, row};
use iced::window::{self, Direction};
use iced::{
    Alignment, Background, Border, Element, Event, Fill, Length, Point, Rectangle, Renderer, Size,
    Theme, border, mouse,
};

use crate::app::Message;
use crate::config::{ColorScheme, Rgb};
use crate::terminal_view::color;

/// Ancho de cada botón de la ventana.
const CONTROL_WIDTH: f32 = 40.0;
/// Ancho total de los botones de la ventana.
pub const CONTROLS_WIDTH: f32 = CONTROL_WIDTH * 3.0;
/// Lado del icono de cada botón.
const ICON_SIZE: f32 = 10.0;
/// Grosor de la franja que redimensiona la ventana.
const EDGE: f32 = 5.0;
/// Lado de las esquinas, que redimensionan en las dos direcciones.
const CORNER: f32 = 14.0;
/// Recorrido con el botón pulsado a partir del cual se mueve la ventana (así
/// un doble clic no empieza a moverla).
const DRAG_THRESHOLD: f32 = 4.0;

/// Margen máximo entre el borde de la ventana y su contenido.
const MAX_MARGIN: f32 = 40.0;
/// Radio de los botones de la ventana.
const CONTROL_RADIUS: f32 = 6.0;
/// Radio máximo de las esquinas de la ventana.
const MAX_CORNER_RADIUS: f32 = 24.0;

/// ¿Se pueden redondear las esquinas? Hace falta una ventana transparente, que
/// solo está garantizada en Wayland y dibujando por software (con el parche de
/// `vendor/softbuffer`); con la GPU puede salir vacía o translúcida.
pub fn rounded_corners_supported() -> bool {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty());
    // `main` siempre define `ICED_BACKEND`, salvo que ya lo hiciera el usuario.
    let software = std::env::var("ICED_BACKEND").is_ok_and(|value| value.starts_with("tiny"));
    wayland && software
}

/// Margen alrededor del contenido a partir del configurado.
pub fn margin(configured: f32) -> f32 {
    if configured.is_finite() {
        configured.clamp(0.0, MAX_MARGIN)
    } else {
        0.0
    }
}

/// Radio de las esquinas a partir del configurado, dentro de lo razonable.
pub fn corner_radius(configured: f32) -> f32 {
    if configured.is_finite() {
        configured.clamp(0.0, MAX_CORNER_RADIUS)
    } else {
        0.0
    }
}

/// Lo que se puede hacer con la ventana desde su propio marco.
#[derive(Debug, Clone, Copy)]
pub enum FrameAction {
    Minimize,
    ToggleMaximize,
    Close,
    /// Empieza a mover la ventana con el puntero.
    Move,
    /// Empieza a redimensionarla desde un borde o una esquina.
    Resize(Direction),
}

// --- Botones ----------------------------------------------------------------

/// Botones de minimizar, maximizar/restaurar y cerrar. `corner_radius`
/// es el radio de la esquina de la ventana si el de cerrar la toca (sin margen).
pub fn controls<'a>(
    window: window::Id,
    maximized: bool,
    scheme: &ColorScheme,
    bar: Rgb,
    corner_radius: f32,
) -> Element<'a, Message> {
    let maximize = if maximized {
        Icon::Restore
    } else {
        Icon::Maximize
    };
    let hover = scheme.foreground.mix(bar, 0.8);
    let icon = scheme.foreground.mix(scheme.background, 0.25);
    row![
        control(
            window,
            Icon::Minimize,
            FrameAction::Minimize,
            icon,
            hover,
            CONTROL_RADIUS,
        ),
        control(
            window,
            maximize,
            FrameAction::ToggleMaximize,
            icon,
            hover,
            CONTROL_RADIUS,
        ),
        control(
            window,
            Icon::Close,
            FrameAction::Close,
            icon,
            // El rojo del tema.
            scheme.normal[1],
            corner_radius.max(CONTROL_RADIUS),
        ),
    ]
    .height(Fill)
    .into()
}

fn control<'a>(
    window: window::Id,
    icon: Icon,
    action: FrameAction,
    icon_color: Rgb,
    hover: Rgb,
    // Radio de la esquina superior derecha; las demás usan `CONTROL_RADIUS`.
    top_right: f32,
) -> Element<'a, Message> {
    let icon = Canvas::new(ControlIcon {
        icon,
        color: icon_color,
    })
    .width(ICON_SIZE)
    .height(ICON_SIZE);
    button(
        container(icon)
            .width(Fill)
            .height(Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(CONTROL_WIDTH)
    .height(Fill)
    .padding(0)
    .on_press(Message::Frame(window, action))
    .style(move |_theme, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then(|| Background::Color(color(hover))),
        border: Border {
            radius: border::radius(CONTROL_RADIUS).top_right(top_right),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .into()
}

#[derive(Debug, Clone, Copy)]
enum Icon {
    Minimize,
    Maximize,
    Restore,
    Close,
}

struct ControlIcon {
    icon: Icon,
    color: Rgb,
}

impl<M> Program<M> for ControlIcon {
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
        let half = line / 2.0;
        let (start, end) = (half, bounds.width - half);
        let path = Path::new(|path| match self.icon {
            Icon::Minimize => {
                let y = bounds.height / 2.0;
                path.move_to(Point::new(start, y));
                path.line_to(Point::new(end, y));
            }
            Icon::Maximize => {
                path.rectangle(
                    Point::new(start, start),
                    Size::new(end - start, end - start),
                );
            }
            Icon::Restore => {
                // Un cuadrado delante y, detrás, las dos aristas visibles del otro.
                let offset = 2.5;
                let side = end - start - offset;
                path.rectangle(Point::new(start, start + offset), Size::new(side, side));
                path.move_to(Point::new(start + offset, start + offset));
                path.line_to(Point::new(start + offset, start));
                path.line_to(Point::new(end, start));
                path.line_to(Point::new(end, end - offset));
                path.line_to(Point::new(end - offset, end - offset));
            }
            Icon::Close => {
                path.move_to(Point::new(start, start));
                path.line_to(Point::new(end, end));
                path.move_to(Point::new(end, start));
                path.line_to(Point::new(start, end));
            }
        });
        frame.stroke(
            &path,
            Stroke::default()
                .with_color(color(self.color))
                .with_width(line)
                .with_line_cap(canvas::LineCap::Round),
        );
        vec![frame.into_geometry()]
    }
}

// --- Mover la ventana -------------------------------------------------------

/// Hueco de la barra desde el que se arrastra la ventana.
pub fn drag_area<'a>(window: window::Id, width: impl Into<Length>) -> Element<'a, Message> {
    Canvas::new(DragArea { window })
        .width(width)
        .height(Fill)
        .into()
}

struct DragArea {
    window: window::Id,
}

#[derive(Default)]
struct DragState {
    /// Dónde se pulsó el botón, mientras siga pulsado y sin mover la ventana.
    pressed: Option<Point>,
    last_click: Option<Click>,
}

impl Program<Message> for DragArea {
    type State = DragState;

    fn update(
        &self,
        state: &mut DragState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let position = cursor.position_over(bounds)?;
                let click = Click::new(position, mouse::Button::Left, state.last_click);
                state.last_click = Some(click);
                if click.kind() == click::Kind::Double {
                    state.pressed = None;
                    let message = Message::Frame(self.window, FrameAction::ToggleMaximize);
                    return Some(Action::publish(message).and_capture());
                }
                state.pressed = Some(position);
                Some(Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.pressed = None;
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.pressed?.distance(*position) < DRAG_THRESHOLD {
                    return None;
                }
                // Desde aquí manda el compositor: Termita ya no ve soltar el botón.
                state.pressed = None;
                state.last_click = None;
                Some(Action::publish(Message::Frame(
                    self.window,
                    FrameAction::Move,
                )))
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &DragState,
        _renderer: &Renderer,
        _theme: &Theme,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        vec![]
    }
}

// --- Redimensionar la ventana -----------------------------------------------

/// Capa transparente que cubre la ventana y solo atiende a sus bordes.
pub fn resize_edges<'a>(window: window::Id, enabled: bool) -> Element<'a, Message> {
    Canvas::new(ResizeEdges { window, enabled })
        .width(Fill)
        .height(Fill)
        .into()
}

struct ResizeEdges {
    window: window::Id,
    enabled: bool,
}

impl ResizeEdges {
    fn direction(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Direction> {
        if !self.enabled {
            return None;
        }
        edge_at(cursor.position_in(bounds)?, bounds.size())
    }
}

impl Program<Message> for ResizeEdges {
    type State = ();

    fn update(
        &self,
        _state: &mut (),
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event else {
            return None;
        };
        let direction = self.direction(bounds, cursor)?;
        let message = Message::Frame(self.window, FrameAction::Resize(direction));
        Some(Action::publish(message).and_capture())
    }

    fn draw(
        &self,
        _state: &(),
        _renderer: &Renderer,
        _theme: &Theme,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        vec![]
    }

    fn mouse_interaction(
        &self,
        _state: &(),
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        // Fuera de los bordes, `None` deja pasar el ratón a lo que hay debajo.
        match self.direction(bounds, cursor) {
            None => mouse::Interaction::None,
            Some(Direction::North | Direction::South) => mouse::Interaction::ResizingVertically,
            Some(Direction::East | Direction::West) => mouse::Interaction::ResizingHorizontally,
            Some(Direction::NorthEast | Direction::SouthWest) => {
                mouse::Interaction::ResizingDiagonallyUp
            }
            Some(Direction::NorthWest | Direction::SouthEast) => {
                mouse::Interaction::ResizingDiagonallyDown
            }
        }
    }
}

/// Borde o esquina de una ventana de tamaño `size` que hay en `point`.
fn edge_at(point: Point, size: Size) -> Option<Direction> {
    let (left, top) = (point.x, point.y);
    let (right, bottom) = (size.width - point.x, size.height - point.y);
    if left.min(right).min(top).min(bottom) >= EDGE {
        return None;
    }
    // En la franja; cerca de una esquina cuentan las dos direcciones.
    let direction = match (top < CORNER, bottom < CORNER, left < CORNER, right < CORNER) {
        (true, _, true, _) => Direction::NorthWest,
        (true, _, _, true) => Direction::NorthEast,
        (_, true, true, _) => Direction::SouthWest,
        (_, true, _, true) => Direction::SouthEast,
        (true, ..) => Direction::North,
        (_, true, ..) => Direction::South,
        (_, _, true, _) => Direction::West,
        _ => Direction::East,
    };
    Some(direction)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size::new(800.0, 600.0);

    /// `Direction` no implementa `PartialEq`: se compara su nombre.
    fn edge(x: f32, y: f32) -> String {
        format!("{:?}", edge_at(Point::new(x, y), SIZE))
    }

    #[test]
    fn el_radio_se_limita() {
        assert_eq!(corner_radius(10.0), 10.0);
        assert_eq!(corner_radius(-3.0), 0.0);
        assert_eq!(corner_radius(500.0), MAX_CORNER_RADIUS);
        assert_eq!(corner_radius(f32::NAN), 0.0);
    }

    #[test]
    fn el_margen_se_limita() {
        assert_eq!(margin(8.0), 8.0);
        assert_eq!(margin(-1.0), 0.0);
        assert_eq!(margin(900.0), MAX_MARGIN);
        assert_eq!(margin(f32::NAN), 0.0);
    }

    #[test]
    fn el_interior_no_redimensiona() {
        assert_eq!(edge(400.0, 300.0), "None");
        assert_eq!(edge(EDGE, EDGE), "None");
        // Cerca de la esquina pero fuera de la franja.
        assert_eq!(edge(10.0, 10.0), "None");
    }

    #[test]
    fn cada_borde_tiene_su_direccion() {
        assert_eq!(edge(400.0, 1.0), "Some(North)");
        assert_eq!(edge(400.0, 599.0), "Some(South)");
        assert_eq!(edge(1.0, 300.0), "Some(West)");
        assert_eq!(edge(799.0, 300.0), "Some(East)");
    }

    #[test]
    fn las_esquinas_se_alcanzan_desde_los_dos_bordes() {
        assert_eq!(edge(1.0, 10.0), "Some(NorthWest)");
        assert_eq!(edge(10.0, 1.0), "Some(NorthWest)");
        assert_eq!(edge(790.0, 1.0), "Some(NorthEast)");
        assert_eq!(edge(1.0, 590.0), "Some(SouthWest)");
        assert_eq!(edge(799.0, 599.0), "Some(SouthEast)");
    }
}
