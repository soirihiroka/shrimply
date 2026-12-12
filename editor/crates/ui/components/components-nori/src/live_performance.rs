use nori_ui::{Label, canvas::TextEnvironment, label::WrappedLabel};
use shrimply_components_core::performance::{self, PerformanceRows};
use std::time::Instant;

/// Mounted only while the inspector is visible. Scrolling reuses the shaped rows.
pub struct LivePerformance {
    rows: PerformanceRows,
    next: Instant,
    layout: Option<(f32, TextEnvironment)>,
    description: std::cell::OnceCell<String>,
    labels: Vec<WrappedLabel>,
}

impl LivePerformance {
    pub fn new(now: Instant) -> Self {
        let mut rows = PerformanceRows::default();
        rows.refresh();
        Self {
            rows,
            next: now + performance::REFRESH_INTERVAL,
            layout: None,
            description: Default::default(),
            labels: Vec::new(),
        }
    }

    pub fn poll(&mut self, now: Instant) -> bool {
        if now < self.next {
            return false;
        }
        self.next = now + performance::REFRESH_INTERVAL;
        if !self.rows.refresh() {
            return false;
        }
        self.layout = None;
        self.description.take();
        true
    }

    pub fn clear(&mut self) {
        performance::clear();
        *self = Self::new(Instant::now());
    }

    pub fn description(&self) -> &str {
        self.description.get_or_init(|| {
            use std::fmt::Write;
            let mut text = String::new();
            for row in self.rows.rows() {
                writeln!(text, "{}. {}", row.title, row.subtitle).unwrap();
            }
            text
        })
    }

    pub fn labels(&mut self, width: f32) -> &[WrappedLabel] {
        let layout = (width, TextEnvironment::current());
        if self.layout.as_ref() != Some(&layout) {
            self.layout = Some(layout);
            self.labels.clear();
            self.labels.extend(self.rows.rows().iter().map(|row| {
                Label::new(&row.title)
                    .subtitle(&row.subtitle)
                    .wrapped(width)
            }));
        }
        &self.labels
    }
}
