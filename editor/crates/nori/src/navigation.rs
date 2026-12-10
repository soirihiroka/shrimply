//! Ordered view traversal, shared by tabs, focus groups, and pane cycling.

pub fn cycle<T: Copy + PartialEq>(views: &[T], current: Option<T>, reverse: bool) -> Option<T> {
    let len = views.len();
    if len == 0 {
        return None;
    }
    let index = match (
        current.and_then(|current| views.iter().position(|view| *view == current)),
        reverse,
    ) {
        (Some(index), true) => (index + len - 1) % len,
        (Some(index), false) => (index + 1) % len,
        (None, true) => len - 1,
        (None, false) => 0,
    };
    Some(views[index])
}
