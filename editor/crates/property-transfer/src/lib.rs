pub mod presets;
pub use presets::{EffectPreset, PresetPayload, apply_preset, encode_presets, load_presets};

use std::cell::RefCell;
use std::rc::Rc;

use hashbrown::HashSet;
use shrimply_audio_modifiers::AudioModifier;
use shrimply_project_document::project::{
    AudioItem, AudioSource, ClipFrameRate, ItemAddress, ItemKind, Project, VideoItem,
    VideoItemContent, VisualModifier, ensure_alpha_mask_ids,
};
use shrimply_visual_modifiers::{
    ModifierEffect, ModifierLifecycle, ModifierState, VisitTimelines, VisualKind,
};
use uuid::Uuid;

pub type SharedClipboard = Rc<RefCell<Clipboard>>;

#[derive(Default)]
pub struct Clipboard {
    payload: Option<Payload>,
}

#[derive(Clone)]
enum Payload {
    Video(Box<VideoItem>),
    Audio(Box<AudioItem>),
    VisualModifier(Box<VisualModifier>),
    AudioModifier(AudioModifier),
}

impl Payload {
    fn visual_modifiers(&self) -> Option<&[VisualModifier]> {
        match self {
            Self::Video(item) => Some(&item.modifiers),
            Self::VisualModifier(modifier) => Some(std::slice::from_ref(modifier.as_ref())),
            _ => None,
        }
    }

    fn audio_modifiers(&self) -> Option<&[AudioModifier]> {
        match self {
            Self::Audio(item) => Some(&item.modifiers),
            Self::AudioModifier(modifier) => Some(std::slice::from_ref(modifier)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct PasteResult {
    pub changed: bool,
    pub changed_items: usize,
    pub modifiers_added: usize,
    pub video: bool,
    pub audio: bool,
    pub audio_waveforms: bool,
    pub audio_beats: bool,
    pub stabilization: bool,
}

pub fn new_clipboard() -> SharedClipboard {
    Rc::new(RefCell::new(Clipboard::default()))
}

macro_rules! clone_fields {
    ($src:expr => $dst:expr; $($field:ident),+ $(,)?) => {
        $( $dst.$field = $src.$field.clone(); )+
    };
}

macro_rules! copy_fields {
    ($src:expr => $dst:expr; $($field:ident),+ $(,)?) => {
        $( $dst.$field = $src.$field; )+
    };
}

impl Clipboard {
    pub fn clear(&mut self) {
        self.payload = None;
    }

    pub fn copy_item(&mut self, project: &Project, address: &ItemAddress) -> bool {
        self.payload = match address.kind() {
            ItemKind::Video => project
                .video_item(address)
                .cloned()
                .map(Box::new)
                .map(Payload::Video),
            ItemKind::Audio => project
                .audio_item(address)
                .cloned()
                .map(Box::new)
                .map(Payload::Audio),
            ItemKind::Comment | ItemKind::Caption => None,
        };
        self.payload.is_some()
    }

    pub fn copy_visual_modifier(&mut self, modifier: &VisualModifier) {
        self.payload = Some(Payload::VisualModifier(Box::new(modifier.clone())));
    }

    pub fn copy_audio_modifier(&mut self, modifier: &AudioModifier) {
        self.payload = Some(Payload::AudioModifier(modifier.clone()));
    }

    pub fn can_replace_properties(&self, project: &Project, targets: &[ItemAddress]) -> bool {
        targets
            .iter()
            .any(|target| match (&self.payload, target.kind()) {
                (Some(Payload::Video(_)), ItemKind::Video) => project.video_item(target).is_some(),
                (Some(Payload::Audio(_)), ItemKind::Audio) => project.audio_item(target).is_some(),
                _ => false,
            })
    }

    pub fn can_append_modifiers(&self, project: &Project, targets: &[ItemAddress]) -> bool {
        let Some(payload) = &self.payload else {
            return false;
        };
        targets.iter().any(|target| match target.kind() {
            ItemKind::Video => payload.visual_modifiers().is_some_and(|modifiers| {
                project
                    .video_item(target)
                    .and_then(|item| item.modifier_output_state().ok())
                    .is_some_and(|state| !adapt_visual_modifiers(state, modifiers).is_empty())
            }),
            ItemKind::Audio => payload.audio_modifiers().is_some_and(|modifiers| {
                !modifiers.is_empty() && project.audio_item(target).is_some()
            }),
            ItemKind::Comment | ItemKind::Caption => false,
        })
    }

    pub fn replace_properties(
        &self,
        project: &mut Project,
        targets: &[ItemAddress],
    ) -> PasteResult {
        let mut result = PasteResult::default();
        for target in targets {
            match (&self.payload, target.kind()) {
                (Some(Payload::Video(source)), ItemKind::Video) => {
                    let mut source = source.as_ref().clone();
                    Project::regenerate_video_property_ids(&mut source);
                    let Some(target) = project.video_item_mut(target) else {
                        continue;
                    };
                    replace_video_properties(&source, target);
                    result.changed = true;
                    result.changed_items += 1;
                    result.video = true;
                    result.stabilization |= target.stabilize_video;
                }
                (Some(Payload::Audio(source)), ItemKind::Audio) => {
                    let mut source = source.as_ref().clone();
                    Project::regenerate_audio_property_ids(&mut source);
                    let Some(target) = project.audio_item_mut(target) else {
                        continue;
                    };
                    replace_audio_properties(&source, target);
                    result.changed = true;
                    result.changed_items += 1;
                    result.audio = true;
                    result.audio_waveforms = true;
                    result.audio_beats |= target.beat_detection;
                }
                _ => {}
            }
        }
        result
    }

    pub fn append_modifiers(&self, project: &mut Project, targets: &[ItemAddress]) -> PasteResult {
        let mut result = PasteResult::default();
        let Some(payload) = &self.payload else {
            return result;
        };
        for target in targets {
            match target.kind() {
                ItemKind::Video => {
                    if let Some(modifiers) = payload.visual_modifiers() {
                        append_visual_modifiers(project, target, modifiers, &mut result);
                    }
                }
                ItemKind::Audio => {
                    if let Some(modifiers) = payload.audio_modifiers() {
                        append_audio_modifiers(project, target, modifiers, &mut result);
                    }
                }
                ItemKind::Comment | ItemKind::Caption => {}
            }
        }
        result
    }
}

fn replace_video_properties(source: &VideoItem, target: &mut VideoItem) {
    target.repeat_strategy = source.repeat_strategy;
    if !matches!(
        source.content,
        VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)
    ) && !matches!(
        target.content,
        VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)
    ) {
        target.motion_blur = source.motion_blur;
    }
    clone_fields!(source => target; visibility, compositing);

    if supports_speed(source) && supports_speed(target) {
        target.playback_speed = source.playback_speed.clone();
    }
    target.frame_rate_limit = Some(ClipFrameRate(source.frame_rate_limit()));

    if source.is_video_media()
        && target.is_video_media()
        && source.alpha_mask_video.is_none()
        && target.alpha_mask_video.is_none()
    {
        copy_fields!(
            source => target;
            stabilize_video,
            stabilization_method,
            stabilization_crop_ratio,
            stabilization_first_derivative_weight,
            stabilization_second_derivative_weight,
            stabilization_third_derivative_weight,
            mesh_flow_rows,
            mesh_flow_columns,
            mesh_flow_smoothing_radius,
            mesh_flow_iterations,
            mesh_flow_adaptive_weights,
        );
    }

    if supports_transform(source) && supports_transform(target) {
        target.transform = source.transform.clone();
    }
    if source.source_visual_kind() == VisualKind::Raster
        && target.source_visual_kind() == VisualKind::Raster
    {
        target.sample_method = source.sample_method.clone();
    }

    adapt_source_properties(source, target);

    let state = target
        .modifier_output_state_for(&[])
        .expect("an empty modifier chain is valid");
    target.modifiers = adapt_visual_modifiers(state, &source.modifiers);
    if target.modifier_output_kind().ok() != Some(VisualKind::Raster) {
        target.compositing.alpha_mask = None;
    }
}

fn replace_audio_properties(source: &AudioItem, target: &mut AudioItem) {
    copy_fields!(source => target; enabled, repeat_strategy, speed_method);
    target.playback_speed = source.playback_speed.clone();
    if matches!(&source.source, AudioSource::Media | AudioSource::Tts(_))
        && matches!(&target.source, AudioSource::Media | AudioSource::Tts(_))
    {
        target.beat_detection = source.beat_detection;
    }
    if let (AudioSource::Generator(src), AudioSource::Generator(dst)) =
        (&source.source, &mut target.source)
    {
        **dst = src.as_ref().clone();
    }
    target.modifiers = source.modifiers.clone();
}

fn supports_speed(item: &VideoItem) -> bool {
    matches!(
        item.content,
        VideoItemContent::Media
            | VideoItemContent::Image
            | VideoItemContent::Gif
            | VideoItemContent::AnimatedImage
            | VideoItemContent::Svg
            | VideoItemContent::Asciinema(_)
            | VideoItemContent::Pdf(_)
            | VideoItemContent::Manim(_)
            | VideoItemContent::Ebi(_)
            | VideoItemContent::Blender(_)
            | VideoItemContent::WebAnimation(_)
            | VideoItemContent::LayeredImage(_)
            | VideoItemContent::FoldedSequence(_)
    ) && !item.is_static_visual_media()
}

fn supports_transform(item: &VideoItem) -> bool {
    !matches!(
        item.content,
        VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_) | VideoItemContent::Manim(_)
    )
}

fn adapt_source_properties(source: &VideoItem, target: &mut VideoItem) {
    macro_rules! copy_stroke_shadow {
        ($src:expr => $dst:expr) => {
            clone_fields!(
                $src => $dst;
                outline_color,
                outline_width,
                shadow_color,
                shadow_distance,
                shadow_direction_degrees,
                shadow_width,
                shadow_blur,
            );
        };
    }
    macro_rules! copy_scene_3d {
        ($src:expr => $dst:expr) => {
            $dst.model = $src.model.clone();
            $dst.camera.projection = $src.camera.projection;
            clone_fields!(
                $src.camera => $dst.camera;
                source,
                position,
                rotation_degrees,
                vertical_fov_degrees,
                orthographic_height,
                focus_distance,
                f_stop,
                exposure_ev,
            );
        };
    }

    match (&source.content, &mut target.content) {
        (VideoItemContent::Asciinema(src), VideoItemContent::Asciinema(dst)) => {
            **dst = src.as_ref().clone();
        }
        (VideoItemContent::Svg, VideoItemContent::Svg) => {
            target.svg_color_overrides = source.svg_color_overrides.clone();
        }
        (VideoItemContent::LayeredImage(src), VideoItemContent::LayeredImage(dst)) => {
            for target_layer in &mut dst.layers {
                if let Some(source_layer) = src.layers.iter().find(|l| l.path == target_layer.path)
                {
                    target_layer.visibility = source_layer.visibility.clone();
                    target_layer.transform = source_layer.transform.clone();
                }
            }
        }
        (VideoItemContent::Text(src), VideoItemContent::Text(dst)) => {
            let text = dst.text.clone();
            **dst = src.as_ref().clone();
            dst.text = text;
        }
        (VideoItemContent::Shape(src), VideoItemContent::Shape(dst)) => {
            let shape = dst.shape.clone();
            **dst = src.as_ref().clone();
            dst.shape = shape;
        }
        (VideoItemContent::Paint(src), VideoItemContent::Paint(dst)) => {
            let revision = dst.revision;
            let drawing = dst.drawing.clone();
            **dst = src.as_ref().clone();
            dst.revision = revision;
            dst.drawing = drawing;
        }
        (VideoItemContent::Text(src), VideoItemContent::Shape(dst)) => {
            dst.fill = src.color.clone();
            copy_stroke_shadow!(src => dst);
        }
        (VideoItemContent::Shape(src), VideoItemContent::Text(dst)) => {
            dst.color = src.fill.clone();
            copy_stroke_shadow!(src => dst);
        }
        (VideoItemContent::Obj(src), VideoItemContent::Obj(dst)) => {
            **dst = src.as_ref().clone();
        }
        (VideoItemContent::Gaussian(src), VideoItemContent::Gaussian(dst)) => {
            **dst = src.as_ref().clone();
        }
        (VideoItemContent::Obj(src), VideoItemContent::Gaussian(dst)) => {
            copy_scene_3d!(src => dst);
        }
        (VideoItemContent::Gaussian(src), VideoItemContent::Obj(dst)) => {
            copy_scene_3d!(src => dst);
        }
        _ => {}
    }
}

pub(crate) fn adapt_visual_modifiers(
    initial: ModifierState,
    source: &[VisualModifier],
) -> Vec<VisualModifier> {
    let mut lifecycle = ModifierLifecycle::new(initial);
    source
        .iter()
        .enumerate()
        .filter_map(|(index, modifier)| {
            let effect = if modifier.alpha_mask.is_some() && modifier.effect.shared().is_some() {
                modifier
                    .contract()
                    .accepts(lifecycle.state())
                    .then(|| modifier.effect.clone())?
            } else {
                modifier.effect.adapted_for(lifecycle.state())?
            };
            if modifier.enabled {
                lifecycle
                    .apply(index, modifier.contract())
                    .expect("adapted modifier satisfies its lifecycle contract");
            }
            let mut modifier = modifier.clone();
            modifier.effect = effect;
            if !matches!(modifier.effect, ModifierEffect::Raster(_)) {
                modifier.alpha_mask = None;
            }
            Some(modifier)
        })
        .collect()
}

pub(crate) fn freshen_ids<T: Clone>(item: &mut T, ensure: impl Fn(&mut T, &mut HashSet<Uuid>)) {
    let mut seen = HashSet::new();
    ensure(&mut item.clone(), &mut seen);
    ensure(item, &mut seen);
}

fn append_visual_modifiers(
    project: &mut Project,
    target: &ItemAddress,
    source: &[VisualModifier],
    result: &mut PasteResult,
) {
    let Some(item) = project.video_item_mut(target) else {
        return;
    };
    let Some(state) = item.modifier_output_state().ok() else {
        return;
    };
    let mut source = source.to_vec();
    for modifier in &mut source {
        freshen_ids(modifier, |m, seen| {
            m.effect.ensure_ids(seen);
            if let Some(mask) = &mut m.alpha_mask {
                ensure_alpha_mask_ids(mask, seen);
            }
        });
        modifier.id = Uuid::new_v4();
    }
    let modifiers = adapt_visual_modifiers(state, &source);
    if modifiers.is_empty() {
        return;
    }
    result.modifiers_added += modifiers.len();
    item.modifiers.extend(modifiers);
    result.changed = true;
    result.changed_items += 1;
    result.video = true;
}

fn append_audio_modifiers(
    project: &mut Project,
    target: &ItemAddress,
    source: &[AudioModifier],
    result: &mut PasteResult,
) {
    if source.is_empty() {
        return;
    }
    let Some(item) = project.audio_item_mut(target) else {
        return;
    };
    let mut source = source.to_vec();
    for modifier in &mut source {
        freshen_ids(&mut modifier.effect, |effect, seen| effect.ensure_ids(seen));
        modifier.id = Uuid::new_v4();
    }
    result.modifiers_added += source.len();
    item.modifiers.extend(source);
    result.changed = true;
    result.changed_items += 1;
    result.audio = true;
    result.audio_waveforms = true;
}
