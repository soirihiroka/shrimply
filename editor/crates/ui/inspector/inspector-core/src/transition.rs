use serde_json::Value;
use shrimply_project_document::project::{
    AudioClipTransition, AudioTransition, GridShape, Interpolation, ItemAddress, ItemMut, ItemRef,
    MAX_VISUAL_CLIP_TRANSITION_CLOCK_SOFTNESS, MAX_VISUAL_CLIP_TRANSITION_DISSOLVE_GRAIN_SIZE,
    MAX_VISUAL_CLIP_TRANSITION_SOFTNESS, MAX_VISUAL_CLIP_TRANSITION_ZOOM_SCALE, Project, Time,
    TransitionSide, VideoItemContent, VisualClipTransition, VisualTransition, VisualTransitionKind,
};

use crate::model::{EditKind, InspectorCommit};
use crate::present::{UNIT, int_range, json, num, range};
use crate::{
    ControlKind, InspectorControl, InspectorController, InspectorSection, InspectorTarget,
    NumberSpec,
};

const DIR_SPEC: NumberSpec = num(-180.0, 180.0, 1.0, 1, "°");
const PCT_SPEC: NumberSpec = int_range(0.0, 100.0, "%");

#[derive(Clone, Copy, Default)]
struct Capabilities {
    vector_transitions: bool,
    text: bool,
    drawing: bool,
}

macro_rules! tfields {
    ($b:expr; $( $cmd:tt )* ) => {{ tfields!(@step $b; $($cmd)*); }};
    (@step $b:expr;) => {};
    (@step $b:expr; num $p:expr => $l:expr, $s:expr $(, $c:expr)?; $($r:tt)*) => {
        $b.num_opt($p, $l, $s, None $(.or(Some($c)))?);
        tfields!(@step $b; $($r)*);
    };
    (@step $b:expr; pct $p:expr => $l:expr, $s:expr $(, $c:expr)?; $($r:tt)*) => {
        $b.pct($p, $l, $s, None $(.or(Some($c)))?);
        tfields!(@step $b; $($r)*);
    };
    (@step $b:expr; toggle $p:expr => $l:expr; $($r:tt)*) => {
        $b.toggle($p, $l);
        tfields!(@step $b; $($r)*);
    };
    (@step $b:expr; center $p:expr; $($r:tt)*) => {
        $b.center($p);
        tfields!(@step $b; $($r)*);
    };
    (@step $b:expr; choice $p:expr => $l:expr, $sel:expr, $opts:expr; $($r:tt)*) => {
        $b.choice($p, $l, $sel, $opts);
        tfields!(@step $b; $($r)*);
    };
    (@step $b:expr; bchoice $p:expr => $l:expr, $t:expr, $f:expr; $($r:tt)*) => {
        let sel = $b.bool($p).to_string();
        $b.choice($p, $l, &sel, &[("true", $t), ("false", $f)]);
        tfields!(@step $b; $($r)*);
    };
}

#[derive(Clone, Copy, serde::Serialize)]
#[serde(untagged)]
pub(crate) enum Selected<'a> {
    Video(&'a VisualTransition),
    VideoCut(&'a VisualClipTransition),
    Audio(&'a AudioTransition),
    AudioCut(&'a AudioClipTransition),
}

impl<'a> Selected<'a> {
    pub fn resolve(item: ItemRef<'a>, side: TransitionSide) -> Option<Self> {
        Some(match item {
            ItemRef::Video(i) => match side {
                TransitionSide::Intro => Self::Video(i.transitions.intro.as_ref()?),
                TransitionSide::Outro => match &i.transitions.to_next {
                    Some(t) => Self::VideoCut(t),
                    None => Self::Video(i.transitions.outro.as_ref()?),
                },
            },
            ItemRef::Audio(i) => match side {
                TransitionSide::Intro => Self::Audio(i.transitions.intro.as_ref()?),
                TransitionSide::Outro => match &i.transitions.to_next {
                    Some(t) => Self::AudioCut(t),
                    None => Self::Audio(i.transitions.outro.as_ref()?),
                },
            },
            _ => return None,
        })
    }

    pub fn duration(self) -> Time {
        match self {
            Self::Video(t) => t.duration,
            Self::VideoCut(t) => t.duration,
            Self::Audio(t) => t.duration,
            Self::AudioCut(t) => t.duration,
        }
    }

    pub fn present(
        self,
        item: ItemRef<'_>,
        side: TransitionSide,
    ) -> (&'static str, InspectorSection) {
        let title = match side {
            TransitionSide::Intro => "Intro",
            TransitionSide::Outro => "Outro",
        };
        let value = json(&self);
        match self {
            Self::VideoCut(_) => ("Transition", visual_clip_section(&value)),
            Self::AudioCut(_) => ("Transition", audio_clip_section(&value)),
            Self::Audio(_) => (title, audio_section(&value)),
            Self::Video(_) => {
                let ItemRef::Video(item) = item else {
                    unreachable!()
                };
                let cap = Capabilities {
                    vector_transitions: item.supports_vector_transitions(),
                    text: matches!(&item.content, VideoItemContent::Text(_)),
                    drawing: matches!(&item.content, VideoItemContent::Paint(_)),
                };
                (title, visual_section(&value, side, cap))
            }
        }
    }

    pub fn details(
        self,
        project: &Project,
        address: &ItemAddress,
        side: TransitionSide,
    ) -> Vec<crate::InspectorDetail> {
        use shrimply_project_document::time_format::playback_time;
        let (start, end) = project.item(address).expect("selected clip").times();
        let duration = self.duration();
        let (from, to) = match self {
            Self::VideoCut(_) | Self::AudioCut(_) => {
                panko_media::clip_transition_bounds(end, duration)
            }
            _ if side == TransitionSide::Intro => (start, start.saturating_add(duration)),
            _ => (end.saturating_sub(duration), end),
        };
        let track = address.track();
        let mut details = vec![
            crate::InspectorDetail {
                label: "Duration",
                value: playback_time(duration),
            },
            crate::InspectorDetail {
                label: "Frames",
                value: duration.as_frame_ceil(project.fps).to_string(),
            },
        ];
        if let (Some(a), Some(b)) = (
            project.sequence_time_to_timeline(&track, from),
            project.sequence_time_to_timeline(&track, to),
        ) {
            details.push(crate::InspectorDetail {
                label: "Timeline Start",
                value: playback_time(a.min(b)),
            });
            details.push(crate::InspectorDetail {
                label: "Timeline End",
                value: playback_time(a.max(b)),
            });
        }
        details
    }
}

impl InspectorController {
    pub(crate) fn set_transition_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
        commit_name: &str,
        commit_immediately: bool,
    ) -> Result<(), String> {
        let InspectorTarget::Transition { item, side } = target else {
            return Err("inspector target is not a transition".into());
        };
        if commit_name.is_empty() {
            return Err("transition edit has no commit name".into());
        }
        let (kind, commit) = if commit_immediately {
            (
                EditKind::Structural,
                InspectorCommit::Immediate(commit_name),
            )
        } else {
            (EditKind::Live, InspectorCommit::Deferred)
        };
        if matches!(path, "/linked" | "/incoming/kind") {
            return self.edit_project_if_changed(target, kind, false, None, commit, |project| {
                let Some(ItemMut::Video(item)) = project.item_mut(item) else {
                    return Err("clip transition is no longer available".into());
                };
                let t = item
                    .transitions
                    .to_next
                    .as_mut()
                    .filter(|t| *side == TransitionSide::Outro && t.kind.is_motion())
                    .ok_or("clip motion is no longer available")?;
                if path == "/linked" {
                    let linked = text.parse::<bool>().map_err(|_| "expected a boolean")?;
                    if linked == t.incoming.is_none() {
                        return Ok(false);
                    }
                    t.incoming = (!linked).then(|| t.motion());
                } else {
                    let mut incoming = *t;
                    incoming.set_kind(crate::present::from_json(Value::String(text.into()))?);
                    if !incoming.kind.is_motion() {
                        return Err("invalid incoming motion".into());
                    }
                    let current = t.incoming.as_mut().ok_or("clip motion is linked")?;
                    if current.kind == incoming.kind {
                        return Ok(false);
                    }
                    *current = incoming.motion();
                }
                Ok(true)
            });
        }
        if path != "/kind" {
            return self.set_field_with_commit(target, path, text, kind, commit);
        }
        self.edit_project_if_changed(target, kind, false, None, commit, |project| {
            let value = crate::model::target_value(project, target)
                .ok_or("inspector transition is no longer available")?;
            let current = value
                .pointer(path)
                .ok_or_else(|| format!("transition field is no longer available: {path}"))?;
            let replacement = crate::model::parsed_value(current, text)?;
            if *current == replacement {
                return Ok(false);
            }
            set_kind(project, item, *side, replacement)?;
            Ok(true)
        })
    }
}

fn set_kind(
    project: &mut Project,
    item: &ItemAddress,
    side: TransitionSide,
    kind: Value,
) -> Result<(), String> {
    match project
        .item_mut(item)
        .ok_or("transition is no longer available")?
    {
        ItemMut::Video(item) => {
            if side == TransitionSide::Outro
                && let Some(t) = item.transitions.to_next.as_mut()
            {
                t.set_kind(crate::present::from_json(kind)?);
            } else {
                let kind: VisualTransitionKind = crate::present::from_json(kind)?;
                let slot = if side == TransitionSide::Intro {
                    item.transitions.intro.as_mut()
                } else {
                    item.transitions.outro.as_mut()
                };
                slot.ok_or("visual transition is no longer available")?
                    .set_kind(side, kind);
            }
        }
        ItemMut::Audio(item) => {
            let slot = if side == TransitionSide::Intro {
                item.transitions.intro.as_mut()
            } else {
                item.transitions.outro.as_mut()
            };
            slot.ok_or("audio transition is no longer available")?.kind =
                crate::present::from_json(kind)?;
        }
        ItemMut::Comment(_) | ItemMut::Caption(_) => {
            return Err("captions do not have inspector transitions".into());
        }
    }
    Ok(())
}

struct JsonBuilder<'a> {
    val: &'a Value,
    section: InspectorSection,
}

impl<'a> JsonBuilder<'a> {
    fn new(val: &'a Value) -> Self {
        Self {
            val,
            section: InspectorSection::default(),
        }
    }
    fn text(&self, path: &str) -> &'a str {
        self.val
            .pointer(path)
            .and_then(Value::as_str)
            .expect("transition string")
    }
    fn f64(&self, path: &str) -> f64 {
        self.val
            .pointer(path)
            .and_then(Value::as_f64)
            .expect("transition number")
    }
    fn bool(&self, path: &str) -> bool {
        self.val
            .pointer(path)
            .and_then(Value::as_bool)
            .expect("transition bool")
    }

    fn choice(
        &mut self,
        path: &str,
        label: &str,
        selected: &str,
        opts: &[(&str, &str)],
    ) -> &mut Self {
        self.section
            .add(crate::present::choice(path, label, selected, opts, ""));
        self
    }

    fn num_opt(
        &mut self,
        path: &str,
        label: &str,
        spec: NumberSpec,
        commit: Option<&'static str>,
    ) -> &mut Self {
        let mut c = InspectorControl::new(ControlKind::Number, path, label)
            .value(self.f64(path).to_string())
            .number(spec);
        if let Some(commit) = commit {
            c = c.live_commit(commit);
        }
        self.section.add(c);
        self
    }

    fn pct(
        &mut self,
        path: &str,
        label: &str,
        spec: NumberSpec,
        commit: Option<&'static str>,
    ) -> &mut Self {
        let mut c = InspectorControl::new(ControlKind::Number, path, label)
            .value((self.f64(path) * 100.0).to_string())
            .number(spec)
            .store_multiplier(0.01);
        if let Some(commit) = commit {
            c = c.live_commit(commit);
        }
        self.section.add(c);
        self
    }

    fn toggle(&mut self, path: &str, label: &str) -> &mut Self {
        self.section
            .add(crate::present::toggle(path, label, self.bool(path), ""));
        self
    }

    fn center(&mut self, base: &str) -> &mut Self {
        self.num_opt(&format!("{base}/0"), "Center X", UNIT, None)
            .num_opt(&format!("{base}/1"), "Center Y", UNIT, None)
    }

    fn curve(&mut self, path: &str) -> &mut Self {
        self.section.add(crate::selector::selector(
            path,
            "Curve",
            self.text(path),
            Interpolation::CONTINUOUS.iter().copied().map(|v| {
                (
                    json(&v).as_str().expect("interpolation text").into(),
                    v.label().into(),
                )
            }),
        ));
        self
    }

    fn finish(mut self, immediate: &'static str, live: &'static str) -> InspectorSection {
        for c in &mut self.section.controls {
            if c.commit_name.is_empty() {
                c.commit_name = match c.kind {
                    ControlKind::Number => live,
                    ControlKind::Boolean | ControlKind::Color | ControlKind::Selector => {
                        c.commit_immediately = true;
                        immediate
                    }
                    _ => panic!("unsupported transition control kind"),
                }
                .into();
            }
        }
        self.section
    }
}

const MOTIONS: &[(&str, &str)] = &[
    ("whip_pan", "Whip Pan"),
    ("crash_zoom", "Crash Zoom"),
    ("spin", "Spin"),
    ("bounce_push", "Bounce Push"),
    ("flip", "Flip"),
    ("glitch", "Glitch"),
];

fn motion_controls(b: &mut JsonBuilder<'_>, prefix: &str, kind: &str) {
    let angle = format!("{prefix}/direction_degrees");
    let strength = format!("{prefix}/strength");
    match kind {
        "whip_pan" | "bounce_push" => {
            let selected = (b.f64(&angle) as i32).to_string();
            b.choice(
                &angle,
                "Direction",
                &selected,
                &[
                    ("0", "Left"),
                    ("180", "Right"),
                    ("90", "Up"),
                    ("-90", "Down"),
                ],
            );
            if kind == "whip_pan" {
                b.pct(&strength, "Motion blur", PCT_SPEC, None);
            }
        }
        "spin" => {
            b.num_opt(&angle, "Rotation", num(-720.0, 720.0, 1.0, 1, "°"), None);
        }
        "flip" => {
            b.pct(&strength, "Perspective", PCT_SPEC, None);
        }
        "glitch" | "crash_zoom" => {
            b.pct(&strength, "Strength", PCT_SPEC, None);
        }
        _ => unreachable!("non-motion preset"),
    }
}

fn visual_clip_section(t: &Value) -> InspectorSection {
    let mut b = JsonBuilder::new(t);
    let kind = b.text("/kind");
    let mut kinds = vec![
        ("cross_fade", "Cross Fade"),
        ("fade_through_color", "Fade Through Color"),
        ("wipe", "Wipe"),
        ("morph", "Morph"),
        ("iris", "Iris"),
        ("clock_wipe", "Clock Wipe"),
        ("dissolve", "Dissolve"),
        ("slide", "Slide"),
        ("push", "Push"),
        ("zoom", "Zoom"),
    ];
    kinds.extend_from_slice(MOTIONS);
    let incoming = t.pointer("/incoming/kind").and_then(Value::as_str);
    if MOTIONS.iter().any(|&(key, _)| key == kind) {
        b.section.add(crate::present::toggle(
            "/linked",
            "Linked",
            incoming.is_none(),
            "",
        ));
    }
    b.choice(
        "/kind",
        if incoming.is_some() {
            "Outgoing"
        } else {
            "Kind"
        },
        kind,
        if incoming.is_some() { MOTIONS } else { &kinds },
    )
    .curve("/interpolation");
    let soft = range(0.0, f64::from(MAX_VISUAL_CLIP_TRANSITION_SOFTNESS), "");
    match kind {
        "fade_through_color" => {
            let obj = t
                .pointer("/fade_color")
                .and_then(Value::as_object)
                .expect("transition color");
            let mut comps = ["r", "g", "b", "a"]
                .map(|k| {
                    obj.get(k)
                        .and_then(Value::as_u64)
                        .expect("color channel")
                        .to_string()
                })
                .to_vec();
            comps[3] = u8::MAX.to_string();
            b.section.add(
                InspectorControl::new(ControlKind::Color, "/fade_color", "Color")
                    .components(comps)
                    .without_alpha()
                    .tooltip("Fade-through color"),
            );
        }
        "wipe" => {
            tfields!(b; num "/direction_degrees" => "Direction", DIR_SPEC; num "/softness" => "Softness", soft;)
        }
        "iris" => {
            tfields!(b; center "/center"; bchoice "/iris_from_inside" => "Direction", "From inside", "From outside"; num "/softness" => "Softness", soft;)
        }
        "clock_wipe" => tfields!(b;
            center "/center";
            num "/direction_degrees" => "Starting angle", DIR_SPEC;
            bchoice "/clockwise" => "Direction", "Clockwise", "Counterclockwise";
            num "/softness" => "Softness", range(0.0, f64::from(MAX_VISUAL_CLIP_TRANSITION_CLOCK_SOFTNESS), "");
        ),
        "dissolve" => {
            tfields!(b; num "/dissolve_grain_size" => "Grain size", int_range(1.0, f64::from(MAX_VISUAL_CLIP_TRANSITION_DISSOLVE_GRAIN_SIZE), "px");)
        }
        "slide" | "push" => {
            tfields!(b; num "/direction_degrees" => "Direction", DIR_SPEC; toggle "/fade_opacity" => "Fade opacity";)
        }
        "zoom" => tfields!(b;
            center "/center";
            num "/zoom_start_scale" => "Starting scale", range(0.0, f64::from(MAX_VISUAL_CLIP_TRANSITION_ZOOM_SCALE), "x");
            toggle "/fade_opacity" => "Fade opacity";
        ),
        "cross_fade" | "morph" => {}
        _ => {
            motion_controls(&mut b, "", kind);
            if let Some(next) = incoming {
                b.choice("/incoming/kind", "Incoming", next, MOTIONS)
                    .curve("/incoming/interpolation");
                motion_controls(&mut b, "/incoming", next);
            }
        }
    }
    b.finish(
        "edit-visual-clip-transition",
        "visual-clip-transition-config",
    )
}

fn audio_clip_section(t: &Value) -> InspectorSection {
    let mut b = JsonBuilder::new(t);
    b.choice(
        "/curve",
        "Curve",
        b.text("/curve"),
        &[("equal_power", "Equal Power"), ("linear", "Linear")],
    );
    b.finish("edit-audio-clip-transition", "edit-audio-clip-transition")
}

fn audio_section(t: &Value) -> InspectorSection {
    let mut b = JsonBuilder::new(t);
    b.choice("/kind", "Kind", b.text("/kind"), &[("fade", "Fade")])
        .curve("/interpolation");
    b.finish("edit-audio-transition", "edit-audio-transition")
}

fn visual_section(t: &Value, side: TransitionSide, cap: Capabilities) -> InspectorSection {
    let mut b = JsonBuilder::new(t);
    let kind = b.text("/kind");
    let intro = side == TransitionSide::Intro;
    let mut kinds: Vec<(&str, &str)> = vec![
        ("fade", "Fade"),
        ("slide", "Slide"),
        ("slide_fade", "Slide + Fade"),
        ("whip", "Whip"),
        ("drop", "Drop"),
        ("rise", "Rise"),
        ("pop", "Pop"),
        ("zoom_blur", "Zoom + Blur"),
        ("tv_power", if intro { "TV On" } else { "TV Off" }),
        ("flip", "Flip"),
        ("glitch", "Glitch"),
        ("wipe", "Wipe"),
        ("iris", "Iris"),
        ("clock_wipe", "Clock Wipe"),
        ("zoom", "Zoom"),
        ("spin", "Spin"),
        ("blur", "Blur"),
        ("pixelate", "Pixelate"),
        ("dissolve", "Dissolve"),
        ("triangular_fold", "Triangular Fold"),
        ("origami", "Origami"),
        ("streak_wipe", "Streak Wipe"),
        ("grid", "Grid"),
    ];
    if cap.text {
        kinds.push(("morph", "Morph"));
    }
    if cap.drawing {
        kinds.push(("drawing", "Drawing"));
    }
    if cap.vector_transitions {
        kinds.extend([
            ("write", if intro { "Write" } else { "Unwrite" }),
            ("create", "Create"),
            ("facet_assembly", "Facet Assembly"),
            ("coalesce", "Coalesce"),
            ("contour_current", "Contour Current"),
            ("soft_refraction", "Soft Refraction"),
            ("morphological_resolve", "Morphological Resolve"),
            ("living_fill", "Living Fill"),
            if intro {
                ("reverse_diffusion", "Reverse Diffusion")
            } else {
                ("diffusion", "Diffusion")
            },
        ]);
    }
    b.choice("/kind", "Kind", kind, &kinds)
        .curve("/interpolation");
    if cap.text && kind == "morph" {
        b.choice(
            "/morph_unit",
            "Morph by",
            b.text("/morph_unit"),
            &[("letter", "Letter"), ("word", "Word")],
        );
    }
    if cap.drawing && kind == "drawing" {
        tfields!(b;
            pct "/drawing_stroke_overlap" => "Stroke overlap", int_range(-100.0, 100.0, "%"), "transition-drawing-overlap";
            pct "/drawing_stroke_length_weight" => "Length timing", PCT_SPEC, "transition-drawing-length";
            choice "/drawing_fill_mode" => "Fill", b.text("/drawing_fill_mode"), &[("fade_together", "Fade together"), ("fade_sequentially", "Fade one by one"), ("direct", "Direct")];
        );
    }
    if matches!(kind, "slide" | "slide_fade") {
        let def = NumberSpec::default();
        tfields!(b;
            num "/slide_rotation_degrees" => "Rotation", num(def.minimum, def.maximum, 1.0, 1, "°"), "transition-slide-rotation";
            num "/slide_distance" => "Distance", num(0.0, def.maximum, 1.0, 1, "px"), "transition-slide-distance";
        );
    }
    let f05 = |min, max| num(min, max, 0.05, 2, "");
    match kind {
        "wipe" => {
            tfields!(b; num "/effect_angle_degrees" => "Direction", DIR_SPEC; num "/effect_detail" => "Softness", range(0.0, 0.5, "");)
        }
        "iris" => {
            let (inside, outside) = if intro { ("1", "0") } else { ("0", "1") };
            let sel = if intro == (b.f64("/effect_amount") >= 0.5) {
                inside
            } else {
                outside
            };
            tfields!(b;
                choice "/effect_amount" => "Direction", sel, &[(inside, "From inside"), (outside, "From outside")];
                center "/iris_center";
                num "/effect_detail" => "Softness", range(0.0, 0.5, "");
            );
        }
        "clock_wipe" => {
            let sel = if b.f64("/effect_amount") >= 0.5 {
                "1"
            } else {
                "0"
            };
            tfields!(b;
                num "/effect_angle_degrees" => "Starting angle", DIR_SPEC;
                num "/effect_detail" => "Softness", range(0.0, 0.25, "");
                choice "/effect_amount" => "Direction", sel, &[("1", "Clockwise"), ("0", "Counterclockwise")];
            );
        }
        "whip" | "drop" | "rise" => {
            tfields!(b;
                num "/effect_angle_degrees" => "Direction", DIR_SPEC;
                pct "/effect_amount" => "Distance", int_range(0.0, 200.0, "%");
            );
            if kind == "whip" {
                tfields!(b; num "/effect_detail" => "Maximum radius", int_range(0.0, 100.0, "px"););
            }
        }
        "zoom" | "spin" | "pop" | "zoom_blur" => {
            tfields!(b; num "/effect_amount" => if intro { "Starting scale" } else { "Ending scale" }, range(0.0, 2.0, "x"););
            if matches!(kind, "spin" | "pop") {
                tfields!(b; num "/effect_angle_degrees" => "Rotation", num(-1440.0, 1440.0, 1.0, 1, "°"););
            } else if kind == "zoom_blur" {
                tfields!(b; center "/iris_center"; pct "/effect_detail" => "Blur", PCT_SPEC;);
            }
        }
        "flip" => tfields!(b; pct "/effect_amount" => "Perspective", PCT_SPEC;),
        "glitch" => tfields!(b; pct "/effect_amount" => "Strength", PCT_SPEC;),
        "tv_power" => {
            tfields!(b; pct "/effect_amount" => "Line height", int_range(1.0, 100.0, "%");)
        }
        "blur" | "pixelate" => {
            let (lbl, max) = if kind == "blur" {
                ("Maximum radius", 100.0)
            } else {
                ("Maximum block size", 512.0)
            };
            tfields!(b; num "/effect_amount" => lbl, int_range(1.0, max, "px"););
        }
        "dissolve" => {
            tfields!(b; num "/effect_detail" => "Grain size", int_range(1.0, 64.0, "px");)
        }
        "triangular_fold" => {
            tfields!(b; num "/effect_detail" => "Fold size", int_range(32.0, 512.0, "px"); num "/effect_amount" => "Fold depth", UNIT; num "/effect_angle_degrees" => "Direction", DIR_SPEC;)
        }
        "origami" => {
            tfields!(b; num "/effect_detail" => "Complexity", int_range(2.0, 6.0, ""); num "/effect_amount" => "Fold depth", UNIT; num "/effect_angle_degrees" => "Direction", DIR_SPEC;)
        }
        "streak_wipe" => tfields!(b;
            num "/effect_angle_degrees" => "Direction", DIR_SPEC;
            num "/effect_detail" => "Line width", int_range(1.0, 256.0, "px");
            num "/effect_amount" => "Variation", UNIT;
            num "/effect_softness" => "Edge softness", num(0.0, 128.0, 1.0, 1, "px");
        ),
        "grid" => tfields!(b;
            choice "/grid_shape" => "Shape", b.text("/grid_shape"), GridShape::CHOICES;
            num "/effect_detail" => "Cell size", int_range(4.0, 1024.0, "px");
            pct "/grid_midpoint_radius" => "Midpoint radius", int_range(1.0, 99.0, "%");
            num "/effect_amount" => "Row offset", UNIT;
            center "/iris_center";
            num "/effect_angle_degrees" => "Direction", DIR_SPEC;
            pct "/grid_direction_strength" => "Direction strength", PCT_SPEC;
            pct "/grid_growth_feather" => "Growth feather", PCT_SPEC;
        ),
        "coalesce" => {
            tfields!(b; num "/effect_amount" => "Softness", f05(0.25, 2.5); num "/effect_detail" => "Pools", int_range(2.0, 5.0, "");)
        }
        "contour_current" => {
            tfields!(b; num "/effect_amount" => "Line width", f05(0.25, 4.0); num "/effect_detail" => "Trail length", range(0.04, 0.7, "");)
        }
        "soft_refraction" => {
            tfields!(b; num "/effect_amount" => "Strength", f05(0.0, 3.0); num "/effect_detail" => "Texture scale", f05(0.25, 3.0);)
        }
        "morphological_resolve" => {
            tfields!(b; num "/effect_amount" => "Amount", f05(0.0, 3.0); num "/effect_detail" => "Softness", f05(0.0, 2.0);)
        }
        "living_fill" => {
            tfields!(b; num "/effect_amount" => "Band width", range(0.03, 0.6, ""); num "/effect_detail" => "Softness", range(0.05, 1.0, ""); num "/effect_angle_degrees" => "Direction", DIR_SPEC;)
        }
        "diffusion" | "reverse_diffusion" => {
            tfields!(b;
                num "/effect_amount" => "Amount", f05(0.0, 3.0);
                num "/effect_detail" => "Detail", f05(0.25, 3.0);
                toggle "/effect_fade" => "Fade opacity";
                toggle "/effect_evolve_seed" => "Evolve seed";
            );
            if b.bool("/effect_evolve_seed") {
                tfields!(b; num "/effect_seed_frequency" => "Seed frequency", int_range(1.0, 60.0, "Hz"), "transition-seed-frequency";);
            }
        }
        _ => {}
    }
    if matches!(
        kind,
        "write"
            | "create"
            | "facet_assembly"
            | "coalesce"
            | "contour_current"
            | "soft_refraction"
            | "morphological_resolve"
            | "living_fill"
            | "diffusion"
            | "reverse_diffusion"
    ) {
        b.choice(
            "/write_ordering",
            "Ordering",
            b.text("/write_ordering"),
            &[
                ("sequential", "Sequential"),
                ("simultaneous", "Simultaneous"),
            ],
        );
    }
    if matches!(kind, "blur" | "pixelate" | "whip" | "zoom_blur" | "glitch") {
        b.toggle("/effect_fade", "Fade opacity");
    }
    b.finish("edit-visual-transition", "transition-effect-config")
}
