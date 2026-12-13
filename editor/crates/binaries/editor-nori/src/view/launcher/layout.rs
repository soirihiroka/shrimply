use super::MARGIN;
use nori_ui::canvas::{FontId, TextOptions, sp, with_typography};
use nori_ui::layout::{Direction, Item, Stack, column, row};
use panko::{Vec2, vec2};
use shrimply_components_nori::Rect;

// Match the GTK launcher's NavigationSplitView and clamped project column.
const SIDEBAR_WIDTH: f32 = 212.;
const IDENTITY_GAP: f32 = 8.;
pub(super) const ACTION_SIZE: f32 = 34.0;
pub(super) const TOOL_GAP: f32 = 6.0;
pub(super) const CARD_GAP: f32 = 8.0;
const LOGO_SIZE: f32 = 56.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Metrics {
    pub size: Vec2,
    pub leading: bool,
    pub style: nori_ui::Style,
    pub text: TextOptions,
    pub fonts: ika::fonts::FontEpoch,
}

impl Metrics {
    pub fn layout(self) -> Layout {
        // Pointer dispatch can request the same geometry outside composition.
        self.text.scope(|| {
            with_typography(self.style.typography(), || {
                Layout::new(self.size, self.leading, self.style.header_style().height)
            })
        })
    }
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub project_stride: f32,
    pub source_stride: f32,
    pub sidebar: Rect,
    pub projects: Rect,
    pub project_viewport: Rect,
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
    fn new(size: Vec2, leading_caption: bool, header_height: f32) -> Self {
        // AdwNavigationSplitView honors the child's minimum even when the
        // configured minimum and maximum sidebar widths are identical.
        let labels = super::identity().natural_size();
        let minimum = MARGIN * 2. + LOGO_SIZE + IDENTITY_GAP + labels.x;
        let split = nori_ui::SplitView::new(SIDEBAR_WIDTH.max(minimum), 420.)
            .rail(60.)
            .resolve(Rect::from_min_size(Vec2::ZERO, size));
        // AdwClampScrollable and both 20px list margins in launcher-gtk.
        let width = (nori::adaptive::clamp_size(split.split.trailing.width(), sp(400.), sp(600.))
            - 40.)
            .max(0.);
        let line = FontId::body().line_height();
        let subtitle = FontId::supporting().line_height();
        let identity_height = if split.compact {
            LOGO_SIZE
        } else {
            LOGO_SIZE.max(labels.y)
        };
        let search_height = ACTION_SIZE.max(line);
        let content = Rect::from_center_size(split.split.trailing.center(), vec2(width, size.y));
        let [_, toolbar, _, projects] = column(
            content,
            0.0,
            [
                Item::fixed(vec2(width, header_height)),
                Item::fixed(vec2(width, search_height)),
                Item::fixed(vec2(width, MARGIN)),
                Item::stretch(vec2(width, 0.0)),
            ],
        );
        let [search, create, open] = Stack::new(Direction::Row).spacing(TOOL_GAP).resolve(
            toolbar,
            [
                Item::stretch(vec2(0.0, search_height)),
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
                Item::fixed(vec2(rail_width, identity_height)),
                Item::stretch(vec2(rail_width, 0.0)),
                Item::fixed(vec2(rail_width, ACTION_SIZE)),
            ],
        );
        let centered_icon = |bounds: Rect, size: f32| {
            let side = size.min(bounds.width()).min(bounds.height()).max(0.0);
            Rect::from_center_size(bounds.center(), Vec2::splat(side))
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
                IDENTITY_GAP,
                [
                    Item::square(logo_size),
                    Item::stretch(vec2(0.0, identity_height)),
                ],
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
            // GTK project cards have 8px vertical padding, 2px label spacing
            // and 4px outside each row. The sidebar has 8px label margins.
            project_stride: line + subtitle + 2. + 16. + CARD_GAP,
            source_stride: (line + 16.).max(36.) + 2.,
            sidebar: split.split.leading,
            logo,
            identity_labels,
            source_picker,
            sources,
            settings,
            projects,
            project_viewport: Rect::from_min_max(
                vec2(split.split.trailing.left(), projects.top()),
                split.split.trailing.max,
            ),
            search,
            create,
            open,
            compact: split.compact,
        }
    }
}
