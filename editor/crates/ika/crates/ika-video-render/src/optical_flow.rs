use crate::{Buffer, Renderer, Submission, device::checked_rgba_bytes};

const MAX_PYRAMID_LEVELS: usize = 8;
const MIN_PYRAMID_EDGE: u32 = 16;

pub struct OpticalFlow {
    pub forward: Buffer,
    pub backward: Buffer,
    pub grid: (u32, u32),
}

impl Renderer {
    pub fn optical_flow(
        &mut self,
        source: Buffer,
        target: Buffer,
        size: (u32, u32),
        submissions: &mut Vec<Submission>,
    ) -> Result<OpticalFlow, String> {
        let length = checked_rgba_bytes(size.0, size.1, "Optical-flow").ok();
        if size.0 < 2 || size.1 < 2 || length != Some(source.len()) || length != Some(target.len()) {
            return Err("Invalid optical-flow endpoint dimensions".into());
        }
        let mut stages = Vec::new();
        let mut resources = vec![source.clone(), target.clone()];
        let mut pyramid = vec![(source, target, size)];
        while pyramid.len() < MAX_PYRAMID_LEVELS {
            let (source, target, size) = pyramid.last().expect("flow pyramid has endpoints");
            let next_size = (size.0.div_ceil(2), size.1.div_ceil(2));
            if next_size.0.min(next_size.1) < MIN_PYRAMID_EDGE {
                break;
            }
            let mut downsample = |input: &Buffer| -> Result<Buffer, String> {
                let count = next_size.0 as usize * next_size.1 as usize;
                let output = self.allocate(count * 4)?;
                let mut args = self.arguments("flow_downsample")?;
                args.set_val("input", input.address())?
                    .set_val("output", output.address())?
                    .set_val("width", size.0)?
                    .set_val("height", size.1)?
                    .set_val("output_width", next_size.0)?
                    .set_val("output_height", next_size.1)?;
                resources.push(output.clone());
                stages.push((args, [count, 1, 1]));
                Ok(output)
            };
            let (src, dst) = (downsample(source)?, downsample(target)?);
            pyramid.push((src, dst, next_size));
        }
        let mut previous: Option<OpticalFlow> = None;
        for (source, target, size) in pyramid.into_iter().rev() {
            let grid_size = panko_geometry::optical_flow_grid_size(size.0, size.1)?;
            let grid = (grid_size.x, grid_size.y);
            let count = grid.0 as usize * grid.1 as usize;
            let mut estimate = |src: &Buffer, dst: &Buffer, prev: Option<&Buffer>| -> Result<Buffer, String> {
                let output = self.allocate(count * size_of::<[f32; 2]>())?;
                let prior = prev.unwrap_or(src);
                let prev_grid = previous.as_ref().map_or((0, 0), |p| p.grid);
                let mut args = self.arguments("estimate_flow")?;
                args.set_val("source", src.address())?
                    .set_val("target", dst.address())?
                    .set_val("previous", prior.address())?
                    .set_val("output", output.address())?
                    .set_val("width", size.0)?
                    .set_val("height", size.1)?
                    .set_val("grid_width", grid.0)?
                    .set_val("grid_height", grid.1)?
                    .set_val("previous_width", prev_grid.0)?
                    .set_val("previous_height", prev_grid.1)?
                    .set_val("has_previous", u8::from(prev.is_some()))?;
                resources.push(output.clone());
                stages.push((args, [count, 1, 1]));
                Ok(output)
            };
            let forward = estimate(&source, &target, previous.as_ref().map(|f| &f.forward))?;
            let backward = estimate(&target, &source, previous.as_ref().map(|f| &f.backward))?;
            previous = Some(OpticalFlow { forward, backward, grid });
        }
        submissions.push(unsafe {
            self.dispatch_batch_extents(stages.iter().map(|(a, e)| (a, *e)), resources)
        }?);
        previous.ok_or_else(|| "Optical-flow pyramid is empty".into())
    }
}
