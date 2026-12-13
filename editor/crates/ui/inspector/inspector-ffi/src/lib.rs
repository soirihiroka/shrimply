mod audio;
mod audio_generator;
mod audio_modifiers;
mod caption;
pub mod control;
mod metadata;
mod modifiers;
mod project;
#[cfg(not(target_arch = "wasm32"))]
pub mod remote;
#[cfg(not(target_arch = "wasm32"))]
pub mod timeline_service;
mod track;
mod video;

use serde_json::Value;
use shrimply_inspector_core::{
    ControlKind, InspectorControl, InspectorController, InspectorDetail, InspectorSection,
    InspectorSnapshot, InspectorTarget, preview::Preview,
};
use shrimply_project_document::project::ItemAddress;

pub use shrimply_inspector_core::BasicInspectorAction;
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_timeline_nori::external_content::PROJECT_FILE_DRAG_MIME;
pub use video::inspector_item as video_item;

pub const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

pub trait InspectorHost {
    const INLINE_PROPERTIES: bool = true;
    const INLINE_SPEECH: bool = false;

    fn format_date(seconds: i64) -> Option<String>;

    fn configure_inspector(
        controller: InspectorController,
        preferences: shrimply_preferences_core::SharedPreferences,
    ) -> InspectorController {
        let controller = controller.with_preferences(preferences);
        #[cfg(not(target_arch = "wasm32"))]
        let controller = controller
            .with_analysis_backend(shrimply_inspector_core::InspectorAnalysisBackend::native());
        controller
    }

    fn inspector_document(controller: &InspectorController) -> InspectorDocument {
        let preferences = shrimply_preferences_core::snapshot(controller.preferences());
        document(
            controller,
            Self::format_date,
            &preferences.compute_server_url,
            &preferences.last_tts_model,
            Self::INLINE_PROPERTIES,
            Self::INLINE_SPEECH,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InspectorDocument {
    pub target: InspectorTarget,
    pub title: String,
    pub categories: Vec<InspectorCategory>,
    pub ebi: Option<shrimply_inspector_core::video::ebi_inspection::Inspection>,
    pub preview: Option<Preview>,
    server_url: String,
}

impl InspectorDocument {
    /// Hosts that embed the Ebi editor share its position and stable tab key.
    pub fn with_code(mut self) -> Self {
        if self.ebi.is_some()
            && !self
                .categories
                .iter()
                .any(|tab| tab.icon == CategoryIcon::Code)
        {
            self.categories.insert(
                1.min(self.categories.len()),
                InspectorCategory {
                    key: "code",
                    label: "Code",
                    icon: CategoryIcon::Code,
                    items: Vec::new(),
                },
            );
        }
        self
    }

    pub fn media_bin(&self) -> Option<(&[InspectorControl], &[InspectorControl])> {
        (self.target == InspectorTarget::MediaBin)
            .then(|| media_bin_controls(&self.categories))
            .flatten()
    }

    /// Native hosts retaining only serialized widgets must refresh running controls.
    pub fn pending(&self) -> bool {
        self.categories
            .iter()
            .flat_map(|category| &category.items)
            .any(|item| {
                let section = match item {
                    InspectorListItem::Item(item) => &item.section,
                    InspectorListItem::Flat(section) => section,
                };
                section
                    .controls
                    .iter()
                    .any(|control| control.visible && control.busy)
            })
    }
}

pub fn media_bin_controls(
    categories: &[InspectorCategory],
) -> Option<(&[InspectorControl], &[InspectorControl])> {
    let [category] = categories else { return None };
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
                    shrimply_inspector_core::InspectorControlAction::AddBinFile
                        | shrimply_inspector_core::InspectorControlAction::CreateEbiBinFile
                )
            )
        })
        .count();
    Some(section.controls.split_at(actions))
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

pub fn media_bin_drag_payload<'a>(rows: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let payloads: Vec<_> = rows.into_iter().filter(|row| !row.is_empty()).collect();
    match payloads.as_slice() {
        [] => None,
        [row] => Some((*row).to_owned()),
        _ => serde_json::to_string(&payloads).ok(),
    }
}

#[derive(Clone, Copy)]
pub enum MediaFileAction {
    Rename,
    ReplaceSource,
    Properties,
    Sync(shrimply_inspector_core::MediaSyncAction),
}

impl MediaFileAction {
    pub const ALL: [Self; 3] = [Self::Rename, Self::ReplaceSource, Self::Properties];

    pub fn for_file(properties: &shrimply_inspector_core::MediaFileProperties) -> Vec<Self> {
        let mut actions = Self::ALL.to_vec();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(sync) = &properties.sync {
            actions.extend(sync.actions().into_iter().map(Self::Sync));
        }
        actions
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Rename => "Rename…",
            Self::ReplaceSource => "Replace Source…",
            Self::Properties => "Properties",
            Self::Sync(action) => action.label(),
        }
    }

    const fn id(self) -> &'static str {
        match self {
            Self::Rename => "rename",
            Self::ReplaceSource => "replace_source",
            Self::Properties => "properties",
            Self::Sync(_) => "sync",
        }
    }
}

pub fn media_file_actions() -> Value {
    Value::Array(
        MediaFileAction::ALL
            .into_iter()
            .map(|action| {
                serde_json::json!({
                    "id": action.id(),
                    "label": shrimply_i18n::text(action.label()),
                })
            })
            .collect(),
    )
}

pub fn media_file_properties(
    controller: &InspectorController,
    path: &str,
) -> Result<Value, String> {
    let properties = controller.media_file_properties(path)?;
    let utf16_offset = |byte| properties.path[..byte].encode_utf16().count();
    let fields: Vec<_> = properties.fields.into_iter().map(|(label, value)| {
        serde_json::json!({"label": shrimply_i18n::text(label), "value": value})
    }).collect();
    Ok(serde_json::json!({
        "path": properties.path,
        "selection_start": utf16_offset(properties.selection.start),
        "selection_end": utf16_offset(properties.selection.end),
        "fields": fields,
        "rename_token": properties.rename_token,
        "replacement_files": properties.replacement_files,
    }))
}

#[derive(Clone, Debug, PartialEq)]
pub struct InspectorCategory {
    pub key: &'static str,
    pub label: &'static str,
    pub icon: CategoryIcon,
    pub items: Vec<InspectorListItem>,
}

impl InspectorCategory {
    pub fn controls(&self) -> impl Iterator<Item = &shrimply_inspector_core::InspectorControl> {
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
            key: shrimply_inspector_core::preview::CATEGORY,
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
    pub presentation: shrimply_inspector_core::item::InspectorItemPresentation,
    pub section: InspectorSection,
    pub reset: Option<shrimply_inspector_core::BasicInspectorAction>,
    pub actions: Vec<
        shrimply_inspector_core::item::HeaderAction<shrimply_inspector_core::BasicInspectorAction>,
    >,
    pub toggle: Option<
        shrimply_inspector_core::item::HeaderToggle<shrimply_inspector_core::BasicInspectorAction>,
    >,
    pub button_toggle: Option<
        shrimply_inspector_core::item::HeaderButtonToggle<
            shrimply_inspector_core::document::InspectorToggleAction,
        >,
    >,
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
            presentation: shrimply_inspector_core::item::InspectorItemPresentation::new(key, title),
            section,
            reset: None,
            actions: Vec::new(),
            toggle: None,
            button_toggle: None,
        }
    }

    pub fn reset(mut self, reset: shrimply_inspector_core::BasicInspectorAction) -> Self {
        self.reset = Some(reset);
        self
    }

    pub fn toggle(
        mut self,
        toggle: shrimply_inspector_core::item::HeaderToggle<
            shrimply_inspector_core::BasicInspectorAction,
        >,
    ) -> Self {
        self.toggle = Some(toggle);
        self
    }

    pub fn alpha_mask(
        mut self,
        target: shrimply_project_document::project::VisualAlphaMaskTarget,
        mask: &shrimply_inspector_core::AlphaMaskPresentation,
    ) -> Self {
        self.section
            .controls
            .extend(mask.section.controls.iter().cloned());
        self.button_toggle = Some(shrimply_inspector_core::item::HeaderButtonToggle {
            icon: "edit-select-all-symbolic",
            active: mask.active,
            tooltip: "Mask",
            activate: shrimply_inspector_core::document::InspectorToggleAction::AlphaMask(target),
        });
        self
    }

    pub fn preview_facet(mut self, facet: shrimply_preview_provider_nori::PreviewFacetKey) -> Self {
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

fn basic(snapshot: InspectorSnapshot) -> InspectorDocument {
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
            items: vec![InspectorListItem::Flat(
                shrimply_inspector_core::benchmarking::section(),
            )],
        }],
        InspectorTarget::Project => project::categories(
            snapshot
                .project
                .as_ref()
                .expect("project snapshot must include project presentation"),
            None,
        ),
        InspectorTarget::Track(_) => track::categories(
            snapshot
                .track
                .as_ref()
                .expect("track snapshot must include track presentation"),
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
        InspectorTarget::Item(ItemAddress::Comment { .. }) => vec![InspectorCategory {
            key: "comment",
            label: "Comment",
            icon: CategoryIcon::Text,
            items: vec![
                InspectorItem::new(
                    "comment",
                    "Comment",
                    shrimply_inspector_core::comment::section(
                        &serde_json::from_value(snapshot.value.clone())
                            .expect("comment must be valid"),
                    ),
                )
                .boxed(),
            ],
        }],
        InspectorTarget::Item(ItemAddress::Caption { .. }) => {
            caption::categories(&snapshot.value, &snapshot.details)
        }
        InspectorTarget::Item(address @ ItemAddress::Audio { .. }) => audio::categories(
            address,
            &snapshot.value,
            &snapshot.details,
            snapshot.runtime,
        ),
        InspectorTarget::Item(ItemAddress::Video { .. }) => video::categories(
            snapshot
                .video
                .as_ref()
                .expect("video snapshot must include video presentation"),
            &snapshot.details,
        ),
    };
    InspectorDocument {
        target: snapshot.target,
        title: snapshot.title,
        categories,
        ebi: snapshot.video.and_then(|video| video.ebi),
        preview: None,
        server_url: String::new(),
    }
}

fn document(
    controller: &InspectorController,
    format_date: fn(i64) -> Option<String>,
    server_url: &str,
    remembered_tts_model: &str,
    inline_properties: bool,
    inline_speech: bool,
) -> InspectorDocument {
    let snapshot = controller.document_snapshot(server_url);
    #[cfg(not(target_arch = "wasm32"))]
    let metadata = inline_properties
        .then(|| media_metadata(controller, &snapshot, format_date))
        .flatten();
    let mut document = basic(snapshot);
    document.server_url = server_url.into();
    if let Some(category) = document
        .categories
        .iter_mut()
        .find(|category| category.icon == CategoryIcon::Preview)
    {
        if !inline_properties {
            // Properties hosts move metadata into a separate dialog. Interactive
            // preview controls (such as beat detection) belong with the player.
            category.items.retain(|item| {
                !matches!(item,
                    InspectorListItem::Flat(section) if section.controls.iter().all(|control|
                        matches!(control.kind, ControlKind::ReadOnly | ControlKind::FileLocation)
                    )
                )
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(section) = metadata {
            category.items.push(InspectorListItem::Flat(section));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            document.preview = Some(controller.inspector_preview(&document.target));
        }
    }
    for category in &mut document.categories {
        for item in &mut category.items {
            let section = match item {
                InspectorListItem::Flat(section) => section,
                InspectorListItem::Item(item) => &mut item.section,
            };
            let mut speech = Vec::new();
            for (index, control) in section.controls.iter_mut().enumerate() {
                if control.kind == ControlKind::ProjectSettings {
                    control.project_settings =
                        Some(Box::new(controller.project_settings_presentation()));
                }
                controller
                    .populate_background_control(&document.target, control, server_url)
                    .expect("background control must match its selected item");
                if control.kind == ControlKind::TtsEditor {
                    match controller.tts_editor(&document.target, server_url, remembered_tts_model)
                    {
                        Ok(presentation) if inline_speech => {
                            speech.push((index, presentation.into_controls()))
                        }
                        Err(error) if inline_speech => {
                            *control = InspectorControl::speech_status(&error, false)
                        }
                        Ok(presentation) => control.tts = Some(Box::new(presentation)),
                        Err(error) => {
                            control.subtitle = error;
                            control.sensitive = false;
                        }
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                if control.kind == ControlKind::VoiceModel {
                    controller.populate_voice_model_control(server_url, control);
                }
                let clipboard = controller.property_clipboard();
                let can_paste = match control.kind {
                    ControlKind::AudioModifierMenu => {
                        controller.can_paste_audio_modifiers(&document.target, &clipboard)
                    }
                    ControlKind::VisualModifierMenu => {
                        controller.can_paste_visual_modifiers(&document.target, &clipboard)
                    }
                    _ => continue,
                };
                if can_paste {
                    control.values.push("__paste__".into());
                    control.labels.push("Paste modifiers".into());
                    control.search_terms.push("Paste copied modifiers".into());
                }
            }
            for (index, controls) in speech.into_iter().rev() {
                section.controls.splice(index..=index, controls);
            }
        }
    }
    document
}

pub fn project_properties(controller: &InspectorController) -> (Vec<InspectorCategory>, bool) {
    let snapshot = controller.snapshot_for(InspectorTarget::Project, None);
    let settings = controller.project_settings_presentation();
    let dirty = settings.dirty;
    (
        project::categories(
            snapshot.project.as_ref().expect("project presentation"),
            Some(settings),
        ),
        dirty,
    )
}

pub fn properties(
    controller: &InspectorController,
    target: InspectorTarget,
    format_date: fn(i64) -> Option<String>,
) -> Vec<InspectorCategory> {
    let snapshot = controller.snapshot_for(target, None);
    #[cfg(not(target_arch = "wasm32"))]
    let metadata = media_metadata(controller, &snapshot, format_date);
    let mut categories = if let Some(track) = &snapshot.track {
        track::categories(track)
    } else {
        vec![InspectorCategory::preview(vec![detail_item(
            &snapshot.details,
        )])]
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

pub fn property_section(category: &InspectorCategory) -> &InspectorSection {
    let [InspectorListItem::Flat(section)] = category.items.as_slice() else {
        unreachable!("properties categories contain flat sections");
    };
    section
}

pub fn property_navigation(model: &[InspectorCategory], target: &InspectorTarget) -> Value {
    use serde_json::json;
    use shrimply_preferences_core::remote::{category_document, category_page};
    use shrimply_project_document::project::ItemKind;

    category_document(
        "Properties",
        model.iter().map(|category| {
            let icon = match (category.key, target) {
                ("track", InspectorTarget::Track(track)) => match track.kind() {
                    ItemKind::Video => "video-x-generic-symbolic",
                    ItemKind::Audio => "audio-x-generic-symbolic",
                    _ => "rich-text-symbolic",
                },
                _ => category.icon.symbolic_name(),
            };
            let controls = property_section(category)
                .controls
                .iter()
                .filter(|control| control.visible)
                .map(|control| {
                    json!({"label":shrimply_i18n::text(&control.label),"display":control.value,"subtitle":control.subtitle})
                })
                .collect::<Vec<_>>();
            category_page(
                category.key,
                category.label,
                icon,
                "#336AC6",
                vec![json!({"controls":controls})],
            )
        }),
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn media_metadata(
    controller: &InspectorController,
    snapshot: &InspectorSnapshot,
    format_date: fn(i64) -> Option<String>,
) -> Option<InspectorSection> {
    if snapshot.target == InspectorTarget::Project {
        return None;
    }
    let source = snapshot.media.as_ref()?;
    let media = controller.document_metadata(Some(source), format_date)?;
    let alpha_mask = snapshot
        .value
        .get("alpha_mask_video")
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());
    Some(metadata::section(&media, source.selected, alpha_mask))
}

fn detail_item(details: &[InspectorDetail]) -> InspectorListItem {
    let mut section = InspectorSection::default();
    for detail in details {
        section.add(
            shrimply_inspector_core::InspectorControl::new(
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

fn text<'a>(value: &'a Value, path: &str) -> &'a str {
    value
        .pointer(path)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("inspector text is unavailable: {path}"))
}
