//! Shared paint-tool presentation and state transitions for native preview rails.
use crate::{PaintPreviewMode, PaintPreviewState};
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
    pub fn icon(self) -> Option<&'static str> {
        match self {
            Self::Pen => Some("document-edit-symbolic"),
            Self::Fill => Some("bucket-fill-symbolic"),
            Self::Eraser => Some("eraser-symbolic"),
            Self::Adjust => Some("function-exponential-symbolic"),
            Self::StrokeTransform => Some("move-tool-symbolic"),
            _ => None,
        }
    }

    pub fn id(self) -> String {
        match self {
            Self::Pen => "pen".into(),
            Self::Fill => "fill".into(),
            Self::StrokeTransform => "stroke_transform".into(),
            Self::Eraser => "eraser".into(),
            Self::Adjust => "adjust".into(),
            Self::Size => "size".into(),
            Self::Palette(id) => format!("palette:{id}"),
            Self::Previous => "previous".into(),
            Self::Next => "next".into(),
        }
    }

    pub fn parse(id: &str) -> Result<Self, String> {
        Ok(match id {
            "pen" => Self::Pen,
            "fill" => Self::Fill,
            "stroke_transform" => Self::StrokeTransform,
            "eraser" => Self::Eraser,
            "adjust" => Self::Adjust,
            "size" => Self::Size,
            "previous" => Self::Previous,
            "next" => Self::Next,
            _ => Self::Palette(
                id.strip_prefix("palette:")
                    .ok_or("Unknown paint tool")?
                    .parse()
                    .map_err(|_| "Invalid paint palette entry")?,
            ),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub action: Action,
    pub label: String,
    pub icon: Option<&'static str>,
    pub text: Option<String>,
    pub color: Option<[f32; 4]>,
    pub active: bool,
    pub separator: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Size {
    pub label: String,
    pub value: f32,
    pub minimum: f32,
    pub maximum: f32,
    pub step: f32,
    pub page: f32,
    pub digits: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Presentation {
    pub buttons: Vec<Button>,
    pub size: Size,
}

// Point selection can contain every sample in a drawing. Only project the
// fields that affect the rail, so pointer motion never copies the selection.
#[derive(PartialEq)]
struct Tools {
    mode: PaintPreviewMode,
    eraser: bool,
    adjusting: bool,
    size: f32,
    palette_index: usize,
    onion_previous: bool,
    onion_next: bool,
}

#[derive(Default)]
pub struct Cache(Option<(Tools, Rc<Presentation>)>);

impl Cache {
    pub fn resolve(
        &mut self,
        state: &PaintPreviewState,
        paint: &PaintItem,
        time: Time,
    ) -> Rc<Presentation> {
        let tools = Tools {
            mode: state.mode,
            eraser: state.eraser,
            adjusting: state.adjusting,
            size: state.tool_size(),
            palette_index: state.palette_index,
            onion_previous: state.onion_previous,
            onion_next: state.onion_next,
        };
        if let Some((previous, model)) = &self.0
            && *previous == tools
            && model
                .buttons
                .iter()
                .filter_map(|button| button.color.map(|color| (button.action, color)))
                .eq(paint.palette.iter().map(|entry| {
                    (
                        Action::Palette(entry.color.id),
                        entry.color.value_at(time).to_srgba(),
                    )
                }))
        {
            return model.clone();
        }
        let model = Rc::new(Presentation::new(&tools, paint, time));
        self.0 = Some((tools, model.clone()));
        model
    }
}

impl Presentation {
    fn new(state: &Tools, paint: &PaintItem, time: Time) -> Self {
        let mut buttons = [
            (
                Action::Pen,
                "Pen (B)",
                state.mode == PaintPreviewMode::Pen && !state.eraser && !state.adjusting,
            ),
            (
                Action::Fill,
                "Fill (F)",
                state.mode == PaintPreviewMode::Fill,
            ),
            (Action::Eraser, "Eraser (E)", state.eraser),
            (
                Action::Adjust,
                "Adjust points (hold Ctrl for temporary adjustment)",
                state.adjusting,
            ),
            (
                Action::StrokeTransform,
                "Stroke Transform (T)",
                state.mode == PaintPreviewMode::StrokeTransform,
            ),
        ]
        .into_iter()
        .map(|(action, label, active)| Button {
            action,
            label: shrimply_i18n::text(label).into_owned(),
            icon: action.icon(),
            text: None,
            color: None,
            active,
            separator: action == Action::Pen,
        })
        .collect::<Vec<_>>();
        let fill = state.mode == PaintPreviewMode::Fill;
        let size = Size {
            label: shrimply_i18n::text(if fill {
                "Fill gap tolerance"
            } else if state.eraser {
                "Eraser width scale"
            } else {
                "Pen width scale"
            })
            .into_owned(),
            value: state.size,
            minimum: if fill { 1.0 } else { 0.1 },
            maximum: 99.0,
            step: if fill { 1.0 } else { 0.1 },
            page: if fill { 10.0 } else { 1.0 },
            digits: u32::from(!fill),
        };
        buttons.push(Button {
            action: Action::Size,
            label: size.label.clone(),
            icon: None,
            text: Some(if fill {
                format!("{:.0}", size.value)
            } else if size.value < 1.0 {
                format!(".{}x", (size.value * 10.0).round() as u8)
            } else {
                format!("{:.0}x", size.value)
            }),
            color: None,
            active: false,
            separator: false,
        });
        for (index, entry) in paint.palette.iter().enumerate() {
            buttons.push(Button {
                action: Action::Palette(entry.color.id),
                label: shrimply_i18n::text_args(
                    "Paint texture %{number}",
                    &[("number", (index + 1).to_string())],
                ),
                icon: None,
                text: None,
                color: Some(entry.color.value_at(time).to_srgba()),
                active: index
                    == state
                        .palette_index
                        .min(paint.palette.len().saturating_sub(1)),
                separator: index == 0,
            });
        }
        for (action, label, text, active) in [
            (
                Action::Previous,
                "Previous drawing onion skin",
                "−1",
                state.onion_previous,
            ),
            (
                Action::Next,
                "Next drawing onion skin",
                "+1",
                state.onion_next,
            ),
        ] {
            buttons.push(Button {
                action,
                label: shrimply_i18n::text(label).into_owned(),
                icon: None,
                text: Some(text.into()),
                color: None,
                active,
                separator: action == Action::Previous,
            });
        }
        Self { buttons, size }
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
            let value = value
                .filter(|value| value.is_finite())
                .ok_or("Paint size requires a finite number")?;
            state.set_tool_size(value);
        }
        Action::Palette(id) => {
            let index = paint
                .palette
                .iter()
                .position(|entry| entry.color.id == id)
                .ok_or("Paint palette changed; select a color again")?;
            state.select_palette(index, paint.palette.len());
        }
        Action::Previous => state.set_onion_skin(true, !state.onion_previous),
        Action::Next => state.set_onion_skin(false, !state.onion_next),
    }
    Ok(())
}
