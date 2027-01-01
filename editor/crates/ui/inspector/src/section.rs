const DEFAULT_MINIMUM: f64 = -1_000_000.0;
const DEFAULT_MAXIMUM: f64 = 1_000_000.0;

use crate::LayeredState;
use crate::keyframe_graph::ScalarGraph;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ControlKind {
    Boolean,
    Number,
    Fraction,
    Text,
    Tags,
    MultilineText,
    #[default]
    ReadOnly,
    Color,
    LayeredColor,
    LayeredText,
    LayeredDrawing,
    FontFamilies,
    VoiceModel,
    Selector,
    OptionalSelector,
    OptionalNumberSelector,
    Vector2,
    Vector3,
    LayeredNumber,
    LayeredBoolean,
    LayeredSelector,
    AudioCache,
    VisualCache,
    CacheFormat,
    Analysis,
    ModifierMenu,
    BeatDetection,
    LayeredVector2,
    LayeredVector3,
    ProjectSettings,
    Performance,
    InfoHeading,
    InfoArtwork,
    FileLocation,
    InfoLoading,
    Action,
    ColorCurve,
    ParametricEq,
    ColorGrading,
}

impl ControlKind {
    pub const fn is_vector(self) -> bool {
        matches!(
            self,
            Self::Vector2 | Self::Vector3 | Self::LayeredVector2 | Self::LayeredVector3
        )
    }

    pub const fn is_modifier_menu(self) -> bool {
        matches!(self, Self::ModifierMenu)
    }

    pub const fn is_selector(self) -> bool {
        matches!(
            self,
            Self::Selector
                | Self::OptionalSelector
                | Self::OptionalNumberSelector
                | Self::VoiceModel
                | Self::CacheFormat
                | Self::LayeredSelector
        )
    }

    pub const fn default_expression(self) -> &'static str {
        match self {
            Self::LayeredVector2 => "[x, y]",
            Self::LayeredVector3 => "[x, y, z]",
            _ => "value",
        }
    }
}

/// Storage type is independent of whether the editor displays whole numbers.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScalarStorage {
    #[default]
    Float,
    UnsignedInteger,
    Fraction,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ActionButtonStyle {
    #[default]
    Default,
    Primary,
    Flat,
    Destructive,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisControlPresentation {
    pub label: String,
    pub progress: f64,
    pub tooltip: AnalysisTooltip,
    pub sensitive: bool,
    pub running: bool,
    pub cancelling: bool,
    pub terminal: bool,
    pub suggested: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProgressButtonPresentation<'a> {
    pub label: &'a str,
    pub tooltip: &'a AnalysisTooltip,
    pub sensitive: bool,
    /// None means idle; a negative fraction means indeterminate.
    pub progress: Option<f64>,
    pub suggested: bool,
    pub destructive: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalysisTooltip {
    MessageKey(&'static str),
    RawError(String),
}

impl AnalysisTooltip {
    pub fn as_str(&self) -> &str {
        match self {
            Self::MessageKey(message) => message,
            Self::RawError(error) => error,
        }
    }
}

impl AnalysisControlPresentation {
    pub fn from_process(
        state: shrimply_resource_pipeline::process::ProcessState,
        tooltip_key: &'static str,
        can_run: bool,
        idle_label: &str,
        ready_label: &str,
        cancelled_label: &str,
    ) -> Self {
        use shrimply_resource_pipeline::process::ProcessState as S;
        let base = Self {
            label: idle_label.into(),
            progress: -1.0,
            tooltip: AnalysisTooltip::MessageKey(tooltip_key),
            sensitive: can_run,
            running: false,
            cancelling: false,
            terminal: false,
            suggested: true,
        };
        match state {
            S::Running { label, progress } => Self {
                label,
                progress,
                sensitive: true,
                running: true,
                suggested: false,
                ..base
            },
            S::Cancelling => Self {
                label: "Cancelling…".into(),
                sensitive: false,
                cancelling: true,
                suggested: false,
                ..base
            },
            S::Ready => Self {
                label: ready_label.into(),
                terminal: true,
                suggested: false,
                ..base
            },
            S::Cancelled => Self {
                label: cancelled_label.into(),
                terminal: true,
                ..base
            },
            S::Failed(error) => Self {
                label: if error == "Compute server connection failed" {
                    error.clone()
                } else {
                    idle_label.into()
                },
                tooltip: AnalysisTooltip::RawError(error),
                terminal: true,
                ..base
            },
            S::Idle => base,
        }
    }

    pub fn active(&self) -> bool {
        self.running || self.cancelling
    }

    pub fn button(&self, hovered: bool) -> ProgressButtonPresentation<'_> {
        let destructive = self.running && hovered;
        ProgressButtonPresentation {
            label: if destructive { "Cancel" } else { &self.label },
            tooltip: &self.tooltip,
            sensitive: self.sensitive,
            progress: self.active().then_some(self.progress),
            suggested: self.suggested && !destructive,
            destructive,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InspectorControlAction {
    AddBinFile,
    CreateEbiBinFile,
    GenerateVideo {
        model: u64,
    },
    CancelVideoGeneration,
    RetryVideoGenerationModels,
    SelectVideoGenerationMedia {
        model: u64,
        input: usize,
    },
    RemoveVideoGenerationMedia {
        model: u64,
        input: usize,
        index: usize,
        items: u64,
    },
    MoveVideoGenerationMedia {
        model: u64,
        input: usize,
        index: usize,
        offset: isize,
        items: u64,
    },
    RebuildVideoStabilization,
    MeasureLoudness {
        modifier_id: uuid::Uuid,
    },
    DeleteClipMarker {
        marker_id: uuid::Uuid,
    },
    ClearMaskSource {
        modifier_id: uuid::Uuid,
    },
    SelectPuppet {
        modifier_id: uuid::Uuid,
    },
    SetPuppetServer {
        modifier_id: uuid::Uuid,
    },
    SelectObject3dModel {
        modifier_id: uuid::Uuid,
    },
    ClearObject3dModel {
        modifier_id: uuid::Uuid,
    },
    SelectScene3dEnvironment,
    ClearScene3dEnvironment,
    AddDitheringPaletteColor {
        modifier_id: uuid::Uuid,
    },
    RemoveDitheringPaletteColor {
        modifier_id: uuid::Uuid,
        color_id: uuid::Uuid,
    },
    AddPaintPaletteColor,
    RemovePaintPaletteColor {
        color_id: uuid::Uuid,
    },
    SelectPaintTexture {
        color_id: uuid::Uuid,
    },
    ClearPaintTexture {
        color_id: uuid::Uuid,
    },
    RemoveSam2Point {
        modifier_id: uuid::Uuid,
        point_id: uuid::Uuid,
    },
    SetSam2PointLabel {
        modifier_id: uuid::Uuid,
        point_id: uuid::Uuid,
    },
    SetSam2Model {
        modifier_id: uuid::Uuid,
    },
    SetSam2Server {
        modifier_id: uuid::Uuid,
    },
    SetSam2PointPosition {
        modifier_id: uuid::Uuid,
        point_id: uuid::Uuid,
    },
    RemoveSam2Box {
        modifier_id: uuid::Uuid,
        box_id: uuid::Uuid,
    },
    ToggleSam2Analysis {
        modifier_id: uuid::Uuid,
        generation: u64,
        prompt_signature: u64,
        can_analyze: bool,
    },
    RemoveTransparentFillPoint {
        modifier_id: uuid::Uuid,
        point_id: uuid::Uuid,
    },
    ToggleTransparentFillAnalysis {
        modifier_id: uuid::Uuid,
    },
    ToggleCameraAnalysis,
    ToggleLiveRecord {
        manual: bool,
    },
    ClearLiveRecording,
    ResetLiveInput,
    PickLiveScreen,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberSpec {
    pub minimum: f64,
    pub maximum: f64,
    pub drag_step: f64,
    pub digits: i32,
    pub unit: &'static str,
}

impl Default for NumberSpec {
    fn default() -> Self {
        Self {
            minimum: DEFAULT_MINIMUM,
            maximum: DEFAULT_MAXIMUM,
            drag_step: 1.0,
            digits: 2,
            unit: "",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NumberConstraint {
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub integer: bool,
}

impl NumberConstraint {
    pub fn clamp(self, value: f64) -> f64 {
        if !value.is_finite() {
            return value;
        }
        let value = if self.integer { value.round() } else { value };
        let value = self.minimum.map_or(value, |m| value.max(m));
        self.maximum.map_or(value, |m| value.min(m))
    }

    pub fn clamp_f32(self, value: f32) -> f32 {
        self.clamp(f64::from(value)) as f32
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum NumberMapping {
    #[default]
    Linear,
    FocalLengthMillimeters,
}

impl NumberMapping {
    pub fn display(self, stored: f64, store_multiplier: f64) -> f64 {
        match self {
            Self::Linear => {
                stored
                    / if store_multiplier == 0.0 {
                        1.0
                    } else {
                        store_multiplier
                    }
            }
            Self::FocalLengthMillimeters => {
                assert_eq!(
                    store_multiplier, 1.0,
                    "focal-length mapping cannot be scaled"
                );
                shrimply_3dgs::focal_length_mm(stored)
            }
        }
    }

    pub fn store(self, displayed: f64, store_multiplier: f64) -> f64 {
        match self {
            Self::Linear => displayed * store_multiplier,
            Self::FocalLengthMillimeters => {
                assert_eq!(
                    store_multiplier, 1.0,
                    "focal-length mapping cannot be scaled"
                );
                shrimply_3dgs::vertical_fov_degrees(displayed)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KeyframeCommits {
    pub toggle: &'static str,
    pub add: &'static str,
    pub delete: &'static str,
    pub move_keyframe: &'static str,
    pub paste: &'static str,
    pub interpolation: &'static str,
    pub text_interpolation: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ControlTree {
    pub depth: usize,
    pub key: String,
    pub has_children: bool,
    pub default_expanded: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct InspectorControl {
    pub path: String,
    pub timeline_path: Option<String>,
    pub label: String,
    pub subtitle: String,
    pub tooltip: String,
    /// Scalar numeric values are in display units, like NumberSpec and scalar_graph.
    /// Convert user edits back to storage with store_number.
    pub value: String,
    pub artwork: Option<std::sync::Arc<crate::info::metadata::Thumbnail>>,
    pub components: Vec<String>,
    pub kind: ControlKind,
    pub editable: bool,
    pub sensitive: bool,
    pub visible: bool,
    pub number: NumberSpec,
    pub number_constraint: NumberConstraint,
    pub accepted_range: Option<(f64, f64)>,
    pub integer: bool,
    pub scalar_storage: ScalarStorage,
    pub width_characters: i32,
    pub prefixes: Vec<String>,
    pub prefix_icon: String,
    pub values: Vec<String>,
    pub labels: Vec<String>,
    pub icons: Vec<String>,
    pub option_icons: Vec<String>,
    pub search_terms: Vec<String>,
    pub layered: LayeredState,
    pub supports_expression: bool,
    pub automatic: Option<bool>,
    pub lock: bool,
    pub with_alpha: bool,
    pub store_multiplier: f64,
    pub number_mapping: NumberMapping,
    pub target_id: Option<uuid::Uuid>,
    pub commit_name: String,
    pub commit_immediately: bool,
    pub keyframe_commit_name: String,
    pub expression_commit_name: String,
    pub keyframe_commits: Option<KeyframeCommits>,
    pub timeline_id: Option<uuid::Uuid>,
    pub scalar_graph: Option<ScalarGraph>,
    pub analysis: Option<AnalysisControlPresentation>,
    pub speech: Option<Box<crate::tts::Binding>>,
    pub project_settings: Option<Box<crate::project::SettingsPresentation>>,
    pub media_access: Option<(&'static str, &'static str)>,
    pub action: Option<InspectorControlAction>,
    pub action_sensitive: bool,
    pub action_style: ActionButtonStyle,
    pub draggable: bool,
    pub mask_source: Option<uuid::Uuid>,
    pub busy: bool,
    pub preview_focus: Option<crate::item::ControlPreviewFocus>,
    pub tree: Option<ControlTree>,
}

macro_rules! control_setters {
    ($( $name:ident ($field:ident : $ty:ty => $expr:expr) ),* $(,)?) => {
        $( pub fn $name(mut self, v: $ty) -> Self { self.$field = $expr(v); self } )*
    };
}

macro_rules! control_flags {
    ($( $name:ident ($field:ident = $val:expr) ),* $(,)?) => {
        $( pub fn $name(mut self) -> Self { self.$field = $val; self } )*
    };
}

impl InspectorControl {
    pub fn value_editable(&self) -> bool {
        self.editable && self.sensitive
    }

    pub fn new(kind: ControlKind, path: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            label: label.into(),
            kind,
            editable: true,
            sensitive: true,
            visible: true,
            width_characters: 8,
            with_alpha: true,
            store_multiplier: 1.0,
            supports_expression: true,
            action_sensitive: true,
            ..Self::default()
        }
    }

    pub(crate) fn tree_heading(
        label: &str,
        key: String,
        depth: usize,
        default_expanded: bool,
    ) -> Self {
        Self::new(ControlKind::ReadOnly, "", label)
            .read_only()
            .tree(ControlTree {
                depth,
                key,
                has_children: true,
                default_expanded,
            })
    }

    pub(crate) fn tree_child(self, depth: usize) -> Self {
        self.tree(ControlTree {
            depth,
            key: String::new(),
            has_children: false,
            default_expanded: false,
        })
    }

    pub fn immediate_commit(self, name: impl Into<String>) -> Self {
        self.set_commit(name, true)
    }

    pub fn live_commit(self, name: impl Into<String>) -> Self {
        self.set_commit(name, false)
    }

    fn set_commit(mut self, name: impl Into<String>, immediately: bool) -> Self {
        let name = name.into();
        self.keyframe_commit_name.clone_from(&name);
        self.expression_commit_name.clone_from(&name);
        self.commit_name = name;
        self.commit_immediately = immediately;
        self
    }

    pub fn timeline_commits(
        mut self,
        keyframes: impl Into<String>,
        expression: impl Into<String>,
    ) -> Self {
        self.keyframe_commit_name = keyframes.into();
        self.expression_commit_name = expression.into();
        self
    }

    pub fn keyframe_commits(mut self, commits: KeyframeCommits) -> Self {
        self.keyframe_commit_name = commits.toggle.to_string();
        self.keyframe_commits = Some(commits);
        self
    }

    control_setters! {
        value(value: impl Into<String> => Into::into),
        subtitle(subtitle: impl Into<String> => Into::into),
        tooltip(tooltip: impl Into<String> => Into::into),
        mask_source(mask_source: uuid::Uuid => Some),
        action(action: InspectorControlAction => Some),
        action_sensitive(action_sensitive: bool => std::convert::identity),
        action_style(action_style: ActionButtonStyle => std::convert::identity),
        busy(busy: bool => std::convert::identity),
        components(components: Vec<String> => std::convert::identity),
        sensitive(sensitive: bool => std::convert::identity),
        visible(visible: bool => std::convert::identity),
        number(number: NumberSpec => std::convert::identity),
        number_mapping(number_mapping: NumberMapping => std::convert::identity),
        target(target_id: uuid::Uuid => Some),
        graph(scalar_graph: Option<ScalarGraph> => std::convert::identity),
        tree(tree: ControlTree => Some),
    }

    control_flags! {
        draggable(draggable = true),
        read_only(editable = false),
        lock(lock = true),
        without_alpha(with_alpha = false),
        without_expression(supports_expression = false),
    }

    pub fn accepted_range(mut self, minimum: f64, maximum: f64) -> Self {
        assert!(minimum <= maximum, "accepted range must be ordered");
        self.accepted_range = Some((minimum, maximum));
        self
    }

    pub fn number_constraint(mut self, constraint: NumberConstraint) -> Self {
        assert!(
            constraint
                .minimum
                .zip(constraint.maximum)
                .is_none_or(|(min, max)| min <= max),
            "stored number constraint must be ordered",
        );
        self.number_constraint = constraint;
        self
    }

    pub fn integer(mut self) -> Self {
        self.integer = true;
        self.number_constraint.integer = true;
        self
    }

    pub fn unsigned_integer_timeline(mut self) -> Self {
        self.scalar_storage = ScalarStorage::UnsignedInteger;
        self.integer()
    }

    pub fn fraction_timeline(mut self) -> Self {
        self.scalar_storage = ScalarStorage::Fraction;
        self
    }

    pub fn width_characters(mut self, width: i32) -> Self {
        assert!(width > 0, "control width must be positive");
        self.width_characters = width;
        self
    }

    pub fn prefixes(mut self, prefixes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.prefixes = prefixes.into_iter().map(Into::into).collect();
        self
    }

    pub fn choices(mut self, values: Vec<String>, labels: Vec<String>) -> Self {
        assert_eq!(
            values.len(),
            labels.len(),
            "selector values must have labels"
        );
        self.values = values;
        self.labels = labels;
        self
    }

    pub fn choice_icons(mut self, icons: Vec<String>) -> Self {
        assert_eq!(
            self.values.len(),
            icons.len(),
            "selector values must have icon entries"
        );
        self.icons = icons;
        self
    }

    pub fn option_icons(mut self, icons: Vec<String>) -> Self {
        assert_eq!(
            self.values.len(),
            icons.len(),
            "selector values must have option icon entries"
        );
        self.option_icons = icons;
        self
    }

    pub fn choice_search_terms(mut self, search_terms: Vec<String>) -> Self {
        assert_eq!(
            self.values.len(),
            search_terms.len(),
            "selector values must have search entries"
        );
        self.search_terms = search_terms;
        self
    }

    pub fn layered(mut self, timeline_path: impl Into<String>, layered: LayeredState) -> Self {
        self.timeline_path = Some(timeline_path.into());
        self.layered = layered;
        self
    }

    pub fn store_multiplier(mut self, multiplier: f64) -> Self {
        assert!(multiplier.is_finite(), "storage multiplier must be finite");
        self.store_multiplier = multiplier;
        self
    }

    /// Scale a scalar presentation built in stored units, including its graph.
    /// NumberSpec already describes the desired display units.
    pub fn scale_number_display(mut self, multiplier: f64) -> Self {
        assert!(multiplier.is_finite() && multiplier > 0.0);
        assert!(matches!(
            self.kind,
            ControlKind::Number | ControlKind::LayeredNumber
        ));
        assert_eq!(self.number_mapping, NumberMapping::Linear);
        let value: f64 = self
            .value
            .parse()
            .expect("numeric presentation must contain a number");
        self.value = (value * multiplier).to_string();
        self.store_multiplier /= multiplier;
        if let Some(graph) = &mut self.scalar_graph {
            for point in &mut graph.points {
                point.value *= multiplier;
            }
            for seg in &mut graph.segments {
                seg.start_value *= multiplier;
                seg.end_value *= multiplier;
            }
        }
        self
    }

    pub fn display_number(&self, stored: f64) -> f64 {
        self.number_mapping.display(stored, self.store_multiplier)
    }

    pub fn map_number_for_storage(&self, displayed: f64) -> f64 {
        self.number_mapping.store(displayed, self.store_multiplier)
    }

    pub fn store_number(&self, displayed: f64) -> f64 {
        self.number_constraint
            .clamp(self.map_number_for_storage(displayed))
    }

    pub fn timeline(mut self, id: uuid::Uuid, graph: Option<ScalarGraph>) -> Self {
        self.timeline_id = Some(id);
        self.scalar_graph = graph;
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct InspectorSection {
    pub controls: Vec<InspectorControl>,
}

impl InspectorSection {
    pub fn add(&mut self, control: InspectorControl) {
        self.controls.push(control);
    }

    pub fn set_target(&mut self, target_id: uuid::Uuid) {
        self.controls
            .iter_mut()
            .for_each(|c| c.target_id = Some(target_id));
    }

    pub fn set_preview_focus(&mut self, focus: crate::item::ControlPreviewFocus) {
        self.controls
            .iter_mut()
            .for_each(|c| c.preview_focus = Some(focus.clone()));
    }

    pub fn set_sensitive(&mut self, sensitive: bool) {
        self.controls
            .iter_mut()
            .for_each(|c| c.sensitive = sensitive);
    }
}
