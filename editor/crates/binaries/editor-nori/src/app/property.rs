use super::*;
use panko_core::fraction_as_f64;
use shrimply_components_core::number;
use shrimply_inspector_core::{ControlKind, InspectorControl, InspectorController};

#[derive(Default)]
pub(crate) struct State {
    pub scroll_top: f32,
    pub scrubbing: Option<(usize, [panko_core::Fraction; 3])>,
    pub focus_regions: Vec<(Rect, shrimply_inspector_core::item::ControlPreviewFocus)>,
    pub focused: Option<Action>,
    pub graphs: graph::Graphs,
    pub families:
        std::collections::HashMap<usize, Vec<shrimply_project_document::project::FontFamily>>,
    pub fields: std::collections::HashMap<usize, Text>,
    pub(super) pending_text: Option<(Rc<Property>, Instant)>,
    pub tree: Vec<shrimply_inspector_core::video::ebi_inspection::Row>,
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
        if !control.value_editable() {
            field = field.read_only();
        }
        field
    }
}

impl Editor {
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
            property.restore(&self.inspector)?;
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

pub(super) struct Scrub {
    property: Property,
    axis: usize,
    index: usize,
    origin: f32,
    drag: number::NumberDrag,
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
        index: usize,
        axis: usize,
        origin: f32,
    ) -> Option<Self> {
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
            origin,
            drag: number::NumberDrag::begin(last),
            pending: false,
            last,
        })
    }

    pub(super) fn moved(&self) -> bool {
        self.drag.moved()
    }

    fn update(&mut self, x: f32, relative: bool) -> bool {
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
        let next = self.drag.value(&config(control));
        if next != self.last {
            let values = self.property.set_number(
                &editor.inspector,
                self.axis,
                editor.inspector_state.locked(control),
                next,
            )?;
            editor.inspector_state.scrubbing = Some((self.index, values));
            editor.layers.inspector.invalidate();
            self.last = next;
        }
        Ok(())
    }
}

pub(crate) struct Edit {
    locked: bool,
    pub action: Action,
    pub field: TextField,
    property: Property,
}

pub(crate) fn selected(control: &InspectorControl) -> Option<usize> {
    control
        .values
        .iter()
        .position(|value| value == &control.value)
}

pub(crate) fn value(control: &InspectorControl, axis: usize) -> std::borrow::Cow<'_, str> {
    if control.kind.is_selector()
        && let Some(i) = selected(control)
    {
        return shrimply_i18n::text(&control.labels[i]);
    }
    if control.kind.is_vector() {
        return (&control.components[axis]).into();
    }
    if control.kind == ControlKind::Fraction {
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

impl Property {
    pub(super) fn choices(self: &Rc<Self>) -> Vec<Choice> {
        shrimply_inspector_ffi::control::choices(&self.control)
            .map(|choice| Choice {
                selected: choice.value == self.control.value,
                ..Choice::new(
                    choice.label,
                    Command::PropertyValue(self.clone(), Some(choice.value)),
                )
            })
            .collect()
    }

    fn vector(&self) -> Vec<f64> {
        self.control
            .components
            .iter()
            .map(|s| s.parse().expect("numeric component"))
            .collect()
    }

    fn finish_number(&self, editor: &mut Editor, commit: bool) -> Result<(), String> {
        if commit {
            editor
                .inspector
                .commit_basic_control(&self.target, &self.control)?;
        } else {
            self.restore(&editor.inspector)?;
        }
        // Read normalized values back once after the whole interaction.
        editor.reload_document();
        editor.layers.inspector.invalidate();
        Ok(())
    }

    fn restore(&self, inspector: &InspectorController) -> Result<(), String> {
        let control = &self.control;
        if control.kind.is_vector() {
            inspector.set_basic_control_components(&self.target, control, &self.vector())
        } else if control.kind == ControlKind::Fraction {
            inspector.set_basic_control_fraction(
                &self.target,
                control,
                number::parse_fraction(&value(control, 0)).expect("valid fraction"),
            )
        } else {
            inspector.set_basic_control_value(&self.target, control, &control.value)
        }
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
        let spec = config(control);
        if control.kind == ControlKind::Fraction {
            let value = number::clamped_value(next, spec.minimum, spec.maximum);
            inspector.set_basic_control_fraction(target, control, value)?;
            Ok([value; 3])
        } else {
            let next = number::accepted_value(&spec, next);
            if !control.kind.is_vector() {
                inspector.set_basic_control_value(
                    target,
                    control,
                    &number::format_value(&spec, next),
                )?;
                return Ok([next; 3]);
            }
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
    pub(super) fn step(&mut self, increase: bool) -> bool {
        let control = &self.property.control;
        let Some(value) = number::parse_fraction(self.field.text()) else {
            return true;
        };
        let spec = config(control);
        let next = if increase {
            value + spec.drag_step
        } else {
            value - spec.drag_step
        };
        let next = number::clamped_value(next, spec.minimum, spec.maximum);
        let text = if control.kind == ControlKind::Fraction {
            next.to_string()
        } else {
            number::format_value(&spec, next)
        };
        self.field.select_all();
        self.field.insert(&text);
        self.field.select_all();
        true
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
        self.property.finish_number(editor, true)
    }
}

impl App {
    pub(super) fn inspector_control(&self, index: usize) -> Option<&InspectorControl> {
        let Screen::Editor(editor) = &self.screen else {
            return None;
        };
        editor.inspector_control(self.inspector_tab, index)
    }

    pub(super) fn scrub_property(&mut self, x: f32) -> bool {
        let (Some(scrub), Screen::Editor(editor)) = (&mut self.ui.scrub, &mut self.screen) else {
            return false;
        };
        if editor.document.target != scrub.property.target {
            editor.inspector_state.scrubbing = None;
            self.ui.scrub = None;
            self.ui.pointer_lock = None;
            self.ui.controls.dispatch(nori_ui::ControlEvent::Cancel);
            return true;
        }
        scrub.update(x, self.ui.pointer_lock.is_some())
    }

    pub(super) fn flush_scrub(&mut self) {
        if let (Some(scrub), Screen::Editor(editor)) = (&mut self.ui.scrub, &mut self.screen)
            && let Err(error) = scrub.flush(editor)
        {
            self.finish_scrub(false);
            self.report(error);
        }
    }

    pub(super) fn finish_scrub(&mut self, commit: bool) -> bool {
        if self.ui.scrub.is_none() {
            return false;
        }
        if commit {
            self.flush_scrub();
        }
        let Some(scrub) = self.ui.scrub.take() else {
            return true;
        };
        self.ui.pointer_lock = None;
        if commit && !scrub.drag.moved() {
            return false;
        }
        self.ui.controls.dispatch(nori_ui::ControlEvent::Cancel);
        if scrub.drag.moved()
            && let Screen::Editor(editor) = &mut self.screen
        {
            editor.inspector_state.scrubbing = None;
            if let Err(error) = scrub.property.finish_number(editor, commit) {
                self.report(error);
            }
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
        let action = Action::Property(index, axis);
        match control.kind {
            ControlKind::Action
            | ControlKind::AudioCache
            | ControlKind::VisualCache
            | ControlKind::Analysis => {
                editor.inspector.activate_control(
                    &property.target,
                    control,
                    &preferences::snapshot(&editor.session.preferences).compute_server_url,
                )?;
            }
            kind if kind.is_modifier_menu() => {
                if axis == 1 {
                    return property.set_value(&editor.inspector, "__paste__");
                }
                let property = Rc::new(property);
                self.searchable_menu(
                    action,
                    dropdown::Search {
                        hint: shrimply_i18n::text(&property.control.tooltip).into_owned(),
                        results: Box::new(move |query| {
                            shrimply_inspector_ffi::control::modifier_choices(
                                &property.control,
                                query,
                            )
                            .map(|(value, label)| {
                                Choice::new(
                                    shrimply_i18n::text(label),
                                    Command::PropertyValue(
                                        property.clone(),
                                        Some(value.to_owned()),
                                    ),
                                )
                            })
                            .collect()
                        }),
                    },
                );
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
                    Dialog::new(
                        &control.label,
                        vec![Choice::new(
                            "Apply",
                            Command::PropertyValue(property.clone(), None),
                        )],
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
