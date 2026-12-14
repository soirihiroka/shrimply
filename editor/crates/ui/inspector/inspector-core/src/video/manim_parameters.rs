#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, OnceLock};

#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::VideoItem;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::{Asset, MANIM_ANTI_ALIASING_KEY};
use shrimply_project_document::project::{
    Color, ManimItem, ManimParameter, ManimParameterValue, VideoItemContent,
};

#[cfg(not(target_arch = "wasm32"))]
use crate::{
    BasicInspectorAction, ControlKind, InspectorControl, InspectorItem, InspectorSection,
    item::HeaderAction, model_catalog::AsyncAssetCache, present, video::ReloadKind,
};
use crate::{InspectorController, InspectorTarget};

pub const SCENE_PATH: &str = "/manim/scene";
pub const PARAMETER_PATH_PREFIX: &str = "/manim/parameters/";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ManimReset {
    pub scene: String,
    pub anti_aliasing_key: Option<String>,
    pub commit_name: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ManimParametersReset {
    pub keys: Vec<String>,
    pub commit_name: &'static str,
}

#[cfg(not(target_arch = "wasm32"))]
type SceneCache = Mutex<AsyncAssetCache<PathBuf, Result<Vec<String>, String>>>;

#[cfg(not(target_arch = "wasm32"))]
fn scene_cache() -> &'static SceneCache {
    static CACHE: OnceLock<SceneCache> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn poll_scenes() -> bool {
    scene_cache()
        .lock()
        .expect("Manim scene cache poisoned")
        .poll()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn cards(item: &VideoItem) -> Option<(Vec<InspectorItem>, Option<String>)> {
    let VideoItemContent::Manim(manim) = &item.content else {
        return None;
    };
    let source_revision = item.file.snapshot().map_or(0, |s| s.revision());
    let reflected = shrimply_editor_state::manim_status::parameters(
        item.id,
        source_revision,
        &manim.scene,
        &manim.parameters,
    )
    .unwrap_or_default();
    let anti_aliasing = reflected.iter().find(|p| p.key == MANIM_ANTI_ALIASING_KEY);
    let mut section = InspectorSection::default();
    let scene = scene_control(&item.file, manim);
    let auto_scene = (scene.sensitive && scene.value != manim.scene).then(|| scene.value.clone());
    section.add(scene);
    if let Some(control) = anti_aliasing.and_then(parameter_control) {
        section.add(control);
    }
    if let Some(error) = shrimply_editor_state::manim_status::error(
        item.id,
        source_revision,
        &manim.scene,
        &manim.parameters,
    ) {
        section.add(InspectorControl::new(ControlKind::ReadOnly, "", "").value(error));
    }
    let mut parameter_controls = Vec::new();
    let mut parameter_keys = Vec::new();
    for p in reflected
        .iter()
        .filter(|p| p.key != MANIM_ANTI_ALIASING_KEY)
    {
        parameter_keys.push(p.key.clone());
        if let Some(c) = parameter_control(p) {
            parameter_controls.push(c);
        }
    }
    let mut items = vec![
        InspectorItem::new("manim", "Manim", section)
            .reset(BasicInspectorAction::ResetManim(ManimReset {
                scene: ManimItem::default().scene,
                anti_aliasing_key: anti_aliasing.map(|p| p.key.clone()),
                commit_name: "reset-manim-scene",
            }))
            .actions([HeaderAction {
                icon: "view-refresh-symbolic",
                tooltip: "Reload Python source and rebuild Manim scene states",
                sensitive: true,
                activate: BasicInspectorAction::ReloadAsset {
                    asset: item.file.path().to_string_lossy().into_owned(),
                    kind: ReloadKind::Manim,
                },
            }]),
    ];
    if !parameter_keys.is_empty() {
        items.push(
            InspectorItem::new(
                "manim-parameters",
                "Parameters",
                InspectorSection {
                    controls: parameter_controls,
                },
            )
            .reset(BasicInspectorAction::ResetManimParameters(
                ManimParametersReset {
                    keys: parameter_keys,
                    commit_name: "reset-manim-parameters",
                },
            )),
        );
    }
    Some((items, auto_scene))
}

#[cfg(not(target_arch = "wasm32"))]
fn scene_control(source: &Asset, manim: &ManimItem) -> InspectorControl {
    let disabled = |label: &str, tooltip: &str| {
        crate::selector::selector(
            SCENE_PATH,
            "Scene",
            label,
            [(label.to_string(), label.to_string())],
        )
        .tooltip(tooltip)
        .sensitive(false)
        .immediate_commit("manim-scene")
    };
    let snapshot = match source.snapshot() {
        Ok(s) => s,
        Err(error) => return disabled("Could not parse scenes", &error),
    };
    let key = snapshot.path().to_path_buf();
    let asset = snapshot.asset().clone();
    let cached = scene_cache()
        .lock()
        .expect("Manim scene cache poisoned")
        .get_or_spawn(key, snapshot, move || {
            shrimply_manim_bridge::discover_scenes(&asset)
        });
    match cached {
        None => disabled(
            if manim.scene.is_empty() {
                "Loading scenes..."
            } else {
                &manim.scene
            },
            "",
        ),
        Some(Err(error)) => disabled("Could not parse scenes", &error),
        Some(Ok(options)) => {
            let Some(first) = options.first() else {
                return disabled(
                    "Could not parse scenes",
                    "Manim scene discovery returned no scenes",
                );
            };
            let selected = options
                .iter()
                .find(|s| s.as_str() == manim.scene)
                .unwrap_or(first)
                .clone();
            crate::selector::selector(
                SCENE_PATH,
                "Scene",
                selected,
                options.into_iter().map(|s| (s.clone(), s)),
            )
            .immediate_commit("manim-scene")
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn reload_source(source: &Asset) -> Result<(), String> {
    let invalidate = shrimply_manim_bridge::invalidate_ir_cache(source);
    let dirty = source.mark_dirty();
    match (invalidate, dirty) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(i), Ok(())) => Err(format!("could not invalidate Manim source: {i}")),
        (Ok(()), Err(d)) => Err(format!("could not mark Manim source dirty: {d}")),
        (Err(i), Err(d)) => Err(format!(
            "could not invalidate Manim source: {i}; could not mark it dirty: {d}"
        )),
    }
}

fn parameter_key(path: &str) -> Option<&str> {
    path.strip_prefix(PARAMETER_PATH_PREFIX)
        .filter(|key| !key.is_empty())
}

impl InspectorController {
    pub(crate) fn set_manim_text_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
        commit_name: &str,
    ) -> Option<Result<(), String>> {
        if path == SCENE_PATH {
            return Some(self.set_manim_scene(target, text.to_string(), commit_name));
        }
        let key = parameter_key(path)?;
        Some((|| {
            let parameter = self.manim_parameter(target, key)?;
            let expect_int = matches!(parameter.default, ManimParameterValue::Integer(_));
            let value = parameter.validate(parameter.control.parse_text(text, expect_int)?)?;
            self.store_manim_parameter(target, key, value, commit_name)
        })())
    }

    pub(crate) fn set_manim_fraction(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: panko_core::Fraction,
        commit_name: &str,
    ) -> Option<Result<(), String>> {
        let key = parameter_key(path)?;
        Some(self.set_manim_parameter(
            target,
            key,
            ManimParameterValue::Fraction {
                numerator: panko_core::fraction_numerator(value),
                denominator: panko_core::fraction_denominator(value),
            },
            commit_name,
        ))
    }

    pub(crate) fn set_manim_color(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: Color<u8>,
        commit_name: &str,
    ) -> Option<Result<(), String>> {
        let key = parameter_key(path)?;
        Some(self.set_manim_parameter(target, key, ManimParameterValue::Color(value), commit_name))
    }

    pub(crate) fn set_manim_scene(
        &self,
        target: &InspectorTarget,
        scene: String,
        commit_name: &str,
    ) -> Result<(), String> {
        self.edit_manim(target, commit_name, false, |manim| {
            if manim.scene == scene {
                return false;
            }
            manim.scene = scene;
            manim.parameters.clear();
            true
        })
    }

    fn set_manim_parameter(
        &self,
        target: &InspectorTarget,
        key: &str,
        value: ManimParameterValue,
        commit_name: &str,
    ) -> Result<(), String> {
        let value = self.manim_parameter(target, key)?.validate(value)?;
        self.store_manim_parameter(target, key, value, commit_name)
    }

    fn store_manim_parameter(
        &self,
        target: &InspectorTarget,
        key: &str,
        value: ManimParameterValue,
        commit_name: &str,
    ) -> Result<(), String> {
        self.edit_manim(target, commit_name, false, |manim| {
            if manim.parameters.get(key) == Some(&value) {
                return false;
            }
            manim.parameters.insert(key.to_string(), value);
            true
        })
    }

    pub(crate) fn reset_manim(
        &self,
        target: &InspectorTarget,
        reset: &ManimReset,
    ) -> Result<(), String> {
        self.edit_manim(target, reset.commit_name, false, |manim| {
            let scene_changed = manim.scene != reset.scene;
            let aa_changed = reset
                .anti_aliasing_key
                .as_ref()
                .is_some_and(|k| manim.parameters.contains_key(k));
            if !scene_changed && !aa_changed {
                return false;
            }
            if scene_changed {
                manim.scene.clone_from(&reset.scene);
                manim.parameters.clear();
            } else if let Some(key) = &reset.anti_aliasing_key {
                manim.parameters.remove(key);
            }
            true
        })
    }

    pub(crate) fn reset_manim_parameters(
        &self,
        target: &InspectorTarget,
        reset: &ManimParametersReset,
    ) -> Result<(), String> {
        self.edit_manim(target, reset.commit_name, true, |manim| {
            manim.parameters.retain(|key, _| !reset.keys.contains(key));
            true
        })
    }

    fn edit_manim(
        &self,
        target: &InspectorTarget,
        commit_name: &str,
        inspector: bool,
        edit: impl FnOnce(&mut ManimItem) -> bool,
    ) -> Result<(), String> {
        self.edit_video_item(target, commit_name, inspector, |item| {
            let VideoItemContent::Manim(manim) = &mut item.content else {
                return Err("inspector target is not a Manim item".into());
            };
            Ok(edit(manim))
        })
    }

    fn manim_parameter(
        &self,
        target: &InspectorTarget,
        key: &str,
    ) -> Result<ManimParameter, String> {
        let InspectorTarget::Item(address) = target else {
            return Err("inspector target is not a video item".to_string());
        };
        let project = self.project.borrow();
        let item = project
            .video_item(address)
            .ok_or("Manim item is no longer available")?;
        let VideoItemContent::Manim(manim) = &item.content else {
            return Err("inspector target is not a Manim item".to_string());
        };
        let rev = item.file.snapshot().map_or(0, |s| s.revision());
        shrimply_editor_state::manim_status::parameters(
            item.id,
            rev,
            &manim.scene,
            &manim.parameters,
        )
        .and_then(|params| params.into_iter().find(|p| p.key == key))
        .ok_or_else(|| format!("Manim parameter {key:?} is no longer available"))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn parameter_control(parameter: &ManimParameter) -> Option<InspectorControl> {
    let control = present::dynamic_control(
        format!("{PARAMETER_PATH_PREFIX}{}", parameter.key),
        &parameter.label,
        &parameter.control,
        &parameter.value,
        "manim-parameter",
    );
    if control.is_none() {
        tracing::warn!(key = %parameter.key, "Ignoring mismatched reflected Manim parameter metadata");
    }
    control
}
