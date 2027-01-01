//! Input dispatch shared by native window events and UI automation.

use crate::{Slider, math};
pub use accesskit::{self, Role};
use panko_geometry::Vec2;
use std::{rc::Rc, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollAxes {
    Horizontal,
    Vertical,
    Both,
}

impl ScrollAxes {
    pub fn overflow(content: Vec2, viewport: Vec2) -> Option<Self> {
        match (content.x > viewport.x, content.y > viewport.y) {
            (true, true) => Some(Self::Both),
            (true, false) => Some(Self::Horizontal),
            (false, true) => Some(Self::Vertical),
            _ => None,
        }
    }
}

pub struct AutoScroll {
    origin: Vec2,
    axes: ScrollAxes,
    last: Instant,
    dragged: bool,
}

impl AutoScroll {
    pub fn new(origin: Vec2, axes: ScrollAxes, now: Instant) -> Self {
        Self {
            origin,
            axes,
            last: now,
            dragged: false,
        }
    }

    pub fn origin(&self) -> Vec2 {
        self.origin
    }
    pub fn axes(&self) -> ScrollAxes {
        self.axes
    }

    /// Remember excursions even if the pointer returns before the next frame.
    pub fn motion(&mut self, position: Vec2) {
        self.dragged |= (position - self.origin).abs().max_element() > 10.;
    }

    pub fn stop_on_release(&self) -> bool {
        self.dragged
    }

    pub fn advance(&mut self, position: Option<Vec2>, now: Instant) -> Vec2 {
        let elapsed = now
            .saturating_duration_since(self.last)
            .min(Duration::from_millis(100));
        self.last = now;
        let mut delta = position.map_or(Vec2::ZERO, |position| position - self.origin);
        match self.axes {
            ScrollAxes::Vertical => delta.x = 0.,
            ScrollAxes::Horizontal => delta.y = 0.,
            ScrollAxes::Both => {}
        }
        Vec2::new(
            math::scroll_velocity(delta.x),
            math::scroll_velocity(delta.y),
        ) * elapsed.as_secs_f32()
    }
}

#[derive(Clone, Copy)]
pub enum ControlEvent<A> {
    Press(Vec2),
    MiddlePress(Vec2),
    Release(Vec2),
    Cancel,
    FocusNext { reverse: bool },
    GroupNext { reverse: bool },
    Activate(A),
}

#[derive(Clone, Copy)]
pub enum Dispatch<A> {
    Ignored,
    Handled,
    Activate(A),
}

use panko_geometry::Rect;

impl<A> Dispatch<A> {
    /// Only unclaimed input bubbles to the containing view and its defaults.
    pub fn or_else(self, outer: impl FnOnce() -> Self) -> Self {
        match self {
            Self::Ignored => outer(),
            result => result,
        }
    }

    pub fn auto_scroll(
        self,
        origin: Vec2,
        eligible: impl FnOnce() -> Option<ScrollAxes>,
    ) -> Option<AutoScroll> {
        if !matches!(self, Self::Ignored) {
            return None;
        }
        Some(AutoScroll::new(origin, eligible()?, Instant::now()))
    }
}

#[derive(Clone, Copy, Default)]
pub struct Pointer {
    pub position: Option<Vec2>,
    pub pressed: bool,
}

/// Busy controls can be indeterminate or report a fraction in the unit interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    Indeterminate,
    Fraction(f32),
}

/// Command metadata shared by the menu layout and the accessibility tree.
#[derive(Clone, Default)]
pub struct MenuItem {
    pub shortcut: Option<String>,
    pub submenu: bool,
    pub check_role: Option<Role>,
}

#[derive(Clone)]
pub struct Target<A> {
    pub menu: Option<Rc<MenuItem>>,
    pub progress: Option<Progress>,
    pub tooltip: Option<Rc<str>>,
    /// Painted control inside the potentially larger activation area.
    pub hover_bounds: Rect,
    /// Scroll adjustment needed to show this control on focus.
    pub reveal_y: f32,
    pub bounds: Rect,
    pub action: A,
    pub label: Rc<str>,
    pub role: Role,
    pub group: Option<A>,
    /// Auxiliary actions may be clickable and accessible without taking Tab focus.
    pub tab_stop: bool,
    pub toggle: bool,
    pub selected: bool,
    pub disabled: bool,
    pub on_middle: Option<Rc<dyn Fn(Vec2) -> bool>>,
    pub on_activate: Option<Rc<dyn Fn()>>,
    pub dropdown: Option<(Rect, Rect)>,
    pub slider: Option<Slider>,
    pub value: Option<Rc<str>>,
}

impl<A> Target<A> {
    pub fn contains(&self, point: Vec2) -> bool {
        self.bounds.height() > 0. && self.bounds.contains(point)
    }

    pub fn accessible_node(&self) -> accesskit::Node {
        use accesskit::{Action, Node};
        let mut node = Node::new(self.role);
        node.set_label(self.label.as_ref());
        if let Some(tooltip) = &self.tooltip
            && tooltip != &self.label
        {
            node.set_description(tooltip.as_ref());
        }
        if let Some(progress) = self.progress {
            node.set_busy();
            if let Progress::Fraction(value) = progress {
                node.set_min_numeric_value(0.);
                node.set_max_numeric_value(1.);
                node.set_numeric_value(value.into());
            }
        }
        if let Some(value) = &self.value {
            node.set_value(value.as_ref());
            if !self.disabled && self.role == Role::TextInput {
                node.add_action(Action::SetValue);
                node.add_action(Action::ReplaceSelectedText);
            }
        }
        if let Some(slider) = self.slider {
            node.set_orientation(if slider.vertical {
                accesskit::Orientation::Vertical
            } else {
                accesskit::Orientation::Horizontal
            });
            node.set_min_numeric_value(0.);
            node.set_max_numeric_value(1.);
            node.set_numeric_value(slider.fraction.into());
        }
        if let Some(menu) = &self.menu {
            if let Some(keys) = &menu.shortcut {
                node.set_keyboard_shortcut(keys.as_str());
            }
            if menu.submenu {
                node.set_has_popup(accesskit::HasPopup::Menu);
                node.set_expanded(false);
            }
        }
        if self.dropdown.is_some() {
            node.set_has_popup(accesskit::HasPopup::Listbox);
            node.set_expanded(false);
        }
        if self.role == Role::Status {
            node.set_live(accesskit::Live::Polite);
        } else if self.disabled {
            node.set_disabled();
        } else {
            node.add_action(Action::Focus);
            if self.role == Role::Slider {
                for a in [Action::Increment, Action::Decrement, Action::SetValue] {
                    node.add_action(a);
                }
            } else if !matches!(
                self.role,
                Role::TextInput
                    | Role::MultilineTextInput
                    | Role::SearchInput
                    | Role::PasswordInput
            ) {
                node.add_action(Action::Click);
            }
        }
        if self.role == Role::DisclosureTriangle {
            node.set_expanded(self.selected);
        } else if matches!(self.role, Role::Tab | Role::ListBoxOption) {
            node.set_selected(self.selected);
        } else if self.toggle
            || matches!(
                self.role,
                Role::Switch
                    | Role::RadioButton
                    | Role::CheckBox
                    | Role::MenuItemCheckBox
                    | Role::MenuItemRadio
            )
        {
            node.set_toggled(self.selected.into());
        }
        node
    }
}

/// Ordered references to mounted subtrees, interleaved with transient controls.
/// Traversal follows paint order for focus, and reverse paint order for picking.
pub struct Targets<A> {
    parts: Vec<Segment<A>>,
    used: usize,
    changed: bool,
}

enum Segment<A> {
    Single(Target<A>),
    Branch(Rc<[Target<A>]>),
}

impl<A> Default for Targets<A> {
    fn default() -> Self {
        Self {
            parts: Vec::new(),
            used: 0,
            changed: false,
        }
    }
}

impl<A> Targets<A> {
    /// Retain segment slots until their replacement is known. An unchanged
    /// branch costs one identity comparison and no target or callback clones.
    pub fn begin(&mut self) {
        self.used = 0;
    }
    fn put(&mut self, segment: Segment<A>) {
        if self.used == self.parts.len() {
            self.parts.push(segment);
        } else {
            self.parts[self.used] = segment;
        }
        self.used += 1;
        self.changed = true;
    }
    pub fn push(&mut self, target: Target<A>) {
        self.put(Segment::Single(target));
    }
    pub fn attach(&mut self, branch: &Rc<[Target<A>]>) {
        if branch.is_empty() {
            return;
        }
        if let Some(Segment::Branch(current)) = self.parts.get(self.used)
            && Rc::ptr_eq(current, branch)
        {
            self.used += 1;
        } else {
            self.put(Segment::Branch(branch.clone()));
        }
    }
    pub fn finish(&mut self) -> bool {
        let changed = std::mem::take(&mut self.changed) || self.parts.len() != self.used;
        self.parts.truncate(self.used);
        changed
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Target<A>> {
        self.parts[..self.used]
            .iter()
            .flat_map(|segment| match segment {
                Segment::Single(target) => std::slice::from_ref(target),
                Segment::Branch(branch) => branch.as_ref(),
            })
    }

    pub fn last_mut(&mut self) -> Option<&mut Target<A>> {
        match self.parts[..self.used].last_mut()? {
            Segment::Single(target) => Some(target),
            Segment::Branch(_) => None,
        }
    }
}

pub struct Dispatcher<A> {
    focused: Option<A>,
    captured: Option<A>,
}

impl<A> Default for Dispatcher<A> {
    fn default() -> Self {
        Self {
            focused: None,
            captured: None,
        }
    }
}

impl<A: Copy + Eq> Dispatcher<A> {
    pub fn focus(&mut self, action: Option<A>) {
        self.focused = action;
    }

    pub fn focused(&self) -> Option<A> {
        self.focused
    }

    pub fn captured(&self) -> Option<A> {
        self.captured
    }

    pub fn target_at<'a>(
        targets: impl DoubleEndedIterator<Item = &'a Target<A>>,
        position: Vec2,
    ) -> Option<&'a Target<A>>
    where
        A: 'a,
    {
        targets.rev().find(|target| target.contains(position))
    }

    pub fn hit<'a>(
        targets: impl DoubleEndedIterator<Item = &'a Target<A>>,
        position: Vec2,
    ) -> Option<A>
    where
        A: 'a,
    {
        Self::target_at(targets, position)
            .filter(|target| !target.disabled)
            .map(|target| target.action)
    }

    pub fn reconcile(&mut self, targets: &Targets<A>) {
        let enabled = |action| {
            targets
                .iter()
                .any(|target| target.action == action && !target.disabled)
        };
        self.focused = self.focused.filter(|&action| enabled(action));
        self.captured = self.captured.filter(|&action| enabled(action));
    }

    pub fn dispatch(&mut self, event: ControlEvent<A>, targets: &Targets<A>) -> Dispatch<A> {
        match event {
            ControlEvent::MiddlePress(position) => {
                if Self::target_at(targets.iter(), position)
                    .filter(|target| !target.disabled)
                    .and_then(|target| target.on_middle.as_ref())
                    .is_some_and(|handler| handler(position))
                {
                    Dispatch::Handled
                } else {
                    Dispatch::Ignored
                }
            }
            ControlEvent::Press(position) => {
                let target = Self::target_at(targets.iter(), position);
                let enabled = target.filter(|target| !target.disabled);
                self.captured = enabled.map(|target| target.action);
                // Auxiliary controls (selection toolbar, search clear) belong to
                // their editor. Losing focus here unmounts them before release.
                if enabled.is_none_or(|target| target.tab_stop) {
                    self.focused = enabled
                        .filter(|target| matches!(target.role, Role::RadioButton | Role::CheckBox))
                        .map(|target| target.action);
                }
                if target.is_some() {
                    Dispatch::Handled
                } else {
                    Dispatch::Ignored
                }
            }
            ControlEvent::Release(position) => match self.captured.take() {
                Some(action) if Self::hit(targets.iter(), position) == Some(action) => {
                    Dispatch::Activate(action)
                }
                Some(_) => Dispatch::Handled,
                None => Dispatch::Ignored,
            },
            ControlEvent::Cancel => {
                self.captured = None;
                Dispatch::Handled
            }
            ControlEvent::FocusNext { reverse } | ControlEvent::GroupNext { reverse } => {
                let group = if matches!(event, ControlEvent::GroupNext { .. }) {
                    let Some(group) = targets
                        .iter()
                        .find(|t| Some(t.action) == self.focused)
                        .and_then(|t| t.group)
                    else {
                        return Dispatch::Ignored;
                    };
                    Some(group)
                } else {
                    None
                };
                let available = targets
                    .iter()
                    .filter(|target| {
                        !target.disabled
                            && target.tab_stop
                            && if let Some(group) = group {
                                target.group == Some(group)
                            } else {
                                // Group IDs name the first visible enabled member. It is
                                // the fallback if the selected option is unavailable.
                                target.group.is_none()
                                    || target.selected
                                    || (target.group == Some(target.action)
                                        && !targets.iter().any(|t| {
                                            t.group == target.group && t.selected && !t.disabled
                                        }))
                            }
                    })
                    .map(|target| target.action);
                self.focused = if reverse {
                    next_focus(available.rev(), self.focused)
                } else {
                    next_focus(available, self.focused)
                };
                if group.is_some()
                    && let Some(action) = self.focused
                {
                    Dispatch::Activate(action)
                } else {
                    Dispatch::Handled
                }
            }
            ControlEvent::Activate(action) => {
                if targets
                    .iter()
                    .any(|target| target.action == action && !target.disabled)
                {
                    Dispatch::Activate(action)
                } else {
                    Dispatch::Ignored
                }
            }
        }
    }
}

pub fn next_focus<A: Copy + Eq>(
    mut available: impl Iterator<Item = A>,
    focused: Option<A>,
) -> Option<A> {
    let first = available.next()?;
    match focused {
        Some(action) if action == first => available.next().or(Some(first)),
        Some(action) => {
            available.find(|&value| value == action);
            available.next().or(Some(first))
        }
        None => Some(first),
    }
}

use web_time::Instant;
