//! Inspector document, category, and control presentation for Nori.

use serde_json::{Value, json};
use shrimply_editing_api::bin_drag::BinFiles;
use shrimply_editor_state::app_settings;
use shrimply_preview_provider::PreviewFacetKey;
use shrimply_project_document::project::{
    AudioGenerator, AudioItem, AudioRole, AudioSource, AudioSpeedMethod, CaptionItem, ItemAddress,
    ItemKind, ItemRef, Project, RepeatStrategy, TrackAddress, VideoItemContent,
    default_playback_speed,
};
use shrimply_property_model::modifier_model::ModifierModel;

use crate::{
    BasicInspectorAction, ControlKind, InspectorControl, InspectorControlAction,
    InspectorController, InspectorDetail, InspectorRuntime, InspectorSection, InspectorTarget,
    VideoReset,
    document::InspectorToggleAction,
    item::{HeaderAction, HeaderButtonToggle, HeaderToggle, InspectorItemPresentation},
    video::playback::{repeat_control, speed_control},
};

pub mod control {
    //! Control presentation and edits for the Nori inspector.

    use shrimply_i18n::text;
    use shrimply_nori_components::{layered, selector::StringChoice};

    use crate::{
        ActionButtonStyle, ControlKind, InspectorControl, InspectorController, InspectorGraphKind,
        InspectorTarget,
    };

    pub fn modifier_choices<'a>(
        control: &'a InspectorControl,
        query: &str,
    ) -> impl Iterator<Item = (&'a str, &'a str)> {
        shrimply_nori_components::selector::ranked_matching_indices(
            &control.labels,
            &control.search_terms,
            query,
        )
        .into_iter()
        .filter_map(move |i| {
            let value = control.values[i].as_str();
            (value != "__paste__").then_some((value, control.labels[i].as_str()))
        })
    }

    pub fn choices(control: &InspectorControl) -> impl Iterator<Item = StringChoice> + '_ {
        assert_eq!(
            control.values.len(),
            control.labels.len(),
            "inspector choices need labels"
        );
        control
            .values
            .iter()
            .zip(&control.labels)
            .map(|(value, label)| StringChoice {
                value: value.clone(),
                label: text(label).into_owned(),
            })
    }

    pub fn tooltip(control: &InspectorControl) -> Option<&str> {
        [&control.tooltip, &control.subtitle]
            .into_iter()
            .find_map(|text| (!text.is_empty()).then_some(text.as_str()))
    }

    pub fn stacked_editor(control: &InspectorControl) -> bool {
        matches!(
            control.kind,
            ControlKind::MultilineText | ControlKind::LayeredText | ControlKind::LayeredDrawing
        )
    }

    pub struct ActionPresentation<'a> {
        pub label: &'a str,
        pub tooltip: &'a str,
        pub icon: Option<&'a str>,
        pub icon_only: bool,
        pub enabled: bool,
    }

    pub fn action(control: &InspectorControl) -> ActionPresentation<'_> {
        use crate::InspectorControlAction as A;
        let file = matches!(
            control.action,
            Some(
                A::AddBinFile
                    | A::SelectVideoGenerationMedia { .. }
                    | A::SelectPuppet { .. }
                    | A::SelectObject3dModel { .. }
                    | A::SelectScene3dEnvironment
                    | A::SelectPaintTexture { .. }
            )
        );
        let label = if control.value.is_empty() {
            &control.label
        } else {
            &control.value
        };
        ActionPresentation {
            label,
            tooltip: tooltip(control).unwrap_or(label),
            icon: (!control.prefix_icon.is_empty()).then_some(control.prefix_icon.as_str()),
            icon_only: !file
                && (label.is_empty() || control.action_style == ActionButtonStyle::Default),
            enabled: control.sensitive && control.action_sensitive,
        }
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
    pub enum TimelineToggle {
        Keyframes,
        Expression,
        Automatic,
    }

    pub struct TogglePresentation {
        pub name: &'static str,
        pub icon: &'static str,
        pub selected: bool,
        pub enabled: bool,
    }

    impl TimelineToggle {
        pub const ANIMATION: [Self; 2] = [Self::Keyframes, Self::Expression];

        pub fn action(self) -> &'static str {
            match self {
                Self::Keyframes => "keyframes",
                Self::Expression => "expression",
                Self::Automatic => "automatic",
            }
        }

        pub fn presentation(self, control: &InspectorControl) -> Option<TogglePresentation> {
            if self != Self::Automatic
                && control.timeline_path.is_none()
                && InspectorGraphKind::for_control(control.kind).is_none()
            {
                return None;
            }
            if self == Self::Expression && !control.supports_expression {
                return None;
            }
            let (name, icon, selected) = match self {
                Self::Keyframes => (
                    "Keyframes",
                    layered::KEYFRAMES_ICON,
                    control.layered.keyframes,
                ),
                Self::Expression => (
                    "Expression",
                    layered::EXPRESSION_ICON,
                    control.layered.expression,
                ),
                Self::Automatic => {
                    let selected = control.automatic?;
                    let icon = if selected {
                        "changes-allow-symbolic"
                    } else {
                        "changes-prevent-symbolic"
                    };
                    ("Auto", icon, selected)
                }
            };
            Some(TogglePresentation {
                name,
                icon,
                selected,
                enabled: control.value_editable(),
            })
        }

        pub fn apply(
            self,
            controller: &InspectorController,
            target: &InspectorTarget,
            control: &InspectorControl,
            enabled: bool,
        ) -> Result<(), String> {
            if controller.target() != *target
                || !control.visible
                || !self.presentation(control).is_some_and(|t| t.enabled)
            {
                return Err("Inspector timeline control is unavailable".into());
            }
            match self {
                Self::Keyframes => controller.set_control_keyframes(target, control, enabled),
                Self::Expression => controller.set_control_expression(target, control, enabled),
                Self::Automatic => controller.set_control_auto(target, control, enabled),
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InspectorDocument {
    pub target: InspectorTarget,
    pub title: String,
    pub categories: Vec<InspectorCategory>,
    pub ebi: Option<crate::video::ebi_inspection::Inspection>,
}

impl InspectorDocument {
    pub fn media_bin(&self) -> Option<(&[InspectorControl], &[InspectorControl])> {
        if self.target != InspectorTarget::MediaBin {
            return None;
        }
        let [category] = self.categories.as_slice() else {
            return None;
        };
        let [InspectorListItem::Flat(section)] = category.items.as_slice() else {
            return None;
        };
        let actions = section
            .controls
            .iter()
            .take_while(|c| {
                matches!(
                    c.action,
                    Some(
                        InspectorControlAction::AddBinFile
                            | InspectorControlAction::CreateEbiBinFile
                    )
                )
            })
            .count();
        Some(section.controls.split_at(actions))
    }
}

pub fn media_bin_matches(path: &str, query: &str) -> bool {
    path.is_empty() || shrimply_nori_components::selector::matches_query(path, query)
}

#[derive(Default)]
pub struct MediaBinSelection {
    paths: std::collections::HashSet<String>,
    anchor: Option<String>,
}

impl MediaBinSelection {
    pub fn select(&mut self, path: &str, visible: &[&str], extend: bool, additive: bool) {
        if let Some(index) = visible.iter().position(|row| *row == path) {
            self.select_index(index, visible.iter().copied(), extend, additive);
        }
    }

    pub fn select_index<'a>(
        &mut self,
        index: usize,
        visible: impl Iterator<Item = &'a str> + Clone,
        extend: bool,
        additive: bool,
    ) {
        let Some(path) = visible.clone().nth(index) else {
            return;
        };
        if !additive {
            self.paths.clear();
        }
        if extend {
            let anchor = self
                .anchor
                .as_deref()
                .and_then(|a| visible.clone().position(|row| row == a))
                .unwrap_or(index);
            if anchor == index {
                self.anchor = Some(path.to_owned());
            }
            self.paths.extend(
                visible
                    .skip(anchor.min(index))
                    .take(anchor.abs_diff(index) + 1)
                    .map(str::to_owned),
            );
            return;
        }
        if !additive || !self.paths.remove(path) {
            self.paths.insert(path.to_owned());
        }
        self.anchor = Some(path.to_owned());
    }

    pub fn retain<'a>(&mut self, paths: impl IntoIterator<Item = &'a str>) {
        let paths: std::collections::HashSet<_> = paths.into_iter().collect();
        self.paths.retain(|path| paths.contains(path.as_str()));
        if self.anchor.as_deref().is_some_and(|p| !paths.contains(p)) {
            self.anchor = None;
        }
    }

    pub fn contains(&self, path: &str) -> bool {
        self.paths.contains(path)
    }

    pub fn drag_payload(&self, path: &str, files: &[InspectorControl]) -> Option<BinFiles> {
        files
            .iter()
            .find(|file| file.draggable && file.path == path)?;
        if !self.contains(path) {
            return BinFiles::new([path]);
        }
        BinFiles::new(files.iter().filter_map(|file| {
            (file.target_id.is_none() && file.draggable && self.contains(&file.path))
                .then_some(file.path.as_str())
        }))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InspectorCategory {
    pub key: &'static str,
    pub label: &'static str,
    pub icon: CategoryIcon,
    pub items: Vec<InspectorListItem>,
}

impl InspectorCategory {
    pub fn controls(&self) -> impl Iterator<Item = &InspectorControl> {
        self.items.iter().flat_map(|item| match item {
            InspectorListItem::Item(item) => item.section.controls.iter(),
            InspectorListItem::Flat(section) => section.controls.iter(),
        })
    }

    fn new(
        key: &'static str,
        label: &'static str,
        icon: CategoryIcon,
        items: Vec<InspectorListItem>,
    ) -> Self {
        Self {
            key,
            label,
            icon,
            items,
        }
    }

    pub(crate) fn flat(
        key: &'static str,
        label: &'static str,
        icon: CategoryIcon,
        section: InspectorSection,
    ) -> Self {
        Self::new(key, label, icon, vec![InspectorListItem::Flat(section)])
    }

    fn single(
        key: &'static str,
        label: &'static str,
        icon: CategoryIcon,
        item: InspectorItem,
    ) -> Self {
        Self::new(key, label, icon, vec![item.boxed()])
    }

    fn effect(key: &'static str, items: Vec<InspectorListItem>) -> Self {
        Self::new(key, "Effect", CategoryIcon::Effect, items)
    }

    fn source() -> Self {
        Self::new("source", "Source", CategoryIcon::Preview, Vec::new())
    }

    fn preview(items: Vec<InspectorListItem>) -> Self {
        Self::new(
            crate::preview::CATEGORY,
            "Inspect",
            CategoryIcon::Preview,
            items,
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CategoryIcon {
    Project,
    MediaBin,
    Track,
    Text,
    Effect,
    Info,
    File,
    Preview,
    Performance,
    Transition,
}

impl CategoryIcon {
    pub const fn symbolic_name(self) -> &'static str {
        match self {
            Self::Project | Self::Track => "sliders-symbolic",
            Self::MediaBin => "folder-symbolic",
            Self::Text => "rich-text-symbolic",
            Self::Effect => "layers-and-objects-symbolic",
            Self::Info => "info-outline-symbolic",
            Self::File => "text-x-generic-symbolic",
            Self::Preview => "object-properties-symbolic",
            Self::Performance => "speedometer-symbolic",
            Self::Transition => "edit-select-symbolic",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InspectorItem {
    pub presentation: InspectorItemPresentation,
    pub section: InspectorSection,
    pub reset: Option<BasicInspectorAction>,
    pub actions: Vec<HeaderAction<BasicInspectorAction>>,
    pub toggle: Option<HeaderToggle<BasicInspectorAction>>,
    pub button_toggle: Option<HeaderButtonToggle<InspectorToggleAction>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HeaderCommand {
    Reset,
    Toggle,
    ButtonToggle,
    Action(usize),
}

impl InspectorItem {
    pub fn apply_header(
        &self,
        controller: &InspectorController,
        target: &InspectorTarget,
        command: HeaderCommand,
    ) -> Result<Option<String>, String> {
        if controller.target() != *target {
            return Err("The inspector selection has changed".into());
        }
        let action = match command {
            HeaderCommand::Reset => self
                .reset
                .as_ref()
                .ok_or("inspector item cannot be reset")?,
            HeaderCommand::Toggle => {
                &self
                    .toggle
                    .as_ref()
                    .ok_or("inspector item has no toggle")?
                    .activate
            }
            HeaderCommand::ButtonToggle => {
                let t = self
                    .button_toggle
                    .as_ref()
                    .ok_or("inspector item has no button toggle")?;
                &t.activate.action(!t.active)
            }
            HeaderCommand::Action(i) => {
                &self
                    .actions
                    .get(i)
                    .filter(|a| a.sensitive)
                    .ok_or("inspector action is unavailable")?
                    .activate
            }
        };
        controller.apply_basic_action(target, action)
    }

    pub fn new(
        key: impl Into<String>,
        title: impl Into<String>,
        section: InspectorSection,
    ) -> Self {
        Self {
            presentation: InspectorItemPresentation::new(key, title),
            section,
            reset: None,
            actions: Vec::new(),
            toggle: None,
            button_toggle: None,
        }
    }

    pub fn reset(mut self, reset: BasicInspectorAction) -> Self {
        self.reset = Some(reset);
        self
    }

    pub(crate) fn reset_video_field(
        self,
        path: impl Into<String>,
        value: Value,
        commit_name: &'static str,
    ) -> Self {
        self.reset_video_fields([(path.into(), value)], commit_name)
    }

    pub(crate) fn reset_video_fields(
        self,
        values: impl IntoIterator<Item = (impl Into<String>, Value)>,
        commit_name: &'static str,
    ) -> Self {
        self.reset(BasicInspectorAction::ResetVideo(VideoReset {
            values: values.into_iter().map(|(p, v)| (p.into(), v)).collect(),
            commit_name,
            ..Default::default()
        }))
    }

    pub(crate) fn actions(
        mut self,
        actions: impl IntoIterator<Item = HeaderAction<BasicInspectorAction>>,
    ) -> Self {
        self.actions = actions.into_iter().collect();
        self
    }

    pub fn toggle(mut self, toggle: HeaderToggle<BasicInspectorAction>) -> Self {
        self.toggle = Some(toggle);
        self
    }

    pub fn preview_facet(mut self, facet: PreviewFacetKey) -> Self {
        self.presentation = self.presentation.preview_facet(facet);
        self
    }

    pub fn boxed(self) -> InspectorListItem {
        InspectorListItem::Item(Box::new(self))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum InspectorListItem {
    Item(Box<InspectorItem>),
    Flat(InspectorSection),
}

impl InspectorController {
    pub fn inspector_document(&self) -> InspectorDocument {
        #[cfg(not(target_arch = "wasm32"))]
        self.retain_analysis_transitions();
        let prefs = self.app_settings.as_ref().map(app_settings::snapshot);
        let servers = prefs
            .as_ref()
            .map_or(&[][..], |p| p.compute_server_urls.as_slice());
        #[cfg(not(target_arch = "wasm32"))]
        let google_ai_key = prefs
            .as_ref()
            .and_then(app_settings::SettingsSnapshot::effective_google_ai_api_key);
        #[cfg(target_arch = "wasm32")]
        let google_ai_key: Option<String> = None;
        let recent_items = prefs
            .as_ref()
            .map_or(&[][..], |p| p.recent_compute_items.as_slice());
        let recent_servers = prefs
            .as_ref()
            .map_or(&[][..], |p| p.recent_compute_servers.as_slice());
        let remembered_tts_model = prefs.as_ref().map_or("", |p| p.last_tts_model.as_str());
        let target = self.target();
        if !matches!(
            &target,
            InspectorTarget::Project | InspectorTarget::Item(ItemAddress::Video { .. })
        ) {
            self.ebi_reflection.borrow_mut().clear();
        }
        let mut ebi = None;
        let (title, mut categories) = match &target {
            InspectorTarget::MediaBin => (
                "Media Bin".into(),
                vec![InspectorCategory::flat(
                    "media-bin",
                    "Media Bin",
                    CategoryIcon::MediaBin,
                    crate::project::media_bin(&self.project.borrow()),
                )],
            ),
            InspectorTarget::Performance => (
                "Performance".into(),
                vec![InspectorCategory::flat(
                    "performance",
                    "Performance",
                    CategoryIcon::Performance,
                    InspectorSection {
                        controls: vec![
                            InspectorControl::new(ControlKind::Performance, "", "Performance")
                                .read_only(),
                        ],
                    },
                )],
            ),
            InspectorTarget::Project => (
                "Project".into(),
                project_categories(&self.project.borrow(), None),
            ),
            InspectorTarget::Track(address) => (
                crate::track::title(address.kind()).into(),
                track_categories(&self.project.borrow(), address, false),
            ),
            InspectorTarget::Transition { item, side } => {
                let project = self.project.borrow();
                let clip = project.item(item).expect("selected transition clip");
                let transition =
                    crate::transition::Selected::resolve(clip, *side).expect("selected transition");
                let (title, section) = transition.present(clip, *side);
                let mut source = InspectorCategory::source();
                source
                    .items
                    .push(detail_item(&transition.details(&project, item, *side)));
                (
                    title.into(),
                    vec![
                        InspectorCategory::single(
                            "transition",
                            "Effect",
                            CategoryIcon::Transition,
                            InspectorItem::new("transition", title, section),
                        ),
                        source,
                    ],
                )
            }
            InspectorTarget::Item(address @ ItemAddress::Comment { .. }) => {
                let project = self.project.borrow();
                let Some(ItemRef::Comment(comment)) = project.item(address) else {
                    panic!("comment must be valid");
                };
                (
                    "Comment".into(),
                    vec![InspectorCategory::single(
                        "comment",
                        "Comment",
                        CategoryIcon::Text,
                        InspectorItem::new("comment", "Comment", crate::comment::section(comment)),
                    )],
                )
            }
            InspectorTarget::Item(address @ ItemAddress::Caption { .. }) => {
                let project = self.project.borrow();
                let Some(ItemRef::Caption(caption)) = project.item(address) else {
                    panic!("caption must be valid");
                };
                ("Caption".into(), caption_categories(caption))
            }
            InspectorTarget::Item(address @ ItemAddress::Audio { .. }) => {
                let is_tts = matches!(
                    self.project.borrow().audio_item(address),
                    Some(audio) if matches!(audio.source, AudioSource::Tts(_))
                );
                let tts = is_tts.then(|| {
                    match self.tts_editor(
                        &target,
                        servers,
                        remembered_tts_model,
                        recent_items,
                        recent_servers,
                    ) {
                        Ok(p) => p.into_controls(),
                        Err(e) => vec![InspectorControl::speech_status(&e, false)],
                    }
                });
                #[cfg(not(target_arch = "wasm32"))]
                let audio_gen = self
                    .video_generation_card(
                        &target,
                        servers,
                        google_ai_key.clone(),
                        recent_items,
                        recent_servers,
                    )
                    .expect("audio generation presentation");
                #[cfg(target_arch = "wasm32")]
                let audio_gen = None;
                let project = self.project.borrow();
                let audio = project.audio_item(address).expect("audio must be valid");
                if matches!(audio.source, AudioSource::Ebi(_)) {
                    use crate::video::ebi_inspection::{Inspection, Source};
                    ebi = Some(Inspection {
                        source: Source::resolve(&project, audio.project_text_path(), &audio.file),
                        duration: Some(audio.source_duration),
                        tree: None,
                        diagnostic: None,
                    });
                }
                let runtime = crate::model::target_runtime(&project, &self.playback_state, &target);
                if let AudioSource::Keyboard(k) = &audio.source
                    && let Some(roll) =
                        shrimply_timeline_edit::selection_state::piano_roll(&self.selection_state)
                            .and_then(|r| r.reconcile(audio))
                {
                    let note = (roll.notes.len() == 1)
                        .then(|| k.notes.iter().position(|n| roll.notes.contains(&n.id)))
                        .flatten();
                    let title = if note.is_some() { "Note" } else { "Keyboard" };
                    (
                        title.into(),
                        vec![InspectorCategory::effect(
                            "audio",
                            vec![keyboard_item(k, note, runtime).boxed()],
                        )],
                    )
                } else {
                    (
                        crate::audio_modifiers::audio_title(audio).into(),
                        audio_categories(address, audio, project.fps, runtime, tts, audio_gen),
                    )
                }
            }
            InspectorTarget::Item(address @ ItemAddress::Video { .. }) => {
                let (title, cats, inspection) = self.build_video_categories(
                    &target,
                    address,
                    servers,
                    google_ai_key,
                    recent_items,
                    recent_servers,
                    prefs.as_ref().map(|p| &p.default_text_font_family),
                );
                ebi = inspection;
                (title, cats)
            }
        };
        if let InspectorTarget::Item(
            address @ (ItemAddress::Video { .. } | ItemAddress::Audio { .. }),
        ) = &target
            && let Some(category) = categories.first_mut()
            && let Some(card) = self.signal_card(address, category)
        {
            category.items.push(card.boxed());
        }
        for category in &mut categories {
            for item in &mut category.items {
                let section = match item {
                    InspectorListItem::Flat(s) => s,
                    InspectorListItem::Item(i) => &mut i.section,
                };
                for control in &mut section.controls {
                    if control.kind == ControlKind::ProjectSettings {
                        control.project_settings =
                            Some(Box::new(self.project_settings_presentation()));
                    }
                    self.populate_background_control(&target, control, servers)
                        .expect("background control must match its selected item");
                    #[cfg(not(target_arch = "wasm32"))]
                    if control.kind == ControlKind::VoiceModel {
                        self.populate_voice_model_control(
                            servers,
                            recent_items,
                            recent_servers,
                            control,
                        );
                    }
                    if control.kind == ControlKind::ModifierMenu {
                        if self.can_paste_modifiers(&target) {
                            control.values.push("__paste__".into());
                            control.labels.push("Paste modifiers".into());
                            control.search_terms.push("Paste copied modifiers".into());
                        }
                        if let InspectorTarget::Item(address) = &target
                            && let Some(store) = &self.app_settings
                        {
                            let raw = shrimply_editor_state::app_settings::snapshot(store)
                                .effect_presets_json;
                            let project = self.project.borrow();
                            for preset in shrimply_property_transfer::load_presets(&raw) {
                                let applies = match project.item(address) {
                                    Some(ItemRef::Video(v)) => preset.applies_to_video(v),
                                    Some(ItemRef::Audio(_)) => preset.applies_to_audio(),
                                    _ => false,
                                };
                                if applies {
                                    control.values.push(format!("__preset__:{}", preset.id));
                                    control.labels.push(format!("Preset: {}", preset.name));
                                    control.search_terms.push(format!("preset {}", preset.name));
                                }
                            }
                        }
                    }
                }
            }
        }
        InspectorDocument {
            target,
            title,
            categories,
            ebi,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_video_categories(
        &self,
        target: &InspectorTarget,
        address: &ItemAddress,
        servers: &[String],
        google_ai_key: Option<String>,
        recent_items: &[String],
        recent_servers: &[String],
        default_text_font: Option<&shrimply_property_model::FontFamily>,
    ) -> (
        String,
        Vec<InspectorCategory>,
        Option<crate::video::ebi_inspection::Inspection>,
    ) {
        #[cfg(target_arch = "wasm32")]
        let _ = google_ai_key;
        let camera_models = crate::camera_source::aggregated_cached_tracking_models(
            servers,
            recent_items,
            recent_servers,
        );
        #[cfg(not(target_arch = "wasm32"))]
        let (mut manim_cards, blender_meta, web_animation_meta) = {
            let project = self.project.borrow();
            let item = project
                .video_item(address)
                .expect("resolved video inspector target must remain available");
            let manim = crate::manim_parameters::cards(item);
            let blender = matches!(item.content, VideoItemContent::Blender(_)).then(|| {
                (
                    item.file.path().to_string_lossy().into_owned(),
                    crate::video::blender::metadata(
                        &item.file,
                        shrimply_blender::binary().as_deref(),
                    ),
                )
            });
            let web_animation = match &item.content {
                VideoItemContent::WebAnimation(web) => {
                    Some(crate::video::web_animation::metadata(web))
                }
                _ => None,
            };
            (manim, blender, web_animation)
        };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((_, Some(scene))) = &manim_cards {
            self.set_manim_scene(target, scene.clone(), "select-manim-scene")
                .expect("default Manim scene selection must succeed");
            let project = self.project.borrow();
            let item = project
                .video_item(address)
                .expect("resolved video inspector target must remain available");
            manim_cards = crate::manim_parameters::cards(item);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((_, crate::video::blender::MetadataState::Ready(metadata))) = &blender_meta {
            self.sync_blender_metadata(target, metadata)
                .unwrap_or_else(|error| panic!("could not synchronize Blender metadata: {error}"));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(crate::video::web_animation::MetadataState::Ready(metadata)) =
            &web_animation_meta
        {
            self.sync_web_animation_metadata(target, metadata)
                .unwrap_or_else(|error| {
                    panic!("could not synchronize Web Animation metadata: {error}")
                });
        }
        #[cfg(not(target_arch = "wasm32"))]
        let video_gen_card = self
            .video_generation_card(target, servers, google_ai_key, recent_items, recent_servers)
            .expect("video generation presentation");
        let project = self.project.borrow();
        let item = project
            .video_item(address)
            .expect("resolved video inspector target must remain available");
        let runtime = crate::model::target_runtime(&project, &self.playback_state, target);
        let title = crate::model::video_title(item).to_string();
        let mut items = Vec::new();
        if !matches!(item.content, VideoItemContent::Browser { .. }) {
            items.push(crate::video::playback::card(item, runtime).boxed());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((cards, _)) = manim_cards {
            items.extend(cards.into_iter().map(InspectorItem::boxed));
        }
        let mut visual_cards = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        {
            visual_cards.extend(self.source_image_cards(item, runtime));
            visual_cards.extend(video_gen_card);
            if let Some((asset, metadata)) = &blender_meta
                && let VideoItemContent::Blender(blender) = &item.content
            {
                visual_cards.push(crate::video::blender::card(blender, asset, metadata));
            }
            if let Some(metadata) = &web_animation_meta
                && let VideoItemContent::WebAnimation(mc) = &item.content
            {
                visual_cards.push(crate::video::web_animation::card(mc, metadata));
            }
        }
        let ebi = self.ebi_presentation(item).map(|(card, inspection)| {
            visual_cards.push(card);
            inspection
        });
        visual_cards.extend(crate::video::visual_cards(
            &project,
            address,
            item,
            runtime,
            camera_models.as_ref(),
            default_text_font,
        ));
        #[cfg(not(target_arch = "wasm32"))]
        if visual_cards.iter().any(|card| {
            card.section
                .controls
                .iter()
                .any(|c| c.path == crate::camera_source::MODEL_PATH)
        }) {
            let mut catalog = self.camera_models.borrow_mut();
            for server in servers {
                catalog.request(
                    server,
                    crate::camera_source::cached_tracking_models(server),
                    crate::camera_source::tracking_models,
                );
            }
        }
        items.extend(visual_cards.into_iter().map(InspectorItem::boxed));
        items.extend(crate::visual_modifiers::visual_modifier_items(
            &project, address, item, runtime,
        ));
        if let Some(card) = clip_markers_item(&item.markers, project.fps) {
            items.push(card.boxed());
        }
        items.push(modifier_menu(
            crate::visual_modifiers::visual_modifier_catalog(item)
                .into_iter()
                .map(|c| (c.key, c.label.to_string(), c.search_text)),
        ));
        (
            title,
            vec![
                InspectorCategory::effect("visual", items),
                InspectorCategory::source(),
            ],
            ebi,
        )
    }

    pub fn project_properties(&self) -> (Vec<InspectorCategory>, bool) {
        let settings = self.project_settings_presentation();
        let dirty = settings.dirty;
        (
            project_categories(&self.project.borrow(), Some(settings)),
            dirty,
        )
    }

    pub fn properties(
        &self,
        target: InspectorTarget,
        format_date: fn(i64) -> Option<String>,
    ) -> Vec<InspectorCategory> {
        let project = self.project.borrow();
        #[cfg(not(target_arch = "wasm32"))]
        let metadata = {
            let alpha_mask = match &target {
                InspectorTarget::Item(address @ ItemAddress::Video { .. }) => {
                    project.video_item(address).and_then(|v| v.alpha_mask_video)
                }
                _ => None,
            };
            crate::info::target_media(&project, &target).and_then(|source| {
                let state = self.document_metadata(Some(&source), format_date)?;
                Some(metadata_section(&state, source.selected, alpha_mask))
            })
        };
        #[cfg(target_arch = "wasm32")]
        let _ = format_date;
        let mut categories = match &target {
            InspectorTarget::Track(address) => track_categories(&project, address, true),
            _ => vec![InspectorCategory::preview(vec![detail_item(
                &crate::model::target_details(&project, &target),
            )])],
        };
        let info = categories.last_mut().expect("properties information page");
        info.key = "info";
        info.label = "Info";
        info.icon = CategoryIcon::Info;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(section) = metadata {
            categories.push(InspectorCategory::flat(
                "file",
                "File",
                CategoryIcon::File,
                section,
            ));
        }
        categories
    }
}

pub fn property_section(category: &InspectorCategory) -> &InspectorSection {
    let [InspectorListItem::Flat(section)] = category.items.as_slice() else {
        unreachable!("properties categories contain flat sections");
    };
    section
}

pub fn property_navigation(
    model: &[InspectorCategory],
    target: &InspectorTarget,
) -> app_settings::remote::SettingsDocument {
    use app_settings::remote::{SettingsDocument, SettingsGroup, SettingsPage, SettingsRow};

    let pages = model
        .iter()
        .map(|category| {
            let icon = match (category.key, target) {
                ("track", InspectorTarget::Track(track)) => match track.kind() {
                    ItemKind::Video => "video-x-generic-symbolic",
                    ItemKind::Audio => "audio-x-generic-symbolic",
                    _ => "rich-text-symbolic",
                },
                _ => category.icon.symbolic_name(),
            };
            let rows = property_section(category)
                .controls
                .iter()
                .filter(|c| c.visible)
                .map(|c| {
                    SettingsRow::text(shrimply_i18n::text(&c.label), &c.value).subtitle(&c.subtitle)
                })
                .collect();
            SettingsPage {
                id: category.key.into(),
                label: shrimply_i18n::text(category.label).into_owned(),
                icon: icon.into(),
                color: panko::Color::ACCENT_BLUE,
                searchable: true,
                groups: vec![SettingsGroup::new("", rows)],
            }
        })
        .collect();
    SettingsDocument {
        pages,
        ..Default::default()
    }
}

fn project_categories(
    project: &Project,
    flat: Option<crate::project::SettingsPresentation>,
) -> Vec<InspectorCategory> {
    let mut controls = if let Some(model) = flat {
        vec![model.frame_rate, model.resolution]
    } else {
        vec![
            InspectorControl::new(ControlKind::ProjectSettings, "", "Project Settings").components(
                vec![
                    project.canvas_size.width.to_string(),
                    project.canvas_size.height.to_string(),
                    panko_core::fraction_numerator(project.fps).to_string(),
                    panko_core::fraction_denominator(project.fps).to_string(),
                ],
            ),
        ]
    };
    let mut tags = InspectorControl::new(ControlKind::Tags, "/tags", "Tags");
    tags.values.clone_from(&project.tags);
    controls.push(tags);
    project_pages(
        project,
        InspectorListItem::Flat(InspectorSection { controls }),
        &shrimply_project_document::project::active_project_path(),
    )
}

/// Inspect a saved document without installing it as the active editor project.
pub fn saved_project_properties(
    project: &Project,
    path: &std::path::Path,
) -> Vec<InspectorCategory> {
    let size = project.canvas_size;
    let settings = detail_item(&[
        InspectorDetail {
            label: "FPS",
            value: shrimply_project_document::project::frame_rate_choices(project.fps)
                .into_iter()
                .find(|(fps, _)| *fps == project.fps)
                .expect("current frame rate")
                .1,
        },
        InspectorDetail {
            label: "Resolution",
            value: format!("{} × {} px", size.width, size.height),
        },
        InspectorDetail {
            label: "Tags",
            value: if project.tags.is_empty() {
                shrimply_i18n::text("None").into_owned()
            } else {
                project.tags.join(", ")
            },
        },
    ]);
    project_pages(project, settings, path)
}

fn project_pages(
    project: &Project,
    settings: InspectorListItem,
    path: &std::path::Path,
) -> Vec<InspectorCategory> {
    vec![
        InspectorCategory::new(
            crate::project::SETTINGS_PAGE.0,
            crate::project::SETTINGS_PAGE.1,
            CategoryIcon::Project,
            vec![settings],
        ),
        InspectorCategory::new(
            crate::project::INFO_PAGE.0,
            crate::project::INFO_PAGE.1,
            CategoryIcon::Info,
            vec![detail_item(&crate::project::details(project, path))],
        ),
    ]
}

fn track_categories(
    project: &Project,
    address: &TrackAddress,
    include_details: bool,
) -> Vec<InspectorCategory> {
    let track = project
        .track(address)
        .expect("resolved track inspector target must remain available");
    let mut controls = vec![
        InspectorControl::new(ControlKind::Boolean, "/enabled", "Enabled")
            .value(track.enabled().to_string()),
    ];
    if address.kind() == ItemKind::Caption {
        controls.push(crate::selector::optional_selector(
            "/language",
            "Language",
            track.caption_language().as_deref(),
            shrimply_project_document::project::caption_languages()
                .iter()
                .cloned()
                .map(|lang| (lang.clone(), lang)),
        ));
    }
    vec![
        InspectorCategory::flat(
            "track",
            "Track",
            CategoryIcon::Track,
            InspectorSection { controls },
        ),
        InspectorCategory::preview(
            include_details
                .then(|| detail_item(&crate::track::details(project, address)))
                .into_iter()
                .collect(),
        ),
    ]
}

fn caption_categories(caption: &CaptionItem) -> Vec<InspectorCategory> {
    let d = crate::caption::default_caption();
    fn reset(pairs: impl IntoIterator<Item = (&'static str, Value)>) -> BasicInspectorAction {
        BasicInspectorAction::ResetFields {
            values: pairs.into_iter().map(|(p, v)| (p.into(), v)).collect(),
        }
    }
    let toggle = |path: &str, active: bool, tooltip: &'static str| HeaderToggle {
        active,
        tooltip,
        activate: BasicInspectorAction::SetBoolean {
            path: path.into(),
            value: !active,
        },
    };
    let text = InspectorItem::new(
        "caption-text",
        "Text",
        crate::caption::text_section(caption),
    )
    .reset(reset(
        crate::present::json_fields!("", d; writing_direction),
    ));
    let layout = InspectorItem::new("caption-layout", "Layout", crate::caption::layout_section(caption))
        .reset(reset(crate::present::json_fields!("", d; layout_enabled, h_align, v_align, position_x, position_y)))
        .toggle(toggle("/layout_enabled", caption.layout_enabled, "Enable layout"));
    let appearance = InspectorItem::new("caption-appearance", "Appearance", crate::caption::appearance_section(caption))
        .reset(reset(crate::present::json_fields!(
            "", d; styling_enabled, font_scale, font, edge_style, text_color, background_color, edge_color
        )))
        .toggle(toggle("/styling_enabled", caption.styling_enabled, "Enable styling"));
    vec![
        InspectorCategory::single("text", "Text", CategoryIcon::Text, text),
        InspectorCategory::effect("visual", vec![layout.boxed(), appearance.boxed()]),
        InspectorCategory::source(),
    ]
}

fn audio_categories(
    address: &ItemAddress,
    audio: &AudioItem,
    fps: panko_core::Fraction,
    runtime: InspectorRuntime,
    tts: Option<Vec<InspectorControl>>,
    audio_gen: Option<InspectorItem>,
) -> Vec<InspectorCategory> {
    let mut items = vec![audio_playback_item(audio, runtime).boxed()];
    if let Some(card) = crate::live::audio_card(address, audio, runtime) {
        items.insert(0, card.boxed());
    }
    if let Some(controls) = tts {
        items.push(
            InspectorItem::new("tts", "Text to Speech", InspectorSection { controls })
                .reset(BasicInspectorAction::ResetFields {
                    values: vec![(
                        "/source".into(),
                        crate::present::json(&AudioSource::Tts(Default::default())),
                    )],
                })
                .boxed(),
        );
    }
    if let Some(card) = audio_gen {
        items.push(card.boxed());
    }
    if let AudioSource::Keyboard(k) = &audio.source {
        items.insert(0, keyboard_item(k, None, runtime).boxed());
    }
    if let AudioSource::Generator(generator) = &audio.source {
        items.push(audio_generator_item(generator, runtime).boxed());
    }
    items.extend(audio.modifiers.iter().enumerate().map(|(index, modifier)| {
        modifier_item(
            format!("audio-modifier:{}", modifier.id),
            modifier.id,
            modifier.effect.display_name(),
            modifier.enabled,
            if modifier.enabled {
                "Disable modifier"
            } else {
                "Enable modifier"
            },
            crate::audio_modifiers::audio_modifier_section(modifier, index, runtime),
            (index > 0, index + 1 < audio.modifiers.len(), true),
        )
        .boxed()
    }));
    if let Some(card) = clip_markers_item(&audio.markers, fps) {
        items.push(card.boxed());
    }
    items.push(modifier_menu(
        crate::audio_modifiers::audio_modifier_catalog()
            .into_iter()
            .map(|c| (c.key, c.label.to_string(), c.search_text)),
    ));
    vec![
        InspectorCategory::effect("audio", items),
        InspectorCategory::source(),
    ]
}

fn keyboard_item(
    k: &shrimply_project_document::project::Keyboard,
    index: Option<usize>,
    runtime: InspectorRuntime,
) -> InspectorItem {
    use crate::present::{SectionBuilder, int_range, range};
    use shrimply_project_document::project::KeyboardSound::*;
    let mut b = SectionBuilder::new("/source", runtime);
    let commit = "edit-keyboard";
    let integer = |path: String, label: &str, value: u32, min: f64, max: f64| {
        InspectorControl::new(ControlKind::Number, path, label)
            .value(value.to_string())
            .number(int_range(min, max, ""))
            .integer()
            .immediate_commit(commit)
    };
    if let Some(i) = index {
        let n = &k.notes[i];
        let path = |field: &str| format!("/source/notes/{i}/{field}");
        b.add(integer(
            path("pitch"),
            "Pitch (MIDI)",
            n.pitch.into(),
            0.,
            127.,
        ));
        b.add(integer(
            path("velocity"),
            "Velocity",
            n.velocity.into(),
            1.,
            127.,
        ));
        b.add(integer(
            path("start"),
            "Start (ticks)",
            n.start,
            0.,
            u32::MAX.into(),
        ));
        b.add(integer(
            path("length"),
            "Length (ticks)",
            n.length,
            1.,
            u32::MAX.into(),
        ));
        b.add(
            InspectorControl::new(ControlKind::Number, path("pan"), "Pan")
                .value(n.pan.to_string())
                .number(range(-1., 1., ""))
                .immediate_commit(commit),
        );
        let (attack, release) = n.envelope_ms(k.sound);
        for (field, label, value) in [
            ("attack_ms", "Attack (ms)", attack),
            ("release_ms", "Release (ms)", release),
        ] {
            b.add(integer(
                path(field),
                label,
                value.into(),
                0.,
                u16::MAX.into(),
            ));
        }
        InspectorItem::new("keyboard-note", "Note", b.finish(None))
    } else {
        b.add(
            InspectorControl::new(ControlKind::Text, b.path("name"), "Name")
                .value(k.name.as_ref())
                .immediate_commit("rename-keyboard"),
        );
        b.enum_choice(
            "sound",
            "Instrument",
            k.sound,
            &[
                (Piano, "Piano"),
                (Guitar, "Guitar"),
                (Bow, "Bowed string"),
                (Flute, "Flute"),
                (Clarinet, "Clarinet"),
                (Horn, "Horn"),
                (Voice, "Voice"),
                (Drums, "Drum kit"),
            ],
            commit,
        );
        b.add(integer(
            b.path("bpm"),
            "Tempo (BPM)",
            k.bpm.into(),
            20.,
            400.,
        ));
        InspectorItem::new("keyboard", "Keyboard", b.finish(None))
    }
}

fn audio_generator_item(generator: &AudioGenerator, runtime: InspectorRuntime) -> InspectorItem {
    use shrimply_project_document::project::AudioWaveform as W;
    let mut b = crate::present::SectionBuilder::new("/source", runtime)
        .commits("audio-generator-value", "", "")
        .scalar_width(0);
    b.enum_choice(
        "waveform",
        "Waveform",
        generator.waveform,
        &[
            (W::Sine, "Sine"),
            (W::SquarePulse, "Square / Pulse"),
            (W::Triangle, "Triangle"),
            (W::Sawtooth, "Sawtooth"),
            (W::WhiteNoise, "White Noise"),
            (W::PinkNoise, "Pink Noise"),
            (W::BrownNoise, "Brown Noise"),
        ],
        "",
    );
    if !generator.waveform.is_noise() {
        b.f32_c(
            "frequency_hz",
            "Frequency",
            &generator.frequency_hz,
            crate::present::range(1.0, 20_000.0, "Hz"),
        );
    }
    if generator.waveform == W::SquarePulse {
        b.pct_f32(
            "pulse_width",
            "Pulse width",
            &generator.pulse_width,
            crate::present::int_range(1.0, 99.0, "%"),
            Some((0.01, 0.99)),
        );
    }
    if generator.waveform.is_noise() {
        b.int_c("seed", "Seed", &generator.seed, 0.0, 16_777_215.0, "");
    }
    let defaults = crate::present::json(&AudioGenerator::default());
    let reset_values = defaults
        .as_object()
        .expect("generator must be an object")
        .iter()
        .map(|(field, value)| (format!("/source/{field}"), value.clone()))
        .collect();
    InspectorItem::new("audio-generator", "Generator", b.finish(None)).reset(
        BasicInspectorAction::ResetFields {
            values: reset_values,
        },
    )
}

fn audio_playback_item(audio: &AudioItem, runtime: InspectorRuntime) -> InspectorItem {
    let mut section = InspectorSection::default();
    section.add(crate::present::toggle(
        "/enabled",
        "Enabled",
        audio.enabled,
        "",
    ));
    section.add(
        crate::present::enum_choice(
            "/role",
            "Role",
            audio.role,
            &[
                (AudioRole::Primary, "Primary"),
                (AudioRole::Background, "Background"),
            ],
            "audio-role",
        )
        .tooltip("Background audio gets quieter when Primary audio plays."),
    );
    let mut values = vec![
        ("/enabled".into(), Value::Bool(true)),
        ("/role".into(), json!(AudioRole::default())),
    ];
    if matches!(
        audio.source,
        AudioSource::Generator(_) | AudioSource::Keyboard(_)
    ) {
        return InspectorItem::new("output", "Output", section)
            .reset(BasicInspectorAction::ResetFields { values });
    }
    section.add(speed_control(&audio.playback_speed, runtime));
    section.add(crate::present::choice(
        "/speed_method",
        "Speed method",
        crate::present::enum_text(audio.speed_method),
        &[("naive", "Naive"), ("preserve_pitch", "Preserve pitch")],
        "",
    ));
    section.add(repeat_control(audio.repeat_strategy));
    values.extend([
        (
            "/playback_speed".into(),
            crate::present::json(&shrimply_property_model::timeline_value::TimelineValue {
                id: audio.playback_speed.id,
                base: shrimply_property_model::timeline_value::TimelineBase::Const(
                    shrimply_property_model::timeline_value::TimelineFraction(
                        default_playback_speed(),
                    ),
                ),
                expression: None,
            }),
        ),
        ("/speed_method".into(), json!(AudioSpeedMethod::default())),
        ("/repeat_strategy".into(), json!(RepeatStrategy::default())),
    ]);
    if audio.uses_file_asset() && !audio.file.as_os_str().is_empty() {
        section.add(
            InspectorControl::new(
                ControlKind::BeatDetection,
                "/beat_detection",
                "Beat Detection",
            )
            .target(audio.id)
            .value(audio.beat_detection.to_string()),
        );
        values.push(("/beat_detection".into(), Value::Bool(false)));
    }
    InspectorItem::new("playback", "Playback", section)
        .reset(BasicInspectorAction::ResetFields { values })
}

pub(crate) fn modifier_item(
    key: String,
    id: uuid::Uuid,
    title: &'static str,
    enabled: bool,
    toggle_tooltip: &'static str,
    section: InspectorSection,
    (up, down, remove): (bool, bool, bool),
) -> InspectorItem {
    use BasicInspectorAction as A;
    let mut item = InspectorItem::new(key, title, section)
        .reset(A::ResetModifier { id })
        .toggle(HeaderToggle {
            active: enabled,
            tooltip: toggle_tooltip,
            activate: A::SetModifierEnabled {
                id,
                enabled: !enabled,
            },
        });
    item.actions = [
        (
            "edit-clear-symbolic",
            "Clear keyframes (keep value)",
            item.section.controls.iter().any(|c| c.layered.keyframes),
            A::ClearKeyframes {
                modifier_id: Some(id),
            },
        ),
        ("edit-copy-symbolic", "Copy", true, A::CopyModifier { id }),
        (
            "go-up-symbolic",
            "Move up",
            up,
            A::MoveModifier { id, offset: -1 },
        ),
        (
            "go-down-symbolic",
            "Move down",
            down,
            A::MoveModifier { id, offset: 1 },
        ),
        (
            "user-trash-symbolic",
            "Remove",
            remove,
            A::RemoveModifier { id },
        ),
    ]
    .into_iter()
    .map(|(icon, tooltip, sensitive, activate)| HeaderAction {
        icon,
        tooltip,
        sensitive,
        activate,
    })
    .collect();
    item
}

fn clip_markers_item(
    markers: &[shrimply_project_document::project::ClipMarker],
    fps: panko_core::Fraction,
) -> Option<InspectorItem> {
    use shrimply_project_document::project::CommentColor;
    if markers.is_empty() {
        return None;
    }
    let mut ordered: Vec<_> = markers.iter().collect();
    ordered.sort_by_key(|m| m.at);
    let mut section = InspectorSection::default();
    let color_values: Vec<String> = CommentColor::ALL
        .iter()
        .map(|c| c.label().to_lowercase())
        .collect();
    let color_labels: Vec<String> = CommentColor::ALL
        .iter()
        .map(|c| c.label().to_string())
        .collect();
    for m in ordered {
        let secs = m.at.as_secs_f64();
        let mins = (secs / 60.0).floor() as u64;
        let rem = secs - (mins as f64) * 60.0;
        let tc = if let Some(smpte) =
            panko_core::smpte_timecode(m.at.as_frame(fps) as i64, fps, false)
        {
            if smpte.hours > 0 {
                format!(
                    "{:02}:{:02}:{:02}:{:02}",
                    smpte.hours, smpte.minutes, smpte.seconds, smpte.frames
                )
            } else {
                format!(
                    "{:02}:{:02}:{:02}",
                    smpte.minutes, smpte.seconds, smpte.frames
                )
            }
        } else {
            format!("{mins:02}:{rem:05.2}")
        };
        section.add(
            InspectorControl::new(
                ControlKind::Text,
                format!("/clip_markers/{}/text", m.id),
                tc.clone(),
            )
            .value(&m.text),
        );
        section.add(
            InspectorControl::new(
                ControlKind::Selector,
                format!("/clip_markers/{}/color", m.id),
                "Color",
            )
            .value(m.color.label().to_lowercase())
            .choices(color_values.clone(), color_labels.clone()),
        );
        section.add(
            InspectorControl::new(
                ControlKind::Action,
                format!("/clip_markers/{}/delete", m.id),
                format!("Delete {tc}"),
            )
            .value("Remove marker")
            .action_style(crate::ActionButtonStyle::Flat)
            .action(InspectorControlAction::DeleteClipMarker { marker_id: m.id }),
        );
    }
    let mut item = InspectorItem::new("clip-markers", "Markers", section);
    item.actions = vec![
        HeaderAction {
            icon: "list-add-symbolic",
            tooltip: "Add marker at playhead",
            sensitive: true,
            activate: BasicInspectorAction::AddClipMarker,
        },
        HeaderAction {
            icon: "user-trash-symbolic",
            tooltip: "Clear all markers",
            sensitive: true,
            activate: BasicInspectorAction::ClearClipMarkers,
        },
    ];
    Some(item)
}

fn modifier_menu(choices: impl Iterator<Item = (String, String, String)>) -> InspectorListItem {
    let (mut values, mut labels, mut terms) = (Vec::new(), Vec::new(), Vec::new());
    for (v, l, t) in choices {
        values.push(v);
        labels.push(l);
        terms.push(t);
    }
    InspectorListItem::Flat(InspectorSection {
        controls: vec![
            InspectorControl::new(ControlKind::ModifierMenu, "", "Add modifier")
                .tooltip("Search modifiers")
                .choices(values, labels)
                .choice_search_terms(terms),
        ],
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn metadata_section(
    state: &crate::info::metadata::MetadataState,
    selected: crate::info::SourceMetadata,
    alpha_mask: Option<u32>,
) -> InspectorSection {
    use crate::info::{SourceMetadata, metadata::MetadataState};
    let ro = |label: &str, value: &str| {
        InspectorControl::new(ControlKind::ReadOnly, "", label)
            .value(value)
            .read_only()
    };
    let heading =
        |label: String| InspectorControl::new(ControlKind::InfoHeading, "", label).read_only();
    let mut section = InspectorSection::default();
    match state {
        MetadataState::Loading => {
            section.add(
                InspectorControl::new(ControlKind::InfoLoading, "", "File Metadata")
                    .value("Loading…")
                    .read_only(),
            );
        }
        MetadataState::Failed(error) => {
            section.add(heading("Diagnostics".into()));
            section.add(ro("Metadata", error));
        }
        MetadataState::Ready(info) => {
            let stream = match selected {
                SourceMetadata::Audio(i) => Some((false, "Audio", info.audio_stream_count, i)),
                SourceMetadata::Video(i) => Some((true, "Video", info.video_stream_count, i)),
                SourceMetadata::None => None,
            };
            if let Some((is_video, label, count, idx)) = stream
                && count > 1
            {
                let idx = idx.min(count - 1);
                section.add(crate::selector::selector(
                    "/track_id",
                    format!("{label} Stream"),
                    idx.to_string(),
                    (0..count).map(|i| (i.to_string(), format!("{label} stream {}", i + 1))),
                ));
                if is_video {
                    section.add(crate::selector::optional_number_selector(
                        "/alpha_mask_video",
                        "Alpha Mask Stream",
                        alpha_mask.filter(|&i| i != idx),
                        (0..count)
                            .filter(|&i| i != idx)
                            .map(|i| (i.to_string(), format!("Video stream {}", i + 1))),
                    ));
                }
            }
            if let Some(artwork) = &info.artwork {
                section.add(match artwork {
                    Ok(artwork) => {
                        let mut c = InspectorControl::new(ControlKind::InfoArtwork, "", "Artwork")
                            .read_only();
                        c.artwork = Some(artwork.clone());
                        c
                    }
                    Err(error) => ro("Artwork", error),
                });
            }
            for group in &info.presentation.groups {
                section.add(heading(group.display_title(selected)));
                for row in &group.rows {
                    section.add(ro(&row.label, &row.value));
                }
            }
        }
    }
    section
}

fn detail_item(details: &[InspectorDetail]) -> InspectorListItem {
    InspectorListItem::Flat(InspectorSection {
        controls: details
            .iter()
            .map(|d| {
                let kind = if matches!(d.label, "File Location" | "Project File") {
                    ControlKind::FileLocation
                } else {
                    ControlKind::ReadOnly
                };
                InspectorControl::new(kind, "", d.label)
                    .value(&d.value)
                    .read_only()
            })
            .collect(),
    })
}
