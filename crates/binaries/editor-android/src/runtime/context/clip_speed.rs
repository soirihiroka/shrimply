use panko_core::{Fraction, fraction_as_f64};
use serde_json::{Value, json};
use shrimply_components_core::number::{self, NumberConfig, NumberDrag};
use shrimply_components_core::presentation::number_input_field;
use shrimply_timeline_nori::scene::{ClipSpeedAdjustment, Scene};

pub(super) struct ClipSpeedDraft {
    adjustment: ClipSpeedAdjustment,
    config: NumberConfig,
    value: Fraction,
    initial: Option<Fraction>,
    drag: Option<Drag>,
    valid: bool,
}

struct Drag {
    number: NumberDrag,
    x: f64,
    y: f64,
    touch: bool,
}

impl ClipSpeedDraft {
    pub(super) fn new(adjustment: ClipSpeedAdjustment) -> Self {
        let value = number::from_f64(adjustment.percentage);
        Self {
            adjustment,
            config: NumberConfig {
                minimum: number::from_f64(ClipSpeedAdjustment::MINIMUM),
                maximum: number::from_f64(ClipSpeedAdjustment::MAXIMUM),
                drag_step: number::from_f64(ClipSpeedAdjustment::STEP),
                digits: ClipSpeedAdjustment::DIGITS,
                ..NumberConfig::new(value)
            },
            value,
            initial: None,
            drag: None,
            valid: true,
        }
    }

    pub(super) fn control(&self) -> Value {
        json!({
            "label": "",
            "editable": true,
            "command": {"op": "context_speed_number"},
            "interaction_active": self.initial.is_some(),
            "fields": [number_input_field(&self.config, self.value, ClipSpeedAdjustment::UNIT)]
        })
    }

    pub(super) fn apply(&self, scene: &mut Scene) -> Result<(), String> {
        if !self.valid {
            return Err("Enter a valid speed percentage".into());
        }
        scene.apply_clip_speed(&self.adjustment, fraction_as_f64(self.value))
    }

    pub(super) fn input(&mut self, request: &Value) -> Result<Value, String> {
        let event = request["event"]
            .as_str()
            .ok_or("Number input event is required")?;
        let point = || {
            request["x"]
                .as_f64()
                .zip(request["y"].as_f64())
                .ok_or("Number input position is required")
        };
        let mut capture = false;
        match event {
            "begin" => {
                let (x, y) = point()?;
                self.initial = Some(self.value);
                self.drag = Some(Drag {
                    number: NumberDrag::begin(self.value),
                    x,
                    y,
                    touch: request["touch"] == true,
                });
                self.valid = true;
            }
            "edit" => {
                self.initial.get_or_insert(self.value);
                self.drag = None;
            }
            "move" | "end" => {
                if let Some(drag) = &mut self.drag {
                    let (x, y) = point()?;
                    let offset = x - drag.x;
                    let vertical = (y - drag.y).abs();
                    if request["contacts"].as_u64().is_some_and(|count| count > 1)
                        || (drag.touch
                            && !drag.number.moved()
                            && vertical > offset.abs()
                            && vertical >= number::DRAG_THRESHOLD_PIXELS)
                    {
                        self.cancel();
                    } else {
                        capture = drag.number.update_absolute(offset);
                        if capture {
                            self.value = drag.number.value(&self.config);
                        }
                        if event == "end" {
                            self.drag = None;
                            if capture {
                                self.initial = None;
                            }
                        }
                    }
                }
            }
            "text" | "commit" => {
                if self.initial.is_some() && self.drag.is_none() {
                    let text = request["text"]
                        .as_str()
                        .ok_or("Number input text is required")?;
                    let value = number::parse_fraction(text.trim());
                    self.valid = value.is_some();
                    if let Some(value) = value {
                        self.value = number::accepted_value(&self.config, value);
                        if event == "commit" {
                            self.initial = None;
                        }
                    }
                }
            }
            "cancel" | "release" => self.cancel(),
            _ => return Err("Unknown number input event".into()),
        }
        Ok(json!({
            "number": self.control(),
            "capture": capture,
            "editing_axis": (self.initial.is_some() && self.drag.is_none()).then_some(0),
            "validation_message": if event == "commit" && !self.valid { "Enter a valid speed percentage" } else { "" },
        }))
    }

    fn cancel(&mut self) {
        if let Some(initial) = self.initial.take() {
            self.value = initial;
        }
        self.drag = None;
        self.valid = true;
    }
}
