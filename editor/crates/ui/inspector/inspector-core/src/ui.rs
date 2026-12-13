//! Inspector document, category, and control presentation for Nori.

use serde_json::{Value, json};
use shrimply_audio_modifiers::AudioModifier;
use shrimply_editor_state::preferences;
use shrimply_preview_provider_nori::{PreviewFacetKey, PreviewTarget};
use shrimply_project_document::project::{
    AudioGenerator, AudioItem, AudioSource, AudioSpeedMethod, CaptionItem, ItemAddress, ItemKind,
    ItemRef, RepeatStrategy, Time, VisualAlphaMaskTarget, default_playback_speed,
};
use shrimply_property_model::modifier_model::ModifierModel;

use crate::{
    AlphaMaskPresentation, BasicInspectorAction, ControlKind, InspectorControl,
    InspectorControlAction, InspectorController, InspectorDetail, InspectorRuntime,
    InspectorSection, InspectorTarget, LayeredState, NumberConstraint, NumberSpec,
    ProjectPresentation, TrackPresentation, VideoCard, VideoPresentation,
    VisualModifierPresentation,
    audio_generator::AudioGeneratorControl,
    document::InspectorToggleAction,
    item::{HeaderAction, HeaderButtonToggle, HeaderToggle, InspectorItemPresentation},
    video::playback::{repeat_control, speed_control},
};

pub mod control {
    //! Control presentation and edits for the Nori inspector.

    use shrimply_components_core::{layered, selector::StringChoice};
    use shrimply_i18n::text;

    use crate::{
        ActionButtonStyle, ControlKind, InspectorControl, InspectorController, InspectorGraphKind,
        InspectorTarget,
    };

    pub fn modifier_choices<'a>(
        control: &'a InspectorControl,
        query: &str,
    ) -> impl Iterator<Item = (&'a str, &'a str)> {
        shrimply_components_core::selector::ranked_matching_indices(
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
        let file = matches!(
            control.action,
            Some(
                crate::InspectorControlAction::AddBinFile
                    | crate::InspectorControlAction::SelectVideoGenerationMedia { .. }
                    | crate::InspectorControlAction::SelectObject3dModel { .. }
                    | crate::InspectorControlAction::SelectScene3dEnvironment
                    | crate::InspectorControlAction::SelectPaintTexture { .. }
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
                || !self
                    .presentation(control)
                    .is_some_and(|toggle| toggle.enabled)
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
            .take_while(|control| {
                matches!(
                    control.action,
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
    path.is_empty() || shrimply_components_core::selector::matches_query(path, query)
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
        if self
            .anchor
            .as_deref()
            .is_some_and(|path| !paths.contains(path))
        {
            self.anchor = None;
        }
    }

    pub fn contains(&self, path: &str) -> bool {
        self.paths.contains(path)
    }

    pub fn group_payload<'a>(
        &self,
        rows: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Option<String> {
        media_bin_drag_payload(
            rows.into_iter()
                .filter_map(|(path, payload)| self.contains(path).then_some(payload)),
        )
    }

    pub fn drag_payload<'a>(
        &self,
        path: &str,
        rows: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Option<String> {
        if self.contains(path) {
            self.group_payload(rows)
        } else {
            media_bin_drag_payload(
                rows.into_iter()
                    .filter_map(|(row, payload)| (row == path).then_some(payload)),
            )
        }
    }
}

fn media_bin_drag_payload<'a>(rows: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let payloads: Vec<_> = rows.into_iter().filter(|row| !row.is_empty()).collect();
    match payloads.as_slice() {
        [] => None,
        [row] => Some((*row).to_owned()),
        _ => serde_json::to_string(&payloads).ok(),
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
        self.items.iter().flat_map(|item| {
            let section = match item {
                InspectorListItem::Item(item) => &item.section,
                InspectorListItem::Flat(section) => section,
            };
            section.controls.iter()
        })
    }

    fn effect(key: &'static str, items: Vec<InspectorListItem>) -> Self {
        Self {
            key,
            label: "Effect",
            icon: CategoryIcon::Effect,
            items,
        }
    }

    fn preview(items: Vec<InspectorListItem>) -> Self {
        Self {
            key: crate::preview::CATEGORY,
            label: "Inspect",
            icon: CategoryIcon::Preview,
            items,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CategoryIcon {
    Code,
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
            Self::Code => "code-symbolic",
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
                let toggle = self
                    .button_toggle
                    .as_ref()
                    .ok_or("inspector item has no button toggle")?;
                &toggle.activate.action(!toggle.active)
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

    pub fn toggle(mut self, toggle: HeaderToggle<BasicInspectorAction>) -> Self {
        self.toggle = Some(toggle);
        self
    }

    pub fn alpha_mask(
        mut self,
        target: VisualAlphaMaskTarget,
        mask: &AlphaMaskPresentation,
    ) -> Self {
        self.section
            .controls
            .extend(mask.section.controls.iter().cloned());
        self.button_toggle = Some(HeaderButtonToggle {
            icon: "edit-select-all-symbolic",
            active: mask.active,
            tooltip: "Mask",
            activate: InspectorToggleAction::AlphaMask(target),
        });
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
        let prefs = preferences::snapshot(self.preferences());
        let server_url = &prefs.compute_server_url;
        let remembered_tts_model = &prefs.last_tts_model;
        let snapshot = self.document_snapshot(server_url);
        let (target, title, mut categories, ebi) =
            self.build_categories(snapshot, server_url, remembered_tts_model);
        if ebi.is_some()
            && !categories
                .iter()
                .any(|tab| tab.icon == CategoryIcon::Code)
        {
            categories.insert(
                1.min(categories.len()),
                InspectorCategory {
                    key: "code",
                    label: "Code",
                    icon: CategoryIcon::Code,
                    items: Vec::new(),
                },
            );
        }
        let clipboard = self.property_clipboard();
        for category in &mut categories {
            for item in &mut category.items {
                let section = match item {
                    InspectorListItem::Flat(section) => section,
                    InspectorListItem::Item(item) => &mut item.section,
                };
                for control in &mut section.controls {
                    if control.kind == ControlKind::ProjectSettings {
                        control.project_settings = Some(Box::new(self.project_settings_presentation()));
                    }
                    self.populate_background_control(&target, control, server_url)
                        .expect("background control must match its selected item");
                    #[cfg(not(target_arch = "wasm32"))]
                    if control.kind == ControlKind::VoiceModel {
                        self.populate_voice_model_control(server_url, control);
                    }
                    let can_paste = match control.kind {
                        ControlKind::AudioModifierMenu => {
                            self.can_paste_audio_modifiers(&target, &clipboard)
                        }
                        ControlKind::VisualModifierMenu => {
                            self.can_paste_visual_modifiers(&target, &clipboard)
                        }
                        _ => false,
                    };
                    if can_paste {
                        control.values.push("__paste__".into());
                        control.labels.push("Paste modifiers".into());
                        control.search_terms.push("Paste copied modifiers".into());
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

    pub fn project_properties(&self) -> (Vec<InspectorCategory>, bool) {
        let project = crate::project::presentation(&self.project.borrow());
        let settings = self.project_settings_presentation();
        let dirty = settings.dirty;
        (project_categories(&project, Some(settings)), dirty)
    }

    pub fn properties(
        &self,
        target: InspectorTarget,
        format_date: fn(i64) -> Option<String>,
    ) -> Vec<InspectorCategory> {
        let project = self.project.borrow();
        let track = match &target {
            InspectorTarget::Track(address) => Some(
                crate::track::presentation(&project, address.clone())
                    .expect("resolved track inspector target must have a presentation"),
            ),
            _ => None,
        };
        let details = crate::model::target_details(&project, &target, track.as_ref());
        #[cfg(not(target_arch = "wasm32"))]
        let metadata = {
            let media = crate::info::target_media(&project, &target);
            let alpha_mask = match &target {
                InspectorTarget::Item(address @ ItemAddress::Video { .. }) => {
                    project.video_item(address).and_then(|v| v.alpha_mask_video)
                }
                _ => None,
            };
            media.and_then(|source| {
                let state = self.document_metadata(Some(&source), format_date)?;
                Some(metadata_section(&state, source.selected, alpha_mask))
            })
        };
        #[cfg(target_arch = "wasm32")]
        let _ = format_date;
        let mut categories = if let Some(track) = &track {
            track_categories(track, Some(&track.details()))
        } else {
            vec![InspectorCategory::preview(vec![detail_item(&details)])]
        };
        let info = categories.last_mut().expect("properties information page");
        info.key = "info";
        info.label = "Info";
        info.icon = CategoryIcon::Info;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(section) = metadata {
            categories.push(InspectorCategory {
                key: "file",
                label: "File",
                icon: CategoryIcon::File,
                items: vec![InspectorListItem::Flat(section)],
            });
        }
        categories
    }

    fn build_categories(
        &self,
        snapshot: crate::model::DocumentSnapshot,
        server_url: &str,
        remembered_tts_model: &str,
    ) -> (
        InspectorTarget,
        String,
        Vec<InspectorCategory>,
        Option<crate::video::ebi_inspection::Inspection>,
    ) {
        let categories = match &snapshot.target {
            InspectorTarget::MediaBin => vec![InspectorCategory {
                key: "media-bin",
                label: "Media Bin",
                icon: CategoryIcon::MediaBin,
                items: vec![InspectorListItem::Flat(snapshot.media_bin)],
            }],
            InspectorTarget::Performance => vec![InspectorCategory {
                key: "performance",
                label: "Performance",
                icon: CategoryIcon::Performance,
                items: vec![InspectorListItem::Flat(InspectorSection {
                    controls: vec![
                        InspectorControl::new(ControlKind::Performance, "", "Performance")
                            .read_only(),
                    ],
                })],
            }],
            InspectorTarget::Project => project_categories(
                snapshot
                    .project
                    .as_ref()
                    .expect("project snapshot must include project presentation"),
                None,
            ),
            InspectorTarget::Track(_) => track_categories(
                snapshot
                    .track
                    .as_ref()
                    .expect("track snapshot must include track presentation"),
                None,
            ),
            InspectorTarget::Transition { .. } => {
                let transition = snapshot
                    .transition
                    .as_ref()
                    .expect("transition snapshot must include transition presentation");
                vec![InspectorCategory {
                    key: "transition",
                    label: transition.title,
                    icon: CategoryIcon::Transition,
                    items: vec![
                        InspectorItem::new("transition", transition.title, transition.section())
                            .boxed(),
                    ],
                }]
            }
            InspectorTarget::Item(address @ ItemAddress::Comment { .. }) => {
                let project = self.project.borrow();
                let Some(ItemRef::Comment(comment)) = project.item(address) else {
                    panic!("comment must be valid");
                };
                vec![InspectorCategory {
                    key: "comment",
                    label: "Comment",
                    icon: CategoryIcon::Text,
                    items: vec![
                        InspectorItem::new("comment", "Comment", crate::comment::section(comment))
                            .boxed(),
                    ],
                }]
            }
            InspectorTarget::Item(address @ ItemAddress::Caption { .. }) => {
                let project = self.project.borrow();
                let Some(ItemRef::Caption(caption)) = project.item(address) else {
                    panic!("caption must be valid");
                };
                caption_categories(caption)
            }
            InspectorTarget::Item(address @ ItemAddress::Audio { .. }) => {
                let tts = {
                    let project = self.project.borrow();
                    let Some(ItemRef::Audio(audio)) = project.item(address) else {
                        panic!("audio must be valid");
                    };
                    matches!(audio.source, AudioSource::Tts(_))
                }
                .then(|| match self.tts_editor(&snapshot.target, server_url, remembered_tts_model) {
                    Ok(presentation) => presentation.into_controls(),
                    Err(error) => vec![InspectorControl::speech_status(&error, false)],
                });
                let project = self.project.borrow();
                let Some(ItemRef::Audio(audio)) = project.item(address) else {
                    panic!("audio must be valid");
                };
                audio_categories(address, audio, snapshot.runtime, tts)
            }
            InspectorTarget::Item(ItemAddress::Video { .. }) => video_categories(
                snapshot
                    .video
                    .as_ref()
                    .expect("video snapshot must include video presentation"),
            ),
        };
        (
            snapshot.target,
            snapshot.title,
            categories,
            snapshot.video.and_then(|video| video.ebi),
        )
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
) -> preferences::remote::SettingsDocument {
    use preferences::remote::{SettingsDocument, SettingsGroup, SettingsPage, SettingsRow};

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
                .filter(|control| control.visible)
                .map(|control| {
                    SettingsRow::text(shrimply_i18n::text(&control.label), &control.value)
                        .subtitle(&control.subtitle)
                })
                .collect();
            SettingsPage {
                id: category.key.into(),
                label: shrimply_i18n::text(category.label).into_owned(),
                icon: icon.into(),
                color: "#336AC6".into(),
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
    project: &ProjectPresentation,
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
                    panko_core::fraction_numerator(project.frame_rate).to_string(),
                    panko_core::fraction_denominator(project.frame_rate).to_string(),
                ],
            ),
        ]
    };
    let mut tags = InspectorControl::new(ControlKind::Tags, "/tags", "Tags");
    tags.values.clone_from(&project.tags);
    controls.push(tags);
    vec![
        InspectorCategory {
            key: crate::project::SETTINGS_PAGE.0,
            label: crate::project::SETTINGS_PAGE.1,
            icon: CategoryIcon::Project,
            items: vec![InspectorListItem::Flat(InspectorSection { controls })],
        },
        InspectorCategory {
            key: crate::project::INFO_PAGE.0,
            label: crate::project::INFO_PAGE.1,
            icon: CategoryIcon::Info,
            items: vec![detail_item(&project.details())],
        },
    ]
}

fn track_categories(
    track: &TrackPresentation,
    details: Option<&[InspectorDetail]>,
) -> Vec<InspectorCategory> {
    let mut controls = vec![
        InspectorControl::new(ControlKind::Boolean, "/enabled", "Enabled")
            .value(track.enabled.to_string()),
    ];
    if track.kind == ItemKind::Caption {
        controls.push(crate::selector::optional_selector(
            "/language",
            "Language",
            track.language.as_deref(),
            shrimply_project_document::project::caption_languages()
                .iter()
                .cloned()
                .map(|language| (language.clone(), language)),
        ));
    }
    vec![
        InspectorCategory {
            key: "track",
            label: "Track",
            icon: CategoryIcon::Track,
            items: vec![InspectorListItem::Flat(InspectorSection { controls })],
        },
        InspectorCategory::preview(details.map(detail_item).into_iter().collect()),
    ]
}

fn caption_categories(caption: &CaptionItem) -> Vec<InspectorCategory> {
    let defaults = crate::caption::default_caption();
    let text = InspectorItem::new(
        "caption-text",
        "Text",
        crate::caption::text_section(caption),
    )
    .reset(BasicInspectorAction::ResetFields {
        values: vec![(
            "/writing_direction".into(),
            json!(defaults.writing_direction),
        )],
    });
    let layout = InspectorItem::new(
        "caption-layout",
        "Layout",
        crate::caption::layout_section(caption),
    )
    .reset(BasicInspectorAction::ResetFields {
        values: vec![
            (
                "/layout_enabled".into(),
                Value::Bool(defaults.layout_enabled),
            ),
            ("/h_align".into(), json!(defaults.h_align)),
            ("/v_align".into(), json!(defaults.v_align)),
            ("/position_x".into(), json!(defaults.position_x)),
            ("/position_y".into(), json!(defaults.position_y)),
        ],
    })
    .toggle(HeaderToggle {
        active: caption.layout_enabled,
        tooltip: "Enable layout",
        activate: BasicInspectorAction::SetBoolean {
            path: "/layout_enabled".into(),
            value: !caption.layout_enabled,
        },
    });
    let appearance = InspectorItem::new(
        "caption-appearance",
        "Appearance",
        crate::caption::appearance_section(caption),
    )
    .reset(BasicInspectorAction::ResetFields {
        values: vec![
            (
                "/styling_enabled".into(),
                Value::Bool(defaults.styling_enabled),
            ),
            ("/font_scale".into(), json!(defaults.font_scale)),
            ("/font".into(), json!(defaults.font)),
            ("/edge_style".into(), json!(defaults.edge_style)),
            ("/text_color".into(), json!(defaults.text_color)),
            (
                "/background_color".into(),
                json!(defaults.background_color),
            ),
            ("/edge_color".into(), json!(defaults.edge_color)),
        ],
    })
    .toggle(HeaderToggle {
        active: caption.styling_enabled,
        tooltip: "Enable styling",
        activate: BasicInspectorAction::SetBoolean {
            path: "/styling_enabled".into(),
            value: !caption.styling_enabled,
        },
    });
    vec![
        InspectorCategory {
            key: "text",
            label: "Text",
            icon: CategoryIcon::Text,
            items: vec![text.boxed()],
        },
        InspectorCategory::effect("visual", vec![layout.boxed(), appearance.boxed()]),
        InspectorCategory::preview(Vec::new()),
    ]
}

fn audio_categories(
    address: &ItemAddress,
    audio: &AudioItem,
    runtime: InspectorRuntime,
    tts: Option<Vec<InspectorControl>>,
) -> Vec<InspectorCategory> {
    let mut output = InspectorSection::default();
    output.add(crate::present::toggle("/enabled", "Enabled", audio.enabled, ""));
    output.add(crate::present::layered_scalar(
        "/gain/decibels",
        "Level",
        &audio.gain.decibels,
        runtime,
        crate::present::range(-60.0, 36.0, "dB"),
        8,
        "audio-gain",
    ));
    let mut items = vec![
        InspectorItem::new("output", "Output", output)
            .reset(BasicInspectorAction::ResetAudioOutput)
            .boxed(),
    ];
    if let Some(card) = crate::live::audio_card(address, audio, runtime) {
        items.insert(0, video_card_item(card).boxed());
    }
    if let Some(controls) = tts {
        items.push(
            InspectorItem::new("tts", "Text to Speech", InspectorSection { controls })
                .reset(BasicInspectorAction::Reset {
                    path: "/source".into(),
                    value: serde_json::to_value(AudioSource::Tts(Default::default()))
                        .expect("default TTS settings must serialize"),
                })
                .boxed(),
        );
    }
    if let AudioSource::Generator(generator) = &audio.source {
        items.push(audio_generator_item(generator, runtime).boxed());
    } else {
        items.push(audio_playback_item(audio));
    }
    items.extend(audio.modifiers.iter().enumerate().map(|(index, modifier)| {
        audio_modifier_item(modifier, index, audio.modifiers.len(), runtime).boxed()
    }));
    items.push(modifier_menu(
        ControlKind::AudioModifierMenu,
        crate::audio_modifier_catalog()
            .into_iter()
            .map(|c| (c.key, c.label.to_string(), c.search_text)),
    ));
    let mut info = Vec::new();
    if matches!(
        audio.source,
        AudioSource::Media | AudioSource::Tts(_) | AudioSource::Live(_)
    ) && !audio.file.as_os_str().is_empty()
    {
        let mut section = InspectorSection::default();
        section.add(
            InspectorControl::new(ControlKind::BeatDetection, "/beat_detection", "Beat Detection")
                .target(audio.id)
                .subtitle("Analyze this clip for beat-grid snapping")
                .value(audio.beat_detection.to_string()),
        );
        info.push(InspectorListItem::Flat(section));
    }
    vec![
        InspectorCategory::effect("audio", items),
        InspectorCategory::preview(info),
    ]
}

fn audio_generator_item(generator: &AudioGenerator, runtime: InspectorRuntime) -> InspectorItem {
    let mut section = InspectorSection::default();
    for control in crate::audio_generator::controls(generator) {
        match control {
            AudioGeneratorControl::Waveform { value, choices } => {
                let selected = choices
                    .iter()
                    .find(|choice| choice.value == value)
                    .expect("generator waveform must have a choice");
                section.add(crate::selector::selector(
                    "/source/waveform",
                    "Waveform",
                    selected.key,
                    choices
                        .iter()
                        .map(|choice| (choice.key.to_string(), choice.label.to_string())),
                ));
            }
            AudioGeneratorControl::Number {
                value,
                presentation,
            } => {
                let path = format!("/source/{}", presentation.field.field());
                section.add(
                    InspectorControl::new(ControlKind::LayeredNumber, &path, presentation.label)
                        .value(
                            (presentation.display)(
                                value.value_at(runtime.local_time.unwrap_or(Time::ZERO)),
                            )
                            .to_string(),
                        )
                        .number(NumberSpec {
                            minimum: presentation.minimum,
                            maximum: presentation.maximum,
                            drag_step: presentation.drag_step,
                            digits: i32::try_from(presentation.digits)
                                .expect("generator digits must fit i32"),
                            unit: presentation.unit,
                        })
                        .store_multiplier(presentation.store_multiplier)
                        .number_constraint(NumberConstraint {
                            minimum: Some(presentation.minimum * presentation.store_multiplier),
                            maximum: Some(presentation.maximum * presentation.store_multiplier),
                            integer: presentation.integer,
                        })
                        .layered(&path, LayeredState::from(value))
                        .timeline(
                            value.id,
                            crate::keyframe_graph::scalar_graph(
                                value,
                                runtime,
                                presentation.display,
                            ),
                        )
                        .live_commit("audio-generator-value"),
                );
            }
        }
    }
    InspectorItem::new("audio-generator", "Generator", section)
        .reset(BasicInspectorAction::ResetAudioGenerator)
}

fn audio_playback_item(audio: &AudioItem) -> InspectorListItem {
    let mut section = InspectorSection::default();
    section.add(speed_control(audio.playback_speed));
    let speed_method = match audio.speed_method {
        AudioSpeedMethod::Naive => "naive",
        AudioSpeedMethod::PreservePitch => "preserve_pitch",
    };
    section.add(crate::present::choice(
        "/speed_method",
        "Speed method",
        speed_method,
        &[("naive", "Naive"), ("preserve_pitch", "Preserve pitch")],
        "",
    ));
    section.add(repeat_control(audio.repeat_strategy));
    InspectorItem::new("playback", "Playback", section)
        .reset(BasicInspectorAction::ResetFields {
            values: vec![
                (
                    "/playback_speed".into(),
                    panko_core::serialize_fraction(
                        &default_playback_speed(),
                        serde_json::value::Serializer,
                    )
                    .expect("default playback speed must serialize"),
                ),
                ("/speed_method".into(), json!(AudioSpeedMethod::default())),
                ("/repeat_strategy".into(), json!(RepeatStrategy::default())),
            ],
        })
        .boxed()
}

fn audio_modifier_item(
    modifier: &AudioModifier,
    index: usize,
    len: usize,
    runtime: InspectorRuntime,
) -> InspectorItem {
    let mut item = InspectorItem::new(
        format!("audio-modifier:{}", modifier.id),
        modifier.effect.display_name(),
        crate::audio_modifier_section(modifier, runtime),
    )
    .reset(BasicInspectorAction::ResetModifier {
        audio: true,
        id: modifier.id,
    })
    .toggle(HeaderToggle {
        active: modifier.enabled,
        tooltip: if modifier.enabled {
            "Disable modifier"
        } else {
            "Enable modifier"
        },
        activate: BasicInspectorAction::SetModifierEnabled {
            audio: true,
            id: modifier.id,
            enabled: !modifier.enabled,
        },
    });
    item.actions = chain_actions(modifier.id, true, index > 0, index + 1 < len, true);
    item
}

fn video_categories(video: &VideoPresentation) -> Vec<InspectorCategory> {
    let manim = video.manim.iter().flat_map(|manim| {
        let mut items = Vec::with_capacity(2);
        items.push(
            video_card_item(manim.main.clone())
                .reset(BasicInspectorAction::ResetManim(manim.main_reset.clone()))
                .boxed(),
        );
        if let Some((card, reset)) = manim.parameters.clone().zip(manim.parameters_reset.clone()) {
            items.push(
                video_card_item(card)
                    .reset(BasicInspectorAction::ResetManimParameters(reset))
                    .boxed(),
            );
        }
        items
    });
    vec![
        InspectorCategory::effect(
            "visual",
            std::iter::once(video_card_item(video.playback.clone()).boxed())
                .chain(manim)
                .chain(video.visual.iter().cloned().map(|c| video_card_item(c).boxed()))
                .chain(video.modifiers.iter().map(visual_modifier_item))
                .chain(std::iter::once(modifier_menu(
                    ControlKind::VisualModifierMenu,
                    video
                        .modifier_choices
                        .iter()
                        .map(|c| (c.key.clone(), c.label.to_string(), c.search_text.clone())),
                )))
                .collect(),
        ),
        InspectorCategory::preview(Vec::new()),
    ]
}

fn video_card_item(card: VideoCard) -> InspectorItem {
    let mut item = InspectorItem::new(card.key, card.title, card.section);
    item.actions = card
        .actions
        .into_iter()
        .map(|action| HeaderAction {
            icon: action.icon,
            tooltip: action.tooltip,
            sensitive: action.sensitive,
            activate: BasicInspectorAction::Video(action.activate),
        })
        .collect();
    if let Some(mask) = &card.alpha_mask {
        item = item.alpha_mask(VisualAlphaMaskTarget::Compositing, mask);
    }
    if let Some(reset) = card.reset {
        item = item.reset(BasicInspectorAction::ResetVideo(reset));
    }
    if let Some(facet) = card.preview_facet {
        item = item.preview_facet(facet);
    }
    item
}

fn visual_modifier_item(modifier: &VisualModifierPresentation) -> InspectorListItem {
    let id = modifier.id;
    let mut section = modifier.body.clone().unwrap_or_default();
    for control in &mut section.controls {
        control.target_id.get_or_insert(id);
    }
    let mut item = InspectorItem::new(format!("modifier:{id}"), modifier.title, section)
        .reset(BasicInspectorAction::ResetModifier { id, audio: false })
        .toggle(HeaderToggle {
            active: modifier.enabled,
            tooltip: "Enable modifier",
            activate: BasicInspectorAction::SetModifierEnabled {
                id,
                enabled: !modifier.enabled,
                audio: false,
            },
        });
    item.presentation = item.presentation.preview_target(PreviewTarget::new(
        id,
        shrimply_visual_modifiers::MODIFIER_PREVIEW_FACET,
    ));
    item.actions = chain_actions(
        id,
        false,
        modifier.can_move_up,
        modifier.can_move_down,
        modifier.can_remove,
    );
    if let Some(mask) = &modifier.alpha_mask {
        item = item.alpha_mask(VisualAlphaMaskTarget::Modifier(id), mask);
    }
    item.boxed()
}

fn chain_actions(
    id: uuid::Uuid,
    audio: bool,
    up: bool,
    down: bool,
    remove: bool,
) -> Vec<HeaderAction<BasicInspectorAction>> {
    use BasicInspectorAction as A;
    [
        ("edit-copy-symbolic", "Copy", true, A::CopyModifier { id, audio }),
        ("go-up-symbolic", "Move up", up, A::MoveModifier { id, offset: -1, audio }),
        ("go-down-symbolic", "Move down", down, A::MoveModifier { id, offset: 1, audio }),
        ("user-trash-symbolic", "Remove", remove, A::RemoveModifier { id, audio }),
    ]
    .into_iter()
    .map(|(icon, tooltip, sensitive, activate)| HeaderAction {
        icon,
        tooltip,
        sensitive,
        activate,
    })
    .collect()
}

fn modifier_menu(
    kind: ControlKind,
    choices: impl Iterator<Item = (String, String, String)>,
) -> InspectorListItem {
    let choices: Vec<_> = choices.collect();
    InspectorListItem::Flat(InspectorSection {
        controls: vec![
            InspectorControl::new(kind, "", "Add modifier")
                .tooltip("Search modifiers")
                .choices(
                    choices.iter().map(|c| c.0.clone()).collect(),
                    choices.iter().map(|c| c.1.clone()).collect(),
                )
                .choice_search_terms(choices.into_iter().map(|c| c.2).collect()),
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
    let mut section = InspectorSection::default();
    match state {
        MetadataState::Loading => section.add(
            InspectorControl::new(ControlKind::InfoLoading, "", "File Metadata")
                .value("Loading…")
                .read_only(),
        ),
        MetadataState::Failed(error) => {
            section.add(
                InspectorControl::new(ControlKind::InfoHeading, "", "Diagnostics").read_only(),
            );
            section.add(
                InspectorControl::new(ControlKind::ReadOnly, "", "Metadata")
                    .value(error)
                    .read_only(),
            );
        }
        MetadataState::Ready(info) => {
            let stream = match selected {
                SourceMetadata::Audio(index) => Some(("audio", "Audio", index)),
                SourceMetadata::Video(index) => Some(("video", "Video", index)),
                SourceMetadata::None => None,
            };
            if let Some((kind, label, selected)) = stream {
                let count = if kind == "audio" {
                    info.audio_stream_count
                } else {
                    info.video_stream_count
                };
                if count > 1 {
                    let selected = selected.min(count - 1);
                    section.add(crate::selector::selector(
                        "/track_id",
                        format!("{label} Stream"),
                        selected.to_string(),
                        (0..count).map(|index| {
                            (index.to_string(), format!("{label} stream {}", index + 1))
                        }),
                    ));
                    if kind == "video" {
                        section.add(crate::selector::optional_number_selector(
                            "/alpha_mask_video",
                            "Alpha Mask Stream",
                            alpha_mask.filter(|index| *index != selected),
                            (0..count).filter(|index| *index != selected).map(|index| {
                                (index.to_string(), format!("Video stream {}", index + 1))
                            }),
                        ));
                    }
                }
            }
            if let Some(artwork) = &info.artwork {
                section.add(match artwork {
                    Ok(artwork) => {
                        let mut control =
                            InspectorControl::new(ControlKind::InfoArtwork, "", "Artwork")
                                .read_only();
                        control.artwork = Some(artwork.clone());
                        control
                    }
                    Err(error) => InspectorControl::new(ControlKind::ReadOnly, "", "Artwork")
                        .value(error)
                        .read_only(),
                });
            }
            for group in &info.presentation.groups {
                section.add(
                    InspectorControl::new(
                        ControlKind::InfoHeading,
                        "",
                        group.display_title(selected),
                    )
                    .read_only(),
                );
                for row in &group.rows {
                    section.add(
                        InspectorControl::new(ControlKind::ReadOnly, "", &row.label)
                            .value(&row.value)
                            .read_only(),
                    );
                }
            }
        }
    }
    section
}

fn detail_item(details: &[InspectorDetail]) -> InspectorListItem {
    let mut section = InspectorSection::default();
    for detail in details {
        section.add(
            InspectorControl::new(
                if matches!(detail.label, "File Location" | "Project File") {
                    ControlKind::FileLocation
                } else {
                    ControlKind::ReadOnly
                },
                "",
                detail.label,
            )
            .value(&detail.value)
            .read_only(),
        );
    }
    InspectorListItem::Flat(section)
}
