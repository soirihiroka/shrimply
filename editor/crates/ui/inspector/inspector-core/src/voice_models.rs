use crate::{InspectorControl, model_catalog::ModelCatalog};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_compute_client::{qualified_compute_model, qualified_label, server_display_name};

#[derive(Default)]
pub struct VoiceModels {
    catalog: ModelCatalog,
}

impl VoiceModels {
    pub fn poll(&mut self) -> bool {
        self.catalog.poll()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn populate(&mut self, servers: &[String], control: &mut InspectorControl) {
        let mut values = vec![shrimply_audio_modifiers::PNEUMA_NO_MODEL.to_owned()];
        let mut labels = vec!["None".to_owned()];
        let mut loading = false;
        let mut errors = Vec::new();
        for server in servers {
            let state = self.catalog.request(
                server,
                crate::audio_modifiers::cached_voice_change_model_catalog(server).map(Ok),
                crate::audio_modifiers::voice_change_model_catalog,
            );
            match state {
                Some(Ok(models)) => {
                    let host = server_display_name(server);
                    for model in models {
                        if model == shrimply_audio_modifiers::PNEUMA_NO_MODEL {
                            continue;
                        }
                        values.push(qualified_compute_model(server, &model));
                        labels.push(qualified_label(&model, host));
                    }
                }
                None => loading = true,
                Some(Err(error)) => {
                    errors.push(format!("{}: {error}", server_display_name(server)))
                }
            }
        }
        if values.len() == 1 {
            if servers.is_empty() {
                control.subtitle = "Configure an Inference Server in Preferences".into();
            } else if loading {
                control.sensitive = false;
                control.subtitle = "Loading Pneuma models…".into();
            } else if !errors.is_empty() {
                control.sensitive = false;
                control.subtitle = errors.join("; ");
            }
        }
        if !values.contains(&control.value) {
            values.insert(0, control.value.clone());
            labels.insert(0, control.value.clone());
        }
        control.values = values;
        control.labels = labels;
    }
}
