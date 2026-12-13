//! Window-local node identity and incremental updates for native assistive tools.
pub use accesskit::{
    Action, ActionData, ActionRequest, Live, Node, NodeId, Role, TextPosition, TextSelection,
};
use accesskit::{TreeId, TreeInfo, TreeUpdate};
pub use accesskit_winit::{Adapter, Event, WindowEvent};
use panko_geometry::{Rect, Vec2};
use std::{collections::HashMap, hash::Hash};

const ROOT: NodeId = NodeId(0);

pub struct Tree<K> {
    keys: HashMap<K, NodeId>,
    previous: HashMap<NodeId, Node>,
    next: u64,
}

impl<K> Default for Tree<K> {
    fn default() -> Self {
        Self {
            keys: HashMap::new(),
            previous: HashMap::new(),
            next: 1,
        }
    }
}

impl<K: Copy + Eq + Hash> Tree<K> {
    pub fn key(&self, id: NodeId) -> Option<K> {
        self.keys
            .iter()
            .find_map(|(key, value)| (*value == id).then_some(*key))
    }

    pub fn update(
        &mut self,
        mut root: Node,
        scale: f32,
        origin: Vec2,
        build: impl FnOnce(&mut Update<'_, K>),
    ) -> TreeUpdate {
        let mut update = Update {
            tree: self,
            scale,
            origin,
            nodes: HashMap::new(),
            children: Vec::new(),
            focus: ROOT,
        };
        build(&mut update);
        root.set_children(update.children);
        update.nodes.insert(ROOT, root);
        update
            .tree
            .keys
            .retain(|_, id| update.nodes.contains_key(id));
        let mut tree = TreeInfo::new(ROOT);
        tree.toolkit_name = Some("Nori".into());
        let nodes = update
            .nodes
            .iter()
            .filter(|(id, node)| update.tree.previous.get(id) != Some(node))
            .map(|(&id, node)| (id, node.clone()))
            .collect();
        update.tree.previous = update.nodes;
        TreeUpdate {
            nodes,
            tree: Some(tree),
            tree_id: TreeId::ROOT,
            focus: update.focus,
        }
    }
}

pub struct Update<'a, K> {
    tree: &'a mut Tree<K>,
    scale: f32,
    origin: Vec2,
    nodes: HashMap<NodeId, Node>,
    children: Vec<NodeId>,
    focus: NodeId,
}

impl<K: Copy + Eq + Hash> Update<'_, K> {
    fn id(&mut self, key: K) -> NodeId {
        *self.tree.keys.entry(key).or_insert_with(|| {
            let id = NodeId(self.tree.next);
            self.tree.next += 1;
            id
        })
    }

    pub fn push(&mut self, key: K, mut node: Node, bounds: Rect, focused: bool) {
        let id = self.id(key);
        if focused {
            self.focus = id;
        }
        self.children.push(id);
        let min = (bounds.min + self.origin) * self.scale;
        let max = (bounds.max + self.origin) * self.scale;
        node.set_bounds(accesskit::Rect {
            x0: f64::from(min.x),
            y0: f64::from(min.y),
            x1: f64::from(max.x),
            y1: f64::from(max.y),
        });
        assert!(
            self.nodes.insert(id, node).is_none(),
            "duplicate accessible node"
        );
    }

    pub fn text(&mut self, parent: &mut Node, run_key: K, text: &str, [anchor, focus]: [usize; 2]) {
        let id = self.id(run_key);
        let mut run = Node::new(Role::TextRun);
        run.set_value(text);
        run.set_character_lengths(text.chars().map(|c| c.len_utf8() as u8).collect::<Vec<_>>());
        self.nodes.insert(id, run);
        parent.set_children([id]);
        parent.add_action(Action::Focus);
        parent.add_action(Action::SetTextSelection);
        if !parent.is_read_only() {
            parent.add_action(Action::SetValue);
            parent.add_action(Action::ReplaceSelectedText);
        }
        let pos = |character_index| TextPosition {
            node: id,
            character_index,
        };
        parent.set_text_selection(TextSelection {
            anchor: pos(anchor),
            focus: pos(focus),
        });
    }
}
