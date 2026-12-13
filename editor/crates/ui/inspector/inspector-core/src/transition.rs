use serde_json::Value;
use shrimply_editor_state::player_state::{self, ProjectChange};
use shrimply_project_document::project::{
    Interpolation, ItemAddress, ItemMut, MAX_VISUAL_CLIP_TRANSITION_CLOCK_SOFTNESS,
    MAX_VISUAL_CLIP_TRANSITION_DISSOLVE_GRAIN_SIZE, MAX_VISUAL_CLIP_TRANSITION_SOFTNESS,
    MAX_VISUAL_CLIP_TRANSITION_ZOOM_SCALE, Project, TransitionSide, VideoItemContent,
    VisualTransitionKind,
};

use crate::present::{UNIT, int_range, json, num, range};
use crate::{
    ControlKind, InspectorCapabilities, InspectorControl, InspectorController, InspectorSection,
    InspectorTarget, NumberSpec,
};

const DIR_SPEC: NumberSpec = num(-180.0, 180.0, 1.0, 1, "°");
const PCT_SPEC: NumberSpec = int_range(0.0, 100.0, "%");

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransitionType {
    Visual,
    Audio,
    VisualClip,
    AudioClip,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TransitionPresentation {
    pub title: &'static str,
    pub side: TransitionSide,
    pub kind: TransitionType,
    pub value: Value,
    pub capabilities: InspectorCapabilities,
}

impl TransitionPresentation {
    pub fn section(&self) -> InspectorSection {
        match self.kind {
            TransitionType::Visual => visual_section(&self.value, self.side, self.capabilities),
            TransitionType::Audio => audio_section(&self.value),
            TransitionType::VisualClip => visual_clip_section(&self.value),
            TransitionType::AudioClip => audio_clip_section(&self.value),
        }
    }
}

pub fn presentation(
    project: &Project,
    item: &ItemAddress,
    side: TransitionSide,
) -> Option<TransitionPresentation> {
    let side_title = match side {
        TransitionSide::Intro => "Intro",
        TransitionSide::Outro => "Outro",
    };
    match item {
        ItemAddress::Video { .. } => {
            let item = project.video_item(item)?;
            if side == TransitionSide::Outro
                && let Some(t) = item.transitions.to_next.as_ref()
            {
                return Some(TransitionPresentation {
                    title: "Transition",
                    side,
                    kind: TransitionType::VisualClip,
                    value: json(t),
                    capabilities: InspectorCapabilities::default(),
                });
            }
            let t = match side {
                TransitionSide::Intro => item.transitions.intro.as_ref(),
                TransitionSide::Outro => item.transitions.outro.as_ref(),
            }?;
            Some(TransitionPresentation {
                title: side_title,
                side,
                kind: TransitionType::Visual,
                value: json(t),
                capabilities: InspectorCapabilities {
                    vector_transitions: item.supports_vector_transitions(),
                    text: matches!(&item.content, VideoItemContent::Text(_)),
                    drawing: matches!(&item.content, VideoItemContent::Paint(_)),
                },
            })
        }
        ItemAddress::Audio { .. } => {
            let item = project.audio_item(item)?;
            if side == TransitionSide::Outro
                && let Some(t) = item.transitions.to_next.as_ref()
            {
                return Some(TransitionPresentation {
                    title: "Transition",
                    side,
                    kind: TransitionType::AudioClip,
                    value: json(t.as_ref()),
                    capabilities: InspectorCapabilities::default(),
                });
            }
            let t = match side {
                TransitionSide::Intro => item.transitions.intro.as_ref(),
                TransitionSide::Outro => item.transitions.outro.as_ref(),
            }?;
            Some(TransitionPresentation {
                title: side_title,
                side,
                kind: TransitionType::Audio,
                value: json(t),
                capabilities: InspectorCapabilities::default(),
            })
        }
        ItemAddress::Comment { .. } | ItemAddress::Caption { .. } => None,
    }
}

impl InspectorController {
    pub(crate) fn set_transition_kind(
        &self,
        target: &InspectorTarget,
        text: &str,
    ) -> Result<(), String> {
        self.set_transition_field(target, "/kind", text, "transition-kind", true)
    }

    pub fn set_transition_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
        commit_name: &str,
        commit_immediately: bool,
    ) -> Result<(), String> {
        self.edit_transition(target, commit_name, commit_immediately, |value| {
            let current = value
                .pointer_mut(path)
                .ok_or_else(|| format!("transition field is no longer available: {path}"))?;
            let replacement = crate::model::parsed_value(current, text)?;
            if *current == replacement {
                return Ok((false, None));
            }
            *current = replacement.clone();
            Ok((true, (path == "/kind").then_some(replacement)))
        })
    }

    pub fn set_transition_components(
        &self,
        target: &InspectorTarget,
        path: &str,
        components: &[(usize, String)],
        commit_name: &str,
        commit_immediately: bool,
    ) -> Result<(), String> {
        self.edit_transition(target, commit_name, commit_immediately, |value| {
            let current = value
                .pointer_mut(path)
                .and_then(Value::as_object_mut)
                .ok_or_else(|| "transition color is no longer available".to_string())?;
            let mut changed = false;
            for (component, text) in components {
                let key = *["r", "g", "b", "a"]
                    .get(*component)
                    .ok_or_else(|| "transition color component is invalid".to_string())?;
                let replacement = text
                    .parse::<serde_json::Number>()
                    .map(Value::Number)
                    .map_err(|_| format!("invalid transition color component: {text}"))?;
                let slot = current
                    .get_mut(key)
                    .ok_or_else(|| "transition color component is unavailable".to_string())?;
                if *slot != replacement {
                    *slot = replacement;
                    changed = true;
                }
            }
            Ok((changed, None))
        })
    }

    pub fn commit_transition_field(
        &self,
        target: &InspectorTarget,
        commit_name: &str,
    ) -> Result<(), String> {
        validate_commit(commit_name)?;
        if !matches!(target, InspectorTarget::Transition { .. }) {
            return Err("inspector target is not a transition".to_string());
        }
        let project = self.project.borrow();
        crate::model::target_value(&project, target)
            .ok_or_else(|| "inspector transition is no longer available".to_string())?;
        shrimply_project_document::project::commit_edit(&project, commit_name);
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            ProjectChange {
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }

    fn edit_transition(
        &self,
        target: &InspectorTarget,
        commit_name: &str,
        commit_immediately: bool,
        edit: impl FnOnce(&mut Value) -> Result<(bool, Option<Value>), String>,
    ) -> Result<(), String> {
        validate_commit(commit_name)?;
        let InspectorTarget::Transition { item, side } = target else {
            return Err("inspector target is not a transition".to_string());
        };
        let mut project = self.project.borrow_mut();
        let mut value = crate::model::target_value(&project, target)
            .ok_or_else(|| "inspector transition is no longer available".to_string())?
            .1;
        let (changed, kind) = edit(&mut value)?;
        if !changed {
            return Ok(());
        }
        if let Some(kind) = kind {
            set_kind(&mut project, item, *side, kind)?;
        } else {
            crate::model::replace_target(&mut project, target, value)?;
        }
        if commit_immediately {
            shrimply_project_document::project::commit_edit(&project, commit_name);
        }
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            crate::refresh::target_change(target, None, commit_immediately),
        );
        Ok(())
    }
}

fn set_kind(
    project: &mut Project,
    item: &ItemAddress,
    side: TransitionSide,
    kind: Value,
) -> Result<(), String> {
    fn de<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, String> {
        serde_json::from_value(v).map_err(|e| format!("invalid inspector value: {e}"))
    }
    match project
        .item_mut(item)
        .ok_or_else(|| "transition is no longer available".to_string())?
    {
        ItemMut::Video(item) => {
            if side == TransitionSide::Outro
                && let Some(t) = item.transitions.to_next.as_mut()
            {
                t.set_kind(de(kind)?);
            } else {
                let kind: VisualTransitionKind = de(kind)?;
                match side {
                    TransitionSide::Intro => item.transitions.intro.as_mut(),
                    TransitionSide::Outro => item.transitions.outro.as_mut(),
                }
                .ok_or_else(|| "visual transition is no longer available".to_string())?
                .set_kind(side, kind);
            }
        }
        ItemMut::Audio(item) => {
            match side {
                TransitionSide::Intro => item.transitions.intro.as_mut(),
                TransitionSide::Outro => item.transitions.outro.as_mut(),
            }
            .ok_or_else(|| "audio transition is no longer available".to_string())?
            .kind = de(kind)?;
        }
        ItemMut::Comment(_) | ItemMut::Caption(_) => {
            return Err("captions do not have inspector transitions".to_string());
        }
    }
    Ok(())
}

fn validate_commit(name: &str) -> Result<(), String> {
    if name.is_empty() {
        Err("transition edit has no commit name".to_string())
    } else {
        Ok(())
    }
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

    fn num(&mut self, path: &str, label: &str, spec: NumberSpec) -> &mut Self {
        self.section.add(
            InspectorControl::new(ControlKind::Number, path, label)
                .value(self.f64(path).to_string())
                .number(spec),
        );
        self
    }

    fn num_commit(
        &mut self,
        path: &str,
        label: &str,
        spec: NumberSpec,
        commit: &'static str,
    ) -> &mut Self {
        self.section.add(
            InspectorControl::new(ControlKind::Number, path, label)
                .value(self.f64(path).to_string())
                .number(spec)
                .live_commit(commit),
        );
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
        self.num(&format!("{base}/0"), "Center X", UNIT)
            .num(&format!("{base}/1"), "Center Y", UNIT)
    }

    fn curve(&mut self) -> &mut Self {
        self.section.add(crate::selector::selector(
            "/interpolation",
            "Curve",
            self.text("/interpolation"),
            Interpolation::CONTINUOUS.iter().copied().map(|v| {
                (
                    json(&v).as_str().expect("interpolation text").to_string(),
                    v.label().to_string(),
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
                .to_string();
            }
        }
        self.section
    }
}

fn visual_clip_section(t: &Value) -> InspectorSection {
    let mut b = JsonBuilder::new(t);
    let kind = b.text("/kind");
    b.choice(
        "/kind",
        "Kind",
        kind,
        &[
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
        ],
    )
    .curve();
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
            b.num("/direction_degrees", "Direction", DIR_SPEC)
                .num("/softness", "Softness", soft);
        }
        "iris" => {
            let from_in = b.bool("/iris_from_inside").to_string();
            b.center("/center")
                .choice(
                    "/iris_from_inside",
                    "Direction",
                    &from_in,
                    &[("true", "From inside"), ("false", "From outside")],
                )
                .num("/softness", "Softness", soft);
        }
        "clock_wipe" => {
            let cw = b.bool("/clockwise").to_string();
            b.center("/center")
                .num("/direction_degrees", "Starting angle", DIR_SPEC)
                .choice(
                    "/clockwise",
                    "Direction",
                    &cw,
                    &[("true", "Clockwise"), ("false", "Counterclockwise")],
                )
                .num(
                    "/softness",
                    "Softness",
                    range(
                        0.0,
                        f64::from(MAX_VISUAL_CLIP_TRANSITION_CLOCK_SOFTNESS),
                        "",
                    ),
                );
        }
        "dissolve" => {
            b.num(
                "/dissolve_grain_size",
                "Grain size",
                int_range(
                    1.0,
                    f64::from(MAX_VISUAL_CLIP_TRANSITION_DISSOLVE_GRAIN_SIZE),
                    "px",
                ),
            );
        }
        "slide" | "push" => {
            b.num("/direction_degrees", "Direction", DIR_SPEC)
                .toggle("/fade_opacity", "Fade opacity");
        }
        "zoom" => {
            b.center("/center")
                .num(
                    "/zoom_start_scale",
                    "Starting scale",
                    range(0.0, f64::from(MAX_VISUAL_CLIP_TRANSITION_ZOOM_SCALE), "x"),
                )
                .toggle("/fade_opacity", "Fade opacity");
        }
        _ => {}
    }
    b.finish(
        "edit-visual-clip-transition",
        "visual-clip-transition-config",
    )
}

fn audio_clip_section(t: &Value) -> InspectorSection {
    let mut b = JsonBuilder::new(t);
    let curve = b.text("/curve");
    b.choice(
        "/curve",
        "Curve",
        curve,
        &[("equal_power", "Equal Power"), ("linear", "Linear")],
    );
    b.finish("edit-audio-clip-transition", "edit-audio-clip-transition")
}

fn audio_section(t: &Value) -> InspectorSection {
    let mut b = JsonBuilder::new(t);
    let kind = b.text("/kind");
    b.choice("/kind", "Kind", kind, &[("fade", "Fade")]).curve();
    b.finish("edit-audio-transition", "edit-audio-transition")
}

fn visual_section(t: &Value, side: TransitionSide, cap: InspectorCapabilities) -> InspectorSection {
    let mut b = JsonBuilder::new(t);
    let kind = b.text("/kind");
    let mut kinds: Vec<(&str, &str)> = vec![
        ("fade", "Fade"),
        ("slide", "Slide"),
        ("slide_fade", "Slide + Fade"),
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
        ("circles", "Circles"),
    ];
    if cap.text {
        kinds.push(("morph", "Morph"));
    }
    if cap.drawing {
        kinds.push(("drawing", "Drawing"));
    }
    if cap.vector_transitions {
        kinds.extend([
            (
                "write",
                if side == TransitionSide::Intro {
                    "Write"
                } else {
                    "Unwrite"
                },
            ),
            ("create", "Create"),
            ("facet_assembly", "Facet Assembly"),
            ("coalesce", "Coalesce"),
            ("contour_current", "Contour Current"),
            ("soft_refraction", "Soft Refraction"),
            ("morphological_resolve", "Morphological Resolve"),
            ("living_fill", "Living Fill"),
            if side == TransitionSide::Intro {
                ("reverse_diffusion", "Reverse Diffusion")
            } else {
                ("diffusion", "Diffusion")
            },
        ]);
    }
    b.choice("/kind", "Kind", kind, &kinds).curve();
    if cap.text && kind == "morph" {
        b.choice(
            "/morph_unit",
            "Morph by",
            b.text("/morph_unit"),
            &[("letter", "Letter"), ("word", "Word")],
        );
    }
    if cap.drawing && kind == "drawing" {
        let fill_mode = b.text("/drawing_fill_mode");
        b.pct(
            "/drawing_stroke_overlap",
            "Stroke overlap",
            int_range(-100.0, 100.0, "%"),
            Some("transition-drawing-overlap"),
        )
        .pct(
            "/drawing_stroke_length_weight",
            "Length timing",
            PCT_SPEC,
            Some("transition-drawing-length"),
        )
        .choice(
            "/drawing_fill_mode",
            "Fill",
            fill_mode,
            &[
                ("fade_together", "Fade together"),
                ("fade_sequentially", "Fade one by one"),
                ("direct", "Direct"),
            ],
        );
    }
    if matches!(kind, "slide" | "slide_fade") {
        let def = NumberSpec::default();
        b.num_commit(
            "/slide_rotation_degrees",
            "Rotation",
            num(def.minimum, def.maximum, 1.0, 1, "°"),
            "transition-slide-rotation",
        )
        .num_commit(
            "/slide_distance",
            "Distance",
            num(0.0, def.maximum, 1.0, 1, "px"),
            "transition-slide-distance",
        );
    }
    match kind {
        "wipe" => {
            b.num("/effect_angle_degrees", "Direction", DIR_SPEC).num(
                "/effect_detail",
                "Softness",
                range(0.0, 0.5, ""),
            );
        }
        "iris" => {
            let amt = b.f64("/effect_amount");
            let (inside, outside) = if side == TransitionSide::Intro {
                ("1", "0")
            } else {
                ("0", "1")
            };
            let sel = if (side == TransitionSide::Intro) == (amt >= 0.5) {
                inside
            } else {
                outside
            };
            b.choice(
                "/effect_amount",
                "Direction",
                sel,
                &[(inside, "From inside"), (outside, "From outside")],
            )
            .center("/iris_center")
            .num("/effect_detail", "Softness", range(0.0, 0.5, ""));
        }
        "clock_wipe" => {
            let sel = if b.f64("/effect_amount") >= 0.5 {
                "1"
            } else {
                "0"
            };
            b.num("/effect_angle_degrees", "Starting angle", DIR_SPEC)
                .num("/effect_detail", "Softness", range(0.0, 0.25, ""))
                .choice(
                    "/effect_amount",
                    "Direction",
                    sel,
                    &[("1", "Clockwise"), ("0", "Counterclockwise")],
                );
        }
        "zoom" => {
            b.num("/effect_amount", "Starting scale", range(0.0, 2.0, "x"));
        }
        "spin" => {
            b.num("/effect_amount", "Starting scale", range(0.0, 2.0, "x"))
                .num(
                    "/effect_angle_degrees",
                    "Rotation",
                    num(-1440.0, 1440.0, 1.0, 1, "°"),
                );
        }
        "blur" | "pixelate" => {
            let (lbl, max) = if kind == "blur" {
                ("Maximum radius", 100.0)
            } else {
                ("Maximum block size", 512.0)
            };
            b.num("/effect_amount", lbl, int_range(1.0, max, "px"))
                .toggle("/effect_fade", "Fade opacity");
        }
        "dissolve" => {
            b.num("/effect_detail", "Grain size", int_range(1.0, 64.0, "px"));
        }
        "triangular_fold" => {
            b.num("/effect_detail", "Fold size", int_range(32.0, 512.0, "px"))
                .num("/effect_amount", "Fold depth", UNIT)
                .num("/effect_angle_degrees", "Direction", DIR_SPEC);
        }
        "origami" => {
            b.num("/effect_detail", "Complexity", int_range(2.0, 6.0, ""))
                .num("/effect_amount", "Fold depth", UNIT)
                .num("/effect_angle_degrees", "Direction", DIR_SPEC);
        }
        "streak_wipe" => {
            b.num("/effect_angle_degrees", "Direction", DIR_SPEC)
                .num("/effect_detail", "Line width", int_range(1.0, 256.0, "px"))
                .num("/effect_amount", "Variation", UNIT)
                .num(
                    "/effect_softness",
                    "Edge softness",
                    num(0.0, 128.0, 1.0, 1, "px"),
                );
        }
        "circles" => {
            b.num(
                "/effect_detail",
                "Circle size",
                int_range(4.0, 1024.0, "px"),
            )
            .num("/effect_amount", "Row offset", UNIT)
            .center("/iris_center")
            .num("/effect_angle_degrees", "Direction", DIR_SPEC)
            .pct(
                "/circle_direction_strength",
                "Direction strength",
                PCT_SPEC,
                None,
            )
            .pct("/circle_growth_feather", "Growth feather", PCT_SPEC, None);
        }
        "coalesce" => {
            b.num("/effect_amount", "Softness", num(0.25, 2.5, 0.05, 2, ""))
                .num("/effect_detail", "Pools", int_range(2.0, 5.0, ""));
        }
        "contour_current" => {
            b.num("/effect_amount", "Line width", num(0.25, 4.0, 0.05, 2, ""))
                .num("/effect_detail", "Trail length", range(0.04, 0.7, ""));
        }
        "soft_refraction" => {
            b.num("/effect_amount", "Strength", num(0.0, 3.0, 0.05, 2, ""))
                .num(
                    "/effect_detail",
                    "Texture scale",
                    num(0.25, 3.0, 0.05, 2, ""),
                );
        }
        "morphological_resolve" => {
            b.num("/effect_amount", "Amount", num(0.0, 3.0, 0.05, 2, ""))
                .num("/effect_detail", "Softness", num(0.0, 2.0, 0.05, 2, ""));
        }
        "living_fill" => {
            b.num("/effect_amount", "Band width", range(0.03, 0.6, ""))
                .num("/effect_detail", "Softness", range(0.05, 1.0, ""))
                .num("/effect_angle_degrees", "Direction", DIR_SPEC);
        }
        "diffusion" | "reverse_diffusion" => {
            b.num("/effect_amount", "Amount", num(0.0, 3.0, 0.05, 2, ""))
                .num("/effect_detail", "Detail", num(0.25, 3.0, 0.05, 2, ""))
                .toggle("/effect_fade", "Fade opacity")
                .toggle("/effect_evolve_seed", "Evolve seed");
            if b.bool("/effect_evolve_seed") {
                b.num_commit(
                    "/effect_seed_frequency",
                    "Seed frequency",
                    int_range(1.0, 60.0, "Hz"),
                    "transition-seed-frequency",
                );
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
    b.finish("edit-visual-transition", "transition-effect-config")
}
