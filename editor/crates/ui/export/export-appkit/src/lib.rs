#![cfg(target_os = "macos")]

use objc2::{DefinedClass, MainThreadOnly, define_class, rc::Retained, sel};
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSPopUpButton, NSSwitch, NSTextField, NSView,
    NSWindow,
};
use objc2_foundation::{NSNumber, NSNumberFormatter, NSObject, NSObjectProtocol, NSSize, NSString};
use serde_json::{Value, json};
use shrimply_components_appkit::export_dialog::{
    self, ROW_HEIGHT, WIDTH, add_choices, popup_row, switch_row, text_row,
};
use shrimply_export_core::{media::Request, video::settings};
use shrimply_project_document::Project;
use std::cell::{OnceCell, RefCell};

enum Control {
    Choice(Retained<NSPopUpButton>),
    Number(Retained<NSTextField>, Retained<NSNumberFormatter>),
    Toggle(Retained<NSSwitch>),
}

struct DialogIvars {
    sheet: Retained<NSWindow>,
    project: Project,
    controls: OnceCell<Vec<(Retained<NSView>, Control)>>,
    schema: RefCell<Value>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DialogIvars]
    struct Dialog;

    unsafe impl NSObjectProtocol for Dialog {}

    impl Dialog {
        #[unsafe(method(exportFieldChanged:))]
        fn changed(&self, _sender: &NSObject) {
            let values = self.values();
            self.apply(settings::schema_for(
                &self.ivars().project, shrimply_export_metal::settings_backend(), Some(&values),
            ));
        }
    }
);

impl Dialog {
    fn values(&self) -> Value {
        let schema = self.ivars().schema.borrow();
        let mut values = schema["values"].clone();
        for ((_, control), field) in self
            .ivars()
            .controls
            .get()
            .expect("installed controls")
            .iter()
            .zip(schema["fields"].as_array().expect("export fields"))
        {
            if field["visible"] != true || field["enabled"] != true {
                continue;
            }
            let id = field["id"].as_str().expect("field id");
            match control {
                Control::Choice(control) => {
                    if let Some(choice) = field["choices"]
                        .as_array()
                        .expect("choices")
                        .get(control.indexOfSelectedItem() as usize)
                    {
                        values[id] = choice["value"].clone();
                    }
                }
                Control::Number(control, _) => {
                    values[id] = json!(control.integerValue());
                }
                Control::Toggle(control) => {
                    values[id] = json!(control.state() == NSControlStateValueOn)
                }
            }
        }
        values
    }

    fn apply(&self, schema: Value) {
        let mut row_index = 0;
        for ((row, control), field) in self
            .ivars()
            .controls
            .get()
            .expect("installed controls")
            .iter()
            .zip(schema["fields"].as_array().expect("export fields"))
            .rev()
        {
            let visible = field["visible"] == true;
            row.setHidden(!visible);
            if !visible {
                continue;
            }
            let mut frame = row.frame();
            frame.origin.y = 60.0 + f64::from(row_index) * ROW_HEIGHT;
            row.setFrame(frame);
            row_index += 1;
            let enabled = field["enabled"] == true;
            match control {
                Control::Choice(control) => {
                    control.setEnabled(enabled);
                    let choices = field["choices"].as_array().expect("choices");
                    control.removeAllItems();
                    let labels: Vec<_> = choices
                        .iter()
                        .map(|choice| choice["label"].as_str().expect("label"))
                        .collect();
                    add_choices(control, &labels);
                    let value = field["value"]
                        .as_str()
                        .map_or_else(|| field["value"].to_string(), str::to_owned);
                    if let Some(index) = choices.iter().position(|choice| choice["value"] == value)
                    {
                        control.selectItemAtIndex(index as isize);
                    }
                }
                Control::Number(control, formatter) => {
                    control.setEnabled(enabled);
                    let range = field["range"].as_array().expect("export range");
                    formatter.setMinimum(Some(&NSNumber::numberWithUnsignedLongLong(
                        range[0].as_u64().expect("minimum"),
                    )));
                    formatter.setMaximum(Some(&NSNumber::numberWithUnsignedLongLong(
                        range[1].as_u64().expect("maximum"),
                    )));
                    control
                        .setIntegerValue(field["value"].as_i64().expect("export number") as isize);
                    row.setToolTip(
                        field["subtitle"]
                            .as_str()
                            .map(NSString::from_str)
                            .as_deref(),
                    );
                }
                Control::Toggle(control) => {
                    control.setEnabled(enabled);
                    control.setState(if field["value"] == true {
                        NSControlStateValueOn
                    } else {
                        NSControlStateValueOff
                    });
                }
            }
        }
        self.ivars()
            .sheet
            .setContentSize(NSSize::new(WIDTH, 75.0 + f64::from(row_index) * ROW_HEIGHT));
        self.ivars().schema.replace(schema);
    }
}

pub fn choose_settings(
    parent: &NSWindow,
    project: &Project,
    selected_audio: bool,
) -> Result<Option<Request>, String> {
    let mtm = parent.mtm();
    let encoders = shrimply_export_metal::settings_backend();
    let initial = selected_audio.then(|| json!({"kind":"audio"}));
    let schema = settings::schema_for(project, encoders, initial.as_ref());
    let sheet = export_dialog::new(
        schema["title"].as_str().expect("export title"),
        schema["cancel_label"].as_str().expect("cancel label"),
        schema["submit_label"].as_str().expect("submit label"),
        mtm,
    );
    let dialog = Dialog::alloc(mtm).set_ivars(DialogIvars {
        sheet: sheet.clone(),
        project: project.clone(),
        controls: OnceCell::new(),
        schema: RefCell::new(Value::Null),
    });
    let dialog: Retained<Dialog> = unsafe { objc2::msg_send![super(dialog), init] };
    let content = sheet.contentView().expect("export dialog content");
    let mut controls = Vec::new();
    for field in schema["fields"].as_array().expect("export fields") {
        let label = field["label"].as_str().expect("export field label");
        let (row, control) = match field["widget"].as_str().expect("export widget") {
            "choice" => {
                let (row, popup) = popup_row(label, &[], 0, mtm);
                unsafe {
                    popup.setTarget(Some(&*dialog));
                    popup.setAction(Some(sel!(exportFieldChanged:)));
                }
                (row, Control::Choice(popup))
            }
            "number" => {
                let (row, field) = text_row(label, "", 0, mtm);
                let formatter = NSNumberFormatter::new();
                formatter.setAllowsFloats(false);
                field.setFormatter(Some(&formatter));
                unsafe {
                    field.setTarget(Some(&*dialog));
                    field.setAction(Some(sel!(exportFieldChanged:)));
                }
                if let Some(cell) = field.cell() {
                    cell.setSendsActionOnEndEditing(true);
                }
                (row, Control::Number(field, formatter))
            }
            "toggle" => {
                let (row, toggle) = switch_row(label, 0, mtm);
                unsafe {
                    toggle.setTarget(Some(&*dialog));
                    toggle.setAction(Some(sel!(exportFieldChanged:)));
                }
                (row, Control::Toggle(toggle))
            }
            _ => unreachable!("export control"),
        };
        content.addSubview(&row);
        controls.push((row, control));
    }
    assert!(dialog.ivars().controls.set(controls).is_ok());
    dialog.apply(schema);
    if !export_dialog::run(parent, &sheet) {
        return Ok(None);
    }
    Request::parse(project, &dialog.values(), encoders).map(Some)
}
