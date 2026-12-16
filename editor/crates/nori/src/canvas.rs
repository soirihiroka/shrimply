//! Retained controls over a transformed Ika canvas. The last painted layer
//! gets first refusal. Only a press constructs the captured action.
use crate::input::{Cursor, PointerButton, PointerInput};
use ika::{
    gpu::canvas::Canvas,
    overlay::{self, BOUNDS_HANDLES, BoundsHandle, bounds_handle_position},
};
use panko::{Color, Mat3, Vec2};
use panko_geometry::Rect;
use std::{cell::Cell, rc::Rc};

pub const KEYPOINT_HIT_RADIUS: f32 = 11.0;

type Pick<A> = dyn Fn(PointerInput, bool) -> Option<(Cursor, Option<A>)>;

struct Layer<A> {
    draw: Box<dyn Fn(&Canvas)>,
    pick: Box<Pick<A>>,
}

pub struct Overlay<A> {
    layers: Vec<Layer<A>>,
    pub accept: fn(PointerButton) -> bool,
}

impl<A> Default for Overlay<A> {
    fn default() -> Self {
        Self {
            layers: Vec::new(),
            accept: |button| button == PointerButton::Primary,
        }
    }
}

impl<A> Overlay<A> {
    /// Each layer chooses its own hit data. A layer can return a handle, an
    /// item ID, a local point or any other value its binding needs.
    pub fn layer<H>(
        &mut self,
        draw: impl Fn(&Canvas) + 'static,
        hit: impl Fn(PointerInput) -> Option<(H, Cursor)> + 'static,
        bind: impl Fn(H, PointerInput) -> A + 'static,
    ) {
        self.layers.push(Layer {
            draw: Box::new(draw),
            pick: Box::new(move |input, capture| {
                let (hit, cursor) = hit(input)?;
                Some((cursor, capture.then(|| bind(hit, input))))
            }),
        });
    }

    pub fn handle(
        &mut self,
        map: Mat3,
        position: Vec2,
        color: impl Fn() -> Color + 'static,
        enabled: bool,
        bind: impl Fn(Rc<Cell<Vec2>>) -> A + 'static,
    ) {
        let position = Rc::new(Cell::new(position));
        let draw = position.clone();
        let probe = position.clone();
        self.layer(
            move |canvas| overlay::draw_keypoint(canvas, map.transform_point2(draw.get()), color()),
            move |input| {
                (enabled && hit_keypoint(input.sample.position, map.transform_point2(probe.get())))
                    .then_some(((), Cursor::Move))
            },
            move |(), _| bind(position.clone()),
        );
    }

    pub fn resizable(
        &mut self,
        view: impl Fn() -> Option<Resizable> + Clone + 'static,
        color: impl Fn() -> Color + 'static,
        bind: impl Fn(Resizable, BoundsHandle) -> A + 'static,
    ) {
        let draw = view.clone();
        self.layer(
            move |canvas| {
                if let Some(view) = draw() {
                    view.draw(canvas, color());
                }
            },
            move |input| {
                let view = view()?;
                let handle = view.hit(input.sample.position)?;
                Some(((view, handle), bounds_handle_cursor(handle)))
            },
            move |(view, handle), _| bind(view, handle),
        );
    }

    pub fn draw(&self, canvas: &Canvas) {
        for layer in &self.layers {
            (layer.draw)(canvas);
        }
    }

    pub fn cursor(&self, input: PointerInput) -> Option<Cursor> {
        self.layers
            .iter()
            .rev()
            .find_map(|layer| (layer.pick)(input, false).map(|hit| hit.0))
    }

    pub fn press(&self, input: PointerInput) -> Option<(A, Cursor)> {
        if !(self.accept)(input.button) {
            return None;
        }
        self.layers.iter().rev().find_map(|layer| {
            let (cursor, action) = (layer.pick)(input, true)?;
            Some((action?, cursor))
        })
    }
}

/// Geometry stays in content coordinates. Handles keep a constant hit radius
/// in screen space, including on rotated or scaled content.
#[derive(Clone, Copy)]
pub struct Resizable {
    pub map: Mat3,
    pub bounds: Rect,
    pub edges: [bool; 4],
    corners_only: bool,
}

impl Resizable {
    pub fn new(map: Mat3, bounds: Rect) -> Self {
        Self {
            map,
            bounds,
            edges: [true; 4],
            corners_only: false,
        }
    }

    pub fn corners(mut self) -> Self {
        self.corners_only = true;
        self
    }

    fn handles(self) -> impl Iterator<Item = (BoundsHandle, Vec2)> {
        BOUNDS_HANDLES
            .into_iter()
            .filter(move |handle| {
                let (x, y) = handle.axes();
                !self.corners_only || x != 0 && y != 0
            })
            .map(move |h| {
                (
                    h,
                    self.map
                        .transform_point2(bounds_handle_position(h, self.bounds)),
                )
            })
    }

    pub fn draw(self, canvas: &Canvas, color: Color) {
        overlay::draw_control_rect(canvas, self.map, self.bounds, color);
        if self.corners_only {
            for (_, point) in self.handles() {
                overlay::draw_keypoint(canvas, point, color);
            }
        } else {
            overlay::draw_bounds_handles(canvas, self.map, self.bounds, color);
        }
    }

    pub fn hit(self, point: Vec2) -> Option<BoundsHandle> {
        let [top, right, bottom, left] = self.edges;
        self.handles().find_map(|(handle, position)| {
            let (x, y) = handle.axes();
            let enabled = (x == 0 || if x < 0 { left } else { right })
                && (y == 0 || if y < 0 { top } else { bottom });
            (enabled && hit_keypoint(point, position)).then_some(handle)
        })
    }

    /// Resolve the moving edges relative to the rectangle at pointer-down.
    pub fn resized(self, handle: BoundsHandle, local: Vec2) -> Rect {
        let (x, y) = handle.axes();
        let mut bounds = self.bounds;
        for (i, direction) in [x, y].into_iter().enumerate() {
            if direction < 0 {
                bounds.min[i] = local[i];
            }
            if direction > 0 {
                bounds.max[i] = local[i];
            }
        }
        bounds
    }
}

pub fn hit_bounds_handle(pointer: Vec2, transform: Mat3, bounds: Rect) -> Option<BoundsHandle> {
    Resizable::new(transform, bounds).hit(pointer)
}

pub fn bounds_handle_cursor(handle: BoundsHandle) -> Cursor {
    match handle {
        BoundsHandle::Top | BoundsHandle::Bottom => Cursor::ResizeVertical,
        BoundsHandle::Left | BoundsHandle::Right => Cursor::ResizeHorizontal,
        BoundsHandle::TopLeft | BoundsHandle::BottomRight => Cursor::ResizeDiagonalDown,
        BoundsHandle::TopRight | BoundsHandle::BottomLeft => Cursor::ResizeDiagonalUp,
    }
}

pub fn hit_keypoint(pointer: Vec2, position: Vec2) -> bool {
    pointer.distance_squared(position) <= KEYPOINT_HIT_RADIUS * KEYPOINT_HIT_RADIUS
}
