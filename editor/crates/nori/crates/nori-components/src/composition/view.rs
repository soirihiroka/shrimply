//! A retained tree. Construction and removal own lifetimes, layout positions
//! children, and only dirty leaves record an Ika display list. Signal reads in
//! these three phases subscribe independently.
use super::{
    layer::{Content, Inputs},
    *,
};
use crate::canvas::TextEnvironment;
use nori_signals::{Reaction, Runtime, Scope, untrack};
use std::{cell::Cell, rc::Weak};

#[derive(Clone)]
pub struct Mount {
    pub(super) runtime: Runtime,
    redraw: Rc<dyn Fn()>,
}

type Paint<A, T, P> = dyn FnMut(&mut Frame<'_, A, T>, Rect, &P);
type Arrange = dyn FnMut(Rect, &mut [Rect]);
type Reconcile<A, T, P> = dyn FnMut(&mut Vec<View<A, T, P>>);

#[must_use = "retain the view while it is mounted"]
pub struct View<A, T, P = ()> {
    node: Node<A, T, P>,
    inputs: Option<Box<Inputs<T, P>>>,
    bounds: Rect,
}

enum Node<A, T, P> {
    Leaf {
        layer: Box<Content<A>>,
        paint: Box<Paint<A, T, P>>,
        _owner: Scope,
    },
    Group(Box<Group<A, T, P>>),
}

struct Group<A, T, P> {
    children: Vec<View<A, T, P>>,
    reconcile: Option<Box<Reconcile<A, T, P>>>,
    structure: Subscription,
    layout: Subscription,
    text: Option<TextEnvironment>,
    arrange: Box<Arrange>,
}

/// A composited child can invalidate its ancestors without retaining them.
/// Sibling tiles remain valid and are reused when recording the parent.
pub(super) struct Dirty {
    stale: Cell<bool>,
    parent: Cell<Weak<Dirty>>,
}

impl Dirty {
    pub(super) fn mark(&self) -> bool {
        if self.stale.replace(true) {
            return false;
        }
        let parent = self.parent.take();
        if let Some(owner) = parent.upgrade() {
            owner.mark();
        }
        self.parent.set(parent);
        true
    }
}

pub(super) struct Subscription {
    pub(super) dirty: Rc<Dirty>,
    reaction: Reaction,
}
impl Subscription {
    pub(super) fn new(runtime: &Runtime, redraw: impl Fn() + 'static) -> Self {
        let dirty = Rc::new(Dirty {
            stale: Cell::new(true),
            parent: Cell::default(),
        });
        let invalidated = dirty.clone();
        let reaction = runtime.create_reaction(move || {
            if invalidated.mark() {
                redraw();
            }
        });
        Self { dirty, reaction }
    }
    pub(super) fn attach<A: Copy + Eq + Hash>(&self, controls: &Controls<A>) {
        self.dirty.parent.set(controls.owner());
    }
    pub(super) fn invalidate(&self) {
        self.dirty.mark();
    }
    pub(super) fn dirty(&self) -> bool {
        self.dirty.stale.get()
    }
    pub(super) fn track(&self, run: impl FnOnce()) {
        self.dirty.stale.set(false);
        self.reaction.track(run)
    }
}

impl Mount {
    pub fn new(runtime: &Runtime, redraw: impl Fn() + 'static) -> Self {
        Self {
            runtime: runtime.clone(),
            redraw: Rc::new(redraw),
        }
    }

    fn subscription(&self) -> Subscription {
        let redraw = self.redraw.clone();
        Subscription::new(&self.runtime, move || redraw())
    }

    pub fn layer<A: Copy + Hash + Eq, K: PartialEq, T>(&self) -> Layer<A, K, T> {
        Layer::new(self.subscription())
    }

    /// Setup runs once. Reads in the returned paint function subscribe only
    /// this leaf. The theme is tracked automatically. Other non-reactive inputs go in props.
    pub fn component<A, T, P, F>(&self, setup: impl FnOnce(&mut Scope) -> F) -> View<A, T, P>
    where
        A: Copy + Eq + Hash,
        P: PartialEq,
        F: FnMut(&mut Frame<'_, A, T>, Rect, &P) + 'static,
    {
        let mut scope = self.runtime.scope();
        let paint = untrack(|| setup(&mut scope));
        View {
            bounds: Rect::default(),
            inputs: None,
            node: Node::Leaf {
                layer: Box::new(Content::new(self.subscription())),
                paint: Box::new(paint),
                _owner: scope,
            },
        }
    }

    /// Render any functional component from props and signal reads. The factory
    /// is re-evaluated only when this leaf needs a new display list.
    pub fn bind<A, T, P, C>(&self, mut render: impl FnMut(&P) -> C + 'static) -> View<A, T, P>
    where
        A: Copy + Eq + Hash,
        T: Theme,
        P: PartialEq,
        C: Component<A, T>,
    {
        self.component(|_| {
            move |ui: &mut Frame<'_, A, T>, bounds, props: &P| {
                render(props).draw(ui, bounds);
            }
        })
    }

    /// Static siblings. Layout may read signals without invalidating paint
    /// on children whose allocations did not change.
    pub fn group<A, T, P>(
        &self,
        children: Vec<View<A, T, P>>,
        layout: impl FnMut(Rect, &mut [Rect]) + 'static,
    ) -> View<A, T, P> {
        View {
            bounds: Rect::default(),
            inputs: None,
            node: Node::Group(Box::new(Group {
                children,
                arrange: Box::new(layout),
                reconcile: None,
                structure: self.subscription(),
                layout: self.subscription(),
                text: None,
            })),
        }
    }

    /// Keep each child's state and handlers attached to its key on insertion,
    /// reorder and deletion. New children run setup untracked. Removed children
    /// release their effects, resources and display lists during reconciliation.
    pub fn keyed<A: 'static, T: 'static, P: 'static, K, I>(
        &self,
        mut keys: impl FnMut() -> I + 'static,
        mut build: impl FnMut(&Mount, K) -> View<A, T, P> + 'static,
        layout: impl FnMut(Rect, &mut [Rect]) + 'static,
    ) -> View<A, T, P>
    where
        K: Clone + Eq + Hash + 'static,
        I: IntoIterator<Item = K>,
    {
        let mut view = self.group(Vec::new(), layout);
        let Node::Group(group) = &mut view.node else {
            unreachable!()
        };
        let mount = self.clone();
        let mut order: HashMap<K, usize> = HashMap::new();
        let mut previous: HashMap<K, usize> = HashMap::new();
        let mut old: Vec<Option<View<A, T, P>>> = Vec::new();
        group.reconcile = Some(Box::new(move |children| {
            old.clear();
            old.extend(children.drain(..).map(Some));
            std::mem::swap(&mut previous, &mut order);
            for key in keys() {
                let child = match previous.remove(&key) {
                    Some(i) => old[i].take().unwrap(),
                    None => untrack(|| build(&mount, key.clone())),
                };
                assert!(
                    order.insert(key, children.len()).is_none(),
                    "duplicate sibling key"
                );
                children.push(child);
            }
            old.clear();
            previous.clear();
        }));
        view
    }

    /// Keep the settled subtree mounted during reloads. Only changing
    /// between pending and ready constructs or disposes a branch.
    pub fn loading<A: 'static, T: 'static, P: 'static>(
        &self,
        mut ready: impl FnMut() -> bool + 'static,
        mut content: impl FnMut(&Mount) -> View<A, T, P> + 'static,
        mut fallback: impl FnMut(&Mount) -> View<A, T, P> + 'static,
    ) -> View<A, T, P> {
        self.keyed(
            move || [ready()],
            move |mount, ready| {
                if ready {
                    content(mount)
                } else {
                    fallback(mount)
                }
            },
            |bounds, slots| slots.fill(bounds),
        )
    }

    pub fn when<A: 'static, T: 'static, P: 'static>(
        &self,
        mut visible: impl FnMut() -> bool + 'static,
        mut build: impl FnMut(&Mount) -> View<A, T, P> + 'static,
    ) -> View<A, T, P> {
        self.keyed(
            move || visible().then_some(()),
            move |mount, ()| build(mount),
            |bounds, slots| slots.fill(bounds),
        )
    }
}

impl<A, T, P> View<A, T, P> {
    pub fn bounds(&self) -> Rect {
        self.bounds
    }
    pub fn children(&self) -> &[Self] {
        match &self.node {
            Node::Group(group) => &group.children,
            Node::Leaf { .. } => &[],
        }
    }

    /// Resolve structure and geometry independently of GPU or platform setup.
    pub fn layout(&mut self, scratch: FrameScratch<'_>, bounds: Rect) {
        arrange_node(
            &mut self.node,
            &mut self.bounds,
            scratch,
            bounds,
            &TextEnvironment::current(),
        );
    }
}

fn arrange_node<A, T, P>(
    node: &mut Node<A, T, P>,
    slot: &mut Rect,
    scratch: FrameScratch<'_>,
    bounds: Rect,
    text: &TextEnvironment,
) {
    let mut changed = *slot != bounds;
    *slot = bounds;
    let Node::Group(group) = node else {
        return;
    };
    if group.structure.dirty()
        && let Some(reconcile) = &mut group.reconcile
    {
        group.structure.track(|| reconcile(&mut group.children));
        changed = true;
    }
    if changed || group.layout.dirty() || group.text.as_ref() != Some(text) {
        group.text = Some(text.clone());
        let placements = scratch.slice(group.children.len(), Rect::default());
        group.layout.track(|| (group.arrange)(bounds, placements));
        for (child, &rect) in group.children.iter_mut().zip(placements.iter()) {
            arrange_node(&mut child.node, &mut child.bounds, scratch, rect, text);
        }
    } else {
        for child in &mut group.children {
            let rect = child.bounds;
            arrange_node(&mut child.node, &mut child.bounds, scratch, rect, text);
        }
    }
}

impl<A: Copy + Eq + Hash, T: Theme + Copy + PartialEq, P: PartialEq + Clone> View<A, T, P> {
    pub fn draw(&mut self, frame: &mut Frame<'_, A, T>, bounds: Rect, props: &P) {
        let revision = frame.compose(|frame| {
            let revision = Inputs::revision(&mut self.inputs, &frame.theme, props);
            arrange_node(
                &mut self.node,
                &mut self.bounds,
                frame.scratch,
                bounds,
                self.inputs.as_ref().unwrap().text(),
            );
            revision
        });
        self.paint(frame, props, revision);
    }

    fn paint(&mut self, frame: &mut Frame<'_, A, T>, props: &P, revision: u64) {
        if self.bounds.size().min_element() <= 0. {
            return;
        }
        match &mut self.node {
            Node::Leaf { layer, paint, .. } => {
                layer.draw(frame, self.bounds, revision, None, |ui, rect| {
                    paint(ui, rect, props)
                })
            }
            Node::Group(group) => {
                group.structure.attach(frame.controls);
                group.layout.attach(frame.controls);
                for child in &mut group.children {
                    child.paint(frame, props, revision);
                }
            }
        }
    }
}

impl<A: Copy + Eq + Hash, T: Theme + Copy + PartialEq> Component<A, T> for &mut View<A, T> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        View::draw(self, frame, bounds, &());
    }
}
