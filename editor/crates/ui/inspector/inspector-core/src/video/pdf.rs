use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use shrimply_pdf::PageSize;
use shrimply_project_document::project::{Asset, Transform, VideoItemContent};
use shrimply_property_model::timeline_value::TimelineBase;

use crate::{
    ControlKind, InspectorControl, InspectorController, InspectorItem, InspectorSection,
    InspectorTarget, NumberSpec, model_catalog::AsyncAssetCache,
};

pub const PAGE_PATH: &str = "/content/page";

#[derive(Clone, Debug, PartialEq)]
pub enum PdfPages {
    Loading,
    Ready(Arc<[PageSize]>),
    Failed(String),
}

type PageCache = AsyncAssetCache<PathBuf, Result<Arc<[PageSize]>, String>>;

fn cache() -> &'static Mutex<PageCache> {
    static CACHE: OnceLock<Mutex<PageCache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

pub(crate) fn pages(source: &Asset) -> PdfPages {
    let snapshot = match source.snapshot() {
        Ok(s) => s,
        Err(error) => return PdfPages::Failed(error),
    };
    let key = snapshot.path().to_path_buf();
    let loader = snapshot.clone();
    match cache()
        .lock()
        .expect("PDF page cache poisoned")
        .get_or_spawn(key, snapshot, move || {
            loader
                .read()
                .and_then(shrimply_pdf::page_sizes)
                .map(Arc::<[PageSize]>::from)
        }) {
        None => PdfPages::Loading,
        Some(Ok(pages)) => PdfPages::Ready(pages),
        Some(Err(error)) => PdfPages::Failed(error),
    }
}

pub(crate) fn poll_pages() -> bool {
    cache().lock().expect("PDF page cache poisoned").poll()
}

pub(crate) fn card(item: &shrimply_project_document::project::VideoItem) -> InspectorItem {
    let VideoItemContent::Pdf(pdf) = &item.content else {
        panic!("PDF inspector card requires a PDF video item")
    };
    let mut section = InspectorSection::default();
    match pages(&item.file) {
        PdfPages::Loading => {
            section.add(
                InspectorControl::new(ControlKind::InfoLoading, "", "").value("Loading pages…"),
            );
        }
        PdfPages::Failed(error) => {
            section.add(InspectorControl::new(ControlKind::ReadOnly, "", "Error").value(error));
        }
        PdfPages::Ready(pages) => {
            let last_page = u32::try_from(pages.len() - 1).expect("PDF page count must fit u32");
            let page_count = if pages.len() == 1 {
                shrimply_i18n::text("1 page").into_owned()
            } else {
                shrimply_i18n::text_args("%{count} pages", &[("count", pages.len().to_string())])
            };
            section.add(
                InspectorControl::new(ControlKind::Number, PAGE_PATH, "Page")
                    .subtitle(page_count)
                    .value((pdf.page.min(last_page) + 1).to_string())
                    .number(NumberSpec {
                        minimum: 1.0,
                        maximum: pages.len() as f64,
                        drag_step: 1.0,
                        digits: 0,
                        ..NumberSpec::default()
                    })
                    .integer()
                    .immediate_commit("pdf-page"),
            );
        }
    }
    InspectorItem::new("pdf", "PDF", section).reset_video_field(
        PAGE_PATH,
        serde_json::Value::from(0),
        "reset-pdf-page",
    )
}

impl InspectorController {
    pub(crate) fn normalize_pdf_page(&self, target: &InspectorTarget) -> Result<(), String> {
        let InspectorTarget::Item(address) = target else {
            return Ok(());
        };
        let (source, selected_page) = {
            let project = self.project.borrow();
            let Some(item) = project.video_item(address) else {
                return Ok(());
            };
            let VideoItemContent::Pdf(pdf) = &item.content else {
                return Ok(());
            };
            (item.file.clone(), pdf.page)
        };
        let PdfPages::Ready(pages) = pages(&source) else {
            return Ok(());
        };
        let last_page = u32::try_from(pages.len() - 1).expect("PDF page count must fit u32");
        self.set_pdf_page(target, selected_page.min(last_page), "normalize-pdf-page")
    }

    pub(crate) fn set_pdf_page(
        &self,
        target: &InspectorTarget,
        page: u32,
        commit_name: &str,
    ) -> Result<(), String> {
        super::validate_video_edit(target, commit_name)?;
        let InspectorTarget::Item(address) = target else {
            unreachable!("validated PDF target must be a video item")
        };
        let source = {
            let project = self.project.borrow();
            let item = project
                .video_item(address)
                .ok_or("video item is no longer available")?;
            if !matches!(item.content, VideoItemContent::Pdf(_)) {
                return Err("video item is not a PDF".to_string());
            }
            item.file.clone()
        };
        let pages = match pages(&source) {
            PdfPages::Ready(pages) => pages,
            PdfPages::Loading => return Err("PDF pages are still loading".to_string()),
            PdfPages::Failed(error) => return Err(error),
        };
        let size = pages
            .get(page as usize)
            .copied()
            .ok_or_else(|| format!("PDF page {} does not exist", page.saturating_add(1)))?;
        self.edit_video_item(target, commit_name, true, |item| {
            let VideoItemContent::Pdf(pdf) = &item.content else {
                return Err("video item is not a PDF".into());
            };
            if pdf.page == page
                && item.source_width == size.width
                && item.source_height == size.height
            {
                return Ok(false);
            }
            let old_center =
                panko::Vec2::new(item.source_width as f32, item.source_height as f32) * 0.5;
            let new_center = panko::Vec2::new(size.width as f32, size.height as f32) * 0.5;
            recenter_default_anchor(&mut item.transform, old_center, new_center);
            if let Some(transform) = &mut item.default_transform {
                recenter_default_anchor(transform, old_center, new_center);
            }
            let VideoItemContent::Pdf(pdf) = &mut item.content else {
                unreachable!()
            };
            pdf.page = page;
            item.source_width = size.width;
            item.source_height = size.height;
            Ok(true)
        })
    }
}

fn recenter_default_anchor(transform: &mut Transform, old: panko::Vec2, new: panko::Vec2) {
    if transform.anchor.expression.is_none()
        && let TimelineBase::Const(anchor) = &mut transform.anchor.base
        && *anchor == old
    {
        *anchor = new;
    }
}
