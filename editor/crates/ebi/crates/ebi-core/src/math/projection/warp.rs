//! A mapped grid or polyline keeps each pair of projected endpoints together.
//! Changing just the progress never calls the user's function again.
use super::*;

type Pair = [[f64; 2]; 2];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Warp {
    pub(super) progress: f64,
    paths: Arc<[Box<[Pair]>]>,
    pub(super) width: Fraction,
    pub(super) paint: Paint,
}

impl Warp {
    pub fn sample(
        axes: [Axis; 2],
        a: Args<'_>,
        mut map: impl FnMut([f64; 2]) -> Result<[f64; 2], String>,
    ) -> Result<Vec<Vec<f64>>, String> {
        let steps = a.usize_in("samples", 1, MAX_POINTS - 1, 32)?;
        let mut rows = Vec::new();
        let mut segment = |line: usize, from: [f64; 2], to: [f64; 2], first: bool| {
            if rows.len() + steps + usize::from(first) > MAX_POINTS {
                return Err(format!(
                    "deformation exceeds {MAX_POINTS} points; reduce samples or grid ticks"
                ));
            }
            let start = DVec2::from_array(from);
            let end = DVec2::from_array(to);
            for i in usize::from(!first)..=steps {
                let [x, y] = start.lerp(end, i as f64 / steps as f64).to_array();
                let [u, v] = map([x, y])?;
                rows.push(vec![line as f64, x, y, u, v]);
            }
            Ok(())
        };
        if let Some(points) = a.opt("points") {
            let points = read_points::<2>(points, Unit::Number)?;
            if points.len() < 2 {
                return Err("deform_path requires at least two points".into());
            }
            for (i, edge) in points.windows(2).enumerate() {
                segment(0, edge[0], edge[1], i == 0)?;
            }
            if a.bool_or("closed", false)? && points.first() != points.last() {
                segment(0, points[points.len() - 1], points[0], false)?;
            }
        } else {
            let mut line = 0;
            for axis in 0..2 {
                let [lo, hi] = axes[1 - axis].domain.ends;
                for tick in axes[axis].ticks()? {
                    let point = |v| if axis == 0 { [tick, v] } else { [v, tick] };
                    segment(line, point(lo), point(hi), true)?;
                    line += 1;
                }
            }
        }
        Ok(rows)
    }

    pub fn new(
        rows: &[Vec<f64>],
        project: impl Fn([f64; 2]) -> Result<[f64; 2], String>,
        progress: f64,
        width: Fraction,
        paint: Paint,
        limit: usize,
    ) -> Result<Self, String> {
        if rows.is_empty() || rows.len() > MAX_POINTS || rows.iter().any(|row| row.len() != 5) {
            return Err("deformation requires a nonempty, bounded grid or path".into());
        }
        let paths = rows
            .chunk_by(|a, b| a[0] == b[0])
            .map(|line| {
                line.iter()
                    .map(|row| Ok([project([row[1], row[2]])?, project([row[3], row[4]])?]))
                    .collect::<Result<Box<[_]>, String>>()
            })
            .collect::<Result<Arc<[_]>, _>>()?;
        check_elements(paths.len(), limit)?;
        Ok(Self {
            paths,
            progress,
            width,
            paint,
        })
    }

    pub(super) fn children(&self, root: &Element) -> Vector<Element> {
        self.paths
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let points = path
                    .iter()
                    .map(|[a, b]| {
                        point(
                            DVec2::from_array(*a)
                                .lerp(DVec2::from_array(*b), self.progress)
                                .to_array(),
                        )
                    })
                    .collect();
                polyline(root, i, points, self.width, self.paint.clone())
            })
            .collect()
    }

    pub(super) fn source_bytes(&self) -> usize {
        size_of_val(self.paths.as_ref())
            + self
                .paths
                .iter()
                .map(|path| size_of_val(path.as_ref()))
                .sum::<usize>()
    }
}
