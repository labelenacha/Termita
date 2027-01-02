//! Paneles de una pestaña (Hito 6), lógica pura: un árbol de divisiones cuyas
//! hojas son sesiones, el panel con foco y si está maximizado.
//!
//! [`PaneLayout::rects`] y [`PaneLayout::dividers`] dan la geometría: la usan
//! tanto el widget que los dibuja (`pane_view.rs`) como la app, para saber
//! sobre qué panel se suelta algo. Mover un panel solo mueve su identificador.

use iced::{Point, Rectangle, Size};

/// Hueco entre paneles, y alrededor de ellos cuando hay varios.
pub const GAP: f32 = 7.0;
/// Parte mínima de una división que conserva cada lado.
const MIN_RATIO: f32 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Un panel junto a otro.
    Horizontal,
    /// Un panel sobre otro.
    Vertical,
}

/// Lado de un panel: dónde se añade otro o hacia dónde se mueve el foco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

impl Side {
    fn axis(self) -> Axis {
        match self {
            Side::Left | Side::Right => Axis::Horizontal,
            Side::Up | Side::Down => Axis::Vertical,
        }
    }

    fn is_before(self) -> bool {
        matches!(self, Side::Left | Side::Up)
    }

    /// Lado de `bounds` más cercano a un punto, en proporción a su tamaño.
    pub fn nearest(point: Point, bounds: Rectangle) -> Self {
        let x = (point.x - bounds.x) / bounds.width.max(1.0);
        let y = (point.y - bounds.y) / bounds.height.max(1.0);
        [
            (x, Side::Left),
            (1.0 - x, Side::Right),
            (y, Side::Up),
            (1.0 - y, Side::Down),
        ]
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Side::Right, |(_, side)| side)
    }

    /// Mitad de `bounds` que queda a este lado.
    pub fn half(self, bounds: Rectangle) -> Rectangle {
        let (first, second) = halves(bounds, self.axis(), 0.5, 0.0);
        if self.is_before() { first } else { second }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Node<T> {
    Leaf(T),
    Split {
        axis: Axis,
        /// Parte del espacio que ocupa el primero, de 0 a 1.
        ratio: f32,
        first: Box<Node<T>>,
        second: Box<Node<T>>,
    },
}

/// Hueco que se puede arrastrar entre los dos lados de una división.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Divider {
    /// Número de la división, para [`PaneLayout::set_ratio`].
    pub index: usize,
    pub axis: Axis,
    /// El hueco.
    pub bounds: Rectangle,
    /// Todo el espacio que reparte la división.
    pub area: Rectangle,
}

impl Divider {
    /// Reparto que deja el centro del hueco en un punto.
    pub fn ratio_at(&self, point: Point) -> f32 {
        let (position, length) = match self.axis {
            Axis::Horizontal => (point.x - self.area.x, self.area.width),
            Axis::Vertical => (point.y - self.area.y, self.area.height),
        };
        (position - GAP / 2.0) / (length - GAP).max(1.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PaneLayout<T> {
    root: Node<T>,
    focus: T,
    zoomed: bool,
}

/// Reparte un rectángulo en dos, con un hueco en medio.
fn halves(area: Rectangle, axis: Axis, ratio: f32, gap: f32) -> (Rectangle, Rectangle) {
    let split = |length: f32| {
        let free = (length - gap).max(0.0);
        let first = (free * ratio).round();
        (first, free - first)
    };
    match axis {
        Axis::Horizontal => {
            let (first, second) = split(area.width);
            (
                Rectangle {
                    width: first,
                    ..area
                },
                Rectangle {
                    x: area.x + first + gap,
                    width: second,
                    ..area
                },
            )
        }
        Axis::Vertical => {
            let (first, second) = split(area.height);
            (
                Rectangle {
                    height: first,
                    ..area
                },
                Rectangle {
                    y: area.y + first + gap,
                    height: second,
                    ..area
                },
            )
        }
    }
}

impl<T: Copy + PartialEq> Node<T> {
    fn first_leaf(&self) -> T {
        match self {
            Node::Leaf(id) => *id,
            Node::Split { first, .. } => first.first_leaf(),
        }
    }

    fn leaves(&self, out: &mut Vec<T>) {
        match self {
            Node::Leaf(id) => out.push(*id),
            Node::Split { first, second, .. } => {
                first.leaves(out);
                second.leaves(out);
            }
        }
    }

    /// Pone `node` junto a la hoja `target`. Lo devuelve si no la encuentra.
    fn insert(&mut self, target: T, side: Side, node: Node<T>) -> Option<Node<T>> {
        match self {
            Node::Leaf(id) if *id == target => {
                let old = Box::new(Node::Leaf(target));
                let new = Box::new(node);
                let (first, second) = if side.is_before() {
                    (new, old)
                } else {
                    (old, new)
                };
                *self = Node::Split {
                    axis: side.axis(),
                    ratio: 0.5,
                    first,
                    second,
                };
                None
            }
            Node::Leaf(_) => Some(node),
            Node::Split { first, second, .. } => {
                let node = first.insert(target, side, node)?;
                second.insert(target, side, node)
            }
        }
    }

    /// Quita una hoja que no sea la raíz. Devuelve la hoja vecina que ocupa su
    /// sitio.
    fn remove(&mut self, id: T) -> Option<T> {
        let Node::Split { first, second, .. } = self else {
            return None;
        };
        let rest = if **first == Node::Leaf(id) {
            second
        } else if **second == Node::Leaf(id) {
            first
        } else {
            return first.remove(id).or_else(|| second.remove(id));
        };
        let heir = rest.first_leaf();
        *self = std::mem::replace(rest, Node::Leaf(id));
        Some(heir)
    }

    /// Recorre hojas y divisiones con el espacio que les toca.
    fn place(
        &self,
        area: Rectangle,
        next: &mut usize,
        panes: &mut Vec<(T, Rectangle)>,
        dividers: &mut Vec<Divider>,
    ) {
        match self {
            Node::Leaf(id) => panes.push((*id, area)),
            Node::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let (a, b) = halves(area, *axis, *ratio, GAP);
                let bounds = match axis {
                    Axis::Horizontal => Rectangle {
                        x: a.x + a.width,
                        width: GAP,
                        ..area
                    },
                    Axis::Vertical => Rectangle {
                        y: a.y + a.height,
                        height: GAP,
                        ..area
                    },
                };
                dividers.push(Divider {
                    index: *next,
                    axis: *axis,
                    bounds,
                    area,
                });
                *next += 1;
                first.place(a, next, panes, dividers);
                second.place(b, next, panes, dividers);
            }
        }
    }

    fn ratio_mut(&mut self, index: usize, next: &mut usize) -> Option<&mut f32> {
        let Node::Split {
            ratio,
            first,
            second,
            ..
        } = self
        else {
            return None;
        };
        if *next == index {
            return Some(ratio);
        }
        *next += 1;
        if let Some(found) = first.ratio_mut(index, next) {
            return Some(found);
        }
        second.ratio_mut(index, next)
    }

    /// Cuántos paneles hay en fila a lo largo de un eje.
    fn span(&self, along: Axis) -> usize {
        match self {
            Node::Split {
                axis,
                first,
                second,
                ..
            } if *axis == along => first.span(along) + second.span(along),
            _ => 1,
        }
    }

    fn balance(&mut self) {
        if let Node::Split {
            axis,
            ratio,
            first,
            second,
        } = self
        {
            let (a, b) = (first.span(*axis) as f32, second.span(*axis) as f32);
            *ratio = a / (a + b);
            first.balance();
            second.balance();
        }
    }
}

impl<T: Copy + PartialEq> PaneLayout<T> {
    pub fn new(pane: T) -> Self {
        Self {
            root: Node::Leaf(pane),
            focus: pane,
            zoomed: false,
        }
    }

    pub fn focus(&self) -> T {
        self.focus
    }

    /// ¿Ocupa el panel con foco toda la pestaña?
    pub fn is_zoomed(&self) -> bool {
        self.zoomed
    }

    pub fn panes(&self) -> Vec<T> {
        let mut panes = Vec::new();
        self.root.leaves(&mut panes);
        panes
    }

    pub fn contains(&self, pane: T) -> bool {
        self.panes().contains(&pane)
    }

    /// ¿Hay un solo panel? Entonces la pestaña no se ve dividida.
    pub fn is_single(&self) -> bool {
        matches!(self.root, Node::Leaf(_))
    }

    /// Da el foco a un panel. Si es otro, deja de haber uno maximizado.
    pub fn set_focus(&mut self, pane: T) {
        if pane != self.focus && self.contains(pane) {
            self.focus = pane;
            self.zoomed = false;
        }
    }

    pub fn toggle_zoom(&mut self) {
        self.zoomed = !self.zoomed && !self.is_single();
    }

    /// Añade un panel nuevo junto a otro y le da el foco.
    pub fn split(&mut self, target: T, side: Side, pane: T) -> bool {
        self.insert(target, side, Self::new(pane)).is_none()
    }

    /// Añade todos los paneles de otra pestaña junto a uno de esta, con su
    /// reparto y su foco. Los devuelve si `target` no está.
    pub fn insert(&mut self, target: T, side: Side, other: Self) -> Option<Self> {
        let Self {
            root,
            focus,
            zoomed,
        } = other;
        if let Some(root) = self.root.insert(target, side, root) {
            return Some(Self {
                root,
                focus,
                zoomed,
            });
        }
        self.focus = focus;
        self.zoomed = false;
        None
    }

    /// Quita un panel; los demás ocupan su sitio. Devuelve `false` si no está o
    /// es el único.
    pub fn remove(&mut self, pane: T) -> bool {
        let Some(heir) = self.root.remove(pane) else {
            return false;
        };
        if self.focus == pane {
            self.focus = heir;
            self.zoomed = false;
        }
        self.zoomed &= !self.is_single();
        true
    }

    /// Lleva un panel junto a otro de la misma pestaña.
    pub fn move_pane(&mut self, pane: T, target: T, side: Side) {
        if pane != target && self.contains(target) && self.remove(pane) {
            self.split(target, side, pane);
        }
    }

    fn placed(&self, size: Size) -> (Vec<(T, Rectangle)>, Vec<Divider>) {
        let (mut panes, mut dividers) = (Vec::new(), Vec::new());
        let mut area = Rectangle::with_size(size);
        if !self.is_single() {
            area = Rectangle {
                x: GAP,
                y: GAP,
                width: (size.width - 2.0 * GAP).max(0.0),
                height: (size.height - 2.0 * GAP).max(0.0),
            };
        }
        if self.zoomed {
            panes.push((self.focus, area));
        } else {
            self.root.place(area, &mut 0, &mut panes, &mut dividers);
        }
        (panes, dividers)
    }

    /// Paneles a la vista y su sitio en un área de este tamaño.
    pub fn rects(&self, size: Size) -> Vec<(T, Rectangle)> {
        self.placed(size).0
    }

    pub fn dividers(&self, size: Size) -> Vec<Divider> {
        self.placed(size).1
    }

    pub fn set_ratio(&mut self, divider: usize, value: f32) {
        if let Some(ratio) = self.root.ratio_mut(divider, &mut 0)
            && value.is_finite()
        {
            *ratio = value.clamp(MIN_RATIO, 1.0 - MIN_RATIO);
        }
    }

    /// Da el mismo espacio a los paneles de cada fila y de cada columna.
    pub fn balance(&mut self) {
        self.root.balance();
    }

    /// Mueve el foco al panel que hay a un lado, si hay alguno.
    pub fn focus_toward(&mut self, side: Side) {
        if let Some(pane) = self.neighbor(side) {
            self.set_focus(pane);
        }
    }

    fn neighbor(&self, side: Side) -> Option<T> {
        let mut panes = Vec::new();
        let area = Rectangle::with_size(Size::new(10_000.0, 10_000.0));
        self.root.place(area, &mut 0, &mut panes, &mut Vec::new());
        let from = panes.iter().find(|(id, _)| *id == self.focus)?.1;
        panes
            .into_iter()
            .filter_map(|(id, to)| {
                let distance = match side {
                    Side::Left => from.x - (to.x + to.width),
                    Side::Right => to.x - (from.x + from.width),
                    Side::Up => from.y - (to.y + to.height),
                    Side::Down => to.y - (from.y + from.height),
                };
                let overlap = match side.axis() {
                    Axis::Horizontal => {
                        (from.y + from.height).min(to.y + to.height) - from.y.max(to.y)
                    }
                    Axis::Vertical => (from.x + from.width).min(to.x + to.width) - from.x.max(to.x),
                };
                (distance >= 0.0 && overlap > 0.0).then_some((id, distance, overlap))
            })
            // El más cercano y, a igual distancia, el que más lado comparte.
            .min_by(|a, b| a.1.total_cmp(&b.1).then(b.2.total_cmp(&a.2)))
            .map(|(id, ..)| id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size::new(1021.0, 621.0);

    /// 1 a la izquierda; 2 sobre 3 a la derecha.
    fn layout() -> PaneLayout<u32> {
        let mut layout = PaneLayout::new(1);
        assert!(layout.split(1, Side::Right, 2));
        assert!(layout.split(2, Side::Down, 3));
        layout
    }

    fn rect(layout: &PaneLayout<u32>, id: u32) -> Rectangle {
        let rects = layout.rects(SIZE);
        rects.into_iter().find(|(pane, _)| *pane == id).unwrap().1
    }

    #[test]
    fn un_panel_ocupa_todo_sin_huecos() {
        let layout = PaneLayout::new(1);
        assert_eq!(layout.rects(SIZE), vec![(1, Rectangle::with_size(SIZE))]);
        assert!(layout.dividers(SIZE).is_empty());
    }

    #[test]
    fn dividir_reparte_el_espacio_y_da_el_foco_al_nuevo() {
        let layout = layout();
        assert_eq!(layout.focus(), 3);
        assert_eq!(layout.panes(), vec![1, 2, 3]);
        let (a, b, c) = (rect(&layout, 1), rect(&layout, 2), rect(&layout, 3));
        assert_eq!((a.x, a.y, a.width, a.height), (7.0, 7.0, 500.0, 607.0));
        assert_eq!((b.x, b.width, b.height), (514.0, 500.0, 300.0));
        assert_eq!((c.x, c.y, c.height), (514.0, 314.0, 300.0));
    }

    #[test]
    fn anadir_antes_lo_pone_primero() {
        let mut layout = PaneLayout::new(1);
        layout.split(1, Side::Left, 2);
        layout.split(1, Side::Up, 3);
        assert_eq!(layout.panes(), vec![2, 3, 1]);
        assert!(!layout.split(99, Side::Up, 4));
        assert_eq!(layout.focus(), 3);
    }

    #[test]
    fn quitar_cede_el_sitio_y_el_foco() {
        let mut layout = layout();
        assert!(layout.remove(3));
        assert_eq!(layout.focus(), 2);
        assert_eq!(rect(&layout, 2).height, 607.0);
        assert!(layout.remove(1));
        assert!(layout.is_single());
        assert_eq!(layout, PaneLayout::new(2));
        // El último y los que no están no se quitan.
        assert!(!layout.remove(2));
        assert!(!layout.remove(99));
    }

    #[test]
    fn maximizar_muestra_solo_el_del_foco() {
        let mut layout = layout();
        layout.toggle_zoom();
        assert_eq!(layout.rects(SIZE).len(), 1);
        assert_eq!(rect(&layout, 3).width, 1007.0);
        assert!(layout.dividers(SIZE).is_empty());
        // Cerrar otro no lo cambia; el foco, la división y quedarse solo, sí.
        layout.remove(1);
        assert!(layout.is_zoomed());
        layout.focus_toward(Side::Up);
        assert_eq!((layout.focus(), layout.is_zoomed()), (2, false));
        layout.toggle_zoom();
        layout.split(2, Side::Right, 4);
        assert!(!layout.is_zoomed());
        let mut single = PaneLayout::new(1);
        single.toggle_zoom();
        assert!(!single.is_zoomed());
        single.split(1, Side::Left, 2);
        single.toggle_zoom();
        single.remove(1);
        assert!(!single.is_zoomed());
    }

    #[test]
    fn el_foco_va_al_vecino_de_ese_lado() {
        let mut layout = layout();
        layout.focus_toward(Side::Up);
        assert_eq!(layout.focus(), 2);
        layout.focus_toward(Side::Up);
        assert_eq!(layout.focus(), 2);
        layout.focus_toward(Side::Left);
        assert_eq!(layout.focus(), 1);
        layout.set_ratio(1, 0.2);
        layout.focus_toward(Side::Right);
        // El 3 es ahora el más alto de la derecha.
        assert_eq!(layout.focus(), 3);
    }

    #[test]
    fn arrastrar_un_divisor_cambia_su_reparto() {
        let mut layout = layout();
        let dividers = layout.dividers(SIZE);
        assert_eq!(dividers.len(), 2);
        let second = dividers[1];
        assert_eq!((second.index, second.axis), (1, Axis::Vertical));
        let center = second.bounds.center();
        assert!((second.ratio_at(center) - 0.5).abs() < 0.001);
        layout.set_ratio(1, second.ratio_at(Point::new(center.x, center.y + 60.0)));
        assert_eq!(rect(&layout, 2).height, 360.0);
        layout.set_ratio(0, -5.0);
        assert_eq!(rect(&layout, 1).width, 100.0);
        layout.set_ratio(0, f32::NAN);
        layout.set_ratio(99, 0.5);
        assert_eq!(rect(&layout, 1).width, 100.0);
    }

    #[test]
    fn igualar_reparte_por_filas_y_columnas() {
        let mut layout = PaneLayout::new(1);
        layout.split(1, Side::Right, 2);
        layout.split(2, Side::Right, 3);
        layout.split(3, Side::Down, 4);
        layout.balance();
        let widths = [1, 2, 3, 4].map(|id| rect(&layout, id).width);
        for width in widths {
            assert!((width - widths[0]).abs() < GAP, "{widths:?}");
        }
    }

    #[test]
    fn mover_un_panel_y_unir_dos_pestanas() {
        let mut one = layout();
        one.move_pane(1, 3, Side::Right);
        assert_eq!(one.panes(), vec![2, 3, 1]);
        assert_eq!(one.focus(), 1);
        let same = one.clone();
        one.move_pane(1, 1, Side::Left);
        one.move_pane(1, 99, Side::Left);
        assert_eq!(one, same);

        let mut other = PaneLayout::new(10);
        other.split(10, Side::Down, 11);
        let other = one.insert(99, Side::Left, other).unwrap();
        assert!(one.insert(2, Side::Left, other).is_none());
        assert_eq!(one.panes(), vec![10, 11, 2, 3, 1]);
        assert_eq!(one.focus(), 11);
    }

    #[test]
    fn el_lado_es_el_mas_cercano() {
        let bounds = Rectangle::new(Point::new(100.0, 100.0), Size::new(400.0, 200.0));
        let side = |x, y| Side::nearest(Point::new(x, y), bounds);
        assert_eq!(side(110.0, 200.0), Side::Left);
        assert_eq!(side(490.0, 200.0), Side::Right);
        assert_eq!(side(300.0, 105.0), Side::Up);
        assert_eq!(side(300.0, 290.0), Side::Down);
        let half = Side::Down.half(bounds);
        assert_eq!((half.y, half.height, half.width), (200.0, 100.0, 400.0));
    }
}
