//! Tira desplazable de pestañas.
//!
//! - [`TabStrip`]: geometría pura (qué parte de la tira se ve, dónde cae cada
//!   pestaña, el deslizador). La usan la barra para dibujar y la aplicación
//!   para desplazar y reordenar.
//! - [`strip`]: widget que coloca las pestañas según el desplazamiento que le da
//!   la aplicación. La rueda y el deslizador de arriba, que solo aparece si las
//!   pestañas no caben, publican el desplazamiento nuevo.

use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, renderer};
use iced::mouse::ScrollDelta;
use iced::{Background, Border, Color, Element, Event, Length, Point, Rectangle, Size, mouse};

/// Separación entre las pestañas.
pub const TAB_SPACING: f32 = 1.0;
/// Píxeles que avanza cada paso de la rueda.
const WHEEL_STEP: f32 = 80.0;
/// Alto de la zona de arriba en la que se puede agarrar el deslizador.
const SLIDER_HIT_HEIGHT: f32 = 8.0;
/// Alto del deslizador en reposo y con el puntero encima.
const SLIDER_HEIGHT: f32 = 3.0;
const SLIDER_HOVER_HEIGHT: f32 = 5.0;
/// Ancho mínimo del deslizador, para poder agarrarlo.
const MIN_THUMB: f32 = 24.0;
/// Distancia a cada extremo en la que arrastrar una pestaña desplaza la tira.
const AUTO_SCROLL_EDGE: f32 = 40.0;
/// Velocidad máxima de ese desplazamiento, en píxeles por segundo.
const AUTO_SCROLL_SPEED: f32 = 900.0;

/// Geometría de la tira. Las posiciones «en la tira» se miden desde la primera
/// pestaña; las «en pantalla», desde el borde izquierdo del contenido de la
/// ventana.
#[derive(Debug, Clone, PartialEq)]
pub struct TabStrip {
    /// Borde izquierdo de la parte visible, en pantalla.
    pub start: f32,
    /// Ancho disponible para las pestañas.
    pub available: f32,
    /// Ancho de una pestaña desplegada.
    pub tab_width: f32,
    /// Ancho de cada pestaña dibujada: menor mientras se despliega o, si ya se ha
    /// ido, mientras se cierra su hueco (`motion.rs`).
    pub widths: Vec<f32>,
}

impl TabStrip {
    fn step(&self) -> f32 {
        self.tab_width + TAB_SPACING
    }

    /// Ancho de todas las pestañas juntas.
    fn content(&self) -> f32 {
        (self.left(self.widths.len()) - TAB_SPACING).max(0.0)
    }

    /// Ancho de la parte visible.
    pub fn viewport(&self) -> f32 {
        self.content().min(self.available).max(0.0)
    }

    pub fn max_offset(&self) -> f32 {
        self.content() - self.viewport()
    }

    pub fn clamp(&self, offset: f32) -> f32 {
        offset.clamp(0.0, self.max_offset())
    }

    /// Borde izquierdo de una pestaña en la tira.
    pub fn left(&self, index: usize) -> f32 {
        self.widths
            .iter()
            .take(index)
            .map(|width| width + TAB_SPACING)
            .sum()
    }

    pub fn width(&self, index: usize) -> f32 {
        self.widths.get(index).copied().unwrap_or(0.0)
    }

    /// Desplazamiento más cercano a `offset` que muestra entera una pestaña.
    pub fn reveal(&self, index: usize, offset: f32) -> f32 {
        let left = self.left(index);
        let last = left + self.width(index) - self.viewport();
        // Si no cabe entera, manda su borde izquierdo.
        self.clamp(offset.max(last).min(left))
    }

    /// Posición en la tira de un punto de la pantalla.
    pub fn to_strip(&self, x: f32, offset: f32) -> f32 {
        x - self.start + offset
    }

    /// Mantiene dentro de la parte visible una pestaña que se arrastra.
    pub fn clamp_dragged(&self, left: f32, offset: f32) -> f32 {
        let room = (self.viewport() - self.tab_width).max(0.0);
        left.clamp(offset, offset + room)
    }

    /// Puesto, entre `count` pestañas desplegadas, que le toca a una arrastrada
    /// hasta `left`.
    pub fn slot(&self, left: f32, count: usize) -> usize {
        // La conversión a entero deja en 0 las posiciones negativas.
        ((left / self.step()).round() as usize).min(count.saturating_sub(1))
    }

    /// Bordes en pantalla de la parte visible de una pestaña de ancho `width`
    /// situada en `left`, o `None` si no se ve.
    pub fn visible(&self, left: f32, width: f32, offset: f32) -> Option<(f32, f32)> {
        let end = self.start + self.viewport();
        let x = self.start + left - offset;
        let edges = (x.max(self.start), (x + width).min(end));
        (edges.1 > edges.0).then_some(edges)
    }

    /// Velocidad (px/s, con signo) a la que se desplaza la tira al arrastrar una
    /// pestaña hasta `x` en pantalla; 0 si no está en un extremo o no queda más.
    pub fn auto_scroll(&self, x: f32, offset: f32) -> f32 {
        let end = self.start + self.viewport();
        let depth = |distance: f32| (distance / AUTO_SCROLL_EDGE).clamp(0.0, 1.0);
        let left = depth(self.start + AUTO_SCROLL_EDGE - x);
        let right = depth(x - (end - AUTO_SCROLL_EDGE));
        if left > 0.0 && offset > 0.0 {
            -left * AUTO_SCROLL_SPEED
        } else if right > 0.0 && offset < self.max_offset() {
            right * AUTO_SCROLL_SPEED
        } else {
            0.0
        }
    }

    /// Posición y ancho del deslizador en la parte visible, si hace falta.
    fn thumb(&self, offset: f32) -> Option<(f32, f32)> {
        let (viewport, max) = (self.viewport(), self.max_offset());
        // Menos de un píxel es redondeo, no pestañas que no caben.
        if max < 1.0 || viewport <= 0.0 {
            return None;
        }
        let width = (viewport * viewport / self.content())
            .max(MIN_THUMB)
            .min(viewport);
        Some((self.clamp(offset) / max * (viewport - width), width))
    }

    /// Desplazamiento que deja el deslizador en `x`.
    fn offset_for_thumb(&self, x: f32) -> f32 {
        let room = self
            .thumb(0.0)
            .map_or(0.0, |(_, width)| self.viewport() - width);
        if room <= 0.0 {
            return 0.0;
        }
        self.clamp(x / room * self.max_offset())
    }
}

/// Cómo se ve la tira en este momento.
#[derive(Debug, Clone)]
pub struct StripState {
    pub geometry: TabStrip,
    /// Desplazamiento, ya dentro de sus límites.
    pub offset: f32,
    /// Pestaña que se arrastra y su posición en la tira: se dibuja encima de las
    /// demás.
    pub dragged: Option<(usize, f32)>,
}

/// Crea el widget. `height` es el alto de las pestañas.
pub fn strip<'a, Message, Theme, Renderer>(
    state: StripState,
    height: f32,
    slider: Color,
    tabs: Vec<Element<'a, Message, Theme, Renderer>>,
    on_scroll: impl Fn(f32) -> Message + 'a,
    on_press: impl Fn(usize, Point) -> Option<Message> + 'a,
) -> Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    Element::new(Strip {
        geometry: state.geometry,
        offset: state.offset,
        dragged: state.dragged,
        height,
        slider,
        tabs,
        on_scroll: Box::new(on_scroll),
        on_press: Box::new(on_press),
    })
}

struct Strip<'a, Message, Theme, Renderer> {
    geometry: TabStrip,
    offset: f32,
    dragged: Option<(usize, f32)>,
    /// Alto de las pestañas, apoyadas en el borde inferior.
    height: f32,
    slider: Color,
    tabs: Vec<Element<'a, Message, Theme, Renderer>>,
    on_scroll: Box<dyn Fn(f32) -> Message + 'a>,
    /// Botón izquierdo sobre una pestaña: índice y punto de la ventana. `None` si
    /// ahí solo queda el hueco de una que se ha ido.
    on_press: Box<dyn Fn(usize, Point) -> Option<Message> + 'a>,
}

#[derive(Default)]
struct State {
    /// Punto del deslizador por el que se ha agarrado.
    grab: Option<f32>,
    hovered: bool,
}

impl<Message, Theme, Renderer> Strip<'_, Message, Theme, Renderer> {
    fn over_slider(&self, bounds: Rectangle, cursor: mouse::Cursor) -> bool {
        self.geometry.thumb(self.offset).is_some()
            && cursor.is_over(Rectangle {
                height: SLIDER_HIT_HEIGHT,
                ..bounds
            })
    }

    /// El puntero tal como lo ven las pestañas: lo que queda recortado o bajo el
    /// deslizador no reacciona.
    fn tabs_cursor(
        &self,
        state: &State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Cursor {
        if state.grab.is_some() || !cursor.is_over(bounds) || self.over_slider(bounds, cursor) {
            mouse::Cursor::Unavailable
        } else {
            cursor
        }
    }

    /// Índices de las pestañas que se ven, sin la que se arrastra.
    fn visible(&self) -> impl Iterator<Item = usize> + '_ {
        let end = self.offset + self.geometry.viewport();
        let mut left = 0.0;
        self.geometry
            .widths
            .iter()
            .enumerate()
            .filter_map(move |(index, width)| {
                let right = left + width;
                let seen = right > self.offset && left < end;
                left = right + TAB_SPACING;
                seen.then_some(index)
            })
            .filter(|index| self.dragged.is_none_or(|(dragged, _)| dragged != *index))
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Strip<'_, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.tabs.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.tabs);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.geometry.viewport()), Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(
            Length::Fixed(self.geometry.viewport()),
            Length::Fill,
            Size::ZERO,
        );
        let children = self
            .tabs
            .iter_mut()
            .zip(&mut tree.children)
            .enumerate()
            .map(|(index, (element, tree))| {
                let left = match self.dragged {
                    Some((dragged, left)) if dragged == index => left,
                    _ => self.geometry.left(index),
                };
                let tab = Size::new(self.geometry.width(index), self.height);
                element
                    .as_widget_mut()
                    .layout(tree, renderer, &layout::Limits::new(Size::ZERO, tab))
                    .move_to(Point::new(left - self.offset, size.height - self.height))
            })
            .collect();
        layout::Node::with_children(size, children)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        for ((element, tree), layout) in self
            .tabs
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            element
                .as_widget_mut()
                .operate(tree, layout, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<State>();

        let hovered = self.over_slider(bounds, cursor);
        if hovered != state.hovered {
            state.hovered = hovered;
            shell.request_redraw();
        }

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if hovered => {
                if let Some(position) = cursor.position()
                    && let Some((left, width)) = self.geometry.thumb(self.offset)
                {
                    let x = position.x - bounds.x;
                    // Fuera del deslizador, este salta hasta el puntero.
                    let grab = if (left..=left + width).contains(&x) {
                        x - left
                    } else {
                        width / 2.0
                    };
                    state.grab = Some(grab);
                    shell.publish((self.on_scroll)(self.geometry.offset_for_thumb(x - grab)));
                    shell.capture_event();
                    return;
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(grab) = state.grab {
                    let x = position.x - bounds.x - grab;
                    shell.publish((self.on_scroll)(self.geometry.offset_for_thumb(x)));
                    shell.capture_event();
                    return;
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.grab.take().is_some() =>
            {
                shell.request_redraw();
                shell.capture_event();
                return;
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta })
                if cursor.is_over(bounds) && self.geometry.thumb(self.offset).is_some() =>
            {
                let (x, y) = match *delta {
                    ScrollDelta::Lines { x, y } => (x * WHEEL_STEP, y * WHEEL_STEP),
                    ScrollDelta::Pixels { x, y } => (x, y),
                };
                // En un panel táctil manda la dirección principal del gesto.
                let delta = if x.abs() > y.abs() { x } else { y };
                let offset = self.geometry.clamp(self.offset - delta);
                if offset != self.offset {
                    shell.publish((self.on_scroll)(offset));
                }
                // También al llegar al final: la rueda no pasa al terminal.
                shell.capture_event();
                return;
            }
            _ => {}
        }

        let tabs_cursor = self.tabs_cursor(state, bounds, cursor);
        for ((element, tree), layout) in self
            .tabs
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            element.as_widget_mut().update(
                tree,
                event,
                layout,
                tabs_cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }

        // Lo que no haya usado el `×` de la pestaña es un clic en ella.
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && !shell.is_event_captured()
            && let Some(position) = tabs_cursor.position()
            && let Some(index) = layout
                .children()
                .position(|tab| tab.bounds().contains(position))
        {
            if let Some(message) = (self.on_press)(index, position) {
                shell.publish(message);
            }
            shell.capture_event();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let state = tree.state.downcast_ref::<State>();
        let cursor = self.tabs_cursor(state, bounds, cursor);
        let draw_tab = |renderer: &mut Renderer, index: usize| {
            if let Some(element) = self.tabs.get(index)
                && let Some(tree) = tree.children.get(index)
                && let Some(layout) = layout.children().nth(index)
            {
                element
                    .as_widget()
                    .draw(tree, renderer, theme, style, layout, cursor, &clip);
            }
        };

        renderer.with_layer(clip, |renderer| {
            for index in self.visible() {
                draw_tab(renderer, index);
            }
        });
        if let Some((index, _)) = self.dragged {
            renderer.with_layer(clip, |renderer| draw_tab(renderer, index));
        }

        if let Some((left, width)) = self.geometry.thumb(self.offset) {
            let engaged = state.hovered || state.grab.is_some();
            let height = if engaged {
                SLIDER_HOVER_HEIGHT
            } else {
                SLIDER_HEIGHT
            };
            let alpha = if engaged { 0.85 } else { 0.45 };
            renderer.with_layer(clip, |renderer| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: bounds.x + left,
                            y: bounds.y,
                            width,
                            height,
                        },
                        border: Border {
                            radius: (height / 2.0).into(),
                            ..Border::default()
                        },
                        ..renderer::Quad::default()
                    },
                    Background::Color(self.slider.scale_alpha(alpha)),
                );
            });
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.grab.is_some() {
            return mouse::Interaction::Grabbing;
        }
        if self.over_slider(layout.bounds(), cursor) {
            return mouse::Interaction::Grab;
        }
        let cursor = self.tabs_cursor(state, layout.bounds(), cursor);
        self.tabs
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((element, tree), layout)| {
                element
                    .as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::clipboard;
    use iced::widget::Space;

    /// 10 pestañas de 99 px (100 con la separación) en 500 px: sobran 499.
    fn tabs(count: usize) -> TabStrip {
        TabStrip {
            start: 40.0,
            available: 500.0,
            tab_width: 99.0,
            widths: vec![99.0; count],
        }
    }

    #[test]
    fn si_caben_no_hay_nada_que_desplazar() {
        let strip = tabs(3);
        assert_eq!(strip.viewport(), 299.0);
        assert_eq!(strip.clamp(80.0), 0.0);
        assert_eq!(strip.thumb(0.0), None);
        assert_eq!(strip.auto_scroll(40.0, 0.0), 0.0);
        // Una ventana diminuta no da medidas negativas.
        let tiny = TabStrip {
            available: -20.0,
            ..tabs(10)
        };
        assert_eq!((tiny.viewport(), tiny.thumb(0.0)), (0.0, None));
    }

    #[test]
    fn mostrar_una_pestana_desplaza_lo_justo() {
        assert_eq!(tabs(10).max_offset(), 499.0);
        assert_eq!(tabs(10).reveal(2, 0.0), 0.0);
        assert_eq!(tabs(10).reveal(5, 0.0), 99.0);
        assert_eq!(tabs(10).reveal(9, 0.0), 499.0);
        assert_eq!(tabs(10).reveal(1, 499.0), 100.0);
    }

    #[test]
    fn puesto_de_una_pestana_arrastrada() {
        assert_eq!(tabs(10).slot(-30.0, 10), 0);
        assert_eq!(tabs(10).slot(149.0, 10), 1);
        assert_eq!(tabs(10).slot(151.0, 10), 2);
        assert_eq!(tabs(10).slot(5000.0, 10), 9);
        assert_eq!(tabs(10).clamp_dragged(-30.0, 100.0), 100.0);
        assert_eq!(tabs(10).clamp_dragged(900.0, 100.0), 501.0);
    }

    #[test]
    fn parte_visible_de_una_pestana() {
        assert_eq!(tabs(10).visible(0.0, 99.0, 0.0), Some((40.0, 139.0)));
        assert_eq!(tabs(10).visible(0.0, 99.0, 50.0), Some((40.0, 89.0)));
        assert_eq!(tabs(10).visible(0.0, 99.0, 200.0), None);
        assert_eq!(tabs(10).visible(900.0, 99.0, 0.0), None);
    }

    #[test]
    fn las_pestanas_a_medio_desplegar_ocupan_lo_que_se_ve() {
        let mut strip = tabs(6);
        // Cabe un hueco casi cerrado en la segunda y una a medio abrir al final.
        strip.widths[1] = 9.0;
        strip.widths[5] = 49.0;
        assert_eq!((strip.left(1), strip.left(2)), (100.0, 110.0));
        assert_eq!(strip.viewport(), 459.0);
        // La tira crece con la que se abre y el desplazamiento la sigue.
        strip.widths[5] = 99.0;
        assert_eq!(strip.max_offset(), 9.0);
        assert_eq!(strip.reveal(5, 0.0), 9.0);
    }

    #[test]
    fn el_deslizador_recorre_toda_la_tira() {
        let (left, width) = tabs(10).thumb(0.0).unwrap();
        assert_eq!(left, 0.0);
        let (left, _) = tabs(10).thumb(499.0).unwrap();
        assert!((left + width - 500.0).abs() < 0.01);
        assert!((tabs(10).offset_for_thumb(left) - 499.0).abs() < 0.01);
        assert_eq!(tabs(10).offset_for_thumb(-10.0), 0.0);
    }

    #[test]
    fn arrastrar_hasta_un_extremo_desplaza() {
        assert_eq!(tabs(10).auto_scroll(300.0, 100.0), 0.0);
        assert!(tabs(10).auto_scroll(535.0, 100.0) > 0.0);
        assert!(tabs(10).auto_scroll(45.0, 100.0) < 0.0);
        // En el tope ya no queda nada que mostrar.
        assert_eq!(tabs(10).auto_scroll(45.0, 0.0), 0.0);
        assert_eq!(tabs(10).auto_scroll(535.0, 499.0), 0.0);
    }

    #[derive(Debug, PartialEq)]
    enum Sent {
        Scroll(f32),
        Press(usize),
    }

    /// Envía eventos al widget, situado en el origen, y devuelve lo publicado.
    fn send(offset: f32, events: &[(mouse::Event, Point)]) -> Vec<Sent> {
        let elements = (0..10)
            .map(|_| Space::new().width(99).height(28).into())
            .collect();
        let mut element: Element<'_, Sent, (), ()> = strip(
            StripState {
                geometry: tabs(10),
                offset,
                dragged: None,
            },
            28.0,
            Color::WHITE,
            elements,
            Sent::Scroll,
            |index, _| Some(Sent::Press(index)),
        );
        let mut tree = Tree::new(&element);
        let limits = layout::Limits::new(Size::ZERO, Size::new(800.0, 32.0));
        let node = element.as_widget_mut().layout(&mut tree, &(), &limits);
        let mut sent = Vec::new();
        for (event, position) in events {
            element.as_widget_mut().update(
                &mut tree,
                &Event::Mouse(*event),
                Layout::new(&node),
                mouse::Cursor::Available(*position),
                &(),
                &mut clipboard::Null,
                &mut Shell::new(&mut sent),
                &Rectangle::with_size(Size::new(800.0, 32.0)),
            );
        }
        sent
    }

    fn wheel(y: f32) -> mouse::Event {
        mouse::Event::WheelScrolled {
            delta: ScrollDelta::Lines { x: 0.0, y },
        }
    }

    const PRESS: mouse::Event = mouse::Event::ButtonPressed(mouse::Button::Left);
    const RELEASE: mouse::Event = mouse::Event::ButtonReleased(mouse::Button::Left);

    #[test]
    fn la_rueda_desplaza_en_los_dos_sentidos() {
        let over = Point::new(100.0, 20.0);
        assert_eq!(send(100.0, &[(wheel(-1.0), over)]), [Sent::Scroll(180.0)]);
        assert_eq!(send(100.0, &[(wheel(1.0), over)]), [Sent::Scroll(20.0)]);
        assert_eq!(send(0.0, &[(wheel(1.0), over)]), []);
        assert_eq!(send(100.0, &[(wheel(1.0), Point::new(600.0, 20.0))]), []);
    }

    #[test]
    fn el_clic_cae_en_la_pestana_que_se_ve() {
        let over = Point::new(10.0, 20.0);
        assert_eq!(send(0.0, &[(PRESS, over)]), [Sent::Press(0)]);
        assert_eq!(send(300.0, &[(PRESS, over)]), [Sent::Press(3)]);
        // Fuera de la parte visible no hay pestañas.
        assert_eq!(send(0.0, &[(PRESS, Point::new(610.0, 20.0))]), []);
    }

    #[test]
    fn el_deslizador_se_arrastra_hasta_soltarlo() {
        let moved = |x: f32, y: f32| {
            let position = Point::new(x, y);
            (mouse::Event::CursorMoved { position }, position)
        };
        let sent = send(
            0.0,
            &[
                (PRESS, Point::new(10.0, 2.0)),
                // Sigue agarrado aunque el puntero baje de la barra.
                moved(2000.0, 90.0),
                (RELEASE, Point::new(2000.0, 90.0)),
                moved(10.0, 2.0),
            ],
        );
        assert_eq!(sent, [Sent::Scroll(0.0), Sent::Scroll(499.0)]);
    }
}
