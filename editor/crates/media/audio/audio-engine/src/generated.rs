//! Browser speech stays in memory until the editor persists the project’s media.
use crate::project::{Asset, Time};

pub struct GeneratedAudio {
    file: Asset,
    pub duration: Time,
}

impl GeneratedAudio {
    pub fn from_wav(filename: &str, wav: Vec<u8>) -> Result<Self, String> {
        let audio = hound::WavReader::new(&wav[..]).map_err(|e| e.to_string())?;
        let rate = audio.spec().sample_rate;
        if rate == 0 || audio.duration() == 0 {
            return Err("Generated file has no valid audio".into());
        }
        let duration = Time::from_fraction(audio.duration().into(), rate.into());
        let file = Asset::from_bytes(format!("{filename}-{}.wav", uuid::Uuid::new_v4()), wav);
        Ok(Self { file, duration })
    }

    pub fn asset(&self) -> Asset {
        self.file.clone()
    }
}
