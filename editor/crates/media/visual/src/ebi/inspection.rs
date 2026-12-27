//! Rendered-item inspection shares the exact commands used for presentation.
use ebi_core::Fraction;
use ebi_runtime::ebi_lang::Prepared;
pub use ebi_runtime::ebi_render::RenderedElement;
use shrimply_project_document::project::{ItemAddress, VideoItem};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

/// Immutable identity of the exact native scene/time used to draw a source frame.
/// Only presented frames retain these snapshots; no global scene history is kept.
pub struct FrameSource {
    prepared: Arc<Prepared>,
    time: Fraction,
    viewport: ebi_core::Viewport,
    #[cfg(not(target_arch = "wasm32"))]
    observation: std::sync::Weak<ebi_runtime::Observation>,
    #[cfg(not(target_arch = "wasm32"))]
    revision: u64,
    item_id: uuid::Uuid,
    path: PathBuf,
}

/// Each nested clip instance has its own key; conflicting samples of one instance are omitted.
#[derive(Default)]
pub struct FrameSources {
    // None marks an instance with conflicting samples for the rest of the frame.
    sources: HashMap<ItemAddress, Option<Arc<FrameSource>>>,
    element_tree: Option<(ItemAddress, ElementTree)>,
}

#[derive(Clone)]
pub struct ElementTree {
    pub recording: Arc<ebi_runtime::ebi_render::Recording>,
    pub transform: panko::Mat3,
}

impl FrameSources {
    pub fn get(&self, address: &ItemAddress) -> Option<&Arc<FrameSource>> {
        self.sources.get(address)?.as_ref()
    }

    pub fn element_tree(&self, address: &ItemAddress) -> Option<&ElementTree> {
        let (target, tree) = self.element_tree.as_ref()?;
        (target == address && self.get(address).is_some()).then_some(tree)
    }

    pub fn set_element_tree(&mut self, address: ItemAddress, tree: ElementTree) {
        self.element_tree = Some((address, tree));
    }

    pub fn transform_elements(&mut self, layer: &ItemAddress, transform: Option<panko::Mat3>) {
        let Some((address, tree)) = &mut self.element_tree else {
            return;
        };
        if &*address != layer
            && address
                .sequence_path()
                .strip_prefix(layer.sequence_path())
                .and_then(|path| path.first())
                != Some(&layer.item_id())
        {
            return;
        }
        if let Some(transform) = transform {
            tree.transform = transform * tree.transform;
        } else {
            self.element_tree = None;
        }
    }

    /// Preserve repeated identical samples; omit an instance if it drew conflicting samples.
    pub fn insert(&mut self, address: ItemAddress, source: Arc<FrameSource>) {
        self.sources
            .entry(address)
            .and_modify(|entry| {
                if entry
                    .as_ref()
                    .is_some_and(|previous| !same_sample(previous, &source))
                {
                    *entry = None;
                }
            })
            .or_insert(Some(source));
    }
}

impl FrameSource {
    pub fn owned_source(&self, id: &str) -> Option<&ebi_runtime::ebi_lang::ElementSource> {
        self.prepared
            .element_sources
            .get(id)
            .map(Arc::as_ref)
            .filter(|source| source.owner.as_ref() == id)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn is_current(&self) -> bool {
        let Some(observation) = self.observation.upgrade() else {
            return false;
        };
        let state = observation.snapshot();
        !state.preparing
            && state.diagnostic.is_none()
            && state.revision == self.revision
            && state
                .prepared
                .is_some_and(|prepared| Arc::ptr_eq(&prepared, &self.prepared))
    }

    /// Generated rows inherit the nearest authored ancestor's source.
    pub fn element_source(
        &self,
        elements: &[RenderedElement],
        element: &RenderedElement,
    ) -> Option<&ebi_runtime::ebi_lang::ElementSource> {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.is_current() {
            return None;
        }
        std::iter::once(element)
            .chain(element.ancestors(elements))
            .find_map(|node| self.prepared.element_sources.get(&node.id).map(Arc::as_ref))
    }

    pub(super) fn new(
        item: &VideoItem,
        prepared: Arc<Prepared>,
        time: Fraction,
        viewport: ebi_core::Viewport,
        #[cfg(not(target_arch = "wasm32"))] observation: &Arc<ebi_runtime::Observation>,
        #[cfg(not(target_arch = "wasm32"))] revision: u64,
    ) -> Arc<Self> {
        Arc::new(Self {
            prepared,
            time,
            viewport,
            #[cfg(not(target_arch = "wasm32"))]
            observation: Arc::downgrade(observation),
            #[cfg(not(target_arch = "wasm32"))]
            revision,
            item_id: item.id,
            path: item.source_path().to_owned(),
        })
    }
}

fn same_sample(source: &FrameSource, frame: &FrameSource) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if source.revision != frame.revision
        || !std::sync::Weak::ptr_eq(&source.observation, &frame.observation)
    {
        return false;
    }
    source.item_id == frame.item_id
        && source.path == frame.path
        && source.time == frame.time
        && source.viewport == frame.viewport
        && Arc::ptr_eq(&source.prepared, &frame.prepared)
}
