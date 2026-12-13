//! Root of a retained interface. Window integrations forward input and supply
//! a canvas when the host wakes. No operating system or GPU handle is needed.
use crate::{
    ControlEvent, Controls, Dispatch, Frame, Mount, Pointer, Theme, View,
    canvas::{Rect, TimelinePainter, Vec2},
    frame::FrameArena,
};
use ika::gpu::canvas::Canvas;
use nori_signals::Runtime;
use std::hash::Hash;

pub struct Tree<A, T, P = ()> {
    pub root: View<A, T, P>,
    controls: Controls<A>,
    pointer: Pointer,
    arena: FrameArena,
    runtime: Runtime,
}

impl<A: Copy + Eq + Hash, T: Theme + Copy + PartialEq, P: PartialEq + Clone> Tree<A, T, P> {
    pub fn new(
        runtime: &Runtime,
        redraw: impl Fn() + 'static,
        build: impl FnOnce(&Mount) -> View<A, T, P>,
    ) -> Self {
        let mount = Mount::new(runtime, redraw);
        Self {
            root: build(&mount),
            controls: Controls::mounted(mount),
            pointer: Pointer::default(),
            arena: FrameArena::default(),
            runtime: runtime.clone(),
        }
    }
    pub fn controls(&self) -> &Controls<A> {
        &self.controls
    }
    pub fn motion(&mut self, position: Option<Vec2>) {
        self.pointer.position = position;
    }
    pub fn dispatch(&mut self, event: ControlEvent<A>) -> Dispatch<A> {
        match event {
            ControlEvent::Press(p) | ControlEvent::Release(p) => {
                self.pointer.position = Some(p);
                self.pointer.pressed = matches!(event, ControlEvent::Press(_));
            }
            ControlEvent::Cancel => self.pointer = Pointer::default(),
            _ => {}
        }
        self.controls.dispatch(event)
    }

    /// Returns whether another frame is needed for a running animation.
    pub fn render(&mut self, canvas: &Canvas, bounds: Rect, theme: T, props: &P) -> bool {
        self.runtime.flush();
        self.controls.begin();
        self.arena.frame(|scratch| {
            let mut frame = Frame {
                painter: TimelinePainter::themed(canvas, &theme),
                scratch,
                theme,
                pointer: self.pointer,
                controls: &mut self.controls,
            };
            self.root.draw(&mut frame, bounds, props);
            frame.finish(bounds);
        });
        self.controls.animating
    }
}
