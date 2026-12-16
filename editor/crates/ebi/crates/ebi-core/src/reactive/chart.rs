//! Retain numeric sample programs in the scene graph. The host supplies the same
//! checked chart kernels used for static plots, never an interpreter or source.
use super::*;
use crate::cache::{WeakCache, weak_matches};
use std::sync::{OnceLock, Weak};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chart {
    pub name: String,
    pub arguments: BTreeMap<String, NodeId>,
    pub callbacks: BTreeMap<String, NodeId>,
    pub max_elements: usize,
    pub max_iterations: usize,
    pub max_values: usize,
    pub max_work: u64,
    pub max_bytes: usize,
}

pub type Sample<'a> = dyn FnMut(&str, &[f64]) -> Result<Value, String> + 'a;
pub struct Backend {
    pub check: fn(&Chart, &ReactiveGraph) -> Result<Type, String>,
    pub evaluate:
        fn(&Chart, OrdMap<String, Value>, &mut Sample<'_>) -> Result<(Value, u64), String>,
}
static BACKEND: OnceLock<Backend> = OnceLock::new();

pub fn install(backend: Backend) {
    BACKEND.get_or_init(|| backend);
}

fn backend() -> Result<&'static Backend, String> {
    BACKEND
        .get()
        .ok_or_else(|| "live plots require the Ebi chart kernels".to_owned())
}

impl Chart {
    pub(super) fn check(&self, graph: &ReactiveGraph) -> Result<Type, String> {
        (backend()?.check)(self, graph)
    }
}

// Keep at most the latest sample per chart. Comparing the values of the input
// cells, rather than time, lets holds and unrelated animation reuse geometry.
struct Cached {
    owner: Weak<Chart>,
    cells: Vec<(CellId, Value)>,
    value: Value,
}
static CACHE: WeakCache<Cached> = WeakCache::new(MAX_REACTIVE_BYTES, 256);

impl Sampler<'_> {
    pub(super) fn chart(&mut self, chart: &Arc<Chart>) -> Result<Value, String> {
        if !self.inputs.is_empty() {
            return Err("a chart callback cannot evaluate another chart".into());
        }
        let graph = self.graph;
        let time = self.time;
        let cached = CACHE.get_or_try_insert(
            chart,
            |c, owner| {
                weak_matches(&c.owner, owner)
                    && c.cells.iter().all(|(id, value)| {
                        graph
                            .sample_cell_at(*id, time)
                            .is_ok_and(|current| &current == value)
                    })
            },
            || {
                let mut cells = vec![];
                let mut bytes = MAX_REACTIVE_BYTES;
                let mut items = MAX_REACTIVE_NODES;
                for id in graph.dependency_cells(
                    chart
                        .arguments
                        .values()
                        .chain(chart.callbacks.values())
                        .copied()
                        .collect(),
                )? {
                    let value = graph.sample_cell_at(id, time)?;
                    crate::value_budget::charge(
                        &value,
                        &mut bytes,
                        &mut items,
                        MAX_REACTIVE_DEPTH,
                    )?;
                    cells.push((id, value));
                }
                let args = self.native_arguments(&chart.arguments)?;
                let initial = self.evaluated;
                let mut calls = 0;
                let (value, work) = (backend()?.evaluate)(chart, args, &mut |name, input| {
                    calls += 1;
                    if calls > chart.max_iterations
                        || self.evaluated.saturating_sub(initial) as u64 > chart.max_work
                    {
                        return Err("plot sampling exceeds the iteration or work budget".into());
                    }
                    self.sample_callback(
                        *chart
                            .callbacks
                            .get(name)
                            .ok_or("missing retained callback")?,
                        input,
                    )
                })?;
                let work = usize::try_from(work)
                    .unwrap_or(usize::MAX)
                    .saturating_add(self.evaluated - initial);
                if work as u64 > chart.max_work {
                    return Err("live plot exceeds its native work budget".into());
                }
                self.reserve_native(crate::code::values::NativeCost {
                    work,
                    bytes: 0,
                    output_bytes: 0,
                })?;
                crate::value_budget::charge(&value, &mut bytes, &mut items, MAX_REACTIVE_DEPTH)?;
                let cost = MAX_REACTIVE_BYTES - bytes
                    + cells.len() * size_of::<(CellId, Value)>()
                    + size_of::<Cached>();
                Ok::<_, String>((
                    Cached {
                        owner: Arc::downgrade(chart),
                        cells,
                        value,
                    },
                    cost,
                ))
            },
        )?;
        Ok(cached.value.clone())
    }

    fn sample_callback(&mut self, root: NodeId, input: &[f64]) -> Result<Value, String> {
        for &v in input {
            self.inputs
                .push(Value::scalar(math::chart::coordinates::sample_fraction(v)?));
        }
        let result = self.value(root);
        self.inputs.clear();
        // Only invalidate slots evaluated inside the callback. The rest of the
        // frame memo (including static chart arguments) stays hot.
        for id in self.scratch.drain(..) {
            if let Some(page) = &mut self.values[id / SAMPLE_PAGE_SIZE] {
                page[id % SAMPLE_PAGE_SIZE] = None;
            }
        }
        result
    }
}
