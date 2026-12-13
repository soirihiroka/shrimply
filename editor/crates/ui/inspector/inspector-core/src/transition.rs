use serde_json::Value;
use shrimply_project_document::project::{
    Interpolation, ItemAddress, ItemMut, MAX_VISUAL_CLIP_TRANSITION_CLOCK_SOFTNESS,
    MAX_VISUAL_CLIP_TRANSITION_DISSOLVE_GRAIN_SIZE, MAX_VISUAL_CLIP_TRANSITION_SOFTNESS,
    MAX_VISUAL_CLIP_TRANSITION_ZOOM_SCALE, Project, TransitionSide, VideoItemContent,
    VisualTransitionKind,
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

pub(crate) fn present(
    project: &Project,
    item: &ItemAddress,
    side: TransitionSide,
) -> Option<(&'static str, InspectorSection)> {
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
                return Some(("Transition", visual_clip_section(&json(t))));
            }
            let t = match side {
                TransitionSide::Intro => item.transitions.intro.as_ref(),
                TransitionSide::Outro => item.transitions.outro.as_ref(),
            }?;
            let cap = Capabilities {
                vector_transitions: item.supports_vector_transitions(),
                text: matches!(&item.content, VideoItemContent::Text(_)),
                drawing: matches!(&item.content, VideoItemContent::Paint(_)),
            };
            Some((side_title, visual_section(&json(t), side, cap)))
        }
        ItemAddress::Audio { .. } => {
            let item = project.audio_item(item)?;
            if side == TransitionSide::Outro
                && let Some(t) = item.transitions.to_next.as_ref()
            {
                return Some(("Transition", audio_clip_section(&json(t.as_ref()))));
            }
            let t = match side {
                TransitionSide::Intro => item.transitions.intro.as_ref(),
                TransitionSide::Outro => item.transitions.outro.as_ref(),
            }?;
            Some((side_title, audio_section(&json(t))))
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

    pub(crate) fn set_transition_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
        commit_name: &str,
        commit_immediately: bool,
    ) -> Result<(), String> {
        let InspectorTarget::Transition { item, side } = target else {
            return Err("inspector target is not a transition".to_string());
        };
        if commit_name.is_empty() {
            return Err("transition edit has no commit name".to_string());
        }
        let kind = if commit_immediately {
            EditKind::Structural
        } else {
            EditKind::Live
        };
        let commit = if commit_immediately {
            InspectorCommit::Immediate(commit_name)
        } else {
            InspectorCommit::Deferred
        };
        if path != "/kind" {
            return self.set_field_with_commit(target, path, text, kind, commit);
        }
        self.edit_project_if_changed(target, kind, false, None, commit, |project| {
            let value = crate::model::target_value(project, target)
                .ok_or_else(|| "inspector transition is no longer available".to_string())?;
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
        self.num_opt(path, label, spec, None)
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

    fn nums(&mut self, items: &[(&str, &str, NumberSpec)]) -> &mut Self {
        for &(path, label, spec) in items {
            self.num(path, label, spec);
        }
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
            b.nums(&[
                ("/direction_degrees", "Direction", DIR_SPEC),
                ("/softness", "Softness", soft),
            ]);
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
        .curve();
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
            b.text("/drawing_fill_mode"),
            &[
                ("fade_together", "Fade together"),
                ("fade_sequentially", "Fade one by one"),
                ("direct", "Direct"),
            ],
        );
    }
    if matches!(kind, "slide" | "slide_fade") {
        let def = NumberSpec::default();
        b.num_opt(
            "/slide_rotation_degrees",
            "Rotation",
            num(def.minimum, def.maximum, 1.0, 1, "°"),
            Some("transition-slide-rotation"),
        )
        .num_opt(
            "/slide_distance",
            "Distance",
            num(0.0, def.maximum, 1.0, 1, "px"),
            Some("transition-slide-distance"),
        );
    }
    let f05 = |min, max| num(min, max, 0.05, 2, "");
    match kind {
        "wipe" => {
            b.nums(&[
                ("/effect_angle_degrees", "Direction", DIR_SPEC),
                ("/effect_detail", "Softness", range(0.0, 0.5, "")),
            ]);
        }
        "iris" => {
            let (inside, outside) = if intro { ("1", "0") } else { ("0", "1") };
            let sel = if intro == (b.f64("/effect_amount") >= 0.5) {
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
            b.nums(&[
                ("/effect_angle_degrees", "Starting angle", DIR_SPEC),
                ("/effect_detail", "Softness", range(0.0, 0.25, "")),
            ])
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
            b.nums(&[
                ("/effect_amount", "Starting scale", range(0.0, 2.0, "x")),
                (
                    "/effect_angle_degrees",
                    "Rotation",
                    num(-1440.0, 1440.0, 1.0, 1, "°"),
                ),
            ]);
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
            b.nums(&[
                ("/effect_detail", "Fold size", int_range(32.0, 512.0, "px")),
                ("/effect_amount", "Fold depth", UNIT),
                ("/effect_angle_degrees", "Direction", DIR_SPEC),
            ]);
        }
        "origami" => {
            b.nums(&[
                ("/effect_detail", "Complexity", int_range(2.0, 6.0, "")),
                ("/effect_amount", "Fold depth", UNIT),
                ("/effect_angle_degrees", "Direction", DIR_SPEC),
            ]);
        }
        "streak_wipe" => {
            b.nums(&[
                ("/effect_angle_degrees", "Direction", DIR_SPEC),
                ("/effect_detail", "Line width", int_range(1.0, 256.0, "px")),
                ("/effect_amount", "Variation", UNIT),
                (
                    "/effect_softness",
                    "Edge softness",
                    num(0.0, 128.0, 1.0, 1, "px"),
                ),
            ]);
        }
        "circles" => {
            b.nums(&[
                (
                    "/effect_detail",
                    "Circle size",
                    int_range(4.0, 1024.0, "px"),
                ),
                ("/effect_amount", "Row offset", UNIT),
            ])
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
            b.nums(&[
                ("/effect_amount", "Softness", f05(0.25, 2.5)),
                ("/effect_detail", "Pools", int_range(2.0, 5.0, "")),
            ]);
        }
        "contour_current" => {
            b.nums(&[
                ("/effect_amount", "Line width", f05(0.25, 4.0)),
                ("/effect_detail", "Trail length", range(0.04, 0.7, "")),
            ]);
        }
        "soft_refraction" => {
            b.nums(&[
                ("/effect_amount", "Strength", f05(0.0, 3.0)),
                ("/effect_detail", "Texture scale", f05(0.25, 3.0)),
            ]);
        }
        "morphological_resolve" => {
            b.nums(&[
                ("/effect_amount", "Amount", f05(0.0, 3.0)),
                ("/effect_detail", "Softness", f05(0.0, 2.0)),
            ]);
        }
        "living_fill" => {
            b.nums(&[
                ("/effect_amount", "Band width", range(0.03, 0.6, "")),
                ("/effect_detail", "Softness", range(0.05, 1.0, "")),
                ("/effect_angle_degrees", "Direction", DIR_SPEC),
            ]);
        }
        "diffusion" | "reverse_diffusion" => {
            b.nums(&[
                ("/effect_amount", "Amount", f05(0.0, 3.0)),
                ("/effect_detail", "Detail", f05(0.25, 3.0)),
            ])
            .toggle("/effect_fade", "Fade opacity")
            .toggle("/effect_evolve_seed", "Evolve seed");
            if b.bool("/effect_evolve_seed") {
                b.num_opt(
                    "/effect_seed_frequency",
                    "Seed frequency",
                    int_range(1.0, 60.0, "Hz"),
                    Some("transition-seed-frequency"),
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
