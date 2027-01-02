//! Dibuja los paneles de una pestaña (`panes.rs`).
//!
//! Con un solo panel, el terminal ocupa todo, como siempre. Con varios, cada uno
//! es una tarjeta redondeada con cabecera (título y botones, estos solo en la
//! que tiene el foco). El widget [`Panes`] las coloca y atiende a lo que no es
//! del terminal: dar el foco con un clic, arrastrar la cabecera, la rueda sobre
//! un panel sin foco y los huecos entre paneles.
//!
//! Un panel nuevo aparece con el efecto elegido (`pane_motion.rs`) y los demás le
//! dejan sitio: [`Panes::track`] compara lo que hay con lo que había.
//!
//! Mientras se arrastra un hueco, los terminales conservan su tamaño y se
//! recortan: la shell recibe un solo cambio, al soltar.

use std::time::{Duration, Instant};

use iced::advanced::mouse::{Click, click};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, overlay};
use iced::mouse::{self, ScrollDelta};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Program, Stroke};
use iced::widget::text::Wrapping;
use iced::widget::{Space, button, container, row, text};
use iced::{
    Alignment, Background, Border, Color, Element, Event, Fill, Length, Padding, Point, Rectangle,
    Renderer, Size, Theme, Vector, window,
};

use crate::app::Message;
use crate::config::{ColorScheme, Rgb};
use crate::pane_motion::{CardFrame, PaneEffect, settle};
use crate::panes::{Axis, Divider, GAP, PaneLayout, Side};
use crate::session::SessionId;
use crate::sidebar::BASE_TEXT_SIZE;
use crate::terminal_view::color;
use crate::workspace::TabId;

const RADIUS: f32 = 10.0;
const BORDER: f32 = 1.0;
/// Alto de la cabecera con el texto de la interfaz a su tamaño base.
const HEADER_HEIGHT: f32 = 28.0;
/// Cuánto sobresale del hueco la zona en la que se puede coger.
const GRAB: f32 = 2.0;
const ICON: f32 = 10.0;
/// Opacidad del velo de los paneles sin foco.
const DIM: f32 = 0.25;
/// Opacidad del resalte de la zona en la que caerá lo que se arrastra.
const DROP: f32 = 0.3;

/// Lo que se puede hacer con los paneles de la pestaña activa.
#[derive(Debug, Clone, Copy)]
pub enum PaneAction {
    Focus(SessionId),
    /// Rueda sobre un panel.
    Scrolled(SessionId, ScrollDelta),
    /// Botón izquierdo sobre la cabecera, en un punto de la ventana.
    Pressed(SessionId, Point),
    /// Nuevo reparto de una división.
    Ratio(usize, f32),
    /// Se soltó un hueco: los terminales toman ya su tamaño.
    ResizeEnd,
    Balance,
    Split(SessionId, Side),
    Zoom(SessionId),
    Close(SessionId),
}

/// Un panel a la vista.
pub struct PaneContent<'a> {
    pub id: SessionId,
    pub title: String,
    /// El terminal, con su margen.
    pub terminal: Element<'a, Message>,
}

fn header_height(text_size: f32) -> f32 {
    (HEADER_HEIGHT * text_size / BASE_TEXT_SIZE).round()
}

/// Sitio del terminal, con su margen, en una tarjeta.
fn body(card: Rectangle, header_height: f32) -> Rectangle {
    Rectangle {
        x: card.x + BORDER,
        y: card.y + header_height,
        width: (card.width - 2.0 * BORDER).max(0.0),
        height: (card.height - header_height - BORDER).max(0.0),
    }
}

pub fn body_size(card: Size, text_size: f32) -> Size {
    body(Rectangle::with_size(card), header_height(text_size)).size()
}

/// Aspecto de los paneles y efecto con el que aparecen.
pub struct PaneStyle<'a> {
    pub scheme: &'a ColorScheme,
    pub text_size: f32,
    /// Hueco alrededor de todos los paneles.
    pub inset: Padding,
    pub effect: PaneEffect,
    pub duration: Duration,
    /// Intensidad del efecto (1 = 100 %).
    pub strength: f32,
    /// Al cambiar, el panel con foco repite el efecto.
    pub preview: u64,
}

/// `panes` son los de `layout.rects`, en el mismo orden. `drop` es la zona en la
/// que caería lo que se arrastra.
pub fn view<'a>(
    window: window::Id,
    tab: Option<TabId>,
    layout: &'a PaneLayout<SessionId>,
    panes: Vec<PaneContent<'a>>,
    drop: Option<(SessionId, Side)>,
    style: PaneStyle<'_>,
) -> Element<'a, Message> {
    let PaneStyle {
        scheme, text_size, ..
    } = style;
    let mut ids = Vec::new();
    let mut children = Vec::new();
    for pane in panes {
        ids.push(pane.id);
        children.push(if layout.is_single() {
            Space::new().into()
        } else {
            header(
                window,
                pane.id,
                pane.title,
                pane.id == layout.focus(),
                layout.is_zoomed(),
                scheme,
                text_size,
            )
        });
        children.push(pane.terminal);
    }
    Element::new(Panes {
        window,
        tab,
        inset: style.inset,
        effect: style.effect,
        duration: style.duration,
        strength: style.strength,
        preview: style.preview,
        layout,
        ids,
        children,
        drop,
        background: color(scheme.background),
        border: color(scheme.background.mix(scheme.foreground, 0.16)),
        accent: color(scheme.normal[4]),
        header_height: if layout.is_single() {
            0.0
        } else {
            header_height(text_size)
        },
    })
}

fn header<'a>(
    window: window::Id,
    id: SessionId,
    title: String,
    focused: bool,
    zoomed: bool,
    scheme: &ColorScheme,
    text_size: f32,
) -> Element<'a, Message> {
    let text_color = if focused {
        scheme.foreground
    } else {
        scheme.foreground.mix(scheme.background, 0.35)
    };
    let title = container(
        text(title)
            .size(text_size)
            .color(color(text_color))
            .wrapping(Wrapping::None),
    )
    .width(Fill)
    .clip(true);
    let mut content = row![title].spacing(2).align_y(Alignment::Center);
    if focused {
        let icon_color = scheme.foreground.mix(scheme.background, 0.3);
        let hover = color(scheme.foreground).scale_alpha(0.14);
        let scale = text_size / BASE_TEXT_SIZE;
        let zoom = if zoomed { Icon::Restore } else { Icon::Zoom };
        let buttons = [
            (Icon::SplitRight, PaneAction::Split(id, Side::Right)),
            (Icon::SplitDown, PaneAction::Split(id, Side::Down)),
            (zoom, PaneAction::Zoom(id)),
            (Icon::Close, PaneAction::Close(id)),
        ];
        for (icon, action) in buttons {
            let icon = Canvas::new(HeaderIcon {
                icon,
                color: icon_color,
            })
            .width(ICON * scale)
            .height(ICON * scale);
            content = content.push(
                button(icon)
                    .padding(5)
                    .on_press(Message::Pane(window, action))
                    .style(move |_theme, status| button::Style {
                        background: matches!(
                            status,
                            button::Status::Hovered | button::Status::Pressed
                        )
                        .then_some(Background::Color(hover)),
                        border: iced::border::rounded(4),
                        ..button::Style::default()
                    }),
            );
        }
    }
    container(content)
        .width(Fill)
        .height(Fill)
        .padding([0, 8])
        .align_y(Alignment::Center)
        .into()
}

#[derive(Debug, Clone, Copy)]
enum Icon {
    SplitRight,
    SplitDown,
    Zoom,
    Restore,
    Close,
}

struct HeaderIcon {
    icon: Icon,
    color: Rgb,
}

impl<M> Program<M> for HeaderIcon {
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
        let (start, end) = (line / 2.0, bounds.width - line / 2.0);
        let middle = bounds.width / 2.0;
        let path = Path::new(|path| {
            let mut segment = |points: &[(f32, f32)]| {
                for (index, (x, y)) in points.iter().enumerate() {
                    let point = Point::new(*x, *y);
                    if index == 0 {
                        path.move_to(point);
                    } else {
                        path.line_to(point);
                    }
                }
            };
            let square = [
                (start, start),
                (end, start),
                (end, end),
                (start, end),
                (start, start),
            ];
            // Mitad de la diagonal: las puntas de flecha de maximizar.
            let arm = bounds.width * 0.38;
            match self.icon {
                Icon::SplitRight => {
                    segment(&square);
                    segment(&[(middle, start), (middle, end)]);
                }
                Icon::SplitDown => {
                    segment(&square);
                    segment(&[(start, middle), (end, middle)]);
                }
                Icon::Zoom => {
                    segment(&[(end - arm, start), (end, start), (end, start + arm)]);
                    segment(&[(start, end - arm), (start, end), (start + arm, end)]);
                    segment(&[(start, end), (end, start)]);
                }
                Icon::Restore => {
                    let (low, high) = (middle - 1.0, middle + 1.0);
                    segment(&[(high, low - arm), (high, low), (high + arm, low)]);
                    segment(&[(low - arm, high), (low, high), (low, high + arm)]);
                    segment(&[(high, low), (end, start)]);
                    segment(&[(low, high), (start, end)]);
                }
                Icon::Close => {
                    segment(&[(start, start), (end, end)]);
                    segment(&[(end, start), (start, end)]);
                }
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

struct Panes<'a> {
    window: window::Id,
    tab: Option<TabId>,
    inset: Padding,
    effect: PaneEffect,
    duration: Duration,
    strength: f32,
    preview: u64,
    layout: &'a PaneLayout<SessionId>,
    ids: Vec<SessionId>,
    /// Cabecera y terminal de cada panel, seguidos.
    children: Vec<Element<'a, Message>>,
    drop: Option<(SessionId, Side)>,
    background: Color,
    border: Color,
    accent: Color,
    header_height: f32,
}

#[derive(Default)]
struct PanesState {
    /// Hueco que se arrastra y distancia del puntero a su centro.
    dragging: Option<(usize, Vector)>,
    last_click: Option<Click>,
    /// Posición del último movimiento recibido. `iced` procesa los eventos por
    /// lotes con la posición final del puntero: si se pulsa y se arrastra
    /// deprisa, la de la pulsación es esta.
    cursor: Option<Point>,
    /// Tamaño de cada terminal antes de empezar a arrastrar.
    sizes: Vec<(SessionId, Size)>,
    /// Lo último que se colocó, para saber qué ha cambiado.
    seen: Option<Seen>,
    motion: Option<Motion>,
    /// Tarjeta de cada panel en este frame, respecto a la esquina del widget.
    frames: Vec<CardFrame>,
}

struct Seen {
    tab: Option<TabId>,
    size: Size,
    preview: u64,
    /// Todos los paneles de la pestaña, también los que tapa uno maximizado.
    panes: Vec<SessionId>,
    cards: Vec<(SessionId, Rectangle)>,
}

/// Paneles que se están colocando.
struct Motion {
    start: Instant,
    /// De dónde sale cada panel que ya estaba a la vista.
    from: Vec<(SessionId, Rectangle)>,
    /// Paneles nuevos y el lado del vecino en el que aparecen.
    new: Vec<(SessionId, Side)>,
}

/// Lleva los bordes a píxeles enteros.
fn round(rect: Rectangle) -> Rectangle {
    let (x, y) = (rect.x.round(), rect.y.round());
    Rectangle {
        x,
        y,
        width: (rect.x + rect.width).round() - x,
        height: (rect.y + rect.height).round() - y,
    }
}

/// Lado de un panel en el que ha aparecido otro dentro de su antiguo sitio.
fn side_of(new: Rectangle, cards: &[(SessionId, Rectangle)]) -> Side {
    let center = new.center();
    let Some((_, old)) = cards.iter().find(|(_, card)| card.contains(center)) else {
        return Side::Right;
    };
    let offset = center - old.center();
    if offset.x.abs() >= offset.y.abs() {
        if offset.x < 0.0 {
            Side::Left
        } else {
            Side::Right
        }
    } else if offset.y < 0.0 {
        Side::Up
    } else {
        Side::Down
    }
}

impl Panes<'_> {
    fn publish(&self, shell: &mut Shell<'_, Message>, action: PaneAction) {
        shell.publish(Message::Pane(self.window, action));
    }

    /// Parte del widget que ocupan los paneles.
    fn area(&self, bounds: Rectangle) -> Rectangle {
        bounds.shrink(self.inset)
    }

    /// Compara los paneles con los de la última vez y pone en marcha el efecto si
    /// han cambiado en la misma pestaña y sin que lo hiciera la ventana.
    fn track(&self, state: &mut PanesState, size: Size, cards: &[(SessionId, Rectangle)]) {
        let now = Instant::now();
        let animated =
            self.effect != PaneEffect::None && !self.layout.is_single() && state.dragging.is_none();
        match state.seen.take() {
            Some(seen) if animated && seen.tab == self.tab && seen.size == size => {
                let preview = seen.preview != self.preview;
                if preview || seen.cards != cards {
                    // Un cambio a medias de otro continúa desde donde se ve.
                    let shown = |index: usize| state.frames.get(index).map(|frame| frame.rect);
                    let from = seen
                        .cards
                        .iter()
                        .enumerate()
                        .map(|(index, (id, card))| (*id, shown(index).unwrap_or(*card)))
                        .collect();
                    let is_new = |id: SessionId| {
                        !seen.panes.contains(&id) || (preview && id == self.layout.focus())
                    };
                    let new = cards
                        .iter()
                        .filter(|(id, _)| is_new(*id))
                        .map(|(id, card)| (*id, side_of(*card, &seen.cards)))
                        .collect();
                    state.motion = Some(Motion {
                        start: now,
                        from,
                        new,
                    });
                }
            }
            _ => state.motion = None,
        }
        state.seen = Some(Seen {
            tab: self.tab,
            size,
            preview: self.preview,
            panes: self.layout.panes(),
            cards: cards.to_vec(),
        });

        let progress = state.motion.as_ref().map_or(1.0, |motion| {
            let elapsed = now.saturating_duration_since(motion.start).as_secs_f32();
            elapsed / self.duration.as_secs_f32().max(0.001)
        });
        if progress >= 1.0 {
            state.motion = None;
        }
        state.frames = cards
            .iter()
            .map(|(id, card)| {
                let Some(motion) = &state.motion else {
                    return CardFrame::still(*card);
                };
                // A medio píxel, los bordes tiemblan y dejan restos.
                let snap = |frame: CardFrame| CardFrame {
                    rect: round(frame.rect),
                    ..frame
                };
                if let Some((_, side)) = motion.new.iter().find(|(new, _)| new == id) {
                    return snap(self.effect.appear(*card, *side, self.strength, progress));
                }
                let from = motion.from.iter().find(|(old, _)| old == id);
                snap(CardFrame::still(
                    from.map_or(*card, |(_, from)| settle(*from, *card, progress)),
                ))
            })
            .collect();
    }

    fn divider_at(&self, bounds: Rectangle, point: Point) -> Option<Divider> {
        let bounds = self.area(bounds);
        let point = point - Vector::new(bounds.x, bounds.y);
        self.layout
            .dividers(bounds.size())
            .into_iter()
            .find(|divider| divider.bounds.expand(GRAB).contains(point))
    }

    /// Panel y su tarjeta, en coordenadas de la ventana.
    fn cards(&self, bounds: Rectangle) -> Vec<(SessionId, Rectangle)> {
        let bounds = self.area(bounds);
        let offset = Vector::new(bounds.x, bounds.y);
        self.layout
            .rects(bounds.size())
            .into_iter()
            .map(|(id, rect)| (id, rect + offset))
            .collect()
    }

    /// Hueco de la tarjeta que queda para el terminal.
    fn body(&self, card: Rectangle) -> Rectangle {
        if self.layout.is_single() {
            card
        } else {
            body(card, self.header_height)
        }
    }
}

/// Rectángulo de un color por encima de lo ya dibujado, recortado a `clip`.
fn cover(
    renderer: &mut Renderer,
    clip: Option<Rectangle>,
    bounds: Rectangle,
    radius: f32,
    fill: Color,
) {
    if let Some(clip) = clip {
        renderer.with_layer(clip, |renderer| {
            renderer.fill_quad(
                Quad {
                    bounds,
                    border: iced::border::rounded(radius),
                    ..Quad::default()
                },
                fill,
            );
        });
    }
}

impl Widget<Message, Theme, Renderer> for Panes<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<PanesState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(PanesState::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.max();
        let cards = self.cards(Rectangle::with_size(size));
        let state = tree.state.downcast_mut::<PanesState>();
        self.track(state, size, &cards);
        let bodies: Vec<Rectangle> = cards.iter().map(|(_, card)| self.body(*card)).collect();
        if state.dragging.is_none() {
            state.sizes = self
                .ids
                .iter()
                .copied()
                .zip(bodies.iter().map(Rectangle::size))
                .collect();
        }
        let mut nodes = Vec::with_capacity(self.children.len());
        for (index, pair) in self.children.chunks_mut(2).enumerate() {
            let (Some((id, card)), Some(body)) = (cards.get(index), bodies.get(index)) else {
                break;
            };
            let held = state.sizes.iter().find(|(held, _)| held == id);
            let body_size = held.map_or(body.size(), |(_, size)| *size);
            let header_size = Size::new(card.width, self.header_height);
            // Cada panel se coloca con su tamaño final, en la tarjeta tal como
            // está en este frame.
            let shown = state.frames.get(index).map_or(*card, |frame| frame.rect);
            let moved = shown.position() - card.position();
            let places = [
                (card.position() + moved, header_size),
                (body.position() + moved, body_size),
            ];
            for (slot, (child, (position, size))) in pair.iter_mut().zip(places).enumerate() {
                let node = child.as_widget_mut().layout(
                    &mut tree.children[index * 2 + slot],
                    renderer,
                    &layout::Limits::new(Size::ZERO, size),
                );
                nodes.push(node.move_to(position));
            }
        }
        layout::Node::with_children(size, nodes)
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
        let state = tree.state.downcast_ref::<PanesState>();
        let bounds = layout.bounds();
        let cards = self.cards(bounds);
        let layouts: Vec<Layout<'_>> = layout.children().collect();
        let child = |renderer: &mut Renderer, slot: usize, viewport: &Rectangle| {
            if let (Some(child), Some(layout)) = (self.children.get(slot), layouts.get(slot)) {
                child.as_widget().draw(
                    &tree.children[slot],
                    renderer,
                    theme,
                    style,
                    *layout,
                    cursor,
                    viewport,
                );
            }
        };
        let single = self.layout.is_single();
        if single {
            child(renderer, 1, viewport);
        } else {
            let is_new = |id: SessionId| {
                let motion = state.motion.as_ref();
                motion.is_some_and(|motion| motion.new.iter().any(|(new, _)| *new == id))
            };
            let offset = Vector::new(bounds.x, bounds.y);
            let moving = state.motion.is_some();
            let mut order: Vec<usize> = (0..cards.len().min(state.frames.len())).collect();
            // Mientras se mueven se pueden pisar: encima, el nuevo y el del foco.
            order.sort_by_key(|index| {
                let id = cards[*index].0;
                (is_new(id), id == self.layout.focus())
            });
            for index in order {
                let id = cards[index].0;
                let focused = id == self.layout.focus();
                let frame = state.frames[index];
                let card = frame.rect + offset;
                let window = if is_new(id) && self.effect.comes_from_outside() {
                    bounds.intersection(viewport)
                } else {
                    Some(*viewport)
                };
                let Some(window) = window else {
                    continue;
                };
                let border = if focused { self.accent } else { self.border };
                let quad = Quad {
                    bounds: card,
                    border: Border {
                        color: border.scale_alpha(frame.alpha),
                        width: BORDER,
                        radius: RADIUS.into(),
                    },
                    ..Quad::default()
                };
                let fill = self.background.scale_alpha(frame.alpha);
                if !moving {
                    renderer.fill_quad(quad, fill);
                } else if let Some(clip) = card.expand(1.0).intersection(&window) {
                    // En su propia capa, para tapar a los que tiene debajo.
                    renderer.with_layer(clip, |renderer| renderer.fill_quad(quad, fill));
                }
                let inside = card.shrink(BORDER);
                let clip = inside.intersection(&window);
                let body = self.body(card).intersection(&window);
                if frame.content > 0.0 {
                    if moving || state.dragging.is_some() {
                        // El contenido tiene su tamaño final y se recorta.
                        for (slot, clip) in [(0, clip), (1, body)] {
                            if let Some(clip) = clip {
                                renderer.with_layer(clip, |renderer| {
                                    child(renderer, index * 2 + slot, &clip);
                                });
                            }
                        }
                    } else {
                        child(renderer, index * 2, &window);
                        if let Some(body) = body {
                            child(renderer, index * 2 + 1, &body);
                        }
                    }
                    if frame.content < 1.0 {
                        let veil = self.background.scale_alpha(1.0 - frame.content);
                        cover(renderer, clip, inside, RADIUS - BORDER, veil);
                    }
                }
                if !focused {
                    let dim = self.background.scale_alpha(DIM * frame.alpha);
                    cover(renderer, clip, inside, RADIUS - BORDER, dim);
                }
            }
        }
        if let Some((target, side)) = self.drop
            && let Some((_, card)) = cards.iter().find(|(id, _)| *id == target)
        {
            let area = side.half(if single { card.shrink(GAP) } else { *card });
            let fill = self.accent.scale_alpha(DROP);
            cover(renderer, area.intersection(viewport), area, RADIUS, fill);
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        for ((child, tree), layout) in self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            child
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
        let area = self.area(bounds);
        let state = tree.state.downcast_mut::<PanesState>();
        if let Event::Window(window::Event::RedrawRequested(_)) = event
            && state.motion.is_some()
        {
            shell.invalidate_layout();
            shell.request_redraw();
        }
        let pressed = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        );
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            state.cursor = Some(*position);
        }
        // Sin posición, el puntero está sobre algo que tapa los paneles.
        let position = cursor
            .position()
            .map(|now| state.cursor.unwrap_or(now))
            .filter(|point| bounds.contains(*point));

        if pressed
            && let Some(point) = position
            && let Some(divider) = self.divider_at(bounds, point)
        {
            shell.capture_event();
            let click = Click::new(point, mouse::Button::Left, state.last_click);
            state.last_click = Some(click);
            if click.kind() == click::Kind::Double {
                self.publish(shell, PaneAction::Balance);
            } else {
                let center = divider.bounds.center() + Vector::new(area.x, area.y);
                state.dragging = Some((divider.index, point - center));
            }
            return;
        }
        if let Some((index, grab)) = state.dragging {
            match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    let point = *position - grab - Vector::new(area.x, area.y);
                    let dividers = self.layout.dividers(area.size());
                    if let Some(divider) = dividers.iter().find(|d| d.index == index) {
                        let ratio = divider.ratio_at(point);
                        self.publish(shell, PaneAction::Ratio(index, ratio));
                    }
                    shell.capture_event();
                    return;
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    state.dragging = None;
                    shell.invalidate_layout();
                    self.publish(shell, PaneAction::ResizeEnd);
                    shell.capture_event();
                    return;
                }
                _ => {}
            }
        }

        let under = position.and_then(|point| {
            self.cards(bounds)
                .into_iter()
                .find(|(_, card)| card.contains(point))
                .map(|(id, card)| (id, card, point))
        });
        if pressed
            && let Some((id, ..)) = under
            && id != self.layout.focus()
        {
            self.publish(shell, PaneAction::Focus(id));
        }

        for ((child, tree), layout) in self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            child.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }

        if shell.is_event_captured() {
            return;
        }
        let Some((id, card, point)) = under else {
            return;
        };
        match event {
            _ if pressed && point.y < card.y + self.header_height => {
                self.publish(shell, PaneAction::Pressed(id, point));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                self.publish(shell, PaneAction::Scrolled(id, *delta));
                shell.capture_event();
            }
            _ => {}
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
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<PanesState>();
        let divider = match state.dragging {
            Some((index, _)) => self
                .layout
                .dividers(self.area(bounds).size())
                .into_iter()
                .find(|divider| divider.index == index),
            None => cursor
                .position_over(bounds)
                .and_then(|point| self.divider_at(bounds, point)),
        };
        if let Some(divider) = divider {
            return match divider.axis {
                Axis::Horizontal => mouse::Interaction::ResizingHorizontally,
                Axis::Vertical => mouse::Interaction::ResizingVertically,
            };
        }
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((child, tree), layout)| {
                child
                    .as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
