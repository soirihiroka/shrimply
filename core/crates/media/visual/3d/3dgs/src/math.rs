const SH_C0: f32 = 0.282_094_8;

pub(crate) fn point_cloud_log_scale(source_radius: f32, point_count: usize) -> f32 {
    (source_radius / (point_count as f32).sqrt()).ln()
}

pub(crate) fn point_cloud_opacity_logit() -> f32 {
    const OPACITY: f32 = 0.99;
    (OPACITY / (1.0 - OPACITY)).ln()
}

pub(crate) fn point_cloud_sh_dc(color: [f32; 3]) -> [f32; 3] {
    color.map(|channel| (channel - 0.5) / SH_C0)
}

pub(crate) fn point_cloud_rgb(dc: [f32; 3]) -> [f32; 3] {
    dc.map(|v| (0.5 + SH_C0 * v).clamp(0., 1.))
}
