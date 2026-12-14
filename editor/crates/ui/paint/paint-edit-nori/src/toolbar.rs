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
        Some(match self {
            Self::Pen => "document-edit-symbolic",
            Self::Fill => "bucket-fill-symbolic",
            Self::Eraser => "eraser-symbolic",
            Self::Adjust => "function-exponential-symbolic",
            Self::StrokeTransform => "move-tool-symbolic",
            _ => return None,
        })
    }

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

impl Button {
    fn base(action: Action, label: String, active: bool, separator: bool) -> Self {
        Self {
            action,
            label,
            icon: None,
            text: None,
            color: None,
            active,
            separator,
        }
    }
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
        let colors = paint.palette.iter().map(|e| {
            (
                Action::Palette(e.color.id),
                e.color.value_at(time).to_srgba(),
            )
        });
        if let Some((prev, model)) = &self.0
            && *prev == tools
            && model
                .buttons
                .iter()
                .filter_map(|b| b.color.map(|c| (b.action, c)))
                .eq(colors)
        {
            return model.clone();
        }
        let model = Rc::new(Presentation::new(&tools, paint, time));
        self.0 = Some((tools, model.clone()));
        model
    }
}

impl Presentation {
    fn new(s: &Tools, paint: &PaintItem, time: Time) -> Self {
        use Action as A;
        use PaintPreviewMode as M;
        let t = |key| shrimply_i18n::text(key).into_owned();
        let fill = s.mode == M::Fill;
        let pen = s.mode == M::Pen && !s.eraser && !s.adjusting;
        let mut buttons: Vec<_> = [
            (A::Pen, "Pen (B)", pen),
            (A::Fill, "Fill (F)", fill),
            (A::Eraser, "Eraser (E)", s.eraser),
            (
                A::Adjust,
                "Adjust points (hold Ctrl for temporary adjustment)",
                s.adjusting,
            ),
            (
                A::StrokeTransform,
                "Stroke Transform (T)",
                s.mode == M::StrokeTransform,
            ),
        ]
        .into_iter()
        .map(|(a, l, on)| Button {
            icon: a.icon(),
            ..Button::base(a, t(l), on, a == A::Pen)
        })
        .collect();
        let label = t(if fill {
            "Fill gap tolerance"
        } else if s.eraser {
            "Eraser width scale"
        } else {
            "Pen width scale"
        });
        let size = Size {
            label,
            value: s.size,
            minimum: if fill { 1.0 } else { 0.1 },
            maximum: 99.0,
            step: if fill { 1.0 } else { 0.1 },
            page: if fill { 10.0 } else { 1.0 },
            digits: u32::from(!fill),
        };
        let size_text = if fill {
            format!("{:.0}", size.value)
        } else if size.value < 1.0 {
            format!(".{}x", (size.value * 10.0).round() as u8)
        } else {
            format!("{:.0}x", size.value)
        };
        buttons.push(Button {
            text: Some(size_text),
            ..Button::base(A::Size, size.label.clone(), false, false)
        });
        let sel = s.palette_index.min(paint.palette.len().saturating_sub(1));
        for (i, e) in paint.palette.iter().enumerate() {
            let lbl = shrimply_i18n::text_args(
                "Paint texture %{number}",
                &[("number", (i + 1).to_string())],
            );
            let rgba = e.color.value_at(time).to_srgba();
            buttons.push(Button {
                color: Some(rgba),
                ..Button::base(A::Palette(e.color.id), lbl, i == sel, i == 0)
            });
        }
        for (a, l, txt, on) in [
            (
                A::Previous,
                "Previous drawing onion skin",
                "−1",
                s.onion_previous,
            ),
            (A::Next, "Next drawing onion skin", "+1", s.onion_next),
        ] {
            buttons.push(Button {
                text: Some(txt.into()),
                ..Button::base(a, t(l), on, a == A::Previous)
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
