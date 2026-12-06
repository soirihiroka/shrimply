use adw::prelude::*;
use gtk::{gdk, glib};
use shrimply_code_editor_ffi::Editor;
use shrimply_components_gtk::{canvas::TimelineRenderer, tr, ui::code_editor_surface};
use shrimply_components_nori::canvas::{Color, FontId, Rect, TimelinePainter, UVec2, vec2};
use shrimply_inspector_core::video::ebi_inspection::{Inspection, Node, Source};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use super::InspectorContext;

#[derive(Clone)]
pub(super) struct Draft {
    original: Rc<RefCell<Arc<str>>>,
    editor: Rc<RefCell<Editor>>,
}

pub(super) type Drafts = Rc<RefCell<HashMap<PathBuf, Draft>>>;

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
            .or_insert_with(|| Draft {
                original: Rc::new(RefCell::new(text.clone())),
                editor: Rc::new(RefCell::new(Editor::script(text.to_string()))),
            })
            .clone();
        if draft.editor.borrow().source() == draft.original.borrow().as_ref()
            && *draft.original.borrow() != text
        {
            draft.editor.borrow_mut().synchronize(text.to_string());
            *draft.original.borrow_mut() = text;
        }
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let filename = gtk::Label::builder()
            .label(source.path().to_string_lossy().as_ref())
            .ellipsize(gtk::pango::EllipsizeMode::Start)
            .hexpand(true)
            .xalign(0.0)
            .build();
        filename.set_tooltip_text(Some(source.path().to_string_lossy().as_ref()));
        toolbar.append(&filename);
        let save = gtk::Button::with_label(tr!("Save").as_ref());
        let discard = gtk::Button::with_label(tr!("Discard draft").as_ref());
        discard.set_visible(false);
        toolbar.append(&discard);
        toolbar.append(&save);
        root.append(&toolbar);
        let message = status("");
        message.set_visible(false);
        let save_source: Rc<dyn Fn()> = Rc::new({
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
                if let Some(discard) = discard.upgrade() {
                    discard.set_visible(result.is_err());
                }
                if let Some(message) = message.upgrade() {
                    if let Err(error) = result {
                        message.set_text(&error);
                        message.set_visible(true);
                    } else {
                        message.set_visible(false);
                    }
                }
            }
        });
        save.connect_clicked({
            let save_source = save_source.clone();
            move |_| save_source()
        });
        let surface = code_editor_surface(
            draft.editor.clone(),
            Rc::new(|_| {}),
            Rc::new(|| {}),
            400,
            None,
        );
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
                match controller.read_ebi_source(&source) {
                    Ok(text) => {
                        let mut editor = draft.editor.borrow_mut();
                        editor.focus(false);
                        editor.synchronize(text.to_string());
                        *draft.original.borrow_mut() = text;
                        discard.set_visible(false);
                        message.set_visible(false);
                        surface.queue_render();
                    }
                    Err(error) => message.set_text(&error),
                }
            }
        ));
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            if key == gdk::Key::s
                && modifiers.contains(gdk::ModifierType::CONTROL_MASK)
                && !modifiers
                    .intersects(gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::ALT_MASK)
            {
                save_source();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        surface.add_controller(keys);
        root.append(&surface);
        root.append(&message);
    });
    root.upcast()
}

pub(super) fn inspect(inspection: &Inspection) -> gtk::Widget {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if let Some(diagnostic) = &inspection.diagnostic {
        panel.append(&status(diagnostic));
    }
    if let Some(tree) = &inspection.tree {
        panel.append(&tree_view(tree.clone()));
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

const ROW: f64 = 26.0;
const HEIGHT: i32 = 338;

struct Tree {
    root: Arc<Node>,
    rows: Vec<(Vec<usize>, Arc<Node>)>,
    open: HashSet<Vec<usize>>,
}

impl Tree {
    fn rebuild(&mut self) {
        fn append(
            node: &Arc<Node>,
            path: &mut Vec<usize>,
            open: &HashSet<Vec<usize>>,
            rows: &mut Vec<(Vec<usize>, Arc<Node>)>,
        ) {
            rows.push((path.clone(), node.clone()));
            if open.contains(path) {
                for (index, child) in node.children.iter().enumerate() {
                    path.push(index);
                    append(child, path, open, rows);
                    path.pop();
                }
            }
        }
        self.rows.clear();
        append(&self.root, &mut Vec::new(), &self.open, &mut self.rows);
    }

    fn toggle(&mut self, index: usize) -> bool {
        let Some((path, _)) = self
            .rows
            .get(index)
            .filter(|(_, node)| !node.children.is_empty())
        else {
            return false;
        };
        if !self.open.remove(path) {
            self.open.insert(path.clone());
        }
        self.rebuild();
        true
    }
}

fn tree_view(root: Arc<Node>) -> gtk::Box {
    let tree = Rc::new(RefCell::new(Tree {
        root,
        rows: Vec::new(),
        open: HashSet::from([Vec::new()]),
    }));
    tree.borrow_mut().rebuild();
    let host = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let area = gtk::GLArea::builder()
        .auto_render(false)
        .hexpand(true)
        .height_request(HEIGHT)
        .build();
    let adjustment = gtk::Adjustment::new(
        0.0,
        0.0,
        tree.borrow().rows.len() as f64 * ROW,
        ROW,
        f64::from(HEIGHT),
        f64::from(HEIGHT),
    );
    let scrollbar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&adjustment));
    scrollbar.set_visible(adjustment.upper() > adjustment.page_size());
    host.append(&area);
    host.append(&scrollbar);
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
            if tree.toggle(((y + adjustment.value()) / ROW).floor() as usize) {
                adjustment.set_upper(tree.rows.len() as f64 * ROW);
                scrollbar.set_visible(adjustment.upper() > adjustment.page_size());
                area.queue_render();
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
            adjustment.set_value((before + dy * ROW).clamp(0.0, limit));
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
    let first = (offset / ROW).floor() as usize;
    for (index, (path, node)) in tree
        .rows
        .iter()
        .enumerate()
        .skip(first)
        .take((f64::from(height) / ROW) as usize + 2)
    {
        let y = index as f64 * ROW - offset;
        let bounds = Rect::from_xywh(0.0, y as f32, width, ROW as f32);
        let hovered = hover.is_some_and(|hover| (y..y + ROW).contains(&hover));
        let row = nori::button::Button::default().draw(
            nori::button::Config::new(bounds, foreground)
                .style(nori::button::Style::Flat)
                .interaction(hovered, false),
        );
        painter.canvas().rounded_rect(row.background);
        let x = (path.len() as f32 * 14.0 + 5.0).min((width - 40.0).max(0.0));
        if !node.children.is_empty() {
            let center = vec2(x + 6.0, y as f32 + ROW as f32 / 2.0);
            let direction = if tree.open.contains(path) {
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
        let label = match &node.detail {
            Some(detail) => format!("<{}>  {detail}", node.tag),
            None => format!("<{}>", node.tag),
        };
        painter.system_text_ellipsized(
            Rect::from_xywh(x + 16.0, y as f32, (width - x - 20.0).max(0.0), ROW as f32),
            label,
            FontId::proportional(12.0),
            foreground,
        );
    }
}
