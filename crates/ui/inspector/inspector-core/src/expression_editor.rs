use crate::ControlKind;

pub const EDITOR_HEIGHT: i32 = 86;
pub const DIAGNOSTIC_DEBOUNCE_MILLISECONDS: i32 = 250;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExpressionValue {
    Bool,
    Scalar,
    Step,
    Text,
    Vec2,
    Vec3,
    Color,
    Drawing,
}

impl ExpressionValue {
    pub fn for_control(kind: ControlKind) -> Self {
        match kind {
            ControlKind::LayeredBoolean => Self::Bool,
            ControlKind::LayeredSelector => Self::Step,
            ControlKind::LayeredColor => Self::Color,
            ControlKind::LayeredText => Self::Text,
            ControlKind::LayeredVector2 => Self::Vec2,
            ControlKind::LayeredVector3 => Self::Vec3,
            ControlKind::LayeredDrawing => Self::Drawing,
            _ => Self::Scalar,
        }
    }
}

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

pub fn completion_words(value: ExpressionValue) -> Vec<&'static str> {
    let mut words: Vec<_> = shrimply_project_evaluation::expression_symbols().collect();
    match value {
        ExpressionValue::Vec2 => words.extend(["x", "y"]),
        ExpressionValue::Vec3 => words.extend(["x", "y", "z"]),
        ExpressionValue::Color => words.extend(["r", "g", "b", "a"]),
        ExpressionValue::Drawing => words.extend([
            "strokes",
            "fills",
            "points",
            "position",
            "pressure",
            "loops",
            "width_scale",
            "color_index",
        ]),
        ExpressionValue::Scalar => words.push("x"),
        ExpressionValue::Bool | ExpressionValue::Step | ExpressionValue::Text => {}
    }
    words
}
