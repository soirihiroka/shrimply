use crate::ControlKind;
use panko::{Color, Vec2, Vec3};
use shrimply_project_document::project::PaintDrawing;
use shrimply_project_evaluation::PropertyExpression;
use shrimply_property_model::timeline_value::TimelineBool;

pub const EDITOR_HEIGHT: i32 = 86;
pub const DIAGNOSTIC_DEBOUNCE_MILLISECONDS: i32 = 250;

pub use shrimply_project_evaluation::ExpressionDiagnostic;

#[derive(Default)]
pub struct DiagnosticCache {
    source: String,
    diagnostic: Option<ExpressionDiagnostic>,
    initialized: bool,
}

impl DiagnosticCache {
    pub fn diagnostic(&mut self, source: &str) -> Option<&ExpressionDiagnostic> {
        if !self.initialized || self.source != source {
            self.source.clear();
            self.source.push_str(source);
            self.diagnostic = syntax_diagnostic(source);
            self.initialized = true;
        }
        self.diagnostic.as_ref()
    }
}

pub fn syntax_diagnostic(source: &str) -> Option<ExpressionDiagnostic> {
    shrimply_project_evaluation::TransformExpressionCache::syntax_diagnostic(source)
}

pub fn completion_words(kind: ControlKind) -> Vec<String> {
    let fields: &[&str] = match kind {
        ControlKind::LayeredVector2 => &["x", "y"],
        ControlKind::LayeredVector3 => &["x", "y", "z"],
        ControlKind::LayeredColor => &["r", "g", "b", "a"],
        ControlKind::LayeredDrawing => &[
            "strokes",
            "fills",
            "points",
            "position",
            "pressure",
            "loops",
            "width_scale",
            "color_index",
        ],
        ControlKind::LayeredBoolean | ControlKind::LayeredSelector | ControlKind::LayeredText => {
            &[]
        }
        _ => &["x"],
    };
    shrimply_project_evaluation::expression_symbols()
        .chain(fields.iter().copied())
        .map(str::to_owned)
        .collect()
}

pub fn property_expression(kind: ControlKind) -> Option<PropertyExpression> {
    Some(match kind {
        ControlKind::LayeredNumber => PropertyExpression::new::<f32>("value + sin(t * 4)"),
        ControlKind::LayeredVector2 => {
            PropertyExpression::new::<Vec2>("value + [0, sin(t * 4) * 20]")
        }
        ControlKind::LayeredVector3 => {
            PropertyExpression::new::<Vec3>("value + [0, 0, sin(t * 4) * 20]")
        }
        ControlKind::LayeredColor => {
            PropertyExpression::new::<Color<u8>>("Rgb(r, g, b, alpha=0.5)")
        }
        ControlKind::LayeredBoolean => PropertyExpression::new::<TimelineBool>("t > 1s and value"),
        ControlKind::LayeredText => {
            PropertyExpression::new::<String>("timecode(frame_index(t, fps), fps)")
        }
        ControlKind::LayeredSelector => PropertyExpression::new::<String>("value"),
        ControlKind::LayeredDrawing => PropertyExpression::new::<PaintDrawing>("value"),
        _ => return None,
    })
}
