//! Cambiar el ancho de los paneles laterales arrastrando el borde que los
//! separa del terminal.
//!
//! - [`PanelDrag`] y [`fit`]: lógica pura de los anchos (límites).
//! - [`handles`]: capa transparente sobre el cuerpo de la ventana que solo
//!   atiende a esos bordes y publica [`PanelResize`].
//!
//! Mientras se arrastra, el ancho vive en la ventana y el terminal conserva su
//! tamaño (la app lo recorta): la shell recibe un solo cambio, al soltar.

use iced::advanced::mouse::{Click, click};
use iced::widget::canvas::{Action, Canvas, Geometry, Program};
use iced::{Element, Event, Fill, Point, Rectangle, Renderer, Theme, mouse, window};

use crate::app::Message;

/// Zona sensible a cada lado del borde. En el panel es menor, para no tapar su
/// barra de desplazamiento.
const GRAB_TERMINAL: f32 = 5.0;
const GRAB_PANEL: f32 = 3.0;
/// Ancho que siempre queda para el terminal.
const MIN_TERMINAL: f32 = 200.0;

/// Lado de la ventana en el que está un panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelSide {
    Left,
    Right,
}

impl PanelSide {
    /// Ancho mínimo con el que el panel sigue siendo útil.
    pub fn min_width(self) -> f32 {
        match self {
            PanelSide::Left => 210.0,
            PanelSide::Right => 240.0,
        }
    }
}

/// Lo que publica el borde de un panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PanelResize {
    Start(PanelSide),
    /// El puntero pide este ancho, aún sin limitar.
    To(PanelSide, f32),
    End,
    /// Doble clic: volver al ancho de fábrica.
    Reset(PanelSide),
}

/// Arrastre en curso del borde de un panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelDrag {
    pub side: PanelSide,
    /// Ancho al empezar: el que sigue contando para el terminal.
    pub start: f32,
    /// Ancho actual, ya limitado.
    pub width: f32,
}

/// Limita el ancho de un panel para que quepa el terminal en `available`, el
/// ancho de la ventana que no ocupa el otro panel.
pub fn fit(width: f32, available: f32, min: f32) -> f32 {
    width.min((available - MIN_TERMINAL).max(min))
}

/// Ancho pedido al arrastrar: píxeles enteros entre el mínimo y lo que cabe.
pub fn drag_width(side: PanelSide, width: f32, available: f32) -> f32 {
    let min = side.min_width();
    fit(width.max(min), available, min).round()
}

/// Capa que cubre el cuerpo de la ventana. Recibe el ancho de cada panel que
/// se puede redimensionar (abierto y quieto).
pub fn handles<'a>(
    window: window::Id,
    left: Option<f32>,
    right: Option<f32>,
) -> Element<'a, Message> {
    Canvas::new(Handles {
        window,
        left,
        right,
    })
    .width(Fill)
    .height(Fill)
    .into()
}

struct Handles {
    window: window::Id,
    left: Option<f32>,
    right: Option<f32>,
}

#[derive(Default)]
struct HandleState {
    /// Borde que se arrastra y distancia del puntero a él al pulsar.
    dragging: Option<(PanelSide, f32)>,
    last_click: Option<Click>,
}

impl Handles {
    /// Borde que hay en `x` y distancia del puntero a él.
    fn edge_at(&self, x: f32, width: f32) -> Option<(PanelSide, f32)> {
        let left = self.left.map(|left| x - left);
        let right = self.right.map(|right| x - (width - right));
        if let Some(offset) = left.filter(|x| (-GRAB_PANEL..GRAB_TERMINAL).contains(x)) {
            return Some((PanelSide::Left, offset));
        }
        right
            .filter(|x| (-GRAB_TERMINAL..GRAB_PANEL).contains(x))
            .map(|offset| (PanelSide::Right, offset))
    }

    fn publish(&self, resize: PanelResize) -> Option<Action<Message>> {
        Some(Action::publish(Message::PanelResize(self.window, resize)).and_capture())
    }
}

/// Ancho del panel que deja su borde bajo el puntero.
fn width_at(side: PanelSide, x: f32, grab: f32, total: f32) -> f32 {
    match side {
        PanelSide::Left => x - grab,
        PanelSide::Right => total - (x - grab),
    }
}

impl Program<Message> for Handles {
    type State = HandleState;

    fn update(
        &self,
        state: &mut HandleState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let position = cursor.position_in(bounds)?;
                let (side, grab) = self.edge_at(position.x, bounds.width)?;
                // En coordenadas de la ventana, el borde se mueve con el
                // puntero: dos clics en el mismo sitio son un doble clic.
                let position: Point = cursor.position()?;
                let click = Click::new(position, mouse::Button::Left, state.last_click);
                state.last_click = Some(click);
                if click.kind() == click::Kind::Double {
                    state.dragging = None;
                    return self.publish(PanelResize::Reset(side));
                }
                state.dragging = Some((side, grab));
                self.publish(PanelResize::Start(side))
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let (side, grab) = state.dragging?;
                let width = width_at(side, position.x - bounds.x, grab, bounds.width);
                self.publish(PanelResize::To(side, width))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.dragging.take()?;
                self.publish(PanelResize::End)
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &HandleState,
        _renderer: &Renderer,
        _theme: &Theme,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        vec![]
    }

    fn mouse_interaction(
        &self,
        state: &HandleState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let over = cursor
            .position_in(bounds)
            .is_some_and(|position| self.edge_at(position.x, bounds.width).is_some());
        if over || state.dragging.is_some() {
            mouse::Interaction::ResizingHorizontally
        } else {
            // `None` deja pasar el ratón a lo que hay debajo.
            mouse::Interaction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handles(left: Option<f32>, right: Option<f32>) -> Handles {
        Handles {
            window: window::Id::unique(),
            left,
            right,
        }
    }

    #[test]
    fn solo_los_bordes_de_los_paneles_abiertos_se_cogen() {
        let both = handles(Some(260.0), Some(300.0));
        assert_eq!(both.edge_at(261.0, 1000.0), Some((PanelSide::Left, 1.0)));
        assert_eq!(both.edge_at(698.0, 1000.0), Some((PanelSide::Right, -2.0)));
        assert_eq!(both.edge_at(250.0, 1000.0), None);
        assert_eq!(both.edge_at(500.0, 1000.0), None);
        assert_eq!(handles(None, None).edge_at(260.0, 1000.0), None);
    }

    #[test]
    fn el_borde_sigue_al_puntero_desde_donde_se_cogio() {
        assert_eq!(width_at(PanelSide::Left, 302.0, 2.0, 1000.0), 300.0);
        // A la derecha, mover el borde a la izquierda ensancha el panel.
        assert_eq!(width_at(PanelSide::Right, 598.0, -2.0, 1000.0), 400.0);
    }

    #[test]
    fn el_ancho_arrastrado_se_limita() {
        let left = |width| drag_width(PanelSide::Left, width, 1000.0);
        assert_eq!(left(-50.0), PanelSide::Left.min_width());
        assert_eq!(left(300.4), 300.0);
        assert_eq!(left(5000.0), 1000.0 - MIN_TERMINAL);
        // En una ventana diminuta manda el mínimo del panel.
        assert_eq!(
            drag_width(PanelSide::Right, 500.0, 100.0),
            PanelSide::Right.min_width()
        );
    }

    fn mouse(event: mouse::Event) -> Event {
        Event::Mouse(event)
    }

    /// Mensaje que publica la capa (en (8, 40), de 1000 px) ante un evento.
    fn send(
        handles: &Handles,
        state: &mut HandleState,
        event: mouse::Event,
        x: f32,
    ) -> Option<PanelResize> {
        let bounds = Rectangle::new(Point::new(8.0, 40.0), iced::Size::new(1000.0, 500.0));
        let cursor = mouse::Cursor::Available(Point::new(x, 100.0));
        let (message, ..) = handles
            .update(state, &mouse(event), bounds, cursor)?
            .into_inner();
        match message? {
            Message::PanelResize(_, resize) => Some(resize),
            _ => None,
        }
    }

    #[test]
    fn arrastrar_soltar_y_doble_clic() {
        let handles = handles(Some(260.0), None);
        let mut state = HandleState::default();
        let press = mouse::Event::ButtonPressed(mouse::Button::Left);
        let release = mouse::Event::ButtonReleased(mouse::Button::Left);
        let moved = |x| mouse::Event::CursorMoved {
            position: Point::new(x, 100.0),
        };

        // Sin pulsar el borde no pasa nada.
        assert_eq!(send(&handles, &mut state, moved(268.0), 268.0), None);
        assert_eq!(send(&handles, &mut state, press, 600.0), None);
        assert_eq!(send(&handles, &mut state, release, 600.0), None);

        let start = send(&handles, &mut state, press, 268.0);
        assert_eq!(start, Some(PanelResize::Start(PanelSide::Left)));
        let to = send(&handles, &mut state, moved(308.0), 308.0);
        assert_eq!(to, Some(PanelResize::To(PanelSide::Left, 300.0)));
        let end = send(&handles, &mut state, release, 308.0);
        assert_eq!(end, Some(PanelResize::End));
        assert_eq!(send(&handles, &mut state, moved(400.0), 400.0), None);

        state.last_click = None;
        send(&handles, &mut state, press, 268.0);
        send(&handles, &mut state, release, 268.0);
        let reset = send(&handles, &mut state, press, 268.0);
        assert_eq!(reset, Some(PanelResize::Reset(PanelSide::Left)));
    }
}
