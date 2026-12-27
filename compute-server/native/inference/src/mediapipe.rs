use super::*;

impl Gpu {
    pub fn face_sample(
        &self,
        rgb: &Tensor,
        size: [usize; 2],
        batch: usize,
        region: Option<&Tensor>,
    ) -> Tensor {
        let [width, height] = size;
        assert_eq!(rgb.size(), (width * height * 3 * batch).div_ceil(4));
        assert!(region.is_none_or(|r| r.size() == batch * 7));
        let y = self.alloc(batch * 192 * 192, 3);
        self.dispatch(
            kernel::FACE_SAMPLE,
            kernel::FaceSampleParams {
                dst: self.ptr(&y),
                pixels: self.ptr(rgb),
                region: self.ptr(region.unwrap_or(rgb)),
                count: y.size() as u32,
                width: width as u32,
                height: height as u32,
                has_region: region.is_some() as u32,
            },
            y.rows,
        );
        y
    }

    pub fn face_region(&self, boxes: &Tensor, scores: &Tensor) -> Tensor {
        let batch = scores.size() / (48 * 48);
        assert_eq!(scores.size(), batch * 48 * 48);
        assert_eq!(boxes.size(), scores.size() * 16);
        let region = self.alloc(batch, 7);
        self.dispatch(
            kernel::FACE_REGION,
            kernel::FaceRegionParams {
                dst: self.ptr(&region),
                boxes: self.ptr(boxes),
                scores: self.ptr(scores),
                count: region.size() as u32,
                cols: region.cols as u32,
            },
            batch * 32,
        );
        region
    }

    pub fn bilinear_residual(&self, x: &Tensor, skip: &Tensor, width: usize) -> Tensor {
        assert_eq!(x.cols, skip.cols);
        assert_eq!(x.rows * 4, skip.rows);
        assert!(x.rows.is_multiple_of(width * width));
        let output = self.alloc(skip.rows, skip.cols);
        self.dispatch(
            kernel::BILINEAR_RESIDUAL,
            kernel::BilinearResidualParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                skip: self.ptr(skip),
                count: output.size() as u32,
                cols: output.cols as u32,
                width: width as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }

    pub fn prelu_residual(
        &self,
        x: &Tensor,
        key: &str,
        skip: Option<&Tensor>,
        pool_width: usize,
    ) -> Tensor {
        let weight = self.weight(&format!("{key}.weight"));
        assert_eq!(weight.size(), x.cols);
        if let Some(s) = skip {
            assert!(s.cols <= x.cols);
            assert_eq!(s.rows, x.rows * if pool_width > 0 { 4 } else { 1 });
            assert!(pool_width == 0 || x.rows.is_multiple_of(pool_width));
        }
        let output = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::PRELU_RESIDUAL,
            kernel::PreluResidualParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                weights: self.ptr(weight),
                skip: self.ptr(skip.unwrap_or(x)),
                count: output.size() as u32,
                cols: output.cols as u32,
                skip_cols: skip.map_or(0, Tensor::cols) as u32,
                pool_width: pool_width as u32,
            },
            output.size(),
        );
        output
    }

    pub fn face_expression(&self, points: &Tensor, indices: &Tensor) -> Tensor {
        assert_eq!(points.cols, 478 * 3);
        let y = self.alloc(points.rows * 2, indices.size());
        self.dispatch(
            kernel::FACE_EXPRESSION,
            kernel::FaceExpressionParams {
                dst: self.ptr(&y),
                points: self.ptr(points),
                indices: self.ptr(indices),
                count: y.size() as u32,
                cols: y.cols as u32,
            },
            points.rows * 32,
        );
        y
    }

    pub fn face_pose(
        &self,
        points: &Tensor,
        indices: &Tensor,
        region: &Tensor,
        presence: &Tensor,
    ) -> Tensor {
        let canonical = self.weight("canonical_vertices");
        assert_eq!(canonical.size(), 468 * 3);
        assert_eq!(points.cols, 478 * 3);
        assert_eq!(region.size(), points.rows * 7);
        assert_eq!(presence.size(), points.rows);
        assert!((1..=32).contains(&indices.size()));
        let y = self.alloc(points.rows, 11);
        self.dispatch(
            kernel::FACE_POSE,
            kernel::FacePoseParams {
                dst: self.ptr(&y),
                points: self.ptr(points),
                indices: self.ptr(indices),
                canonical: self.ptr(canonical),
                region: self.ptr(region),
                presence: self.ptr(presence),
                elements: y.size() as u32,
                cols: y.cols as u32,
                count: indices.size() as u32,
                _padding_0: [0; 4],
            },
            points.rows * 32,
        );
        y
    }
}
