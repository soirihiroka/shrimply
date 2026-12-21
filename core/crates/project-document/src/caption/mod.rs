use crate::project::{Color, Time};
use serde::{Deserialize, Serialize};
pub use shrimply_property_model::VerticalAlign;
use uuid::Uuid;

pub mod markup;
pub mod math;

pub fn clean_text_for_speech(source: &str) -> String {
    markup::parse(source)
        .into_iter()
        .map(|span| span.ruby.map_or(span.text, |ruby| ruby.annotation))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptionItem {
    pub id: Uuid,
    pub start: Time,
    pub end: Time,
    pub text: String,
    pub group_id: Option<u64>,
    #[serde(default = "crate::project::default_true")]
    pub styling_enabled: bool,
    #[serde(default = "crate::project::default_true")]
    pub layout_enabled: bool,
    pub h_align: HorizontalAlign,
    pub v_align: VerticalAlign,
    pub position_x: u8,
    pub position_y: u8,
    pub text_color: Color<u8>,
    pub background_color: Color<u8>,
    pub edge_color: Color<u8>,
    pub edge_style: CaptionEdgeStyle,
    pub font: CaptionFont,
    pub font_scale: u16,
    pub writing_direction: CaptionWritingDirection,
}

impl CaptionItem {
    pub fn new(start: Time, end: Time, text: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            start,
            end,
            text,
            group_id: None,
            styling_enabled: false,
            layout_enabled: false,
            h_align: HorizontalAlign::Center,
            v_align: VerticalAlign::Bottom,
            position_x: 50,
            position_y: 90,
            text_color: Color::<u8>::WHITE,
            background_color: Color::<u8>::from_rgba(8, 8, 8, 191),
            edge_color: Color::<u8>::from_rgb(34, 34, 34),
            edge_style: CaptionEdgeStyle::None,
            font: CaptionFont::Roboto,
            font_scale: 100,
            writing_direction: CaptionWritingDirection::Horizontal,
        }
    }
}

snake_enum! {
    pub enum HorizontalAlign {
        Left,
        #[default]
        Center,
        Right,
    }
}

snake_enum! {
    #[repr(u8)]
    pub enum CaptionEdgeStyle {
        #[default]
        None,
        HardShadow,
        Bevel,
        Glow,
        SoftShadow,
    }
}

snake_enum! {
    #[repr(u8)]
    pub enum CaptionFont {
        #[default]
        Roboto,
        MonospaceSerif,
        Serif,
        MonospaceSans,
        Casual,
        Cursive,
        SmallCapitals,
    }
}

snake_enum! {
    #[repr(u8)]
    pub enum CaptionWritingDirection {
        #[default]
        Horizontal,
        VerticalRightToLeft,
        VerticalLeftToRight,
        RotatedLeftToRight,
        RotatedRightToLeft,
    }
}

pub fn font_name(font: CaptionFont) -> &'static str {
    match font {
        CaptionFont::Roboto => "Roboto",
        CaptionFont::MonospaceSerif => "Courier New",
        CaptionFont::Serif => "Times New Roman",
        CaptionFont::MonospaceSans => "Lucida Console",
        CaptionFont::Casual => "Comic Sans MS",
        CaptionFont::Cursive => "Monotype Corsiva",
        CaptionFont::SmallCapitals => "Arial",
    }
}

#[derive(Clone, Copy)]
pub struct Style {
    pub text_color: Color<u8>,
    pub bg_color: Color<u8>,
    pub edge_color: Color<u8>,
    pub edge_style: CaptionEdgeStyle,
    pub font: CaptionFont,
    pub font_scale: u16,
    pub h_align: HorizontalAlign,
    pub v_align: VerticalAlign,
    pub pos: (u8, u8),
}

pub fn resolve_style(item: &CaptionItem, default_bg: Color<u8>) -> Style {
    let mut s = Style {
        text_color: Color::WHITE,
        bg_color: default_bg,
        edge_color: Color::from_rgb(34, 34, 34),
        edge_style: CaptionEdgeStyle::None,
        font: CaptionFont::Roboto,
        font_scale: 100,
        h_align: HorizontalAlign::Center,
        v_align: VerticalAlign::Bottom,
        pos: (50, 90),
    };
    if item.styling_enabled {
        s.text_color = item.text_color;
        s.bg_color = item.background_color;
        s.edge_color = item.edge_color;
        s.edge_style = item.edge_style;
        s.font = item.font;
        s.font_scale = item.font_scale;
    }
    if item.layout_enabled {
        s.h_align = item.h_align;
        s.v_align = item.v_align;
        s.pos = (item.position_x, item.position_y);
    }
    s
}

impl CaptionItem {
    pub fn text_clip(
        &self,
        canvas: crate::CanvasSize,
        font_size: f32,
        background: Color<u8>,
    ) -> crate::VideoItem {
        use crate::project::{
            FontFamily, TextDirection, TextFontStyle, TextHorizontalAlign, VideoItem,
            VideoItemContent,
        };
        use panko_geometry::Size2D;
        let mut clip = VideoItem::text_item(canvas, self.start, self.end);
        clip.id = self.id;
        clip.group_id = self.group_id;
        let style = resolve_style(self, background);
        let size = canvas.size_2d();
        let scale = math::caption_scale(size);
        clip.transform
            .position
            .set_const(math::anchor(style, size, scale));
        let VideoItemContent::Text(text) = &mut clip.content else {
            unreachable!()
        };
        let mut spans = markup::parse(&self.text);
        // Keep uniform emphasis editable through the clip-wide font controls.
        if !spans.is_empty() && spans.iter().all(|s| s.bold) {
            text.font_weight.set_const(700.);
            for span in &mut spans {
                span.bold = false;
            }
        }
        if !spans.is_empty() && spans.iter().all(|s| s.italic) {
            text.font_style.set_const(TextFontStyle::Italic);
            for span in &mut spans {
                span.italic = false;
            }
        }
        let (content, styles) = markup::styled_text(&spans);
        text.text.set_const(content);
        text.inline_styles = styles;
        text.font_families = vec![FontFamily::Local {
            name: font_name(style.font).into(),
        }];
        text.font_size
            .set_const(math::font_size(style, font_size, scale));
        text.color.set_const(style.text_color);
        text.background_color.set_const(style.bg_color);
        text.background_padding.set_const(math::PADDING * scale);
        text.h_align.set_const(match style.h_align {
            HorizontalAlign::Left => TextHorizontalAlign::Left,
            HorizontalAlign::Center => TextHorizontalAlign::Center,
            HorizontalAlign::Right => TextHorizontalAlign::Right,
        });
        text.v_align.set_const(style.v_align);
        if self.writing_direction != CaptionWritingDirection::Horizontal {
            text.direction.set_const(TextDirection::Vertical);
        }
        match style.edge_style {
            CaptionEdgeStyle::None => {}
            CaptionEdgeStyle::HardShadow | CaptionEdgeStyle::SoftShadow => {
                text.shadow_color.set_const(style.edge_color);
                text.shadow_distance
                    .set_const(2. * std::f32::consts::SQRT_2 * scale);
                text.shadow_direction_degrees.set_const(45.);
                if style.edge_style == CaptionEdgeStyle::SoftShadow {
                    text.shadow_blur.set_const(scale);
                }
            }
            CaptionEdgeStyle::Glow | CaptionEdgeStyle::Bevel => {
                text.outline_color.set_const(style.edge_color);
                text.outline_width.set_const(scale);
            }
        }
        clip
    }
}
