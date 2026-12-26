use super::*;
use panko_core::fraction_as_f64;
use shrimply_components_nori::number;
use shrimply_inspector_core::{ControlKind, InspectorControl, InspectorController};

#[derive(Default)]
pub(crate) struct State {
    pub performance: Option<shrimply_components_nori::live_performance::LivePerformance>,
    pub scrubbing: Option<(usize, [panko_core::Fraction; 3])>,
    pub eq_drag: Option<(usize, usize, [f32; 14])>,
    pub eq_plots: std::collections::HashMap<usize, Rect>,
    pub grading_states: std::collections::HashMap<uuid::Uuid, nori_ui::ColorGradingState>,
    pub grading_live: Option<(uuid::Uuid, nori_ui::ColorGradingValues)>,
    pub grading_wb_pick: Option<(usize, uuid::Uuid)>,
    pub focus_regions: Vec<(Rect, shrimply_inspector_core::item::ControlPreviewFocus)>,
    pub focused: Option<Action>,
    pub graphs: graph::Graphs,
    pub families:
        std::collections::HashMap<usize, Vec<shrimply_project_document::project::FontFamily>>,
    pub fields: std::collections::HashMap<usize, Text>,
    pub(super) pending_text: Option<(Rc<Property>, Instant)>,
    pub tree: Vec<shrimply_inspector_core::video::ebi_inspection::Row>,
    pub tree_root: Option<Arc<shrimply_inspector_core::video::ebi_inspection::Node>>,
    pub tree_target: Option<shrimply_inspector_core::InspectorTarget>,
    pub tree_selected: Option<String>,
    pub tree_hovered: Option<usize>,
    pub tree_keypoints: Vec<f32>,
    pub tree_duration: panko_core::Time,
    pub list: shrimply_inspector_core::list::InspectorListState,
    pub transitions: std::collections::HashMap<String, nori_ui::layout::Revealer>,
    pub unlocked: std::collections::HashSet<String>,
}

pub(crate) struct Text {
    pub(super) property: Rc<Property>,
    pub field: TextField,
}

impl Text {
    pub(super) fn entry(control: &InspectorControl) -> TextField {
        let mut field = TextField::new(control.value.clone());
        if matches!(
            control.kind,
            ControlKind::MultilineText | ControlKind::LayeredText
        ) {
            field = field.multiline();
        }
        use shrimply_inspector_core::tts::{Binding, Part};
        if let Some(Binding::Input {
            part: Part::Text(limit) | Part::Cell { limit, .. },
            ..
        }) = control.speech.as_deref()
        {
            field = field.max_length(*limit);
        }
        if !control.value_editable() {
            field = field.read_only();
        }
        field
    }
}

impl Editor {
    pub(crate) fn inspector_field(&self, action: Action) -> Option<&TextField> {
        match action {
            Action::InspectorText(i) => Some(&self.inspector_state.fields.get(&i)?.field),
            Action::ExpressionText(i, part) => Some(
                self.inspector_state
                    .graphs
                    .expressions
                    .active
                    .get(&i)?
                    .text(part),
            ),
            _ => None,
        }
    }

    pub(super) fn inspector_field_mut(&mut self, action: Action) -> Option<&mut TextField> {
        match action {
            Action::InspectorText(i) => Some(&mut self.inspector_state.fields.get_mut(&i)?.field),
            Action::ExpressionText(i, part) => Some(
                self.inspector_state
                    .graphs
                    .expressions
                    .active
                    .get_mut(&i)?
                    .text_mut(part),
            ),
            _ => None,
        }
    }

    pub(super) fn update_text(&mut self, index: usize) -> Result<(), String> {
        let Some(text) = self
            .inspector_state
            .fields
            .get(&index)
            .filter(|text| !text.field.is_read_only())
        else {
            return Ok(());
        };
        let property = text.property.clone();
        if self
            .inspector_state
            .pending_text
            .as_ref()
            .is_some_and(|(prev, _)| !prev.same_control(&property))
        {
            self.finish_text(true)?;
        }
        let state = &mut self.inspector_state;
        self.inspector.set_basic_control_value(
            &property.target,
            &property.control,
            state.fields[&index].field.text(),
        )?;
        let deadline = Instant::now() + Duration::from_millis(750);
        state.pending_text.get_or_insert((property, deadline)).1 = deadline;
        Ok(())
    }

    pub(super) fn finish_text(&mut self, commit: bool) -> Result<(), String> {
        let Some((property, _)) = self.inspector_state.pending_text.take() else {
            return Ok(());
        };
        if commit {
            self.inspector
                .commit_basic_control(&property.target, &property.control)
        } else {
            self.inspector.set_basic_control_value(
                &property.target,
                &property.control,
                &property.control.value,
            )?;
            if let Some(text) = self
                .inspector_state
                .fields
                .values_mut()
                .find(|t| t.property.same_control(&property))
            {
                text.field = Text::entry(&property.control);
                text.property = property;
            }
            Ok(())
        }
    }
}

pub(crate) const CURVE_HEIGHT: f32 = 148.0;

pub(crate) struct Scrub {
    property: Property,
    axis: usize,
    index: usize,
    origin: f32,
    vertical: bool,
    drag: number::NumberDrag,
    transaction: Option<Box<shrimply_inspector_core::InspectorEditTransaction>>,
    pending: bool,
    last: panko_core::Fraction,
}

pub(crate) fn numeric(kind: ControlKind) -> bool {
    kind.is_vector()
        || matches!(
            kind,
            ControlKind::Number | ControlKind::LayeredNumber | ControlKind::Fraction
        )
}

impl State {
    fn locked(&self, control: &InspectorControl) -> bool {
        control.lock && !self.unlocked.contains(&control.path)
    }
}

impl Scrub {
    pub(super) fn begin(
        editor: &Editor,
        category: usize,
        action: Action,
        origin: Vec2,
    ) -> Option<Self> {
        let (index, axis, vertical) = match action {
            Action::Property(index, axis) => (index, axis, false),
            Action::CurvePoint(index) => (index, 0, true),
            _ => return None,
        };
        let control = editor.inspector_control(category, index)?;
        if !numeric(control.kind) || !control.value_editable() {
            return None;
        }
        let last = number::parse_fraction(&value(control, axis))?;
        Some(Self {
            property: Property {
                target: editor.document.target.clone(),
                control: control.clone(),
            },
            axis,
            index,
            origin: if vertical { -origin.y } else { origin.x },
            vertical,
            drag: number::NumberDrag::begin(last),
            transaction: None,
            pending: false,
            last,
        })
    }

    pub(super) fn capture_pointer(&self) -> bool {
        !self.vertical && self.drag.moved()
    }

    fn update(&mut self, point: Vec2, relative: bool) -> bool {
        let x = if self.vertical { -point.y } else { point.x };
        let moved = if relative {
            self.drag.update_relative(f64::from(x))
        } else {
            self.drag.update_absolute(f64::from(x - self.origin))
        };
        self.pending |= moved;
        moved
    }

    // Preserve every relative delta, but publish only the latest value per
    // frame. A release must flush the final delta even between redraws.
    fn flush(&mut self, editor: &mut Editor) -> Result<(), String> {
        if !std::mem::take(&mut self.pending) {
            return Ok(());
        }
        let control = &self.property.control;
        let mut config = config(control);
        if self.vertical {
            let spec = &control.number;
            config.drag_pixels =
                f64::from(CURVE_HEIGHT) * spec.drag_step / (spec.maximum - spec.minimum);
        }
        let next = self.drag.value(&config);
        if next != self.last {
            let transaction = match &mut self.transaction {
                Some(transaction) => transaction,
                None => self.transaction.insert(Box::new(
                    editor.inspector.begin_control_edit(&self.property.target)?,
                )),
            };
            let locked = editor.inspector_state.locked(control);
            let values = transaction.apply(&editor.inspector, |inspector| {
                self.property.set_number(inspector, self.axis, locked, next)
            })?;
            editor.inspector_state.scrubbing = Some((self.index, values));
            editor.layers.inspector.invalidate();
            self.last = next;
        }
        Ok(())
    }

    pub(super) fn finish(self, editor: &mut Editor, commit: bool) -> Result<(), String> {
        let Some(edit) = self.transaction else {
            return Ok(());
        };
        editor.inspector_state.scrubbing = None;
        let result = if commit {
            edit.finish(&editor.inspector)
        } else {
            edit.cancel(&editor.inspector)
        };
        editor.reload_document();
        result
    }
}

pub(crate) struct EqBandDrag {
    target: shrimply_inspector_core::InspectorTarget,
    modifier_id: uuid::Uuid,
    index: usize,
    band: usize,
    plot: Rect,
    start_q: f32,
    origin_y: f32,
    transaction: Option<Box<shrimply_inspector_core::InspectorEditTransaction>>,
    moved: bool,
}

impl EqBandDrag {
    pub(super) fn begin(
        editor: &Editor,
        category: usize,
        index: usize,
        band: usize,
        plot: Rect,
        origin_y: f32,
    ) -> Option<Self> {
        let control = editor.inspector_control(category, index)?;
        if control.kind != ControlKind::ParametricEq {
            return None;
        }
        let modifier_id = control.target_id?;
        let q_idx = match band {
            0 => 1,
            1 => 4,
            2 => 7,
            3 => 10,
            4 => 13,
            _ => return None,
        };
        let start_q = control
            .components
            .get(q_idx)
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(1.0);
        Some(Self {
            target: editor.document.target.clone(),
            modifier_id,
            index,
            band,
            plot,
            start_q,
            origin_y,
            transaction: None,
            moved: false,
        })
    }

    pub(super) fn update(
        &mut self,
        editor: &mut Editor,
        point: Vec2,
        adjust_q: bool,
    ) -> Result<(), String> {
        let min_log = 20.0_f32.ln();
        let max_log = 20_000.0_f32.ln();
        let tx = ((point.x - self.plot.left()) / self.plot.width().max(1.0)).clamp(0.0, 1.0);
        let freq = (min_log + tx * (max_log - min_log)).exp();
        let ty = ((point.y - self.plot.top()) / self.plot.height().max(1.0)).clamp(0.0, 1.0);
        let gain = 24.0 - ty * 48.0;
        let (freq_opt, gain_opt, q_opt) = if self.band == 0 {
            if adjust_q {
                let q =
                    (self.start_q * 2.0_f32.powf((self.origin_y - point.y) / 40.0)).clamp(0.5, 4.0);
                (None, None, Some(q))
            } else {
                (Some(freq), None, None)
            }
        } else if adjust_q {
            let max_q = if self.band == 1 || self.band == 4 {
                4.0
            } else {
                10.0
            };
            let q =
                (self.start_q * 2.0_f32.powf((self.origin_y - point.y) / 40.0)).clamp(0.3, max_q);
            (None, None, Some(q))
        } else {
            (Some(freq), Some(gain), None)
        };
        let transaction = match &mut self.transaction {
            Some(t) => t,
            None => self
                .transaction
                .insert(Box::new(editor.inspector.begin_control_edit(&self.target)?)),
        };
        let target = &self.target;
        let modifier_id = self.modifier_id;
        let band = self.band;
        let vals = transaction.apply(&editor.inspector, |inspector| {
            inspector.set_parametric_eq_band(
                target,
                modifier_id,
                band,
                shrimply_inspector_core::ParametricEqBandEdit {
                    freq_hz: freq_opt,
                    gain_db: gain_opt,
                    q: q_opt,
                },
                shrimply_inspector_core::InspectorCommit::Deferred,
            )
        })?;
        self.moved = true;
        editor.inspector_state.eq_drag = Some((self.index, self.band, vals));
        editor.layers.inspector.invalidate();
        Ok(())
    }

    pub(super) fn finish(self, editor: &mut Editor, commit: bool) -> Result<(), String> {
        editor.inspector_state.eq_drag = None;
        let Some(edit) = self.transaction else {
            return Ok(());
        };
        let result = if commit && self.moved {
            edit.finish(&editor.inspector)
        } else {
            edit.cancel(&editor.inspector)
        };
        editor.reload_document();
        result
    }
}

pub(crate) struct Edit {
    locked: bool,
    pub action: Action,
    pub field: TextField,
    property: Property,
}

fn is_fraction(control: &InspectorControl) -> bool {
    control.kind == ControlKind::Fraction
        || (control.kind == ControlKind::LayeredNumber
            && control.scalar_storage == shrimply_inspector_core::ScalarStorage::Fraction)
}

pub(crate) fn selected(control: &InspectorControl) -> Option<usize> {
    control
        .values
        .iter()
        .position(|value| value == &control.value)
}

pub(crate) fn value(control: &InspectorControl, axis: usize) -> std::borrow::Cow<'_, str> {
    if control.kind.is_selector() {
        if let Some(i) = selected(control) {
            return shrimply_i18n::text(&control.labels[i]);
        }
        if control.value.is_empty() {
            return shrimply_i18n::text("(None)");
        }
    }
    if control.kind.is_vector() {
        return (&control.components[axis]).into();
    }
    if is_fraction(control) {
        let [n, d] = control.components.as_slice() else {
            panic!("fraction needs exact components")
        };
        return format!("{n}/{d}").into();
    }
    (&control.value).into()
}

pub(crate) fn config(control: &InspectorControl) -> number::NumberConfig {
    let spec = &control.number;
    let (minimum, maximum) = control
        .accepted_range
        .unwrap_or((spec.minimum, spec.maximum));
    number::NumberConfig {
        minimum: number::from_f64(minimum),
        maximum: number::from_f64(maximum),
        drag_step: number::from_f64(spec.drag_step),
        digits: spec.digits.try_into().expect("nonnegative digits"),
        ..number::NumberConfig::new(panko_core::FRACTION_ZERO)
    }
}

pub(super) fn options(
    control: &InspectorControl,
    command: impl Fn(String) -> Command,
) -> Vec<Choice> {
    shrimply_inspector_core::control::choices(control)
        .enumerate()
        .map(|(index, choice)| {
            let selected = choice.value == control.value;
            let icon = control
                .option_icons
                .get(index)
                .filter(|icon| !icon.is_empty())
                .cloned();
            Choice::new(choice.label, command(choice.value))
                .selected(selected)
                .trailing_icon(icon)
        })
        .collect()
}
pub(super) fn audio_options(_path: &std::path::Path, clear: Command) -> Vec<Choice> {
    use shrimply_inspector_core::tts;
    vec![
        Choice::new(shrimply_i18n::text(tts::CLEAR_AUDIO_LABEL), clear),
        #[cfg(not(target_arch = "wasm32"))]
        Choice::new(
            shrimply_i18n::text(tts::REVEAL_AUDIO_LABEL),
            Command::ShowFolder(_path.to_owned()),
        ),
    ]
}
impl Property {
    pub(super) fn choices(self: &Rc<Self>) -> Vec<Choice> {
        options(&self.control, |value| {
            Command::PropertyValue(self.clone(), Some(value))
        })
    }

    fn vector(&self) -> Vec<f64> {
        self.control
            .components
            .iter()
            .map(|s| s.parse().expect("numeric component"))
            .collect()
    }

    pub(super) fn edited_vector(
        &self,
        axis: usize,
        locked: bool,
        next: panko_core::Fraction,
    ) -> Vec<f64> {
        let spec = config(&self.control);
        let next = number::accepted_value(&spec, next);
        let mut components = self.vector();
        if locked {
            let fraction = number::from_f64;
            let accepted = |v| fraction_as_f64(number::accepted_value(&spec, v));
            match components.as_mut_slice() {
                [x, y] => {
                    [*x, *y] = number::locked_pair(
                        axis,
                        next,
                        number::pair_ratio(fraction(*x), fraction(*y)),
                    )
                    .map(accepted)
                }
                [x, y, z] => {
                    [*x, *y, *z] = number::locked_triple(
                        axis,
                        next,
                        number::triple_ratios([*x, *y, *z].map(fraction)),
                    )
                    .map(accepted)
                }
                _ => unreachable!("expected two or three components"),
            }
        } else {
            components[axis] = fraction_as_f64(next);
        }
        components
    }
    pub(super) fn set_number(
        &self,
        inspector: &InspectorController,
        axis: usize,
        locked: bool,
        next: panko_core::Fraction,
    ) -> Result<[panko_core::Fraction; 3], String> {
        let control = &self.control;
        let target = &self.target;
        if is_fraction(control) {
            let spec = config(control);
            let value = number::clamped_value(next, spec.minimum, spec.maximum);
            inspector.set_basic_control_fraction(target, control, value)?;
            Ok([value; 3])
        } else {
            if !control.kind.is_vector() {
                let spec = config(control);
                let next = number::accepted_value(&spec, next);
                inspector.set_basic_control_value(
                    target,
                    control,
                    &number::format_value(&spec, next),
                )?;
                return Ok([next; 3]);
            }
            let components = self.edited_vector(axis, locked, next);
            if *target == shrimply_inspector_core::InspectorTarget::Project
                && control.path == "resolution"
            {
                inspector.stage_project_resolution([components[0], components[1]])?;
            } else {
                inspector.set_basic_control_components(target, control, &components)?;
            }
            let mut result = [next; 3];
            for (slot, value) in result.iter_mut().zip(components) {
                *slot = number::from_f64(value);
            }
            Ok(result)
        }
    }

    pub(super) fn set_value(
        &self,
        inspector: &InspectorController,
        value: &str,
    ) -> Result<(), String> {
        if self.control.kind.is_modifier_menu() {
            if inspector.target() != self.target {
                return Err("The inspector selection has changed".into());
            }
            return inspector.add_control_modifier(&self.target, self.control.kind, value);
        }
        inspector.set_basic_control_value(&self.target, &self.control, value)?;
        inspector.commit_basic_control(&self.target, &self.control)
    }
}

impl Edit {
    pub(super) fn step(&mut self, increase: bool) {
        let control = &self.property.control;
        let Some(value) = number::parse_fraction(self.field.text()) else {
            return;
        };
        let spec = config(control);
        let next = if increase {
            value + spec.drag_step
        } else {
            value - spec.drag_step
        };
        let next = number::clamped_value(next, spec.minimum, spec.maximum);
        let text = if is_fraction(control) {
            next.to_string()
        } else {
            number::format_value(&spec, next)
        };
        self.field.select_all();
        self.field.insert(&text);
        self.field.select_all();
    }

    pub(super) fn commit(self, editor: &mut Editor) -> Result<(), String> {
        let inspector = &editor.inspector;
        let Action::Property(_, axis) = self.action else {
            unreachable!()
        };
        let control = &self.property.control;
        let text = self.field.text();
        if text == value(control, axis) {
            return Ok(());
        }
        let next = number::parse_fraction(text.trim()).ok_or("Enter a finite number")?;
        self.property
            .set_number(inspector, axis, self.locked, next)?;
        inspector.commit_basic_control(&self.property.target, control)?;
        editor.reload_document();
        Ok(())
    }
}

impl App {
    pub(super) fn choose_speech_audio(
        &mut self,
        action: PathAction,
        _file: Option<&std::path::Path>,
    ) {
        #[cfg(target_arch = "wasm32")]
        self.open_path(action);
        #[cfg(not(target_arch = "wasm32"))]
        self.choose_file(
            action,
            nori_sys::FileDialog::new().set_title(shrimply_i18n::text(
                shrimply_inspector_core::tts::AUDIO_PICKER_TITLE,
            )),
            nori_sys::Selection::Open,
            _file,
        );
    }

    pub(super) fn inspector_control(&self, index: usize) -> Option<&InspectorControl> {
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        editor.inspector_control(self.inspector_tab, index)
    }

    pub(super) fn begin_eq_drag(&mut self, index: usize, band: usize, point: Vec2) -> bool {
        let Screen::Editor(editor) = &mut self.screen else {
            return false;
        };
        let Some(&plot) = editor.inspector_state.eq_plots.get(&index) else {
            return false;
        };
        let Some(drag) =
            property::EqBandDrag::begin(editor, self.inspector_tab, index, band, plot, point.y)
        else {
            return false;
        };
        self.ui.gesture = Gesture::EqBand(Box::new(drag));
        true
    }

    pub(super) fn drag_eq_band(&mut self, point: Vec2) -> bool {
        let shift = self.ui.modifiers.shift;
        let (Gesture::EqBand(drag), Screen::Editor(editor)) =
            (&mut self.ui.gesture, &mut self.screen)
        else {
            return false;
        };
        if let Err(error) = drag.update(editor, point, shift) {
            self.finish_eq_band(false);
            self.report(error);
        }
        true
    }

    pub(super) fn finish_eq_band(&mut self, commit: bool) -> bool {
        if !matches!(self.ui.gesture, Gesture::EqBand(_)) {
            return false;
        }
        let Gesture::EqBand(drag) = std::mem::take(&mut self.ui.gesture) else {
            unreachable!()
        };
        self.ui.cancel_controls();
        if let Screen::Editor(editor) = &mut self.screen {
            let res = drag.finish(editor, commit);
            self.report_err(res);
        }
        true
    }

    pub(super) fn reset_eq_band(&mut self, index: usize, band: usize) {
        let tab = self.inspector_tab;
        let res = (|| -> Result<(), String> {
            let editor = self.active_editor()?;
            let control = editor
                .inspector_control(tab, index)
                .ok_or("Parametric EQ is no longer visible")?;
            let modifier_id = control
                .target_id
                .ok_or("Parametric EQ modifier is unavailable")?;
            let target = editor.document.target.clone();
            editor
                .inspector
                .reset_parametric_eq_band(&target, modifier_id, band)
        })();
        self.report_err(res);
    }

    pub(super) fn adjust_eq_band_q(&mut self, index: usize, band: usize, delta_y: f32) -> bool {
        let tab = self.inspector_tab;
        let res = (|| -> Result<(), String> {
            let editor = self.active_editor()?;
            let control = editor
                .inspector_control(tab, index)
                .ok_or("Parametric EQ is no longer visible")?;
            let modifier_id = control
                .target_id
                .ok_or("Parametric EQ modifier is unavailable")?;
            let q_idx = match band {
                0 => 1,
                1 => 4,
                2 => 7,
                3 => 10,
                4 => 13,
                _ => return Ok(()),
            };
            let current = control
                .components
                .get(q_idx)
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(1.0);
            let factor = 2.0_f32.powf((delta_y / 120.0).clamp(-1.0, 1.0) * 0.25);
            let target = editor.document.target.clone();
            editor.inspector.set_parametric_eq_band(
                &target,
                modifier_id,
                band,
                shrimply_inspector_core::ParametricEqBandEdit {
                    q: Some(current * factor),
                    ..Default::default()
                },
                shrimply_inspector_core::InspectorCommit::Coalesced("edit-parametric-eq"),
            )?;
            Ok(())
        })();
        self.report_err(res);
        true
    }

    pub(super) fn scrub_property(&mut self, point: Vec2) -> bool {
        let (Gesture::Scrub { scrub, lock }, Screen::Editor(editor)) =
            (&mut self.ui.gesture, &mut self.screen)
        else {
            return false;
        };
        if editor.document.target != scrub.property.target {
            return self.finish_scrub(false);
        }
        scrub.update(point, lock.is_some())
    }

    pub(super) fn flush_scrub(&mut self) {
        if let (Gesture::Scrub { scrub, .. }, Screen::Editor(editor)) =
            (&mut self.ui.gesture, &mut self.screen)
            && let Err(error) = scrub.flush(editor)
        {
            self.finish_scrub(false);
            self.report(error);
        }
    }

    pub(super) fn finish_scrub(&mut self, commit: bool) -> bool {
        if !self.ui.gesture.is_scrub() {
            return false;
        }
        if commit {
            self.flush_scrub();
        }
        let Gesture::Scrub { scrub, .. } = std::mem::take(&mut self.ui.gesture) else {
            return true;
        };
        if commit && !scrub.drag.moved() {
            return false;
        }
        self.ui.cancel_controls();
        if let Screen::Editor(editor) = &mut self.screen {
            let res = scrub.finish(editor, commit);
            self.report_err(res);
        }
        true
    }

    pub(super) fn focus_inline(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        if matches!(action, Action::Property(..))
            && self.ui.controls.targets().iter().any(|target| {
                target.action == action
                    && target.role == nori_ui::Role::TextInput
                    && !target.disabled
            })
        {
            self.activate(action, event_loop);
        } else {
            self.begin_number_edit(action, false);
        }
    }

    pub(super) fn edit_property(&mut self, index: usize, axis: usize) -> Result<(), String> {
        let tab = self.inspector_tab;
        let editor = self.active_editor()?;
        let property = Property {
            target: editor.document.target.clone(),
            control: editor
                .inspector_control(tab, index)
                .ok_or("The property is no longer visible")?
                .clone(),
        };
        let control = &property.control;
        if control.mask_source.is_some() && control.action.is_none() {
            return Ok(());
        }
        let action = Action::Property(index, axis);
        use shrimply_inspector_core::tts::{self, Binding, Part};
        if control.kind == ControlKind::Action
            && let Some(binding) = control.speech.as_deref()
        {
            if let Binding::Input {
                part: Part::Audio(file),
                ..
            } = binding
            {
                if axis == 1
                    && let Some(path) = file
                {
                    let path = path.clone();
                    self.command_menu(
                        MenuAnchor::Control(action),
                        audio_options(&path, Command::ClearSpeechAudio(Rc::new(property))),
                        Default::default(),
                    );
                    return Ok(());
                }
                let file = file.clone();
                self.choose_speech_audio(
                    PathAction::SpeechAudio(Rc::new(property)),
                    file.as_deref(),
                );
                return Ok(());
            }
            return editor.inspector.apply_speech_control(
                &property.target,
                control,
                tts::Change::Activate,
            );
        }
        match control.kind {
            ControlKind::Action
            | ControlKind::AudioCache
            | ControlKind::VisualCache
            | ControlKind::Analysis => {
                #[cfg(target_arch = "wasm32")]
                if let Some(shrimply_inspector_core::InspectorControlAction::MeasureLoudness {
                    modifier_id,
                }) = control.action
                {
                    let target = property.target.clone();
                    let (snapshot, index) = editor
                        .inspector
                        .prepare_loudness_snapshot(&target, modifier_id)?;
                    let task = editor.media.measure_loudness(snapshot)?;
                    self.file_task(task, move |app, lufs| {
                        app.active_editor()?.inspector.apply_measured_loudness(
                            &target,
                            modifier_id,
                            index,
                            lufs,
                        )
                    });
                    return Ok(());
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(shrimply_inspector_core::InspectorControlAction::SelectPuppet {
                    modifier_id,
                }) = control.action
                {
                    self.choose_file(
                        PathAction::Puppet {
                            target: property.target.clone(),
                            modifier_id,
                        },
                        nori_sys::FileDialog::new()
                            .set_title("Select Inochi2D model")
                            .add_filter("Inochi2D", &["inp", "inx"]),
                        nori_sys::Selection::Open,
                        None,
                    );
                    return Ok(());
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(
                    shrimply_inspector_core::InspectorControlAction::SelectVideoGenerationMedia {
                        model,
                        input,
                    },
                ) = control.action
                {
                    let target = property.target.clone();
                    self.choose_file(
                        PathAction::GenerationMedia {
                            target,
                            model,
                            input,
                        },
                        nori_sys::FileDialog::new().set_title(shrimply_i18n::text("Choose media")),
                        nori_sys::Selection::Open,
                        None,
                    );
                    return Ok(());
                }
                editor.render_prefs.with(|prefs| {
                    editor.inspector.activate_control(
                        &property.target,
                        control,
                        &prefs.compute_server_urls,
                    )
                })?;
            }
            kind if kind.is_modifier_menu() => {
                if axis == 1 {
                    return property.set_value(&editor.inspector, "__paste__");
                }
                let property = Rc::new(property);
                let hint = shrimply_i18n::text(&property.control.tooltip).into_owned();
                self.searchable_menu(action, hint, move |query| {
                    modifier_menu_choices(&property, query)
                });
            }
            _ if !control.value_editable() => return Err("The property is read-only".into()),
            ControlKind::Boolean | ControlKind::LayeredBoolean | ControlKind::BeatDetection => {
                let value = if control.value == "true" {
                    "false"
                } else {
                    "true"
                };
                property.set_value(&self.active_editor()?.inspector, value)?;
            }
            ControlKind::Color | ControlKind::LayeredColor => {
                let property = Rc::new(property);
                let control = &property.control;
                self.ui.dialog = Some(
                    Dialog::single(
                        &control.label,
                        "Apply",
                        Command::PropertyValue(property.clone(), None),
                    )
                    .color(
                        picker::property_color(control),
                        control.with_alpha,
                        false,
                    ),
                );
            }
            kind if kind.is_selector()
                && !control.icons.is_empty()
                && selected(control).is_some() =>
            {
                let value = control
                    .values
                    .get(axis)
                    .ok_or("The option is no longer available")?;
                property.set_value(&self.active_editor()?.inspector, value)?;
            }
            kind if kind.is_selector() => {
                let property = Rc::new(property);
                let choices = property.choices();
                self.present_dropdown(action, choices);
            }
            _ => {
                let mut field = TextField::new(value(control, axis).into_owned());
                field.select_all();
                let editor = self.active_editor()?;
                let locked = editor.inspector_state.locked(control);
                editor.property_edit = Some(Edit {
                    locked,
                    action,
                    property,
                    field,
                });
                self.ui.controls.focus(Some(action));
            }
        }
        Ok(())
    }
}

pub(super) fn modifier_menu_choices(property: &Rc<Property>, query: &str) -> Vec<Choice> {
    shrimply_inspector_core::control::modifier_choices(&property.control, query)
        .map(|(value, label)| {
            Choice::new(
                shrimply_i18n::text(label),
                Command::PropertyValue(property.clone(), Some(value.to_owned())),
            )
        })
        .collect()
}

pub(crate) fn grading_values_from_control(
    control: &InspectorControl,
) -> nori_ui::ColorGradingValues {
    let parsed: Vec<f32> = control
        .components
        .iter()
        .filter_map(|s| s.parse::<f32>().ok())
        .collect();
    if let Ok(arr) = <[f32; 31]>::try_from(parsed) {
        nori_ui::ColorGradingValues::from_array(arr)
    } else {
        nori_ui::ColorGradingValues::default()
    }
}

pub(crate) struct ColorGradingDrag {
    target: shrimply_inspector_core::InspectorTarget,
    modifier_id: uuid::Uuid,
    action: nori_ui::GradingAction,
    values: nori_ui::ColorGradingValues,
    is_slider: bool,
    transaction: Option<Box<shrimply_inspector_core::InspectorEditTransaction>>,
    moved: bool,
}

impl ColorGradingDrag {
    fn apply_deferred(&mut self, editor: &mut Editor) -> Result<(), String> {
        let transaction = match &mut self.transaction {
            Some(t) => t,
            None => self
                .transaction
                .insert(Box::new(editor.inspector.begin_control_edit(&self.target)?)),
        };
        let target = &self.target;
        let modifier_id = self.modifier_id;
        let arr = self.values.to_array();
        let next = transaction.apply(&editor.inspector, |inspector| {
            inspector.set_color_grading(
                target,
                modifier_id,
                &arr,
                shrimply_inspector_core::InspectorCommit::Deferred,
            )
        })?;
        self.values = nori_ui::ColorGradingValues::from_array(next);
        self.moved = true;
        editor.inspector_state.grading_live = Some((self.modifier_id, self.values));
        editor.layers.inspector.invalidate();
        Ok(())
    }

    pub(super) fn finish(self, editor: &mut Editor, commit: bool) -> Result<(), String> {
        editor.inspector_state.grading_live = None;
        if let Some(state) = editor
            .inspector_state
            .grading_states
            .get_mut(&self.modifier_id)
        {
            state.release();
        }
        let Some(edit) = self.transaction else {
            return Ok(());
        };
        let result = if commit && self.moved {
            edit.finish(&editor.inspector)
        } else {
            edit.cancel(&editor.inspector)
        };
        editor.reload_document();
        result
    }
}

impl App {
    pub(super) fn begin_color_grading_drag(
        &mut self,
        index: usize,
        action: nori_ui::GradingAction,
        point: Vec2,
    ) -> bool {
        let shift = self.ui.modifiers.shift;
        let Screen::Editor(editor) = &mut self.screen else {
            return false;
        };
        let Some(control) = editor.inspector_control(self.inspector_tab, index) else {
            return false;
        };
        if control.kind != ControlKind::ColorGrading || !control.value_editable() {
            return false;
        }
        let Some(modifier_id) = control.target_id else {
            return false;
        };
        let mut values = editor
            .inspector_state
            .grading_live
            .filter(|(id, _)| *id == modifier_id)
            .map(|(_, v)| v)
            .unwrap_or_else(|| grading_values_from_control(control));
        let before = values;
        let state = editor
            .inspector_state
            .grading_states
            .entry(modifier_id)
            .or_default();
        let consumed = state.press(&mut values, action, point, shift);
        let is_slider =
            !consumed && matches!(action, nori_ui::GradingAction::Param(p) if p.is_slider());
        if !consumed && !is_slider {
            return false;
        }
        let mut drag = ColorGradingDrag {
            target: editor.document.target.clone(),
            modifier_id,
            action,
            values,
            is_slider,
            transaction: None,
            moved: false,
        };
        if is_slider {
            if let Some(fraction) = self.ui.controls.drag_slider(point, shift, 0.1)
                && state.apply_slider(&mut drag.values, action, fraction)
                && let Err(error) = drag.apply_deferred(editor)
            {
                self.ui.cancel_controls();
                let _ = drag.finish(editor, false);
                self.report(error);
                return true;
            }
        } else if drag.values != before
            && let Err(error) = drag.apply_deferred(editor)
        {
            self.ui.cancel_controls();
            let _ = drag.finish(editor, false);
            self.report(error);
            return true;
        }
        editor.layers.inspector.invalidate();
        self.ui.gesture = Gesture::ColorGrading(Box::new(drag));
        true
    }

    pub(super) fn drag_color_grading(&mut self, point: Vec2) -> bool {
        let shift = self.ui.modifiers.shift;
        let (Gesture::ColorGrading(drag), Screen::Editor(editor)) =
            (&mut self.ui.gesture, &mut self.screen)
        else {
            return false;
        };
        if editor.document.target != drag.target {
            self.finish_color_grading(false);
            return true;
        }
        let state = editor
            .inspector_state
            .grading_states
            .entry(drag.modifier_id)
            .or_default();
        let changed = if drag.is_slider {
            self.ui
                .controls
                .drag_slider(point, shift, 0.1)
                .is_some_and(|fraction| state.apply_slider(&mut drag.values, drag.action, fraction))
        } else {
            let before = drag.values;
            state.drag(&mut drag.values, drag.action, point, shift);
            drag.values != before
        };
        if changed && let Err(error) = drag.apply_deferred(editor) {
            self.finish_color_grading(false);
            self.report(error);
        }
        true
    }

    pub(super) fn finish_color_grading(&mut self, commit: bool) -> bool {
        if !matches!(self.ui.gesture, Gesture::ColorGrading(_)) {
            return false;
        }
        let Gesture::ColorGrading(drag) = std::mem::take(&mut self.ui.gesture) else {
            unreachable!()
        };
        self.ui.cancel_controls();
        if let Screen::Editor(editor) = &mut self.screen
            && let Err(error) = drag.finish(editor, commit)
        {
            self.report(error);
        }
        true
    }

    pub(super) fn activate_color_grading(
        &mut self,
        index: usize,
        action: nori_ui::GradingAction,
    ) -> Result<(), String> {
        let Screen::Editor(editor) = &mut self.screen else {
            return Ok(());
        };
        let Some(control) = editor.inspector_control(self.inspector_tab, index) else {
            return Ok(());
        };
        if control.kind != ControlKind::ColorGrading {
            return Ok(());
        }
        let Some(modifier_id) = control.target_id else {
            return Ok(());
        };
        let editable = control.value_editable();
        if matches!(action, nori_ui::GradingAction::ToggleWhiteBalancePicker) {
            let picking = editor.inspector_state.grading_wb_pick != Some((index, modifier_id));
            editor.inspector_state.grading_wb_pick = picking.then_some((index, modifier_id));
            editor
                .inspector_state
                .grading_states
                .entry(modifier_id)
                .or_default()
                .picking_white_balance = picking;
            editor.layers.inspector.invalidate();
            return Ok(());
        }
        let mut values = grading_values_from_control(control);
        let state = editor
            .inspector_state
            .grading_states
            .entry(modifier_id)
            .or_default();
        let changed = state.activate(&mut values, action);
        if changed && editable {
            let target = editor.document.target.clone();
            let arr = values.to_array();
            editor.inspector.set_color_grading(
                &target,
                modifier_id,
                &arr,
                shrimply_inspector_core::InspectorCommit::Immediate("Color grading"),
            )?;
            editor.reload_document();
        }
        editor.layers.inspector.invalidate();
        Ok(())
    }

    pub(super) fn clear_wb_pick(&mut self) {
        if let Screen::Editor(editor) = &mut self.screen
            && let Some((_, modifier_id)) = editor.inspector_state.grading_wb_pick.take()
        {
            if let Some(state) = editor.inspector_state.grading_states.get_mut(&modifier_id) {
                state.picking_white_balance = false;
            }
            editor.layers.inspector.invalidate();
        }
    }

    pub(super) fn sample_preview_white_balance(
        &mut self,
        preview_rect: Rect,
        position: Vec2,
    ) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (preview_rect, position);
            false
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Screen::Editor(editor) = &mut self.screen else {
                return false;
            };
            let Some((index, modifier_id)) = editor.inspector_state.grading_wb_pick else {
                return false;
            };
            let surface_layout = editor.element_layout(preview_rect);
            let local = position - preview_rect.min;
            if !surface_layout.clip_rect.contains(local)
                || !surface_layout.viewport.content_rect.contains(local)
            {
                return true;
            }
            editor.inspector_state.grading_wb_pick = None;
            if let Some(state) = editor.inspector_state.grading_states.get_mut(&modifier_id) {
                state.picking_white_balance = false;
            }
            editor.layers.inspector.invalidate();

            let Some(frame) = editor.frame.as_ref() else {
                self.ui
                    .toasts
                    .push("No preview frame is available to sample");
                return true;
            };
            let Some(control) = editor.inspector_control(self.inspector_tab, index) else {
                return true;
            };
            if control.kind != ControlKind::ColorGrading
                || control.target_id != Some(modifier_id)
                || !control.value_editable()
            {
                return true;
            }
            let size = [frame.width, frame.height];
            if size.contains(&0) {
                return true;
            }
            let canvas_pt = surface_layout.viewport.screen_point_to_canvas(local);
            let canvas_size = surface_layout.viewport.canvas_size;
            // Copy each pixel once, then repeat edge samples in the 3×3 average.
            let axis = |position: f32, extent: f32, pixels: u32| {
                let last = pixels - 1;
                let u = (position / extent.max(1.0)).clamp(0.0, 1.0);
                let center = ((u * last as f32).round() as u32).min(last);
                let first = center.saturating_sub(1);
                let end = (center + 1).min(last);
                (
                    first..end + 1,
                    [0, (center - first) as usize, (end - first) as usize],
                )
            };
            let (columns, xs) = axis(canvas_pt.x, canvas_size.x, frame.width);
            let (rows, ys) = axis(canvas_pt.y, canvas_size.y, frame.height);
            let width = columns.len();
            let Ok(rgba) = frame.rendered.readback_rgba_region(size, columns, rows) else {
                self.ui.toasts.push("Failed to read preview frame");
                return true;
            };
            let mut sum = [0.0_f32; 3];
            for y in ys {
                for x in xs {
                    let offset = (y * width + x) * 4;
                    for (total, &channel) in sum.iter_mut().zip(&rgba[offset..]) {
                        *total += f32::from(channel) / 255.0;
                    }
                }
            }
            let rgb = sum.map(|value| value / (xs.len() * ys.len()) as f32);
            let mut values = grading_values_from_control(control);
            values.apply_white_balance_sample(rgb);
            let target = editor.document.target.clone();
            let arr = values.to_array();
            if let Err(error) = editor.inspector.set_color_grading(
                &target,
                modifier_id,
                &arr,
                shrimply_inspector_core::InspectorCommit::Immediate("White balance"),
            ) {
                self.report(error);
            } else {
                editor.reload_document();
            }
            true
        }
    }
}
