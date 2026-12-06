use adw::prelude::*;
use gtk::{gdk, glib};
use shrimply_code_editor_ffi::Editor;
use shrimply_components_gtk::{canvas::TimelineRenderer, tr, ui::code_editor_surface};
use shrimply_components_nori::canvas::{Color, FontId, Rect, TimelinePainter, UVec2, vec2};
use shrimply_inspector_core::{
    InspectorTarget,
    list::InspectorListState,
    video::ebi_inspection::{Inspection, Node, Source},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use super::InspectorContext;

const AUTOSAVE_DELAY: Duration = Duration::from_millis(750);
pub(super) const CODE_SURFACE_CLASS: &str = "ebi-code-surface";

pub(super) struct Draft {
    original: RefCell<Arc<str>>,
    editor: Rc<RefCell<Editor>>,
    error: RefCell<Option<String>>,
}

pub(super) type Drafts = Rc<RefCell<HashMap<PathBuf, Rc<Draft>>>>;

pub(super) fn code(context: &InspectorContext, source: Source) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_vexpand(true);
    let controller = context.inspector_core.clone();
    let drafts = context.ebi_drafts.clone();
    let target = context.list_target.clone();
    root.connect_map(move |root| {
        if root.first_child().is_some() {
            return;
        }
        let text = match controller.read_ebi_source(&source) {
            Ok(text) => text,
            Err(error) => {
                root.append(&status(&error));
                return;
            }
        };
        let draft = drafts
            .borrow_mut()
            .entry(source.path().to_owned())
            .or_insert_with(|| {
                Rc::new(Draft {
                    original: RefCell::new(text.clone()),
                    editor: Rc::new(RefCell::new(Editor::script(text.to_string()))),
                    error: RefCell::new(None),
                })
            })
            .clone();
        if draft.editor.borrow().source() == draft.original.borrow().as_ref()
            && *draft.original.borrow() != text
        {
            draft.editor.borrow_mut().synchronize(text.to_string());
            *draft.original.borrow_mut() = text;
            draft.error.borrow_mut().take();
        }

        let message = status(draft.error.borrow().as_deref().unwrap_or_default());
        let discard = gtk::Button::with_label(tr!("Discard draft").as_ref());
        message.set_visible(draft.error.borrow().is_some());
        discard.set_visible(message.is_visible());
        let save = Rc::new({
            let message = message.downgrade();
            let discard = discard.downgrade();
            let source = source.clone();
            let target = target.clone();
            let controller = controller.clone();
            let draft = draft.clone();
            move || {
                let text = draft.editor.borrow().source().to_owned();
                let result =
                    controller.save_ebi_source(&target, &source, &draft.original.borrow(), &text);
                if result.is_ok() {
                    *draft.original.borrow_mut() = Arc::from(text);
                }
                let error = result.err();
                if let Some(discard) = discard.upgrade() {
                    discard.set_visible(error.is_some());
                }
                if let Some(message) = message.upgrade() {
                    message.set_text(error.as_deref().unwrap_or_default());
                    message.set_visible(error.is_some());
                }
                *draft.error.borrow_mut() = error;
            }
        });
        let pending = Rc::new(Cell::new(None::<glib::SourceId>));
        let cancel_pending = {
            let pending = pending.clone();
            move || {
                if let Some(timer) = pending.take() {
                    timer.remove();
                    true
                } else {
                    false
                }
            }
        };
        let flush: Rc<dyn Fn()> = Rc::new({
            let save = save.clone();
            let cancel_pending = cancel_pending.clone();
            move || {
                if cancel_pending() {
                    save();
                }
            }
        });
        let changed = Rc::new({
            let cancel_pending = cancel_pending.clone();
            move |_| {
                cancel_pending();
                let timer_pending = pending.clone();
                let save = save.clone();
                pending.set(Some(glib::timeout_add_local_once(
                    AUTOSAVE_DELAY,
                    move || {
                        timer_pending.take();
                        save();
                    },
                )));
            }
        });
        let surface = code_editor_surface(draft.editor.clone(), changed, flush.clone(), 400, None);
        surface.add_css_class(CODE_SURFACE_CLASS);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed({
            let flush = flush.clone();
            move |_, key, _, modifiers| {
                let modifiers = modifiers & gtk::accelerator_get_default_mod_mask();
                if key == gdk::Key::s && modifiers == gdk::ModifierType::CONTROL_MASK {
                    flush();
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        });
        surface.add_controller(keys);
        let card = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["card"])
            .overflow(gtk::Overflow::Hidden)
            .build();
        card.append(&surface);
        root.append(&card);
        root.append(&message);
        root.append(&discard);
        surface.connect_unmap(move |_| flush());
        discard.connect_clicked(glib::clone!(
            #[weak]
            surface,
            #[weak]
            message,
            #[strong]
            controller,
            #[strong]
            source,
            move |discard| {
                cancel_pending();
                match controller.read_ebi_source(&source) {
                    Ok(text) => {
                        let mut editor = draft.editor.borrow_mut();
                        editor.focus(false);
                        editor.synchronize(text.to_string());
                        *draft.original.borrow_mut() = text;
                        draft.error.borrow_mut().take();
                        discard.set_visible(false);
                        message.set_visible(false);
                        surface.queue_render();
                    }
                    Err(error) => message.set_text(&error),
                }
            }
        ));
    });
    root.upcast()
}

pub(super) fn inspect(context: &InspectorContext, inspection: &Inspection) -> gtk::Widget {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
    match &inspection.source {
        Source::External(asset) => {
            panel.append(&super::info::file_row(
                asset.path().to_owned(),
                "File Location",
            ));
        }
        source => panel.append(&status(source.path().to_string_lossy().as_ref())),
    }
    if let Some(diagnostic) = &inspection.diagnostic {
        panel.append(&status(diagnostic));
    }
    if let Some(tree) = &inspection.tree {
        panel.append(&tree_view(tree.clone(), context));
    } else if inspection.diagnostic.is_none() {
        panel.append(&status(tr!("Preparing animation…").as_ref()));
    }
    panel.upcast()
}

fn status(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .selectable(true)
        .wrap(true)
        .xalign(0.0)
        .build()
}

const ROW: i32 = 26;
const MAX_ROWS: i32 = 13;

struct Row {
    node: Arc<Node>,
    key: String,
    depth: usize,
    expanded: bool,
}

impl Row {
    fn label(&self) -> String {
        match &self.node.detail {
            Some(detail) => format!("{}  {detail}", self.node.label),
            None => self.node.label.clone(),
        }
    }
}

struct Tree {
    root: Arc<Node>,
    rows: Vec<Row>,
    state: Rc<RefCell<InspectorListState>>,
    target: InspectorTarget,
}

impl Tree {
    fn rebuild(&mut self) {
        fn append(
            rows: &mut Vec<Row>,
            node: &Arc<Node>,
            key: String,
            depth: usize,
            state: &InspectorListState,
            target: &InspectorTarget,
        ) {
            let expanded = !node.children.is_empty()
                && state.expanded_or(target, &key, depth < 2 || key == "ebi-tree/1/0");
            rows.push(Row {
                node: node.clone(),
                key: key.clone(),
                depth,
                expanded,
            });
            if expanded {
                for (index, child) in node.children.iter().enumerate() {
                    append(
                        rows,
                        child,
                        format!("{key}/{index}"),
                        depth + 1,
                        state,
                        target,
                    );
                }
            }
        }
        self.rows.clear();
        append(
            &mut self.rows,
            &self.root,
            "ebi-tree".into(),
            0,
            &self.state.borrow(),
            &self.target,
        );
    }

    fn toggle(&mut self, index: usize) -> bool {
        let Some(row) = self
            .rows
            .get(index)
            .filter(|row| !row.node.children.is_empty())
        else {
            return false;
        };
        self.state
            .borrow_mut()
            .set_expanded(&self.target, &row.key, !row.expanded);
        self.rebuild();
        true
    }

    fn fit(&self, area: &gtk::GLArea, scrollbar: &gtk::Scrollbar) {
        let total = self.rows.len() as f64 * f64::from(ROW);
        let height = self.rows.len().min(MAX_ROWS as usize) as i32 * ROW;
        let page = f64::from(height);
        let adjustment = scrollbar.adjustment();
        adjustment.configure(
            adjustment.value().min(total - page),
            0.0,
            total,
            f64::from(ROW),
            page,
            page,
        );
        area.set_height_request(height);
        scrollbar.set_visible(total > page);
        area.queue_render();
    }
}

fn tree_view(root: Arc<Node>, context: &InspectorContext) -> gtk::Box {
    let tree = Rc::new(RefCell::new(Tree {
        root,
        rows: Vec::new(),
        state: context.list_state.clone(),
        target: context.list_target.clone(),
    }));
    tree.borrow_mut().rebuild();
    let host = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let area = gtk::GLArea::builder()
        .auto_render(false)
        .has_tooltip(true)
        .hexpand(true)
        .build();
    let adjustment = gtk::Adjustment::new(0.0, 0.0, 0.0, f64::from(ROW), 0.0, 0.0);
    let scrollbar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&adjustment));
    tree.borrow().fit(&area, &scrollbar);
    host.append(&area);
    host.append(&scrollbar);
    area.connect_query_tooltip({
        let tree = tree.clone();
        let adjustment = adjustment.clone();
        move |_, _, y, keyboard, tooltip| {
            let index = ((f64::from(y) + adjustment.value()) / f64::from(ROW)) as usize;
            if !keyboard && let Some(row) = tree.borrow().rows.get(index) {
                tooltip.set_text(Some(&row.label()));
                return true;
            }
            false
        }
    });
    let cursor = Rc::new(Cell::new(None));
    let renderer = Rc::new(RefCell::new(TimelineRenderer::new()));
    area.connect_render({
        let (tree, adjustment, cursor, renderer) = (
            tree.clone(),
            adjustment.clone(),
            cursor.clone(),
            renderer.clone(),
        );
        move |area, _| {
            let scale = area.scale_factor().max(1);
            let size = UVec2::new(
                (area.width().max(1) * scale) as u32,
                (area.height().max(1) * scale) as u32,
            );
            let foreground = if adw::StyleManager::for_display(&area.display()).is_dark() {
                Color::WHITE
            } else {
                Color::BLACK
            };
            if let Err(error) =
                renderer
                    .borrow_mut()
                    .draw(size, scale as f32, Color::TRANSPARENT, |painter| {
                        draw_tree(
                            &tree.borrow(),
                            painter,
                            [area.width(), area.height()],
                            adjustment.value(),
                            cursor.get(),
                            foreground,
                        );
                    })
            {
                tracing::warn!(%error, "Could not draw the Ebi animation tree");
            }
            glib::Propagation::Stop
        }
    });
    area.connect_unrealize(move |area| {
        area.make_current();
        renderer.borrow_mut().destroy();
    });
    let click = gtk::GestureClick::new();
    click.set_button(1);
    click.connect_released(glib::clone!(
        #[weak]
        area,
        #[weak]
        scrollbar,
        #[strong]
        adjustment,
        #[strong]
        tree,
        move |_, _, _, y| {
            let mut tree = tree.borrow_mut();
            if tree.toggle(((y + adjustment.value()) / f64::from(ROW)).floor() as usize) {
                tree.fit(&area, &scrollbar);
            }
        }
    ));
    area.add_controller(click);
    let motion = gtk::EventControllerMotion::new();
    motion.connect_motion(glib::clone!(
        #[weak]
        area,
        #[strong]
        cursor,
        move |_, _, y| {
            cursor.set(Some(y));
            area.queue_render();
        }
    ));
    motion.connect_leave(glib::clone!(
        #[weak]
        area,
        move |_| {
            cursor.set(None);
            area.queue_render();
        }
    ));
    area.add_controller(motion);
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    scroll.connect_scroll(glib::clone!(
        #[strong]
        adjustment,
        move |_, _, dy| {
            let before = adjustment.value();
            let limit = (adjustment.upper() - adjustment.page_size()).max(0.0);
            adjustment.set_value((before + dy * f64::from(ROW)).clamp(0.0, limit));
            if before == adjustment.value() {
                glib::Propagation::Proceed
            } else {
                glib::Propagation::Stop
            }
        }
    ));
    area.add_controller(scroll);
    adjustment.connect_value_changed(glib::clone!(
        #[weak]
        area,
        move |_| area.queue_render()
    ));
    host
}

fn draw_tree(
    tree: &Tree,
    painter: &TimelinePainter<'_>,
    viewport: [i32; 2],
    offset: f64,
    hover: Option<f64>,
    foreground: Color,
) {
    let [width, height] = viewport;
    let width = width.max(1) as f32;
    let row_height = f64::from(ROW);
    let first = (offset / row_height).floor() as usize;
    for (index, entry) in tree
        .rows
        .iter()
        .enumerate()
        .skip(first)
        .take((f64::from(height) / row_height) as usize + 2)
    {
        let node = &entry.node;
        let y = index as f64 * row_height - offset;
        let bounds = Rect::from_xywh(0.0, y as f32, width, ROW as f32);
        let hovered = hover.is_some_and(|hover| (y..y + row_height).contains(&hover));
        let row = nori::button::Button::default().draw(
            nori::button::Config::new(bounds, foreground)
                .style(nori::button::Style::Flat)
                .interaction(hovered, false),
        );
        painter.canvas().rounded_rect(row.background);
        let x = (entry.depth as f32 * 14.0 + 5.0).min((width - 40.0).max(0.0));
        if !node.children.is_empty() {
            let center = vec2(x + 6.0, y as f32 + ROW as f32 / 2.0);
            let direction = if entry.expanded {
                [vec2(-4.0, -2.0), vec2(4.0, -2.0), vec2(0.0, 3.0)]
            } else {
                [vec2(-2.0, -4.0), vec2(-2.0, 4.0), vec2(3.0, 0.0)]
            };
            painter.convex_polygon(
                &direction.map(|point| center + point),
                foreground,
                shrimply_components_nori::canvas::Stroke::none(),
            );
        }
        painter.system_text_ellipsized(
            Rect::from_xywh(x + 16.0, y as f32, (width - x - 20.0).max(0.0), ROW as f32),
            entry.label(),
            FontId::proportional(12.0),
            foreground,
        );
    }
}
