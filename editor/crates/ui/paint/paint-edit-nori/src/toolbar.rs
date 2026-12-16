//! Paint tool inputs for the Nori preview rail.
use crate::{
    PaintPreviewMode, PaintPreviewState,
    math::{MAX_TOOL_SIZE, MIN_TOOL_SIZE},
};
use shrimply_paint_model::PaintItem;
use shrimply_timeline_value::Time;
use std::rc::Rc;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Pen,
    Fill,
    StrokeTransform,
    Eraser,
    Adjust,
    Size,
    Palette(Uuid),
    Previous,
    Next,
}

impl Action {
    pub fn id(self) -> String {
        match self {
            Self::Palette(id) => return format!("palette:{id}"),
            Self::Pen => "pen",
            Self::Fill => "fill",
            Self::StrokeTransform => "stroke_transform",
            Self::Eraser => "eraser",
            Self::Adjust => "adjust",
            Self::Size => "size",
            Self::Previous => "previous",
            Self::Next => "next",
        }
        .into()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Size {
    label: &'static str,
    pub value: f32,
    pub minimum: f32,
    pub maximum: f32,
    pub step: f32,
    pub page: f32,
}

impl Size {
    pub fn label(self) -> std::borrow::Cow<'static, str> {
        shrimply_i18n::text(self.label)
    }
}

impl PaintPreviewState {
    pub fn toolbar_size(&self) -> Size {
        let fill = self.mode == PaintPreviewMode::Fill;
        let minimum = if fill { 1.0 } else { MIN_TOOL_SIZE };
        Size {
            label: if fill {
                "Fill gap tolerance"
            } else if self.eraser {
                "Eraser width scale"
            } else {
                "Pen width scale"
            },
            value: self.tool_size(),
            minimum,
            maximum: MAX_TOOL_SIZE,
            step: minimum,
            page: if fill { 10.0 } else { 1.0 },
        }
    }
}

pub type Palette = Rc<[(Uuid, panko::Color<u8>)]>;

#[derive(Clone, PartialEq)]
pub struct Tools {
    pub active: Action,
    pub size: Size,
    pub palette: Palette,
    pub selected: usize,
    pub previous: bool,
    pub next: bool,
}

impl Tools {
    pub fn new(
        state: &PaintPreviewState,
        paint: &PaintItem,
        time: Time,
        palette: &mut Palette,
    ) -> Self {
        // Reuse unchanged colors while scrubbing through animated palettes.
        let colors = paint
            .palette
            .iter()
            .map(|e| (e.color.id, e.color.value_at(time)));
        if !palette.iter().copied().eq(colors.clone()) {
            *palette = colors.collect();
        }
        Self {
            active: match state.mode {
                PaintPreviewMode::Fill => Action::Fill,
                PaintPreviewMode::StrokeTransform => Action::StrokeTransform,
                PaintPreviewMode::Pen if state.eraser => Action::Eraser,
                PaintPreviewMode::Pen if state.adjusting => Action::Adjust,
                PaintPreviewMode::Pen => Action::Pen,
            },
            size: state.toolbar_size(),
            selected: state.palette_index.min(palette.len().saturating_sub(1)),
            palette: palette.clone(),
            previous: state.onion_previous,
            next: state.onion_next,
        }
    }
}

pub fn apply(
    state: &mut PaintPreviewState,
    paint: &PaintItem,
    action: Action,
    value: Option<f32>,
) -> Result<(), String> {
    match action {
        Action::Pen => state.set_mode(PaintPreviewMode::Pen),
        Action::Fill => state.set_mode(PaintPreviewMode::Fill),
        Action::StrokeTransform => state.set_mode(PaintPreviewMode::StrokeTransform),
        Action::Eraser => state.set_eraser(!state.eraser),
        Action::Adjust => {
            let adjusting = !state.adjusting;
            state.set_mode(PaintPreviewMode::Pen);
            state.adjusting = adjusting;
        }
        Action::Size => {
            let v = value
                .filter(|v| v.is_finite())
                .ok_or("Paint size requires a finite number")?;
            state.set_tool_size(v);
        }
        Action::Palette(id) => {
            let i = paint
                .palette
                .iter()
                .position(|e| e.color.id == id)
                .ok_or("Paint palette changed; select a color again")?;
            state.select_palette(i, paint.palette.len());
        }
        Action::Previous => state.set_onion_skin(true, !state.onion_previous),
        Action::Next => state.set_onion_skin(false, !state.onion_next),
    }
    Ok(())
}
