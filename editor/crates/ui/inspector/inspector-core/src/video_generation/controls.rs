use super::*;
use crate::{
    BasicInspectorAction, ControlKind as K, InspectorControl as C, InspectorControlAction as A,
    InspectorItem, InspectorSection,
};

fn action(path: impl Into<String>, label: &str, action: A, enabled: bool) -> C {
    C::new(K::Action, path, label)
        .action(action)
        .sensitive(enabled)
        .action_sensitive(enabled)
}

impl InspectorController {
    pub fn video_generation_card(
        &self,
        target: &InspectorTarget,
        servers: &[String],
        google_ai_key: Option<String>,
        recent_items: &[String],
        recent_servers: &[String],
    ) -> Result<Option<InspectorItem>, String> {
        let InspectorTarget::Item(address) = target else {
            return Ok(None);
        };
        let enabled = {
            let project = self.project.borrow();
            match address {
                ItemAddress::Video { .. } => project
                    .video_item(address)
                    .is_some_and(|i| i.video_generation.is_some()),
                ItemAddress::Audio { .. } => project
                    .audio_item(address)
                    .is_some_and(|i| i.audio_generation.is_some()),
                _ => false,
            }
        };
        if !enabled {
            return Ok(None);
        }
        let (kind, mut settings, generated) = self.generation_settings(target)?;
        let mut runtime = self.video_generation_runtime.borrow_mut();
        runtime.configure(servers, google_ai_key, recent_items, recent_servers);
        runtime
            .jobs
            .retain(|owner, job| owner == target || job.task.is_some());
        let catalog = runtime.aggregated(kind);
        let active = runtime
            .jobs
            .get(target)
            .is_some_and(|job| job.task.is_some());
        let commit_name = kind.commit_name();
        let mut controls = Vec::new();
        if catalog.entries.is_empty() {
            if catalog.loading {
                controls.push(C::new(
                    K::InfoLoading,
                    "generation-catalog",
                    "Loading generation models…",
                ));
            } else if !catalog.errors.is_empty() {
                let summary = catalog
                    .errors
                    .iter()
                    .map(|(host, error)| format!("{host}: {error}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                controls.push(C::new(K::ReadOnly, "generation-error", "Status").value(summary));
                controls.push(action(
                    "generation-retry",
                    "Retry",
                    A::RetryVideoGenerationModels,
                    !active,
                ));
            } else {
                let msg = if servers.is_empty() && runtime.google_ai_key.is_none() {
                    "Configure an Inference Server or Google AI API key in Preferences"
                } else {
                    "No generation models available"
                };
                controls.push(C::new(K::ReadOnly, "generation-empty", "Status").value(msg));
            }
        } else {
            let model = find_model(&catalog.entries, settings.model.as_deref())
                .expect("non-empty generation catalog");
            shrimply_video_generation::sync_settings(&mut settings, model);
            let model_id = signature(model);
            let option_icons = catalog
                .entries
                .iter()
                .map(|e| install_option_icon(e.installed))
                .collect();
            controls.push(
                crate::selector::selector(
                    MODEL_PATH,
                    "Model",
                    &model.id,
                    catalog
                        .entries
                        .iter()
                        .map(|e| (e.model.id.clone(), e.model.label.clone())),
                )
                .option_icons(option_icons)
                .sensitive(!active)
                .immediate_commit(commit_name),
            );
            for (index, input) in model
                .inputs
                .iter()
                .enumerate()
                .filter(|(_, i)| shrimply_video_generation::is_visible(i, &settings.inputs))
            {
                let path = format!("{INPUT_PREFIX}{model_id}/{index}");
                let stored = settings
                    .inputs
                    .get(input.key())
                    .expect("synchronized generation input");
                let mut control = match (input, stored) {
                    (
                        InputDefinition::Text {
                            label, multiline, ..
                        },
                        VideoGenerationValue::Text { value },
                    ) => C::new(
                        if *multiline {
                            K::MultilineText
                        } else {
                            K::Text
                        },
                        path,
                        label,
                    )
                    .value(value),
                    (
                        InputDefinition::Select { label, options, .. },
                        VideoGenerationValue::Select { value },
                    ) => crate::selector::selector(
                        path,
                        label,
                        value,
                        options.iter().map(|o| (o.value.clone(), o.label.clone())),
                    ),
                    (
                        InputDefinition::Number {
                            label,
                            minimum,
                            maximum,
                            step,
                            ..
                        },
                        VideoGenerationValue::Number { value },
                    ) => C::new(K::Fraction, path, label)
                        .components(vec![
                            panko_core::fraction_numerator(*value).to_string(),
                            panko_core::fraction_denominator(*value).to_string(),
                        ])
                        .number(crate::present::fraction_spec(*minimum, *maximum, *step)),
                    (
                        InputDefinition::Media {
                            label,
                            maximum_items,
                            ordered,
                            ..
                        },
                        VideoGenerationValue::Media { items },
                    ) => {
                        let items_id = signature(items);
                        for (media_index, item) in items.iter().enumerate() {
                            controls.push(
                                C::new(
                                    K::ReadOnly,
                                    format!("{path}/{items_id}/{media_index}/name"),
                                    label,
                                )
                                .value(item.value.path().to_string_lossy()),
                            );
                            if *ordered {
                                for (lbl, offset, enabled) in [
                                    ("Move up", -1, media_index > 0),
                                    ("Move down", 1, media_index + 1 < items.len()),
                                ] {
                                    controls.push(action(
                                        format!("{path}/{items_id}/{media_index}/{offset}"),
                                        lbl,
                                        A::MoveVideoGenerationMedia {
                                            model: model_id,
                                            input: index,
                                            index: media_index,
                                            offset,
                                            items: items_id,
                                        },
                                        !active && enabled,
                                    ));
                                }
                            }
                            controls.push(action(
                                format!("{path}/{items_id}/{media_index}/remove"),
                                "Remove",
                                A::RemoveVideoGenerationMedia {
                                    model: model_id,
                                    input: index,
                                    index: media_index,
                                    items: items_id,
                                },
                                !active,
                            ));
                        }
                        controls.push(
                            action(
                                path,
                                label,
                                A::SelectVideoGenerationMedia {
                                    model: model_id,
                                    input: index,
                                },
                                !active && items.len() < *maximum_items,
                            )
                            .value(if *maximum_items == 1 {
                                "Choose…"
                            } else {
                                "Add…"
                            }),
                        );
                        continue;
                    }
                    _ => unreachable!("generation settings match model definitions"),
                };
                control.sensitive = !active;
                control.commit_name = commit_name.into();
                controls.push(control);
            }
            if !active {
                controls.push(action(
                    format!("generation-start/{model_id}"),
                    if generated { "Regenerate" } else { "Generate" },
                    A::GenerateVideo { model: model_id },
                    true,
                ));
            }
            if catalog.loading {
                controls.push(C::new(
                    K::InfoLoading,
                    "generation-catalog-partial",
                    "Checking additional servers…",
                ));
            } else if !catalog.errors.is_empty() {
                controls.push(action(
                    "generation-retry",
                    "Retry unavailable servers",
                    A::RetryVideoGenerationModels,
                    !active,
                ));
            }
        }
        if let Some(job) = runtime.jobs.get(target) {
            controls.push(
                C::new(
                    if active { K::InfoLoading } else { K::ReadOnly },
                    "generation-status",
                    "Status",
                )
                .value(shrimply_i18n::text(&job.status)),
            );
        }
        if active {
            controls.push(action(
                "generation-cancel",
                "Cancel",
                A::CancelVideoGeneration,
                !runtime.jobs.get(target).is_some_and(|job| job.cancelling),
            ));
        }
        let item = match kind {
            GenerationKind::Video => InspectorItem::new(
                "video-generation",
                kind.label(),
                InspectorSection { controls },
            )
            .reset_video_field(
                "/video_generation",
                crate::present::json(&VideoGenerationSettings::default()),
                "reset-video-generation",
            ),
            GenerationKind::Audio => InspectorItem::new(
                "audio-generation",
                kind.label(),
                InspectorSection { controls },
            )
            .reset(BasicInspectorAction::ResetFields {
                values: vec![(
                    "/audio_generation".into(),
                    crate::present::json(&VideoGenerationSettings::default()),
                )],
            }),
        };
        Ok(Some(item))
    }
}
