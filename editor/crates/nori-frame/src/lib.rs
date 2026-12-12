//! Temporary allocations that borrow the frame and cannot escape it.

use bumpalo::{Bump, collections::Vec};

/// Reuses allocation storage across frames and resets it after every draw.
#[derive(Default)]
pub struct FrameArena(Bump);

impl FrameArena {
    pub fn frame<R>(&mut self, draw: impl FnOnce(FrameScratch<'_>) -> R) -> R {
        struct Reset<'a>(&'a mut Bump);
        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                self.0.reset();
            }
        }
        let reset = Reset(&mut self.0);
        draw(FrameScratch(reset.0))
    }
}

/// Scratch storage for plain values and temporary text. GPU resources and
/// other types with destructors belong in ordinary owned Rust values.
#[derive(Clone, Copy)]
pub struct FrameScratch<'a>(&'a Bump);

impl<'a> FrameScratch<'a> {
    pub fn alloc<T: Copy>(self, value: T) -> &'a mut T {
        self.0.alloc(value)
    }

    pub fn slice<T: Copy>(self, len: usize, value: T) -> &'a mut [T] {
        self.0.alloc_slice_fill_copy(len, value)
    }

    pub fn text(self, value: &str) -> &'a str {
        self.0.alloc_str(value)
    }

    pub fn vec<T: Copy>(self) -> Vec<'a, T> {
        Vec::new_in(self.0)
    }
}
