//! Ebi color adapters for Panko's conversion matrices and ramps.
pub use panko::perceptual::*;
mod operations;
mod spaces;
pub use operations::Op;
pub use spaces::Space;

pub fn from_rgba(color: [f32; 4]) -> Result<crate::Color, String> {
    validate_rgba(color)?;
    let mut channels = [crate::Fraction::from(0); 4];
    for (out, channel) in channels.iter_mut().zip(color) {
        *out = super::functions::approximate(f64::from(channel))?;
    }
    Ok(channels.into())
}

/// Packed linear RGB multiplies material color in both Ika render paths.
pub fn instance_tints(colors: &[crate::Color]) -> Result<Vec<u32>, String> {
    colors
        .iter()
        .map(|c| Ok(pack_linear_rgba8(c.srgba()?) & 0x00ff_ffff))
        .collect()
}
pub fn pack_linear_rgba8(srgba: [f32; 4]) -> u32 {
    panko::Color::from(srgba).to_linear().to_rgba_u32()
}
