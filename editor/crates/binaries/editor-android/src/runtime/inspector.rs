use super::Runtime;
use serde_json::Value;
use shrimply_inspector_core::{InspectorAnalysisBackend, InspectorController};
use shrimply_inspector_ffi::{self as document, InspectorHost};
use shrimply_player_core as player;

impl InspectorHost for Runtime {
    #[cfg(target_os = "android")]
    fn format_date(seconds: i64) -> Option<String> {
        crate::localization::format_date(seconds)
    }

    #[cfg(not(target_os = "android"))]
    fn format_date(_: i64) -> Option<String> {
        None
    }

    fn analysis_backend() -> InspectorAnalysisBackend {
        let backend = InspectorAnalysisBackend::default();
        #[cfg(target_os = "android")]
        let backend = backend
            .camera(shrimply_preview_render_vulkan::analysis::camera)
            .transparent_fill(shrimply_preview_render_vulkan::analysis::transparent_fill)
            .visual_cache_images(shrimply_preview_render_vulkan::modifier_cache::bake);
        backend
    }
}

impl Runtime {
    pub(super) fn project_settings_dialog(&mut self, request: &Value) -> Result<Value, String> {
        let controller = self
            .project_inspector
            .clone()
            .ok_or("Open a project first")?;
        let build = || Self::inspector_document(&controller);
        if request["close"] == true {
            self.project_settings_interaction.cancel(&controller)?;
            self.project_settings_interaction.clear();
            controller.discard_project_settings();
            return Ok(Value::Null);
        }
        let revision = player::snapshot(&self.player).revision;
        let number = if let Some(numeric) = request.get("numeric") {
            let number =
                match self
                    .project_settings_interaction
                    .apply(&controller, &build(), numeric)
                {
                    Ok(number) => number,
                    Err(error) => {
                        return Ok(serde_json::json!({
                            "numeric_error": error,
                            "document": self.project_settings_interaction.snapshot(&build()),
                        }));
                    }
                };
            if !matches!(
                numeric["event"].as_str(),
                Some("end" | "commit" | "lock" | "cancel" | "release")
            ) {
                return Ok(serde_json::json!({"number_response": number}));
            }
            Some(number)
        } else {
            if let Some(command) = request.get("command") {
                self.project_settings_interaction.finish(&controller)?;
                document::remote::apply(&controller, &build(), command)?;
            }
            None
        };
        if player::snapshot(&self.player).revision != revision {
            self.inspector_stamp = None;
            self.timeline_changed()?;
        }
        let model = self.project_settings_interaction.snapshot(&build());
        Ok(match number {
            Some(number) => serde_json::json!({"number_response": number, "document": model}),
            None => model,
        })
    }

    pub(super) fn media_bin_rows(&mut self, request: &Value) -> Result<Value, String> {
        let query = request["query"]
            .as_str()
            .ok_or("Search query is required")?;
        let files = self
            .inspector_document
            .as_ref()
            .and_then(document::InspectorDocument::media_bin)
            .map_or(&[][..], |(_, files)| files);
        let visible: Vec<_> = files
            .iter()
            .filter(|file| file.visible && document::media_bin_matches(&file.path, query))
            .collect();
        let paths: Vec<_> = visible.iter().map(|file| file.path.as_str()).collect();
        if let Some(path) = request["path"].as_str() {
            self.media_bin_selection.select(path, &paths, false, true);
        }
        Ok(serde_json::json!({
            "paths": paths,
            "selected_paths": paths.iter().filter(|path| self.media_bin_selection.contains(path)).collect::<Vec<_>>(),
            "selected_drag": self.media_bin_selection.group_payload(visible.iter().map(|file| (
                file.path.as_str(), file.drag_payload.as_str()
            ))).unwrap_or_default(),
        }))
    }

    pub(super) fn media_file_properties(&self, request: &Value) -> Result<Value, String> {
        let controller = self.inspector.as_ref().ok_or("Open a project first")?;
        let path = request["path"].as_str().ok_or("Choose a project file")?;
        document::media_file_properties(controller, path)
    }

    pub(super) fn rename_media_file(&mut self, request: &Value) -> Result<Value, String> {
        let controller = self.inspector.as_ref().ok_or("Open a project first")?;
        let token = request["rename_token"]
            .as_str()
            .ok_or("Choose a project file")?;
        let new_path = request["new_path"]
            .as_str()
            .ok_or("Enter a project file path")?;
        controller.rename_media_file(token, new_path)?;
        self.inspector_stamp = None;
        self.timeline_changed()?;
        Ok(serde_json::json!({}))
    }

    pub(super) fn replace_media_file(&self, request: &Value) -> Result<Value, String> {
        let controller = self.inspector.as_ref().ok_or("Open a project first")?;
        let token = request["rename_token"]
            .as_str()
            .ok_or("Choose a project file")?;
        let key = request["source_key"]
            .as_str()
            .ok_or("Choose a replacement source")?;
        controller.replace_media_file_with_blob(token, key)?;
        Ok(serde_json::json!({}))
    }

    pub fn poll_inspector(&mut self) -> bool {
        if !self.foreground
            || self.preview_interaction.active()
            || self.inspector_interaction.active()
            || self
                .framegraphs
                .sessions
                .values()
                .any(|graph| graph.is_editing())
        {
            return false;
        }
        if self.inspector_polled_at.elapsed() < document::POLL_INTERVAL {
            return false;
        }
        self.inspector_polled_at = std::time::Instant::now();
        let revision = player::snapshot(&self.player).revision;
        let mut changed = self
            .inspector
            .as_ref()
            .is_some_and(InspectorController::poll_document_dependencies);
        if let Some(result) = self
            .inspector
            .as_ref()
            .and_then(|controller| controller.poll_bin_import())
        {
            if let Err(error) = result {
                self.error = Some(error);
            }
            changed = true;
        }
        changed |= self.inspector_visible
            && self
                .inspector_document
                .as_ref()
                .is_some_and(document::InspectorDocument::pending);
        if let (Some(controller), Some(document)) = (&self.inspector, &self.inspector_document) {
            match self.inspector_fonts.poll(controller, document) {
                Ok(value) => changed |= value,
                Err(error) => {
                    self.error = Some(error);
                    changed = true;
                }
            }
        }
        if changed {
            self.inspector_stamp = None;
            if player::snapshot(&self.player).revision != revision
                && let Err(error) = self.timeline_changed()
            {
                self.error = Some(error);
            }
        }
        changed
    }

    pub(super) fn update_inspector(&mut self) {
        let Some(controller) = &self.inspector else {
            return;
        };
        if !self.inspector_visible || self.preview_interaction.active() {
            return;
        }
        if let Err(error) = self.inspector_interaction.synchronize(controller) {
            self.error = Some(error);
        }
        if self.inspector_interaction.active()
            && let Some(document) = &self.inspector_document
        {
            let mut snapshot = self.inspector_interaction.snapshot(document);
            if let Err(error) = self
                .framegraphs
                .synchronize(controller, document, &mut snapshot)
            {
                self.error = Some(error);
            }
            if let Some(path) = self.backend.path() {
                document::remote::scope_commands(&mut snapshot, path);
            }
            self.inspector_status = snapshot.to_string();
            return;
        }
        let player = player::snapshot(&self.player);
        let target = controller.target();
        let position = if target == shrimply_inspector_core::InspectorTarget::MediaBin {
            shrimply_project_document::project::Time::ZERO
        } else {
            player.position
        };
        let stamp = (player.revision, position, target);
        if self.inspector_stamp.as_ref() == Some(&stamp) {
            return;
        }
        self.inspector_interaction
            .prepare_preview(controller, &stamp.2);
        let next = Self::inspector_document(controller);
        if let Some((_, files)) = next.media_bin() {
            self.media_bin_selection
                .retain(files.iter().map(|file| file.path.as_str()));
        }
        let mut snapshot = self.inspector_interaction.snapshot(&next);
        self.inspector_fonts.decorate(&next, &mut snapshot);
        if let Err(error) = self
            .framegraphs
            .synchronize(controller, &next, &mut snapshot)
        {
            self.error = Some(error);
        }
        self.graph_dirty = true;
        if let Some(path) = self.backend.path() {
            document::remote::scope_commands(&mut snapshot, path);
        }
        self.inspector_status = snapshot.to_string();
        self.inspector_document = Some(next);
        self.inspector_stamp = Some(stamp);
    }

    pub fn cancel_numeric(&mut self) -> Result<(), String> {
        if let Some(controller) = &self.inspector {
            self.inspector_interaction.cancel(controller)?;
        }
        self.inspector_stamp = None;
        Ok(())
    }

    pub fn leave_numeric(&mut self) -> Result<(), String> {
        if let Some(controller) = &self.inspector {
            self.inspector_interaction.external_input(controller)?;
        }
        self.inspector_stamp = None;
        Ok(())
    }

    pub fn finish_numeric(&mut self) -> Result<(), String> {
        if let Some(controller) = &self.inspector {
            self.inspector_interaction.finish(controller)?;
        }
        self.inspector_stamp = None;
        Ok(())
    }

    pub(super) fn apply_inspector_fonts(&mut self, request: &Value) -> Result<Value, String> {
        self.finish_numeric()?;
        self.update_inspector();
        let controller = self.inspector.as_ref().ok_or("Open a project first")?;
        let document = self
            .inspector_document
            .as_ref()
            .ok_or("Open the inspector first")?;
        let revision = player::snapshot(&self.player).revision;
        let result = self.inspector_fonts.apply(controller, document, request);
        self.inspector_stamp = None;
        if player::snapshot(&self.player).revision != revision {
            self.timeline_changed()?;
        }
        result?;
        Ok(Value::Null)
    }

    pub(super) fn inspector_resource(&mut self, request: &Value) -> Result<Value, String> {
        self.update_inspector();
        let controller = self.inspector.as_ref().ok_or("Open a project first")?;
        let document = self
            .inspector_document
            .as_ref()
            .ok_or("Open the inspector first")?;
        document::remote::resource_request(controller, document, request)
    }

    pub(super) fn apply_inspector_numeric(&mut self, request: &Value) -> Result<Value, String> {
        self.update_inspector();
        let controller = self.inspector.as_ref().ok_or("open a project first")?;
        let document = self
            .inspector_document
            .as_ref()
            .ok_or("open the inspector first")?;
        if let Some(focus) = document::remote::preview_focus(controller, document, request) {
            self.preview_interaction.focus(Some(focus));
        }
        let revision = player::snapshot(&self.player).revision;
        let result = self
            .inspector_interaction
            .apply(controller, document, request);
        self.inspector_stamp = None;
        if player::snapshot(&self.player).revision != revision {
            self.timeline_changed()?;
        }
        result
    }

    pub(super) fn apply_inspector_file(
        &mut self,
        request: &Value,
        source: Option<std::fs::File>,
    ) -> Result<Value, String> {
        let mut command = request["command"].clone();
        if command["op"] == "replace_media_file" {
            let token = command["rename_token"]
                .as_str()
                .ok_or("Choose a project file")?;
            self.queue_bin_inputs(
                vec![super::file_drop::BinInput::new(request, source)?],
                Some(token),
            )?;
            return self.backend.snapshot();
        }
        self.inspector_stamp = None;
        self.update_inspector();
        let controller = self.inspector.as_ref().ok_or("open a project first")?;
        let document = self
            .inspector_document
            .as_ref()
            .ok_or("open the inspector first")?;
        let media_bin = document.target == shrimply_inspector_core::InspectorTarget::MediaBin;
        document::remote::validate_file_command(controller, document, &command)?;
        if media_bin {
            self.queue_bin_inputs(
                vec![super::file_drop::BinInput::new(request, source)?],
                None,
            )?;
            return self.backend.snapshot();
        }
        let staged = self.backend.stage_picked_file(request, source)?;
        let inspected = shrimply_asset::Asset::new(&staged.path).snapshot();
        let result = (|| {
            inspected.as_ref().map_err(Clone::clone)?;
            command["path"] = serde_json::json!(staged.path);
            self.apply_inspector(&command)?;
            self.backend.snapshot()
        })();
        if let Err(error) = &result {
            self.backend
                .discard_staged(&staged, inspected.as_ref().ok())
                .map_err(|cleanup| format!("{error}; {cleanup}"))?;
        }
        result
    }

    pub(super) fn apply_inspector(&mut self, request: &Value) -> Result<Option<String>, String> {
        self.finish_numeric()?;
        self.inspector_stamp = None;
        self.update_inspector();
        let controller = self.inspector.as_ref().ok_or("open a project first")?;
        let document = self
            .inspector_document
            .as_ref()
            .ok_or("open the inspector first")?;
        if let Some(focus) = document::remote::preview_focus(controller, document, request) {
            self.preview_interaction.focus(Some(focus));
        }
        let revision = player::snapshot(&self.player).revision;
        let result = self
            .inspector_interaction
            .apply_control(controller, document, request);
        // A native control can commit or start asynchronous work before a later
        // operation fails. Publish the canonical document in either case.
        self.inspector_stamp = None;
        if player::snapshot(&self.player).revision != revision {
            self.refresh(false);
            self.timeline_changed()?;
        }
        result
    }
}
