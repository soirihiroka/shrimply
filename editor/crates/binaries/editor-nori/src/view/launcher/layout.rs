use super::MARGIN;
use ika::layout::flow::Justify;
use nori_ui::layout::{Direction, Item, Stack, aligned_row, column, row};
use panko::{Vec2, vec2};
use shrimply_components_nori::Rect;

// Match the GTK launcher's NavigationSplitView and clamped project column.
const SIDEBAR: nori_ui::SplitView = nori_ui::SplitView::new(212., 420.).rail(60.);
pub(super) const ACTION_SIZE: f32 = 34.0;
pub(super) const TOOL_GAP: f32 = 6.0;
pub(super) const CARD_GAP: f32 = 8.0;
const LOGO_SIZE: f32 = 56.0;
pub const SOURCE_ROW: f32 = 38.0;
pub const PROJECT_ROW: f32 = 61.0;

#[derive(Clone, Copy)]
pub struct Layout {
    pub sidebar: Rect,
    pub projects: Rect,
    pub sources: Rect,
    pub settings: Rect,
    pub logo: Rect,
    pub identity_labels: Rect,
    pub source_picker: Rect,
    pub search: Rect,
    pub create: Rect,
    pub open: Rect,
    pub compact: bool,
}

impl Layout {
    pub fn new(size: Vec2, leading_caption: bool, header_height: f32) -> Self {
        let split = SIDEBAR.resolve(Rect::from_min_size(Vec2::ZERO, size));
        let inset = (split.split.trailing.width() * 0.068).clamp(20.0, 38.0);
        let width = (split.split.trailing.width() - inset * 2.0).clamp(0.0, 600.0);
        let content = Rect::from_center_size(split.split.trailing.center(), vec2(width, size.y));
        let [_, toolbar, _, projects] = column(
            content,
            0.0,
            [
                Item::fixed(vec2(width, header_height)),
                Item::fixed(vec2(width, ACTION_SIZE)),
                Item::fixed(vec2(width, MARGIN)),
                Item::stretch(vec2(width, 0.0)),
            ],
        );
        let [search, create, open] = Stack::new(Direction::Row).spacing(TOOL_GAP).resolve(
            toolbar,
            [
                Item::stretch(vec2(0.0, ACTION_SIZE)),
                Item::square(ACTION_SIZE),
                Item::square(ACTION_SIZE),
            ],
        );
        let sidebar_padding = if split.compact { TOOL_GAP } else { MARGIN };
        let [_, sidebar_body] = column(
            split.split.leading,
            0.0,
            [
                Item::fixed(vec2(
                    split.split.leading.width(),
                    if leading_caption { header_height } else { 0.0 },
                )),
                Item::stretch(vec2(split.split.leading.width(), 0.0)),
            ],
        );
        let sidebar_body = sidebar_body.outset(vec2(-sidebar_padding, -MARGIN));
        let rail_width = sidebar_body.width();
        let [identity, sources, settings_row] = column(
            sidebar_body,
            MARGIN,
            [
                Item::fixed(vec2(rail_width, LOGO_SIZE)),
                Item::stretch(vec2(rail_width, 0.0)),
                Item::fixed(vec2(rail_width, ACTION_SIZE)),
            ],
        );
        let centered_icon = |bounds: Rect, size: f32| {
            aligned_row(bounds, 0.0, Justify::Center, &[Item::square(size)])[0]
        };
        let logo_size = LOGO_SIZE.min(identity.width());
        let (logo, identity_labels, settings) = if split.compact {
            (
                centered_icon(identity, logo_size),
                Rect::default(),
                centered_icon(settings_row, ACTION_SIZE),
            )
        } else {
            let [logo, labels] = row(
                identity,
                TOOL_GAP,
                [Item::square(logo_size), Item::stretch(vec2(0.0, LOGO_SIZE))],
            );
            let [settings, _] = row(
                settings_row,
                0.0,
                [
                    Item::square(ACTION_SIZE),
                    Item::stretch(vec2(0.0, ACTION_SIZE)),
                ],
            );
            (logo, labels, settings)
        };
        let [source_picker_row, _] = column(
            sources,
            0.0,
            [
                Item::fixed(vec2(sources.width(), ACTION_SIZE)),
                Item::stretch(vec2(sources.width(), 0.0)),
            ],
        );
        let source_picker = centered_icon(source_picker_row, ACTION_SIZE);
        Self {
            sidebar: split.split.leading,
            logo,
            identity_labels,
            source_picker,
            sources,
            settings,
            projects,
            search,
            create,
            open,
            compact: split.compact,
        }
    }
}
