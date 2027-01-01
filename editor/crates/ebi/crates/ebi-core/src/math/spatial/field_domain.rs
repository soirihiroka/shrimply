//! The checker and evaluator share one table of geometry field sockets.
//! Resolve against the input component, before selection or topology changes.
use super::{ArgMap, Args, Op, Value, context, elements, geometry_domain, named, topology};

enum Rule {
    Fixed(&'static str),
    Override(&'static str, &'static str),
    Context,
    Native,
    Element,
    Column,
    CurveSelection,
    Target,
}

impl Op {
    pub fn voxel_fields(self) -> bool {
        matches!(
            self,
            Self::GridField
                | Self::GridPointsInfo
                | Self::GridDeactivate
                | Self::Curl
                | Self::Divergence
                | Self::Advect
        )
    }

    pub fn field_source(self) -> &'static str {
        if self.voxel_fields() {
            "volume"
        } else {
            "geometry"
        }
    }

    pub fn active_rows(self) -> bool {
        matches!(
            self,
            Self::GridField | Self::GridPointsInfo | Self::GridDeactivate
        )
    }

    fn field_rule(self, socket: &str) -> Option<Rule> {
        use Op::*;
        use Rule::*;
        Some(match (self, socket) {
            (GridField, "values" | "fields" | "selection")
            | (GridPointsInfo | GridDeactivate, "selection")
            | (Curl | Divergence, "vectors")
            | (Advect, "velocities") => Fixed("voxel"),
            (Store, "values" | "selection")
            | (EvaluateDomain, "values")
            | (Blur, "values" | "selection" | "weights")
            | (Statistics, "values" | "selection")
            | (FieldStatistics | Accumulate, "values" | "groups")
            | (Gather | EvaluateAtIndex, "indices" | "values" | "fields")
            | (FieldToList, "fields")
            | (Raycast | NearestSurface | UvSample, "values")
            | (Nearest, "queries" | "groups" | "sample_groups")
            | (MeshPoints, "positions" | "radius" | "selection")
            | (Rasterize, "values" | "vectors" | "velocities") => Context,
            (SetPosition, "positions" | "offsets" | "selection")
            | (SetId, "ids" | "selection")
            | (SetCurveRadius | CloudRadius, "radii" | "selection")
            | (SetCurveTilt, "tilts" | "selection")
            | (Density | SdfPoints, "radius") => Native,

            (DuplicateElements, "amount") | (SortElements, "weights" | "groups") => Element,
            (
                CaptureAttribute | DuplicateElements | SortElements | DeleteGeometry
                | SeparateGeometry,
                _,
            ) => match socket {
                "selection" if self != CaptureAttribute => Element,
                "selection" | "ids" | "fields" | "point_fields" | "edge_fields" | "face_fields"
                | "corner_fields" => Column,
                "point_ids" | "colors" => Fixed("point"),
                "cyclic" => Fixed("curve"),
                "radii" | "tilts" => Native,
                _ => return None,
            },
            (Distribute, "selection") => Override("selection_domain", "corner"),
            (Distribute, "density" | "density_factors") => Override("density_domain", "corner"),
            (ScaleElements, "selection" | "scale" | "centers" | "axes") => {
                Override("domain", "face")
            }
            (EdgeCurvesInfo, "selection") => CurveSelection,
            (UvSample, "source_uvs" | "uvs") => Override("uv_domain", "corner"),
            (Proximity, "groups") => Target,
            (NearestSurface, "groups") | (CornersOfFace, "indices" | "sort_indices") => {
                Fixed("face")
            }
            (Paths, "costs")
            | (CornersOfEdge, "indices" | "sort_indices")
            | (EdgesOfVertex, "weights") => Fixed("edge"),
            (EdgesOfCorner | FaceOfCorner | VertexOfCorner, "indices")
            | (OffsetCornerInFace, "indices" | "offsets")
            | (CornersOfEdge | CornersOfFace | CornersOfVertex, "weights") => Fixed("corner"),

            (LandscapeSample, "offsets")
            | (Vertices, "selection")
            | (Paths, "ends")
            | (Follow | PathSelection, "starts" | "next")
            | (CornersOfVertex | EdgesOfVertex, "indices" | "sort_indices")
            | (EdgeCurvesInfo, "point_fields")
            | (Raycast, "points" | "directions" | "lengths")
            | (NearestSurface | Proximity, "points" | "sample_groups")
            | (PointsToCurvesInfo, "groups" | "weights")
            | (CurveOfPoint, "indices")
            | (OffsetPoint, "indices" | "offsets")
            | (PointsOfCurve, "weights")
            | (DivideCurves, "edge_cuts")
            | (SampleCurves, "factors" | "distances" | "curve_indices")
            | (
                PickInfo | PickStrandInfo,
                "indices" | "selection" | "fields" | "normals" | "scales" | "rotations"
                | "matrices" | "colors",
            ) => Fixed("point"),

            (SetCyclic, "selection")
            | (EndpointSelection | CurvesInfo, "start_size" | "end_size")
            | (PointsOfCurve, "indices" | "sort_indices")
            | (CurveToPoints | ResampleCurves, "counts" | "lengths")
            | (ResampleCurves | TrimCurves | DivideCurves | ReverseCurves, "selection")
            | (TrimCurves, "starts" | "ends" | "start_distances" | "end_distances")
            | (SetCyclic | CurveTopology | OffsetPoint | CurvesInfo, "cyclic") => Fixed("curve"),
            (
                CurveToPoints | SampleCurves | ResampleCurves | TrimCurves | DivideCurves
                | ReverseCurves,
                _,
            ) => match socket {
                "curve_fields" | "cyclic" => Fixed("curve"),
                "point_fields" | "radii" | "tilts" => Fixed("point"),
                _ => return None,
            },

            (InstancePoints, "positions" | "radii" | "fields" | "selection")
            | (SetInstances, "matrices" | "colors" | "selection")
            | (RandomInstances, "selection")
            | (
                EditInstances | TranslateInstances | RotateInstances | ScaleInstances,
                "selection" | "local",
            )
            | (EditInstances | TranslateInstances, "translations")
            | (EditInstances | RotateInstances, "rotations")
            | (EditInstances | ScaleInstances, "scales")
            | (RotateInstances, "pivots")
            | (ScaleInstances, "centers")
            | (EditInstances, "colors") => Fixed("instance"),
            _ => return None,
        })
    }

    pub fn accepts_field(self, socket: &str) -> bool {
        self.field_rule(socket).is_some()
    }

    /// Capture's selection is evaluated on the newly supplied record's domain.
    /// Its socket name is sufficient, even when its values depend on selection.
    pub fn domain_socket<'a>(
        self,
        socket: &'a str,
        mut supplied: impl Iterator<Item = &'a str>,
    ) -> &'a str {
        if self == Self::CaptureAttribute && socket == "selection" {
            supplied
                .find(|key| key.ends_with("fields"))
                .unwrap_or(socket)
        } else {
            socket
        }
    }

    /// Only skip rows the consumer discards. Blur still needs neighboring
    /// values and scatter can adapt density and selection from different domains.
    pub fn masks_field(self, socket: &str) -> bool {
        use Op::*;
        if socket == "selection" || !self.accepts_field(socket) {
            return false;
        }
        match self {
            GridField => true,
            CaptureAttribute => socket.ends_with("fields"),
            DuplicateElements => socket == "amount",
            SortElements => matches!(socket, "weights" | "groups"),
            Blur => socket == "weights",
            ResampleCurves => matches!(socket, "counts" | "lengths"),
            TrimCurves => matches!(
                socket,
                "starts" | "ends" | "start_distances" | "end_distances"
            ),
            Store | Statistics | SetPosition | SetId | SetCurveRadius | SetCurveTilt
            | SetCyclic | CloudRadius | MeshPoints | ScaleElements | InstancePoints | PickInfo
            | PickStrandInfo | SetInstances | EditInstances | TranslateInstances
            | RotateInstances | ScaleInstances => true,
            _ => false,
        }
    }

    /// Keep the full row indices, including gaps. A missing or true selection
    /// needs no mask allocation.
    pub fn row_mask(
        selection: Option<&Value>,
        active: Option<&Value>,
        n: usize,
    ) -> Result<Option<Vec<bool>>, String> {
        let mut mask: Option<Vec<bool>> = None;
        for column in [active, selection].into_iter().flatten() {
            if matches!(column, Value::None | Value::Bool(true)) {
                continue;
            }
            let args = ArgMap::from_iter([("selection".to_owned(), column.clone())]);
            let flags = topology::mask(Args::new(&args), n)?;
            if let Some(ref mut rows) = mask {
                for (row, enabled) in rows.iter_mut().zip(flags) {
                    *row &= enabled;
                }
            } else {
                mask = Some(flags)
            }
        }
        Ok(mask)
    }

    /// Retained fields only depend on the geometry and the socket's domain selectors.
    pub fn field_dependency(self, socket: &str, key: &str) -> bool {
        if self.voxel_fields() {
            return key == "volume"
                || self == Self::GridField
                    && matches!(key, "origin" | "spacing" | "size" | "basis");
        }
        if key == "geometry" {
            return true;
        }
        match self.field_rule(socket) {
            Some(Rule::Override(name, _)) => key == name,
            Some(Rule::Context) => key == "domain" || self == Op::Store && key == "name",
            Some(Rule::Element) => key == "domain",
            Some(Rule::CurveSelection) => key == "mode",
            Some(Rule::Target) => key == "target",
            _ => false,
        }
    }

    pub(super) fn field_domain(
        self,
        socket: &str,
        args: Args<'_>,
    ) -> Result<Option<&'static str>, String> {
        let (Some(rule), Some(geometry)) = (self.field_rule(socket), args.opt("geometry")) else {
            return Ok(None);
        };
        let geometry = geometry.fields()?;
        let key = elements::source(|k| geometry.contains_key(k))?;
        let default = context::default_domain(key);
        let domain = match rule {
            Rule::Fixed(d) => d,
            Rule::Override(name, fallback) => args.str_or(name, fallback)?,
            Rule::Native => default,
            Rule::Context => {
                let cyclic = self == Self::Store
                    && key == "curves"
                    && args.opt_str("name")? == Some("cyclic");
                let domain = args.str_or("domain", if cyclic { "curve" } else { default })?;
                // Nearest corner first selects the nearest triangle.
                if self == Self::Nearest && socket == "groups" && domain == "corner" {
                    "face"
                } else {
                    domain
                }
            }
            Rule::Element => args.str_or(
                "domain",
                match key {
                    "mesh" => "face",
                    "curves" => "curve",
                    _ => default,
                },
            )?,
            Rule::Column => {
                let name = if socket == "ids" {
                    "fields"
                } else {
                    self.domain_socket(socket, args.map.keys().map(String::as_str))
                };
                named::domains(key)
                    .iter()
                    .find(|(column, _)| *column == name)
                    .ok_or("expected a field record for this geometry component")?
                    .1
            }
            Rule::CurveSelection => match args.str_or("mode", "edges")? {
                "edges" => "edge",
                "faces" => "face",
                _ => return Err("expected edges or faces mode".into()),
            },
            Rule::Target => args.str_or(
                "target",
                if matches!(key, "mesh" | "network") {
                    "face"
                } else {
                    "point"
                },
            )?,
        };
        geometry_domain::validate_domain(key, domain)?;
        Ok(context::DOMAINS.into_iter().find(|&d| d == domain))
    }
}
