//! Widget que enseña su contenido a través de un hueco de otro ancho: el
//! contenido se coloca siempre con su ancho final y el hueco lo recorta. Es la
//! base de las animaciones de pestañas y paneles (`motion.rs`): nada se
//! recoloca en cada frame y el terminal cambia de tamaño una sola vez.

use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Fill, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

/// Ancho con el que se coloca el contenido.
#[derive(Debug, Clone, Copy)]
pub enum Inner {
    Fixed(f32),
    /// El del hueco más esta diferencia.
    Offset(f32),
}

/// Borde del hueco al que va pegado el contenido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Right,
}

pub struct Reveal<'a, Message> {
    content: Element<'a, Message>,
    width: Length,
    inner: Inner,
    anchor: Anchor,
    interactive: bool,
}

/// `width` es el ancho del hueco; el alto es todo el disponible.
pub fn reveal<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    width: impl Into<Length>,
    inner: Inner,
    anchor: Anchor,
) -> Reveal<'a, Message> {
    Reveal {
        content: content.into(),
        width: width.into(),
        inner,
        anchor,
        interactive: true,
    }
}

impl<Message> Reveal<'_, Message> {
    /// Sin interacción, el contenido (que se está yendo) no recibe eventos.
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }
}

/// ¿Sobresale el contenido del hueco?
fn overflows(layout: Layout<'_>) -> bool {
    layout
        .children()
        .next()
        .is_some_and(|child| child.bounds().width > layout.bounds().width + 0.5)
}

/// El puntero no existe para lo que queda recortado.
fn clip_cursor(layout: Layout<'_>, cursor: mouse::Cursor) -> mouse::Cursor {
    if overflows(layout) && !cursor.is_over(layout.bounds()) {
        mouse::Cursor::Unavailable
    } else {
        cursor
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Reveal<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.width(self.width).height(Fill).max();
        let width = match self.inner {
            Inner::Fixed(width) => width,
            Inner::Offset(offset) => (size.width + offset).max(0.0),
        };
        let child = self.content.as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, size.height)),
        );
        let x = match self.anchor {
            Anchor::Left => 0.0,
            Anchor::Right => size.width - width,
        };
        layout::Node::with_children(size, vec![child.move_to(Point::new(x, 0.0))])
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
        let Some(content) = layout.children().next() else {
            return;
        };
        let cursor = if self.interactive {
            clip_cursor(layout, cursor)
        } else {
            mouse::Cursor::Unavailable
        };
        let draw = |renderer: &mut Renderer, viewport: &Rectangle| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                content,
                cursor,
                viewport,
            );
        };
        // En reposo no hace falta una capa más.
        if !overflows(layout) {
            draw(renderer, viewport);
        } else if let Some(clip) = layout.bounds().intersection(viewport) {
            use iced::advanced::Renderer as _;
            renderer.with_layer(clip, |renderer| draw(renderer, &clip));
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(content) = layout.children().next().filter(|_| self.interactive) {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                content,
                renderer,
                operation,
            );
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
        if let Some(content) = layout.children().next().filter(|_| self.interactive) {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                content,
                clip_cursor(layout, cursor),
                renderer,
                clipboard,
                shell,
                viewport,
            );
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
        match layout.children().next().filter(|_| self.interactive) {
            Some(content) => self.content.as_widget().mouse_interaction(
                &tree.children[0],
                content,
                clip_cursor(layout, cursor),
                viewport,
                renderer,
            ),
            None => mouse::Interaction::default(),
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let content = layout.children().next().filter(|_| self.interactive)?;
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            content,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<Reveal<'a, Message>> for Element<'a, Message> {
    fn from(reveal: Reveal<'a, Message>) -> Self {
        Element::new(reveal)
    }
}
