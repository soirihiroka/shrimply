use panko_core::Fraction;
use shrimply_project_types::{
    COMMON_FRAME_RATES, CanvasSize, DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS, MAX_CANVAS_DIMENSION,
    MIN_CANVAS_DIMENSION, PROJECT_PRESETS, validate_video_settings,
};

const CUSTOM_PRESET_INDEX: usize = PROJECT_PRESETS.len();

pub const SETTINGS_TITLE: &str = "Change Project Settings?";
pub const SETTINGS_WARNING: &str = "Changing the frame rate or resolution can affect timing, visual layout, and rendered output. Existing media and effects may no longer match the project.";
pub const SETTINGS_APPLY: &str = "Apply";
pub const SETTINGS_DISCARD: &str = "Discard";
pub const SETTINGS_CANCEL: &str = "Cancel";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProjectSettings {
    pub original: Option<(CanvasSize, Fraction)>,
    pub preset: usize,
    pub width: u32,
    pub height: u32,
    pub frame_rate: usize,
    pub custom_frame_rate: Option<Fraction>,
}

impl Default for ProjectSettings {
    fn default() -> Self {
        let mut settings = Self::from_values(DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS);
        settings.original = None;
        settings
    }
}

fn clamp_dimension(value: u32) -> u32 {
    value.clamp(MIN_CANVAS_DIMENSION, MAX_CANVAS_DIMENSION)
}

fn common_rate_index(fps: Fraction) -> Option<usize> {
    COMMON_FRAME_RATES.iter().position(|rate| rate.value == fps)
}

impl ProjectSettings {
    pub fn from_values(canvas_size: CanvasSize, frame_rate: Fraction) -> Self {
        let preset = PROJECT_PRESETS
            .iter()
            .position(|preset| preset.canvas_size == canvas_size && preset.fps == frame_rate)
            .unwrap_or(CUSTOM_PRESET_INDEX);
        let common = common_rate_index(frame_rate);
        Self {
            original: Some((canvas_size, frame_rate)),
            preset,
            width: clamp_dimension(canvas_size.width),
            height: clamp_dimension(canvas_size.height),
            frame_rate: common.unwrap_or(COMMON_FRAME_RATES.len()),
            custom_frame_rate: common.is_none().then_some(frame_rate),
        }
    }

    pub fn select_preset(&mut self, index: usize) {
        let Some(preset) = PROJECT_PRESETS.get(index) else {
            self.preset = CUSTOM_PRESET_INDEX;
            return;
        };
        self.preset = index;
        self.width = preset.canvas_size.width;
        self.height = preset.canvas_size.height;
        self.frame_rate =
            common_rate_index(preset.fps).expect("project preset frame rate must be listed");
        self.custom_frame_rate = None;
    }

    pub fn set_width(&mut self, width: u32) {
        self.width = clamp_dimension(width);
        self.preset = CUSTOM_PRESET_INDEX;
    }

    pub fn set_height(&mut self, height: u32) {
        self.height = clamp_dimension(height);
        self.preset = CUSTOM_PRESET_INDEX;
    }

    pub fn set_frame_rate(&mut self, index: usize) {
        assert!(
            index < COMMON_FRAME_RATES.len(),
            "frame rate index out of range"
        );
        self.frame_rate = index;
        self.custom_frame_rate = None;
        self.preset = CUSTOM_PRESET_INDEX;
    }

    pub fn settings(self) -> Option<(CanvasSize, Fraction)> {
        Some((
            CanvasSize {
                width: self.width,
                height: self.height,
            },
            self.custom_frame_rate.or_else(|| {
                COMMON_FRAME_RATES
                    .get(self.frame_rate)
                    .map(|rate| rate.value)
            })?,
        ))
    }

    pub fn changed(self) -> bool {
        self.original
            .is_some_and(|original| self.settings() != Some(original))
    }

    pub fn discard(&mut self) {
        if let Some((canvas, fps)) = self.original {
            *self = Self::from_values(canvas, fps);
        }
    }

    pub fn stage_dimensions(&mut self, width: u32, height: u32) -> Result<(), String> {
        let fps = self
            .settings()
            .expect("project settings include frame rate")
            .1;
        validate_video_settings(CanvasSize { width, height }, fps)?;
        self.set_width(width);
        self.set_height(height);
        Ok(())
    }

    pub fn stage_frame_rate(&mut self, fps: Fraction) -> Result<(), String> {
        let canvas = self
            .settings()
            .expect("project settings include frame rate")
            .0;
        validate_video_settings(canvas, fps)?;
        if let Some(index) = common_rate_index(fps) {
            self.set_frame_rate(index);
        } else {
            self.frame_rate = COMMON_FRAME_RATES.len();
            self.custom_frame_rate = Some(fps);
            self.preset = CUSTOM_PRESET_INDEX;
        }
        Ok(())
    }
}
