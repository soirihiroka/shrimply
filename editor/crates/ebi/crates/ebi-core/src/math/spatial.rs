//! World-space meshes, solid geometry and transformations shared by 3D scenes.
mod algebra;
mod assets;
mod attributes;
mod bake;
mod bevel;
pub(crate) mod bundle;
mod cloud;
mod collection;
mod curves;
mod drawing;
mod dynamics;
mod fields;
mod geometry;
mod guides;
mod handles;
mod instances;
mod modeling;
mod network;
mod nurbs;
mod points;
mod regions;
mod shading;
mod spectrum;
mod splines;

mod scatter;
mod strands;
mod surface;
mod topology;
mod volume;
use super::chart::plot::MAX_POINTS;
use crate::args::Args;
use crate::{
    Type, Unit, Value,
    code::values::NativeCost,
    math::projection::{
        Series, StrandInstances, instance_matrices_type, mesh_triangles, native::series_value,
        output_vector as numbers, point_cost, points_type, read_points, read_vector, triangle_list,
        vector_list,
    },
};
use imbl::OrdMap;
use panko::{DMat4, DQuat, DVec3, EulerRot};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
pub use volume::{grid_size, voxel_count};

/// Camera-space vertices and the coefficients consumed by the GPU projection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub positions: Vec<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub normals: Vec<[f32; 3]>,
    pub zoom: f32,
    pub weight_z: f32,
    pub clip_depth: [f32; 2],
}

pub use ika::scene_3d::Stroke;

define_native_ops! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub enum Op {
        Mesh => ("Mesh3D", "Make an indexed triangle mesh from world-space vertices."),
        Transform => ("Transform3D", "Scale, rotate, and translate a 3D object around the world origin."),
        Cube => ("Cube", "Make a cube at the world origin."),
        Prism => ("Prism", "Make a rectangular prism from three lengths."),
        Sphere => ("Sphere", "Make a sphere at the world origin."),
        Torus => ("Torus", "Make a torus around the world z-axis."),
        Cylinder => ("Cylinder", "Make a capped cylinder along the world z-axis."),
        Cone => ("Cone", "Make a cone along the world z-axis."),
        Line => ("Line3D", "Make a solid cylindrical segment between two world points."),
        Dot => ("Dot3D", "Make a small sphere centered at a world point."),
        Hair => ("HairCurves3D", "Grow editable polyline guides from a seeded distribution of roots."),
        Strands => ("Strands3D", "Grow seeded clusters of tapered, curved grass or hair ribbons from world-space roots."),
        Grid => ("Grid3D", "Create a triangulated XY grid with optional row-major height field."),
        Subdivide => ("Subdivide3D", "Split each triangle into four, sharing edge midpoints."),
        Extrude => ("Extrude3D", "Extrude an open triangle region along an offset, closing its boundary."),
        Realize => ("RealizeInstances3D", "Combine transformed explicit meshes into one indexed mesh with a shared material."),
        PickInstances => ("PickInstances3D", "Place the mesh or model selected by each signed index and batch by prototype."),
        PickStrandInstances => ("PickStrandInstances3D", "Place the strand profile group selected by each signed index and batch by prototype."),
        StrandInstances => ("StrandInstances3D", "Place a shared analytic strand profile batch on points or affine transforms."),
        Instances => ("InstanceOnPoints3D", "Place an object on points with optional local Z alignment and per-point scales."),
        Distribute => ("DistributeOnFaces3D", "Sample a triangle mesh by weighted area, returning stable surface coordinates and normals."),
        Resample => ("ResampleCurve3D", "Space points evenly by distance along a polyline."),
        Sweep => ("CurveToMesh3D", "Sweep circular profiles along a 3D curve with a parallel-transport frame."),
        Density => ("PointsToVolume3D", "Sample compact radial point kernels into an X-fastest density field."),
        Iso => ("VolumeToMesh3D", "Extract an indexed isosurface from a scalar grid using surface nets."),
        Simulate => ("SimulatePoints3D", "Advance points with per-point forces, drag, floor collisions and XPBD distance constraints."),
        Hull => ("ConvexHull3D", "Construct a convex hull around a world-space point cloud."),
        Boolean => ("MeshBoolean3D", "Combine two closed oriented triangle meshes by union, intersection or difference."),
        Raycast => ("Raycast3D", "Return surface hits with source indices, distances, normals and face coordinates."),
        Proximity => ("GeometryProximity3D", "Project query points to the nearest surface within a distance."),
        Topology => ("MeshTopology3D", "Read triangle connectivity, edge lengths and angles, face areas, normals, and islands."),
        Paths => ("ShortestEdgePaths3D", "Find a minimum-cost route to any endpoint along mesh edges."),
        Flip => ("FlipFaces3D", "Reverse the winding of selected faces."),
        Delete => ("DeleteFaces3D", "Remove selected triangles and unused vertices."),
        Split => ("SplitFaces3D", "Detach selected triangles by duplicating their vertices."),
        SetPosition => ("SetPosition3D", "Replace positions or apply offsets on selected vertices."),
        Smooth => ("SmoothGeometry3D", "Smooth selected positions by iterated neighbor averaging."),
        Blur => ("BlurAttribute3D", "Diffuse a scalar field along mesh edges."),
        GridField => ("FieldToGrid3D", "Build an x-fastest scalar grid from samples or a constant."),
        SdfPoints => ("PointsToSdfGrid3D", "Compute signed distances to a union of spheres in points."),
        SdfMesh => ("MeshToSdfGrid3D", "Compute signed distances to an oriented solid mesh in points."),
        SampleGrid => ("SampleGrid3D", "Trilinearly sample scalar values at world positions."),
        GridPoints => ("GridToPoints3D", "Extract voxel centers above a threshold."),
        ScatterVolume => ("DistributeInVolume3D", "Scatter points by nonnegative grid density."),
        CombineGrid => ("SdfGridBoolean3D", "Combine equal-lattice signed distance grids or scalar fields."),
        FilterGrid => ("FilterGrid3D", "Apply mean, median, Laplacian, morphology, offset, curvature flow, fillet or Poisson relaxation."),
        Gradient => ("GridGradient3D", "Differentiate a sampled scalar field with respect to position."),
        Curl => ("GridCurl3D", "Compute the curl of a sampled vector field."),
        Divergence => ("GridDivergence3D", "Compute the divergence of a sampled vector field."),
        Advect => ("AdvectGrid3D", "Transport a scalar field by semi-Lagrangian backtracing."),
        Arc => ("Arc3D", "Sample an XY arc between two angles."),
        Circle => ("CurveCircle3D", "Create a closed XY circle."),
        Spiral => ("Spiral3D", "Sample a helical curve with linearly varying radius."),
        Star => ("StarCurve3D", "Create a closed star with alternating inner and outer radii."),
        Bezier => ("BezierCurve3D", "Evaluate a Bezier segment from its control polygon."),
        Nurbs => ("NurbsCurve3D", "Sample a rational B-spline with generated or custom knots."),
        Trim => ("TrimCurve3D", "Keep an interval of normalized distance along a polyline."),
        SampleCurve => ("SampleCurve3D", "Sample positions by normalized distance along a polyline."),
        CurveInfo => ("CurveInfo3D", "Compute length, arc parameters, tangents and endpoints."),
        Fillet => ("FilletCurve3D", "Round polyline corners with bounded circular fillets."),
        Reverse => ("ReverseCurve3D", "Reverse a polyline."),
        DivideCurve => ("SubdivideCurve3D", "Insert equally spaced points on each polyline segment."),
        Store => ("StoreNamedAttribute3D", "Attach a scalar field to mesh points, edges, faces or corners."),
        Remove => ("RemoveNamedAttribute3D", "Remove a named field from a mesh."),
        Rename => ("RenameAttribute3D", "Rename a mesh field without changing its domain."),
        Names => ("AttributeNames3D", "Return the names of the fields carried by a mesh."),
        Attribute => ("NamedAttribute3D", "Read a named field, optionally adapting its domain by incidence."),
        EvaluateDomain => ("EvaluateOnDomain3D", "Average scalar samples over incident elements of another domain."),
        Gather => ("SampleIndex3D", "Gather values by zero-based indices with optional clamping or an explicit fallback."),
        Enable => ("EnableOutput3D", "Expose a typed optional value when a procedural output is enabled."),
        SampleAttribute => ("SampleAttribute3D", "Interpolate a point or corner field at barycentric surface coordinates."),
        Statistics => ("AttributeStatistic3D", "Compute sum, mean, variance, median, extrema and standard deviation."),
        Accumulate => ("AccumulateField3D", "Compute inclusive and exclusive sums within each group."),
        Bounds => ("BoundingBox3D", "Compute axis-aligned bounds of a point cloud."),
        Principal => ("PrincipalComponents3D", "Compute covariance axes and variances in descending order."),
        Nearest => ("SampleNearest3D", "Find nearest point indices and distances, excluding self for same-set queries."),
        Cluster => ("ClusterByDistance3D", "Find connected components within a radius and their centroids."),
        MergeDistance => ("MergeByDistance3D", "Weld nearby vertices and discard collapsed and duplicate faces."),
        BoxSelection => ("BoxSelection3D", "Select points inside an axis-aligned box."),
        SphereSelection => ("SphereSelection3D", "Select points inside a sphere."),
        SortFaces => ("SortFaces3D", "Stably sort selected faces by weights and preserve domain attributes."),
        InstanceBounds => ("InstanceBounds3D","Compute world bounds of the local bounding box for every mesh instance."),
        Prototype => ("InstanceReference3D","Extract the shared object with its placement reset to identity."),
        InstanceInfo => ("InstanceInfo3D", "Read instance translations, XYZ rotations, scales and affine matrices."),
        EditInstances => ("TransformInstances3D", "Apply world or local transforms to selected placements."),
        SetInstances => ("SetInstanceTransforms3D", "Replace the placement matrices of a shared object."),
        Array => ("Array3D", "Place a regular row of objects along an offset."),
        RandomInstances => ("RandomizeTransforms3D", "Apply deterministic translation, rotation and uniform scale variation."),
        Groom => ("GroomHair3D", "Smooth, straighten, rotate, displace or twist guides with optional segment-length restoration."),
        Braid => ("BraidHair3D", "Create interleaved plaits around a polyline using a parallel-transport frame."),
        HairProfile => ("SetHairCurveProfile3D", "Shape radii along editable guides by arc length for analytic strand rendering."),
        Ribbon => ("HairToMesh3D", "Render editable guide curves as tapered ribbon meshes with longitudinal UVs."),
        Icosphere => ("Icosphere3D", "Subdivide an icosahedron and project to a sphere."),
        FillCurve => ("FillCurve3D", "Tessellate a planar 3D polygon with the Ika path tessellator."),
        Dual => ("DualMesh3D", "Connect face centers around each vertex of a closed manifold."),
        LoopSurface => ("SubdivisionSurface3D", "Apply Loop subdivision to a triangle surface."),
        EdgeCurves => ("MeshToCurves3D", "Trace connected selected edges into ordered maximal polylines."),
        ScaleFaces => ("ScaleFaces3D", "Scale selected triangles around their centers, separating their vertices."),
        Normals => ("SetMeshNormals3D", "Set explicit point normals or derive smooth or flat shading."),
        Unwrap => ("BoxProjectUV3D", "Create per-face box-projection UV coordinates on a triangle mesh."),
        EulerRotation => ("EulerRotation3D", "Create an XYZW unit quaternion from XYZ Euler angles."),
        ToAxisAngle => ("RotationToAxisAngle3D","Separate a quaternion into a unit axis and a shortest rotation angle."),
        SampleVoxel => ("SampleGridIndex3D","Gather grid values and active flags at integer XYZ voxel coordinates."),
        VoxelIndex => ("VoxelIndex3D","Convert flat sample indices to XYZ grid coordinates in X-fastest order."),
        MaterialIndex => ("MaterialIndex3D","Read the material slot ID of each triangle."),
        SetMaterialIndex => ("SetMaterialIndex3D","Assign a material slot ID on selected triangles."),
        AxisAngle => ("AxisAngleRotation3D", "Create an XYZW rotation from an axis and angle."),
        Align => ("AlignRotation3D", "Rotate a direction onto another using the shortest arc."),
        Axes => ("AxesToRotation3D", "Create an orientation using a Z axis and a projected X axis."),
        InvertRotation => ("InvertRotation3D", "Invert an XYZW rotation."),
        MixRotation => ("MixRotation3D", "Interpolate rotations along the shortest arc."),
        ComposeRotation => ("ComposeRotation3D", "Apply the first rotation followed by the second."),
        EulerAngles => ("RotationToEuler3D", "Convert a quaternion to XYZ Euler angles."),
        RotateVector => ("RotateVector3D", "Rotate a direction by a quaternion."),
        RandomRotation => ("RandomRotation3D", "Sample a uniform random rotation by seed."),
        Matrix => ("CombineTransform3D", "Build a column-major 3D affine transform from translation, rotation and scale."),
        Decompose => ("SeparateTransform3D", "Separate an affine transform into its rotation, scale and translation."),
        ApplyPoint => ("TransformPoint3D", "Apply an affine matrix to a position."),
        ApplyDirection => ("TransformDirection3D", "Apply a linear transform to a direction without translation."),
        Homogeneous => ("ProjectPoint3D","Apply a column-major 4 by 4 projective matrix with homogeneous division."),
        BitMath => ("bit_math","Combine, shift or rotate signed 32-bit integer values."),
        Project => ("ProjectWithDepth3D", "Project a point into centered screen coordinates with camera-space Z."),
        Unproject => ("ScreenToWorld3D", "Reconstruct a world point from screen coordinates and camera-space Z."),
        Determinant => ("MatrixDeterminant3D", "Calculate the determinant of a square numeric matrix."),
        Svd => ("MatrixSvd3D", "Calculate the thin singular value decomposition of a row-major matrix."),
        Cartesian => ("SphericalToCartesian3D", "Convert a radius, azimuth and inclination into a 3D position."),
        Polar => ("CartesianToSpherical3D", "Read radius, azimuth and inclination of a world position."),
        CylinderPoint => ("CylindricalToCartesian3D", "Convert a radius, azimuth and Z into a world position."),
        CylinderCoords => ("CartesianToCylindrical3D", "Read radial distance, azimuth and Z from a world position."),
        MeshDensity => ("MeshToVolume3D", "Sample a solid mesh as a density field with optional surface falloff."),
        GridNames => ("GridNames3D", "Read scalar grid names in storage order."),
        GetGrid => ("GetNamedGrid3D", "Find a scalar grid by name."),
        StoreGrid => ("StoreNamedGrid3D", "Insert or replace a named grid in an immutable grid collection."),
        GridTransform => ("SetGridTransform3D", "Change a grid origin or uniform sample spacing without resampling."),
        GridBackground => ("SetGridBackground3D", "Change the exterior and inactive voxel value."),
        GridClip => ("ClipGrid3D", "Keep active voxels in an axis-aligned region."),
        GridDeactivate => ("DeactivateVoxels3D", "Deactivate selected voxels."),
        GridActivate => ("VoxelizeGrid3D", "Activate all voxels in a finite grid."),
        GridBoolean => ("GridTopologyBoolean3D", "Combine the active regions of aligned grids."),
        Regions => ("EdgesToFaceGroups3D", "Flood connected face groups across edges outside a boundary mask."),
        Borders => ("FaceGroupBoundaries3D", "Return an edge mask separating different face groups."),
        AngleSmooth => ("SmoothByAngle3D", "Split sharp edges into separate shading fans and recompute smooth normals."),
        NormalSelect => ("NormalSelection3D", "Select triangle normals in a cone."),
        Follow => ("EdgePathsToCurves3D", "Trace next-vertex paths from start vertices into polylines."),
        Tangents => ("UvTangent3D", "Compute unit U and V tangent directions per triangle."),
        UvSample => ("SampleUvSurface3D", "Map UV coordinates to surface positions and face weights."),
        Pack => ("PackUvIslands3D", "Pack connected UV charts in padded atlas cells without distortion."),
        Pencil => ("CurvesToGreasePencil3D", "Append styled world-space strokes to a named layer."),
        EditPencil => ("SetGreasePencil3D", "Edit selected strokes or merge their layers under a shared name."),
        PencilLayer => ("NamedLayerSelection3D", "Select all strokes in a named drawing layer."),
        PencilCurves => ("GreasePencilToCurves3D", "Extract selected strokes as editable world polylines."),
        PencilFills => ("GreasePencilFills3D", "Fill visible contours by layer and positive fill ID with a color palette, returning editable meshes."),
        PencilPaths => ("GreasePencilPaths3D", "Draw layered strokes with optional timed reveal as Scene3D paths."),
        GuideInfo => ("HairAttachmentInfo3D", "Locate curve roots on a mesh with reusable face and barycentric coordinates."),
        Shrinkwrap => ("ShrinkwrapHair3D", "Wrap selected strands to nearest faces, optionally preserving the roots."),
        DeformGuides => ("DeformCurvesOnSurface3D", "Move guides with a deforming mesh using face anchors and orthogonal frames."),
        PointsToCurves => ("PointsToCurves3D", "Group points into curves and stably order each curve by weight."),
        PointsToCurvesInfo => ("PointsToCurvesInfo3D", "Group and order points, returning curves, group IDs and source point indices."),
        GuideBlend => ("InterpolateCurvesInfo3D","Interpolate grouped guides and return closest guide indices and normalized weights."),
        InterpolateGuides => ("InterpolateCurves3D", "Interpolate nearby guides by distance, resampling unequal guides by arc length."),
        CurveOfPoint => ("CurveOfPoint3D","Find the parent curve and local index of each requested control point."),
        PointsOfCurve => ("PointsOfCurve3D","Find points by wrapped rank in each curve, with optional weights."),
        OffsetPoint => ("OffsetPointInCurve3D","Shift control indices with per-curve cyclic wrapping and validity flags."),
        CurveTopology => ("CurveTopology3D", "Index control points by curve, local offset and adjacent control points."),
        Join => ("JoinGeometry3D", "Combine two geometry lists without expanding repeated meshes."),
        Materials => ("GeometryMaterials3D", "Read the base paint of each object in a geometry list."),
        MaterialMask => ("MaterialSelection3D", "Select objects whose base paint matches a target paint."),
        ReplacePaint => ("ReplaceMaterial3D", "Replace the base paint of selected objects, optionally matching a specific paint."),
        Separate => ("SeparateComponents3D", "Partition geometry by component kind without realizing instances."),
        GroupFaces => ("SplitToInstances3D", "Group faces by integer ID into independently placeable submeshes."),
        Collection => ("Collection3D", "Bundle geometry with a name, per-object identifiers and selection flags."),
        EditCollection => ("SetCollection3D", "Change a collection name, selection or object identifiers."),
        CollectionPlacement => ("TransformCollection3D", "Compose a transform with the selected objects of a collection."),
        Effector => ("Effector3D", "Create a wind, radial or vortex force with optional finite falloff."),
        Forces => ("SampleEffectors3D", "Evaluate an additive list of spatial effectors at world positions."),
        MapRange => ("MapRange3D", "Remap scalar values between two ranges with optional clamping and easing."),
        ScalarCurve => ("FloatCurve3D", "Apply a piecewise linear transfer curve to a numeric field."),
        VectorCurve => ("VectorCurves3D", "Apply independent transfer curves to XYZ components."),
        ColorCurve => ("RgbCurves3D", "Apply independent transfer curves to RGB channels while retaining opacity."),
        Gamma => ("Gamma3D", "Raise each RGB channel to a nonnegative exponent."),
        Blackbody => ("Blackbody3D", "Approximate peak-normalized visible sRGB for temperatures in Kelvin."),
        Ramp => ("ColorRamp3D", "Sample an evenly spaced or nonuniform color ramp across a numeric field."),
        Pattern => ("TextureField3D", "Sample a 3D pattern at world positions with scale and phase."),
        RadialTile => ("RadialTiling3D", "Fold positions into a repeated angular sector about the Z axis."),
        Spline => ("Spline3D", "Create an editable piecewise spline and sample its positions, radii and tilts."),
        EditSpline => ("SetSpline3D", "Edit selected controls and handles or change the interpolation and resolution."),
        HandleSelection => ("HandleTypeSelection3D", "Select controls by handle type on either or both sides."),
        Prune => ("PruneGrid3D", "Compress adjacent scalar voxels with matching activity and bounded error."),
        Expand => ("ExpandGrid3D", "Reconstruct dense samples and topology from a pruned grid."),
        CurveNormals => ("SetCurveNormal3D", "Transport a starting normal or project custom normals onto the normal planes."),
        Network => ("EdgeNetwork3D", "Build indexed geometry with optional loose vertices, edges and triangles."),
        Vertices => ("PointsToVertices3D", "Create isolated vertices from selected points."),
        MeshLine => ("MeshLine3D", "Create a line of connected vertices between two positions."),
        MeshCircle => ("MeshCircle3D", "Create a circular edge loop with optional triangular fill."),
        NetworkCurves => ("EdgeNetworkToCurves3D", "Trace selected network edges as open chains and cycles."),
        Bevel => ("MeshBevel3D", "Chamfer vertices or round selected edges on a closed convex solid."),
        Shading => ("MeshShading3D", "Inspect face sets, normals, UV splits and coplanarity of triangle groups."),
        SetFaceSet => ("SetFaceSet3D", "Assign a sculpt face set ID to selected triangles."),
        ModelMeshes => ("ModelMeshes3D", "Evaluate hierarchy, skinning and morphs to editable triangles with normals, UVs and base paint."),
        BoneInfo => ("BoneInfo3D", "Read bone names, parents, lengths, positions and model-space transforms from a pose."),
        ImageInfo => ("ImageInfo3D", "Read the pixel size and aspect ratio of a texture."),
        GlyphCurves => ("StringToCurves3D", "Convert shaped text into positioned closed XY curves."),
        FillContours => ("FillCurves3D", "Tessellate planar contours with even-odd holes."),
        Cloud => ("PointCloud3D", "Build a regular or Gaussian particle cloud with instancing matrices."),
        CloudRadius => ("SetPointRadius3D", "Change the radii of selected particles."),
        CloudType => ("SetPointCloudType3D", "Convert between spherical and oriented Gaussian particles."),
        SampleCloud => ("SamplePointCloud3D", "Sample summed opacity of bounded spherical or oriented Gaussian particles."),
        SoundFrequencies => ("SampleSoundFrequencies3D", "Sum windowed FFT amplitudes for a frequency band at each requested time in one audio pass."),
        JoinBundle => ("JoinBundle3D", "Merge two typed records, keeping the first value of duplicate fields."),
        StoreBundle => ("StoreBundleItem3D", "Write a typed value to a slash-separated record path."),
        GetBundle => ("GetBundleItem3D", "Read a typed value by literal record path."),
        BundlePaths => ("GetNestedBundlePaths3D", "List nested record paths, optionally filtered by kind and a wildcard."),
        Bake => ("BakeGeometry3D", "Capture explicit solid-color geometry, fields and shared transforms for the CLI bake command."),
        Restore => ("RestoreGeometry3D", "Load a typed geometry snapshot, validating meshes and preserving instance batches."),
        ViewportTransform => ("ViewportTransform3D", "Return the camera view, centered screen projection and orthographic flag."),
        Pointer => ("PointerRay3D", "Map bottom-left pixel input to a centered screen position and a world-space ray."),
        LinearGizmo => ("LinearGizmo3D", "Measure signed translation along a local axis from a drag in centered screen space."),
        DialGizmo => ("DialGizmo3D", "Measure signed rotation in a plane from a drag in centered screen space."),
        TransformGizmo => ("TransformGizmo3D", "Translate, rotate or scale an affine transform around a world-space handle."),
    }
}

const LEN: Type = Type::Numeric(Unit::Length);
const NUM: Type = Type::Numeric(Unit::Number);
const MAX_RESOLUTION: usize = 96;
type ArgMap = OrdMap<String, Value>;

/// Parse optional uniform scalar or `[sx, sy, sz]` non-uniform positive 3D scale.
pub fn read_scale_vec3(args: &ArgMap, label: &str) -> Result<DVec3, String> {
    let a = Args::new(args);
    match args.get("scale") {
        None => Ok(DVec3::ONE),
        Some(Value::List(_)) | Some(Value::Array { .. }) => {
            let s = read_vector::<3>(args.get("scale").unwrap(), Unit::Number)?;
            if s.iter().any(|&v| v <= 0.) {
                return Err(format!("{label} scale components must be positive"));
            }
            Ok(DVec3::from_array(s))
        }
        Some(_) => Ok(DVec3::splat(a.positive_f64("scale", 1.)?)),
    }
}

/// Build an affine `DMat4` from optional `translation`, `rotation` (XYZ degrees), and `scale`.
pub fn trs_model_matrix(args: &ArgMap, label: &str) -> Result<DMat4, String> {
    let translation = DVec3::from_array(
        args.get("translation")
            .map(|v| read_vector::<3>(v, Unit::Length))
            .transpose()?
            .unwrap_or([0.; 3]),
    );
    let rot = instances::from_angles(
        instances::order(Args::new(args))?,
        args.get("rotation")
            .map(|v| read_vector(v, Unit::Angle))
            .transpose()?
            .unwrap_or_default(),
    );
    let scale = read_scale_vec3(args, label)?;
    Ok(DMat4::from_scale_rotation_translation(
        scale,
        rot,
        translation,
    ))
}

/// Compress displayed vectors smoothly while keeping their world direction.
pub fn limit_vector(start: [f64; 3], end: [f64; 3], limit: f64) -> [f64; 3] {
    if !limit.is_finite() {
        return end;
    }
    let origin = DVec3::from_array(start);
    let vector = DVec3::from_array(end) - origin;
    vector.try_normalize().map_or(start, |dir| {
        (origin + dir * (limit * (vector.length() / limit).tanh())).to_array()
    })
}

/// Integrate a field in data coordinates with the explicit midpoint method.
pub fn streamline(
    seed: [f64; 3],
    dt: f64,
    steps: usize,
    stride: usize,
    mut field: impl FnMut([f64; 3]) -> Result<[f64; 3], String>,
) -> Result<Vec<[f64; 3]>, String> {
    let mut point = DVec3::from_array(seed);
    let mut path = vec![seed];
    let checked = |v: DVec3| {
        v.is_finite()
            .then_some(v)
            .ok_or_else(|| "streamline leaves the finite numeric range".to_owned())
    };
    for step in 1..=steps {
        let mid = checked(point + (dt / 2.) * DVec3::from_array(field(point.to_array())?))?;
        let next = checked(point + dt * DVec3::from_array(field(mid.to_array())?))?;
        if next == point {
            if path.last() != Some(&point.to_array()) {
                path.push(point.to_array());
            }
            break;
        }
        point = next;
        if step.is_multiple_of(stride) || step == steps {
            path.push(point.to_array());
        }
    }
    Ok(path)
}

/// Uniform samples of a cubic spline through integration anchors.
pub fn smooth_path(anchors: &[[f64; 3]]) -> Result<Vec<[f64; 3]>, String> {
    let intervals = anchors.len().saturating_sub(1);
    let count = 4usize.min((super::chart::plot::MAX_POINTS - 1) / intervals.max(1));
    if count == 0 {
        return Err("smooth streamline exceeds the plot point limit; reduce steps".into());
    }
    let mut points: Vec<_> = anchors.first().copied().into_iter().collect();
    for (i, pair) in anchors.windows(2).enumerate() {
        let [a, b, before, after] = [
            pair[0],
            pair[1],
            anchors[i.saturating_sub(1)],
            anchors[(i + 2).min(anchors.len() - 1)],
        ]
        .map(DVec3::from_array);
        let (first, second) = (a + (b - before) / 6., b - (after - a) / 6.);
        for step in 1..=count {
            let t = step as f64 / count as f64;
            let pt = cubic(a, first, second, b, t);
            points.push(pt.to_array());
        }
    }
    Ok(points)
}

fn cubic(a: DVec3, b: DVec3, c: DVec3, d: DVec3, t: f64) -> DVec3 {
    let mid = b.lerp(c, t);
    a.lerp(b, t).lerp(mid, t).lerp(mid.lerp(c.lerp(d, t), t), t)
}

fn push_quad_ring(tris: &mut Vec<[usize; 3]>, start: usize, next: usize, segments: usize) {
    for u in 0..segments {
        let (a, b) = (start + u, start + (u + 1) % segments);
        let (c, d) = (next + u, next + (u + 1) % segments);
        tris.extend([[a, b, d], [a, d, c]]);
    }
}

fn transform(
    object: &Value,
    xform: DMat4,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mut fields = object.fields()?.clone();
    let base = super::mesh_shader::model(fields.get("model"))?;
    let mut instances = super::mesh_shader::instance_models(&fields)?;
    if !instances.is_empty()
        || base != super::mesh_shader::IDENTITY
        || [
            "vertex_shader",
            "fragment_shader",
            "generator",
            "texture",
            "model_3d",
        ]
        .iter()
        .any(|k| matches!(fields.get(*k), Some(Value::Some(_))))
    {
        if !instances.is_empty() {
            reserve(point_cost(instances.len() * 5))?;
            for m in &mut instances {
                *m = xform * *m;
            }
            fields.insert(
                "instance_models".into(),
                super::mesh_shader::models_value(&instances)?,
            );
        }
        let model = xform * base;
        fields.insert("model".into(), super::mesh_shader::model_value(&model)?);
        return Ok(Value::Record(fields));
    }
    let source = Args::new(&fields);
    let points = source.req("points")?;
    reserve(point_cost(
        points.list()?.len() + source.opt_list("normals")?.map_or(0, |v| v.len()),
    ))?;
    let points = read_points::<3>(points, Unit::Length)?;
    if let Some(normals) = fields.get("normals")
        && !normals.list()?.is_empty()
    {
        let normal = xform.inverse().transpose();
        let rotated: Vec<_> = read_points::<3>(normals, Unit::Number)?
            .into_iter()
            .map(|n| {
                (normal * DVec3::from_array(n).extend(0.))
                    .truncate()
                    .try_normalize()
                    .unwrap_or_default()
                    .to_array()
            })
            .collect();
        fields.insert("normals".into(), vector_list(&rotated, Unit::Number)?);
    }
    let moved: Vec<_> = points
        .into_iter()
        .map(|p| xform.transform_point3(DVec3::from_array(p)).to_array())
        .collect();
    fields.insert("points".into(), vector_list(&moved, Unit::Length)?);
    fields
        .entry("normals".into())
        .or_insert_with(|| Value::List(Vec::new().into()));
    Ok(Value::Record(fields))
}

impl Op {
    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        let (pt, paint) = (Type::vec(LEN, 3), crate::Paint::ty());
        let mut params = match self {
            Self::ViewportTransform
            | Self::Pointer
            | Self::LinearGizmo
            | Self::DialGizmo
            | Self::TransformGizmo => return handles::signature(self),
            Self::Bake | Self::Restore => return bake::signature(self),
            Self::JoinBundle | Self::StoreBundle | Self::GetBundle | Self::BundlePaths => {
                return bundle::signature(self);
            }
            Self::SoundFrequencies => {
                return (
                    vec![
                        ("sound", Type::Animation, true),
                        ("times", Type::list(Type::duration()), true),
                        ("low", NUM, false),
                        ("high", NUM, false),
                        ("fft_size", NUM, false),
                        (
                            "window",
                            Type::string_choices(["hann", "hamming", "blackman", "rectangular"]),
                            false,
                        ),
                        (
                            "channel",
                            Type::string_choices(["mix", "left", "right"]),
                            false,
                        ),
                    ],
                    Type::list(NUM),
                );
            }
            Self::Cloud | Self::CloudRadius | Self::CloudType | Self::SampleCloud => {
                return cloud::signature(self);
            }
            Self::GlyphCurves => {
                return (
                    vec![
                        ("shaped", super::outline::shaped_text_type(), true),
                        ("tolerance", LEN, false),
                        ("selection", Type::list(Type::Bool), false),
                    ],
                    Type::list(points_type(3, Unit::Length)),
                );
            }
            Self::FillContours => vec![("curves", Type::list(points_type(3, Unit::Length)), true)],
            Self::ModelMeshes | Self::BoneInfo | Self::ImageInfo => return assets::signature(self),
            Self::MaterialIndex | Self::SetMaterialIndex | Self::Shading | Self::SetFaceSet => {
                return shading::signature(self);
            }
            Self::Bevel => vec![
                ("mesh", Series::ty(), true),
                ("width", LEN, true),
                ("selection", Type::list(Type::Bool), false),
                ("mode", Type::String, false),
                ("segments", NUM, false),
            ],
            Self::Network
            | Self::Vertices
            | Self::MeshLine
            | Self::MeshCircle
            | Self::NetworkCurves => return network::signature(self),
            Self::CurveNormals => {
                return (
                    vec![
                        ("points", points_type(3, Unit::Length), true),
                        ("initial", Type::vec(NUM, 3), false),
                        ("curve_normals", points_type(3, Unit::Number), false),
                    ],
                    points_type(3, Unit::Number),
                );
            }

            Self::Prune | Self::Expand => {
                let packed = volume::grid_type(true);
                return if self == Self::Prune {
                    (
                        vec![
                            ("volume", volume::field_type(), true),
                            ("tolerance", NUM, false),
                        ],
                        packed,
                    )
                } else {
                    (vec![("volume", packed, true)], volume::field_type())
                };
            }

            Self::Spline | Self::EditSpline | Self::HandleSelection => {
                return splines::signature(self);
            }
            Self::ScalarCurve
            | Self::VectorCurve
            | Self::ColorCurve
            | Self::MapRange
            | Self::Gamma
            | Self::Blackbody
            | Self::Ramp
            | Self::Pattern
            | Self::RadialTile => return fields::signature(self),

            Self::Effector => {
                return (
                    vec![
                        ("kind", Type::String, true),
                        ("center", pt.clone(), false),
                        ("axis", Type::vec(NUM, 3), false),
                        ("strength", LEN, true),
                        ("radius", LEN, false),
                    ],
                    dynamics::effector_type(),
                );
            }
            Self::Forces => {
                return (
                    vec![
                        ("effectors", Type::list(dynamics::effector_type()), true),
                        ("points", points_type(3, Unit::Length), true),
                    ],
                    points_type(3, Unit::Length),
                );
            }

            Self::Join
            | Self::Materials
            | Self::MaterialMask
            | Self::ReplacePaint
            | Self::Separate
            | Self::GroupFaces
            | Self::Collection
            | Self::EditCollection
            | Self::CollectionPlacement => return collection::signature(self),

            Self::PointsToCurves | Self::PointsToCurvesInfo => {
                let points = points_type(3, Unit::Length);
                let params = vec![
                    ("points", points.clone(), true),
                    ("groups", Type::list(NUM), false),
                    ("weights", Type::list(NUM), false),
                ];
                let curves = Type::list(points);
                return (
                    params,
                    if self == Self::PointsToCurvesInfo {
                        Type::record([
                            ("curves", curves),
                            ("groups", Type::list(NUM)),
                            ("indices", Type::list(NUM)),
                        ])
                    } else {
                        curves
                    },
                );
            }
            Self::GuideInfo
            | Self::Shrinkwrap
            | Self::DeformGuides
            | Self::GuideBlend
            | Self::InterpolateGuides
            | Self::CurveOfPoint
            | Self::PointsOfCurve
            | Self::OffsetPoint
            | Self::CurveTopology => {
                let curves = Type::list(points_type(3, Unit::Length));
                let mut params = vec![("curves", curves.clone(), true)];
                if matches!(
                    self,
                    Self::CurveOfPoint | Self::OffsetPoint | Self::PointsOfCurve
                ) {
                    params.push(("indices", Type::list(NUM), false));
                }
                if matches!(self, Self::CurveTopology | Self::OffsetPoint) {
                    params.push(("cyclic", Type::list(Type::Bool), false));
                }
                let fields: &[&str] = match self {
                    Self::CurveTopology => {
                        &["curves", "offsets", "counts", "starts", "next", "previous"]
                    }
                    Self::CurveOfPoint => &["curves", "offsets"],
                    Self::PointsOfCurve => {
                        params.extend([
                            ("sort_indices", Type::list(NUM), false),
                            ("weights", Type::list(NUM), false),
                        ]);
                        &["indices", "totals"]
                    }
                    Self::OffsetPoint => {
                        params.push(("offsets", Type::list(NUM), true));
                        return (
                            params,
                            Type::record([
                                ("indices", Type::list(NUM)),
                                ("valid", Type::list(Type::Bool)),
                            ]),
                        );
                    }
                    _ => &[],
                };
                if !fields.is_empty() {
                    return (
                        params,
                        Type::record(fields.iter().map(|&k| (k, Type::list(NUM)))),
                    );
                }
                if matches!(self, Self::GuideBlend | Self::InterpolateGuides) {
                    params.extend([
                        ("roots", points_type(3, Unit::Length), true),
                        ("neighbors", NUM, false),
                        ("guide_up", points_type(3, Unit::Number), false),
                        ("point_up", points_type(3, Unit::Number), false),
                        ("guide_groups", Type::list(NUM), false),
                        ("point_groups", Type::list(NUM), false),
                    ]);
                    if self == Self::GuideBlend {
                        let fields = Type::list(Type::list(NUM));
                        params.extend([
                            ("curve_fields", fields.clone(), false),
                            ("point_fields", fields.clone(), false),
                        ]);
                        return (
                            params,
                            Type::record([
                                ("curves", curves),
                                ("closest_index", Type::list(NUM)),
                                ("closest_weight", Type::list(NUM)),
                                ("curve_fields", fields.clone()),
                                ("point_fields", fields),
                            ]),
                        );
                    }
                } else {
                    params.push(("mesh", Series::ty(), true));
                    if self == Self::GuideInfo {
                        return (params, scatter::samples_type());
                    }
                    params.push(("selection", Type::list(Type::Bool), false));
                    if self == Self::Shrinkwrap {
                        params.extend([
                            ("offset", LEN, false),
                            ("factor", NUM, false),
                            ("preserve_roots", Type::Bool, false),
                        ]);
                    } else {
                        params.push(("deformed", Series::ty(), true));
                    }
                }
                return (params, curves);
            }

            Self::Pencil
            | Self::EditPencil
            | Self::PencilLayer
            | Self::PencilCurves
            | Self::PencilFills
            | Self::PencilPaths => return drawing::signature(self),

            Self::Regions => {
                return (
                    vec![
                        ("mesh", Series::ty(), true),
                        ("boundaries", Type::list(Type::Bool), true),
                    ],
                    Type::list(NUM),
                );
            }
            Self::Borders => {
                return (
                    vec![
                        ("mesh", Series::ty(), true),
                        ("groups", Type::list(NUM), true),
                    ],
                    Type::list(Type::Bool),
                );
            }
            Self::AngleSmooth => vec![("mesh", Series::ty(), true), ("angle", Type::angle(), true)],
            Self::NormalSelect => {
                return (
                    vec![
                        ("mesh", Series::ty(), true),
                        ("direction", Type::vec(NUM, 3), true),
                        ("angle", Type::angle(), true),
                    ],
                    Type::list(Type::Bool),
                );
            }
            Self::Follow => {
                return (
                    vec![
                        ("mesh", Series::ty(), true),
                        ("next", Type::list(NUM), true),
                        ("starts", Type::list(NUM), true),
                    ],
                    Type::list(points_type(3, Unit::Length)),
                );
            }
            Self::Tangents => {
                return (
                    vec![("mesh", Series::ty(), true)],
                    Type::record([
                        ("u", points_type(3, Unit::Number)),
                        ("v", points_type(3, Unit::Number)),
                    ]),
                );
            }
            Self::UvSample => {
                return (
                    vec![
                        ("mesh", Series::ty(), true),
                        ("uvs", points_type(2, Unit::Number), true),
                    ],
                    Type::record([
                        ("points", points_type(3, Unit::Length)),
                        ("faces", Type::list(NUM)),
                        ("ids", Type::list(NUM)),
                        ("barycentric", points_type(3, Unit::Number)),
                    ]),
                );
            }
            Self::Pack => vec![("mesh", Series::ty(), true), ("margin", NUM, false)],

            Self::GridNames | Self::GetGrid | Self::StoreGrid => {
                let grids = Type::list(Type::record([
                    ("name", Type::String),
                    ("grid", volume::field_type()),
                ]));
                let mut params = vec![("grids", grids.clone(), self != Self::StoreGrid)];
                if self != Self::GridNames {
                    params.push(("name", Type::String, true));
                }
                if self == Self::StoreGrid {
                    params.push(("grid", volume::field_type(), true));
                }
                return (
                    params,
                    match self {
                        Self::GridNames => Type::list(Type::String),
                        Self::GetGrid => volume::field_type(),
                        _ => grids,
                    },
                );
            }
            Self::GridTransform
            | Self::GridBackground
            | Self::GridClip
            | Self::GridDeactivate
            | Self::GridActivate
            | Self::GridBoolean => {
                let mut params = vec![("volume", volume::field_type(), true)];
                match self {
                    Self::GridTransform => {
                        params.extend([("origin", pt, false), ("spacing", LEN, false)])
                    }
                    Self::GridBackground => params.push(("background", NUM, true)),
                    Self::GridClip => params.extend([("min", pt.clone(), true), ("max", pt, true)]),
                    Self::GridDeactivate => {
                        params.push(("selection", Type::list(Type::Bool), true))
                    }
                    Self::GridBoolean => params.extend([
                        ("operation", Type::String, true),
                        ("other", volume::field_type(), true),
                    ]),
                    _ => {}
                }
                return (params, volume::field_type());
            }

            Self::SortFaces => vec![
                ("mesh", Series::ty(), true),
                ("weights", Type::list(NUM), true),
                ("selection", Type::list(Type::Bool), false),
                ("reverse", Type::Bool, false),
            ],
            Self::EulerRotation
            | Self::ToAxisAngle
            | Self::AxisAngle
            | Self::Align
            | Self::Axes
            | Self::InvertRotation
            | Self::MixRotation
            | Self::ComposeRotation
            | Self::EulerAngles
            | Self::RotateVector
            | Self::RandomRotation
            | Self::Matrix
            | Self::Decompose
            | Self::ApplyPoint
            | Self::ApplyDirection
            | Self::Homogeneous
            | Self::BitMath
            | Self::Project
            | Self::Unproject
            | Self::Determinant
            | Self::Svd
            | Self::Cartesian
            | Self::Polar
            | Self::CylinderPoint
            | Self::CylinderCoords => return algebra::signature(self),

            Self::Icosphere => vec![
                ("radius", LEN, false),
                ("subdivisions", NUM, false),
                ("smooth", Type::Bool, false),
            ],
            Self::FillCurve => vec![("points", points_type(3, Unit::Length), true)],
            Self::Dual | Self::Unwrap => vec![("mesh", Series::ty(), true)],
            Self::LoopSurface => vec![("mesh", Series::ty(), true), ("levels", NUM, false)],
            Self::ScaleFaces => vec![
                ("mesh", Series::ty(), true),
                ("selection", Type::list(Type::Bool), false),
                ("scale", NUM, true),
            ],
            Self::Normals => vec![
                ("mesh", Series::ty(), true),
                ("normals", points_type(3, Unit::Number), false),
                ("smooth", Type::Bool, false),
            ],
            Self::EdgeCurves => {
                return (
                    vec![
                        ("mesh", Series::ty(), true),
                        ("selection", Type::list(Type::Bool), false),
                    ],
                    Type::list(points_type(3, Unit::Length)),
                );
            }

            Self::Braid => {
                return (
                    vec![
                        ("points", points_type(3, Unit::Length), true),
                        ("radius", LEN, true),
                        ("turns", NUM, true),
                        ("strands", NUM, false),
                    ],
                    Type::list(points_type(3, Unit::Length)),
                );
            }
            Self::Groom => {
                return (
                    vec![
                        ("curves", Type::list(points_type(3, Unit::Length)), true),
                        ("smooth", NUM, false),
                        ("straighten", NUM, false),
                        ("rotation", Type::vec(Type::angle(), 3), false),
                        ("roll", Type::angle(), false),
                        ("displacement", pt, false),
                        ("preserve_length", Type::Bool, false),
                    ],
                    Type::list(points_type(3, Unit::Length)),
                );
            }
            Self::HairProfile => {
                return (
                    vec![
                        ("curves", Type::list(points_type(3, Unit::Length)), true),
                        ("radius", LEN, false),
                        ("radii", Type::list(LEN), false),
                        ("replace_radius", Type::Bool, false),
                        ("shape", NUM, false),
                        ("factor_min", NUM, false),
                        ("factor_max", NUM, false),
                        ("color", Type::Color, false),
                    ],
                    super::projection::Landscape::strand_type(),
                );
            }
            Self::Ribbon => vec![
                ("curves", Type::list(points_type(3, Unit::Length)), true),
                ("width", LEN, true),
                ("taper", NUM, false),
                ("axis", Type::vec(NUM, 3), false),
            ],

            Self::InstanceBounds
            | Self::Prototype
            | Self::InstanceInfo
            | Self::EditInstances
            | Self::SetInstances
            | Self::Array
            | Self::RandomInstances
            | Self::StrandInstances
            | Self::PickStrandInstances
            | Self::PickInstances
            | Self::Instances => {
                let pick = matches!(self, Self::PickInstances | Self::PickStrandInstances);
                let strands = matches!(self, Self::StrandInstances | Self::PickStrandInstances);
                let prototype = if strands {
                    Type::list(super::projection::Landscape::strand_type())
                } else {
                    Series::ty()
                };
                let mut params = if pick {
                    vec![("prototypes", Type::list(prototype), true), ("indices", Type::list(NUM), true)]
                } else {
                    vec![(if strands { "profiles" } else { "object" }, prototype, true)]
                };
                let matrices = instance_matrices_type();
                match self {
                    Self::InstanceBounds => {
                        return (
                            params,
                            Type::record([
                                ("min", points_type(3, Unit::Length)),
                                ("max", points_type(3, Unit::Length)),
                            ]),
                        );
                    }
                    Self::Prototype => {}
                    Self::InstanceInfo => {
                        params.push(("rotation_order", Type::String, false));
                        return (
                            params,
                            Type::record([
                                ("points", points_type(3, Unit::Length)),
                                ("rotations", points_type(3, Unit::Angle)),
                                ("scales", points_type(3, Unit::Number)),
                                ("matrices", matrices),
                            ]),
                        );
                    }
                    Self::Instances | Self::StrandInstances | Self::PickInstances | Self::PickStrandInstances => {
                        let scales = if pick {
                            Type::union_of([Type::list(NUM), points_type(3, Unit::Number)])
                        } else {
                            Type::list(NUM)
                        };
                        params.extend([
                            (
                                "points",
                                points_type(3, Unit::Length),
                                self == Self::Instances,
                            ),
                            ("normals", points_type(3, Unit::Number), false),
                            ("scales", scales, false),
                            ("rotations", points_type(3, Unit::Angle), false),
                        ]);
                        if strands || pick {
                            params.push(("matrices", matrices, false));
                        }
                        if pick {
                            params.push(("selection", Type::list(Type::Bool), false));
                        }
                    }
                    Self::EditInstances => params.extend([
                        ("translations", points_type(3, Unit::Length), false),
                        ("rotations", points_type(3, Unit::Angle), false),
                        ("scales", points_type(3, Unit::Number), false),
                        ("selection", Type::list(Type::Bool), false),
                        ("local", Type::Bool, false),
                    ]),
                    Self::RandomInstances => params.extend([
                        ("translation", pt, false),
                        ("rotation", Type::vec(Type::angle(), 3), false),
                        ("scale_range", Type::vec(NUM, 2), false),
                        ("selection", Type::list(Type::Bool), false),
                        ("seed", NUM, false),
                    ]),
                    Self::SetInstances => params.push(("matrices", matrices, true)),
                    Self::Array => params.extend([("count", NUM, true), ("offset", pt, true)]),
                    _ => unreachable!(),
                }
                if pick || matches!(
                    self,
                    Self::Instances
                        | Self::StrandInstances
                        | Self::SetInstances
                        | Self::Array
                        | Self::EditInstances
                ) {
                    params.push(("colors", Type::list(Type::Color), false));
                }
                if pick || matches!(
                    self,
                    Self::Instances
                        | Self::StrandInstances
                        | Self::EditInstances
                        | Self::RandomInstances
                ) {
                    params.push(("rotation_order", Type::String, false));
                }
                let batch = if strands { StrandInstances::ty(true) } else { Series::ty() };
                return (params, if pick { Type::list(batch) } else { batch });
            }

            Self::MergeDistance => vec![("mesh", Series::ty(), true), ("distance", LEN, true)],
            Self::Bounds
            | Self::Principal
            | Self::Nearest
            | Self::Cluster
            | Self::BoxSelection
            | Self::SphereSelection => {
                let mut params = vec![("points", points_type(3, Unit::Length), true)];
                let output = match self {
                    Self::Bounds => Type::record([
                        ("min", pt.clone()),
                        ("max", pt.clone()),
                        ("center", pt.clone()),
                        ("size", pt),
                    ]),
                    Self::Principal => Type::record([
                        ("center", pt),
                        ("axes", points_type(3, Unit::Number)),
                        ("variances", Type::list(NUM)),
                    ]),
                    Self::Nearest => {
                        params.push(("queries", points_type(3, Unit::Length), false));
                        Type::record([("indices", Type::list(NUM)), ("distances", Type::list(LEN))])
                    }
                    Self::Cluster => {
                        params.push(("distance", LEN, true));
                        Type::record([
                            ("points", points_type(3, Unit::Length)),
                            ("ids", Type::list(NUM)),
                            ("sizes", Type::list(NUM)),
                        ])
                    }
                    _ => {
                        params.push(("center", pt.clone(), true));
                        params.push(if self == Self::BoxSelection {
                            ("size", pt, true)
                        } else {
                            ("radius", LEN, true)
                        });
                        Type::list(Type::Bool)
                    }
                };
                return (params, output);
            }

            Self::Store
            | Self::Remove
            | Self::Rename
            | Self::Names
            | Self::Attribute
            | Self::EvaluateDomain
            | Self::SampleAttribute => {
                let mut params = vec![("mesh", Series::ty(), true)];
                if self == Self::Names {
                    return (params, Type::list(Type::String));
                }
                if matches!(
                    self,
                    Self::EvaluateDomain | Self::SampleAttribute | Self::Store
                ) {
                    params.extend([
                        ("values", Type::list(NUM), true),
                        ("domain", Type::String, false),
                    ]);
                }
                if !matches!(self, Self::EvaluateDomain | Self::SampleAttribute) {
                    params.push(("name", Type::String, true));
                }
                match self {
                    Self::Rename => params.push(("new_name", Type::String, true)),
                    Self::Attribute => params.push(("domain", Type::String, false)),
                    Self::EvaluateDomain => params.push(("target", Type::String, true)),
                    Self::SampleAttribute => params.extend([
                        ("faces", Type::list(NUM), true),
                        ("barycentric", points_type(3, Unit::Number), true),
                    ]),
                    _ => {}
                }
                return (
                    params,
                    if matches!(
                        self,
                        Self::Attribute | Self::EvaluateDomain | Self::SampleAttribute
                    ) {
                        Type::list(NUM)
                    } else {
                        Series::ty()
                    },
                );
            }
            Self::Gather => {
                return (
                    vec![
                        ("values", Type::list(Type::Unknown), true),
                        ("indices", Type::list(NUM), true),
                        ("clamp", Type::Bool, false),
                        ("fallback", Type::Unknown, false),
                    ],
                    Type::list(Type::Unknown),
                );
            }
            Self::Enable => {
                return (
                    vec![
                        ("enabled", Type::Bool, true),
                        ("value", Type::Unknown, true),
                    ],
                    Type::opt(Type::Unknown),
                );
            }
            Self::Statistics => {
                return (
                    vec![
                        ("values", Type::list(NUM), true),
                        ("selection", Type::list(Type::Bool), false),
                    ],
                    Type::record([
                        ("count", NUM),
                        ("sum", NUM),
                        ("mean", NUM),
                        ("median", NUM),
                        ("min", NUM),
                        ("max", NUM),
                        ("range", NUM),
                        ("variance", NUM),
                        ("standard_deviation", NUM),
                    ]),
                );
            }
            Self::Accumulate => {
                return (
                    vec![
                        ("values", Type::list(NUM), true),
                        ("groups", Type::list(NUM), false),
                    ],
                    Type::record([
                        ("leading", Type::list(NUM)),
                        ("trailing", Type::list(NUM)),
                        ("total", Type::list(NUM)),
                    ]),
                );
            }

            Self::Arc | Self::Circle | Self::Spiral | Self::Star => {
                let mut params = vec![("radius", LEN, true), ("segments", NUM, false)];
                match self {
                    Self::Arc => params
                        .extend([("start", Type::angle(), true), ("end", Type::angle(), true)]),
                    Self::Star => params.push(("inner_radius", LEN, true)),
                    Self::Spiral => params.extend([
                        ("end_radius", LEN, false),
                        ("height", LEN, true),
                        ("turns", NUM, true),
                    ]),
                    _ => {}
                }
                return (params, points_type(3, Unit::Length));
            }
            Self::Bezier
            | Self::Nurbs
            | Self::Trim
            | Self::CurveInfo
            | Self::Reverse
            | Self::DivideCurve
            | Self::SampleCurve
            | Self::Fillet
            | Self::Resample => {
                let mut params = vec![("points", points_type(3, Unit::Length), true)];
                match self {
                    Self::Bezier | Self::Nurbs => {
                        params.push(("count", NUM, true));
                        if self == Self::Nurbs {
                            params.extend([
                                ("order", NUM, true),
                                ("weights", Type::list(NUM), false),
                                ("knot_mode", Type::String, false),
                                ("knots", Type::list(NUM), false),
                                ("cyclic", Type::Bool, false),
                            ]);
                        }
                    }
                    Self::CurveInfo => {
                        return (
                            params,
                            Type::record([
                                ("length", LEN),
                                ("distances", Type::list(LEN)),
                                ("factors", Type::list(NUM)),
                                ("tangents", points_type(3, Unit::Number)),
                                ("root", pt.clone()),
                                ("tip", pt.clone()),
                                ("cyclic", Type::Bool),
                            ]),
                        );
                    }
                    Self::SampleCurve => params.push(("factors", Type::list(NUM), true)),
                    Self::Trim => params.extend([("start", NUM, false), ("end", NUM, false)]),
                    Self::Fillet => {
                        params.extend([("radius", LEN, true), ("segments", NUM, false)])
                    }
                    Self::DivideCurve => params.push(("cuts", NUM, false)),
                    Self::Resample => params.push(("count", NUM, true)),
                    _ => {}
                }
                return (params, points_type(3, Unit::Length));
            }

            Self::MeshDensity
            | Self::GridField
            | Self::SdfPoints
            | Self::SdfMesh
            | Self::Density => {
                let mut params = vec![
                    ("origin", pt.clone(), true),
                    ("spacing", LEN, true),
                    ("size", Type::vec(NUM, 3), true),
                ];
                match self {
                    Self::GridField => params.extend([
                        ("values", Type::list(NUM), false),
                        ("background", NUM, false),
                    ]),
                    Self::MeshDensity => params.extend([
                        ("mesh", Series::ty(), true),
                        ("density", NUM, false),
                        ("falloff", LEN, false),
                    ]),
                    Self::SdfMesh => params.push(("mesh", Series::ty(), true)),
                    _ => params.extend([
                        ("points", points_type(3, Unit::Length), true),
                        ("radius", LEN, true),
                    ]),
                }
                return (params, volume::field_type());
            }
            Self::SampleGrid
            | Self::VoxelIndex
            | Self::SampleVoxel
            | Self::GridPoints
            | Self::ScatterVolume
            | Self::CombineGrid
            | Self::FilterGrid
            | Self::Gradient
            | Self::Curl
            | Self::Divergence
            | Self::Advect => {
                let mut params = vec![("volume", volume::field_type(), true)];
                let mut result = volume::field_type();
                match self {
                    Self::VoxelIndex => {
                        params.push(("indices", Type::list(NUM), true));
                        result = points_type(3, Unit::Number);
                    }
                    Self::SampleVoxel => {
                        params.push(("indices", points_type(3, Unit::Number), true));
                        result = Type::record([
                            ("values", Type::list(NUM)),
                            ("active", Type::list(Type::Bool)),
                        ]);
                    }
                    Self::SampleGrid => {
                        params.extend([
                            ("points", points_type(3, Unit::Length), true),
                            ("background", NUM, false),
                        ]);
                        result = Type::list(NUM);
                    }
                    Self::GridPoints => {
                        params.push(("threshold", NUM, false));
                        result = points_type(3, Unit::Length);
                    }
                    Self::ScatterVolume => {
                        params.extend([("count", NUM, true), ("seed", NUM, false)]);
                        result = points_type(3, Unit::Length);
                    }
                    Self::CombineGrid => params.extend([
                        ("other", volume::field_type(), true),
                        ("operation", Type::String, true),
                    ]),
                    Self::FilterGrid => params.extend([
                        ("operation", volume::Filter::ty(), true),
                        ("iterations", NUM, false),
                        ("amount", NUM, false),
                    ]),
                    Self::Advect => params.extend([
                        ("velocities", points_type(3, Unit::Length), true),
                        ("duration", Type::duration(), true),
                        ("background", NUM, false),
                    ]),
                    Self::Gradient => result = points_type(3, Unit::Number),
                    Self::Curl | Self::Divergence => {
                        params.push(("vectors", points_type(3, Unit::Number), true));
                        if self == Self::Curl {
                            result = points_type(3, Unit::Number);
                        }
                    }
                    _ => unreachable!(),
                }
                return (params, result);
            }

            Self::Topology => {
                return (
                    vec![("mesh", Series::ty(), true)],
                    topology::topology_type(),
                );
            }
            Self::Paths => {
                return (
                    vec![
                        ("mesh", Series::ty(), true),
                        ("ends", Type::list(NUM), true),
                        ("costs", Type::list(NUM), false),
                    ],
                    Type::record([("next", Type::list(NUM)), ("costs", Type::list(NUM))]),
                );
            }
            Self::SetPosition
            | Self::Smooth
            | Self::Blur
            | Self::Flip
            | Self::Delete
            | Self::Split => {
                let mut params = vec![
                    ("mesh", Series::ty(), true),
                    ("selection", Type::list(Type::Bool), self == Self::Delete),
                ];
                if self == Self::SetPosition {
                    params.extend([
                        ("positions", points_type(3, Unit::Length), false),
                        ("offsets", points_type(3, Unit::Length), false),
                    ]);
                }
                if matches!(self, Self::Smooth | Self::Blur) {
                    params.extend([("iterations", NUM, false), ("factor", NUM, false)]);
                    if self == Self::Blur {
                        params.push(("values", Type::list(NUM), true));
                        return (params, Type::list(NUM));
                    }
                }
                params
            }

            Self::Hull => vec![("points", points_type(3, Unit::Length), true)],
            Self::Boolean => vec![
                ("mesh", Series::ty(), true),
                ("other", Series::ty(), true),
                ("operation", Type::String, true),
            ],
            Self::Raycast | Self::Proximity => {
                let mut params = vec![
                    ("mesh", Series::ty(), true),
                    ("points", points_type(3, Unit::Length), true),
                    ("max_distance", LEN, false),
                ];
                if self == Self::Raycast {
                    params.push(("directions", points_type(3, Unit::Number), true));
                }
                let Type::Record(mut result) = scatter::samples_type() else {
                    unreachable!()
                };
                result.insert("distances".into(), Type::list(LEN));
                return (params, Type::Record(result));
            }

            Self::Grid => vec![
                ("columns", NUM, true),
                ("rows", NUM, true),
                ("size", Type::vec(LEN, 2), true),
                ("heights", Type::list(LEN), false),
            ],
            Self::Subdivide => vec![("mesh", Series::ty(), true)],
            Self::Extrude => vec![("mesh", Series::ty(), true), ("offset", pt.clone(), true)],
            Self::Realize => vec![(
                "instances",
                Type::union_of([Series::ty(), Type::list(Series::ty())]),
                true,
            )],
            Self::Distribute => {
                let Type::Record(mut fields) = scatter::samples_type() else {
                    unreachable!()
                };
                fields.insert("rotations".into(), points_type(3, Unit::Angle));
                return (
                    vec![
                        ("mesh", Series::ty(), true),
                        ("count", NUM, false),
                        ("weights", Type::list(NUM), false),
                        ("min_distance", LEN, false),
                        ("seed", NUM, false),
                        ("selection", Type::list(Type::Bool), false),
                        ("density", NUM, false),
                        ("density_factors", Type::list(NUM), false),
                        ("smooth", Type::Bool, false),
                    ],
                    Type::Record(fields),
                );
            }
            Self::Sweep => vec![
                ("curve_normals", points_type(3, Unit::Number), false),
                ("points", points_type(3, Unit::Length), true),
                ("radius", LEN, true),
                ("radii", Type::list(LEN), false),
                ("tilts", Type::list(Type::angle()), false),
                ("profile", points_type(2, Unit::Number), false),
                ("sides", NUM, false),
                ("caps", Type::Bool, false),
            ],
            Self::Iso => vec![
                ("volume", volume::field_type(), true),
                ("threshold", NUM, true),
                ("inside_below", Type::Bool, false),
            ],
            Self::Simulate => {
                return (
                    vec![
                        ("points", points_type(3, Unit::Length), true),
                        ("velocities", points_type(3, Unit::Length), false),
                        ("forces", points_type(3, Unit::Length), false),
                        ("edges", points_type(2, Unit::Number), false),
                        ("inverse_masses", Type::list(NUM), false),
                        ("rest_lengths", Type::list(LEN), false),
                        ("iterations", NUM, false),
                        ("compliance", NUM, false),
                        ("duration", Type::duration(), true),
                        ("steps", NUM, false),
                        ("acceleration", pt.clone(), false),
                        ("drag", NUM, false),
                        ("floor_z", LEN, false),
                        ("collider", Series::ty(), false),
                        ("friction", NUM, false),
                        ("radius", LEN, false),
                        ("effectors", Type::list(dynamics::effector_type()), false),
                        ("restitution", NUM, false),
                    ],
                    Type::record([
                        ("points", points_type(3, Unit::Length)),
                        ("velocities", points_type(3, Unit::Length)),
                    ]),
                );
            }
            Self::Strands | Self::Hair => vec![
                ("roots", points_type(3, Unit::Length), true),
                ("length", LEN, true),
                ("width", LEN, true),
                ("direction", Type::vec(NUM, 3), false),
                ("directions", points_type(3, Unit::Number), false),
                ("curl", NUM, false),
                ("frizz", NUM, false),
                ("clump", NUM, false),
                ("guides", Type::list(points_type(3, Unit::Length)), false),
                ("count", NUM, false),
                ("segments", NUM, false),
                ("clump_radius", LEN, false),
                ("spread", NUM, false),
                ("bend", NUM, false),
                ("droop", NUM, false),
                ("blade_twist", NUM, false),
                ("taper", NUM, false),
                ("variation", NUM, false),
                ("wind", pt.clone(), false),
                ("seed", NUM, false),
            ],
            Self::Mesh => vec![
                ("points", points_type(3, Unit::Length), false),
                ("triangles", Type::list(Type::vec(NUM, 3)), false),
                ("normals", points_type(3, Unit::Number), false),
                ("uvs", points_type(2, Unit::Number), false),
                ("vertex_count", NUM, false),
                ("triangle_count", NUM, false),
            ],
            Self::Transform => vec![
                ("object", Series::input_type(), true),
                ("translation", pt, false),
                ("rotation", Type::vec(Type::angle(), 3), false),
                ("scale", Type::union_of([NUM, Type::vec(NUM, 3)]), false),
                ("rotation_order", Type::String, false),
            ],
            Self::Cube => vec![("size", LEN, false)],
            Self::Prism => vec![("size", pt, true)],
            Self::Sphere => vec![
                ("radius", LEN, false),
                ("samples", NUM, false),
                ("v_samples", NUM, false),
                ("alternate_fill", paint.clone(), false),
            ],
            Self::Torus => vec![
                ("radius", LEN, false),
                ("tube_radius", LEN, false),
                ("samples", NUM, false),
                ("v_samples", NUM, false),
                ("alternate_fill", paint.clone(), false),
            ],
            Self::Cylinder | Self::Cone => vec![
                ("radius", LEN, false),
                ("height", LEN, false),
                ("samples", NUM, false),
            ],
            Self::Line => vec![
                ("start", pt.clone(), true),
                ("end", pt, true),
                ("radius", LEN, false),
                ("samples", NUM, false),
            ],
            Self::Dot => vec![
                ("point", pt, true),
                ("radius", LEN, false),
                ("samples", NUM, false),
            ],
        };
        if self == Self::Strands {
            params.push(("spikelets", NUM, false));
        }
        if self == Self::Hair {
            params.retain(|(k, _, _)| !matches!(*k, "width" | "taper" | "blade_twist"));
            return (params, Type::list(points_type(3, Unit::Length)));
        }
        if matches!(
            self,
            Self::Sphere | Self::Torus | Self::Dot | Self::Strands | Self::Ribbon
        ) {
            params.push(("smooth", Type::Bool, false));
        }
        if self == Self::Mesh {
            params.extend(super::mesh_shader::Stage::ALL.map(|s| (s.parameter(), s.ty(), false)));
        }
        if self != Self::Transform {
            params.extend([
                ("fill", paint, false),
                ("lit", Type::Bool, false),
                ("texture", super::scene_texture::MeshTextureRef::ty(), false),
                ("ray_triplanar", Type::vec(LEN, 2), false),
                ("ray_grain", Type::vec(LEN, 2), false),
                ("ray_pbr", Type::Bool, false),
                ("ray_ior", NUM, false),
                ("ray_transmission", NUM, false),
                ("ray_subsurface", LEN, false),
                ("repeat_x", Type::Bool, false),
                ("repeat_y", Type::Bool, false),
            ]);
        }
        if self == Self::Mesh {
            params.push(("opaque", Type::Bool, false));
        }
        (params, Series::ty())
    }

    pub fn evaluate(
        self,
        args: &ArgMap,
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        let a = Args::new(args);
        match self {
            Self::Hull | Self::Boolean | Self::Raycast | Self::Proximity => {
                return surface::evaluate(self, a, reserve);
            }
            Self::Topology
            | Self::Paths
            | Self::Flip
            | Self::Delete
            | Self::Split
            | Self::SetPosition
            | Self::Smooth
            | Self::Blur
            | Self::SortFaces => return topology::evaluate(self, a, reserve),
            Self::GridField
            | Self::SdfPoints
            | Self::SdfMesh
            | Self::SampleGrid
            | Self::VoxelIndex
            | Self::SampleVoxel
            | Self::GridPoints
            | Self::ScatterVolume
            | Self::CombineGrid
            | Self::FilterGrid
            | Self::Gradient
            | Self::Curl
            | Self::Divergence
            | Self::Advect => return volume::evaluate(self, a, reserve),
            Self::Resample
            | Self::Arc
            | Self::Circle
            | Self::Spiral
            | Self::Star
            | Self::Bezier
            | Self::Nurbs
            | Self::Trim
            | Self::SampleCurve
            | Self::CurveInfo
            | Self::Fillet
            | Self::Reverse
            | Self::DivideCurve => return curves::evaluate(self, a, reserve),
            Self::Store
            | Self::Remove
            | Self::Rename
            | Self::Names
            | Self::Attribute
            | Self::EvaluateDomain
            | Self::SampleAttribute
            | Self::Gather
            | Self::Enable
            | Self::Statistics
            | Self::Accumulate => return attributes::evaluate(self, a, reserve),
            Self::Bounds
            | Self::Principal
            | Self::Nearest
            | Self::Cluster
            | Self::MergeDistance
            | Self::BoxSelection
            | Self::SphereSelection => return points::evaluate(self, a, reserve),
            Self::PickInstances | Self::PickStrandInstances => return instances::pick(self, a, reserve),
            Self::Instances
            | Self::StrandInstances
            | Self::InstanceBounds
            | Self::Prototype
            | Self::InstanceInfo
            | Self::EditInstances
            | Self::SetInstances
            | Self::Array
            | Self::RandomInstances => return instances::evaluate(self, a, reserve),
            Self::Groom | Self::Braid | Self::Ribbon | Self::HairProfile => {
                return strands::evaluate(self, a, reserve);
            }
            Self::Icosphere
            | Self::FillCurve
            | Self::Dual
            | Self::LoopSurface
            | Self::EdgeCurves
            | Self::ScaleFaces
            | Self::Normals
            | Self::Unwrap => return modeling::evaluate(self, a, reserve),
            Self::EulerRotation
            | Self::ToAxisAngle
            | Self::AxisAngle
            | Self::Align
            | Self::Axes
            | Self::InvertRotation
            | Self::MixRotation
            | Self::ComposeRotation
            | Self::EulerAngles
            | Self::RotateVector
            | Self::RandomRotation
            | Self::Matrix
            | Self::Decompose
            | Self::ApplyPoint
            | Self::ApplyDirection
            | Self::Homogeneous
            | Self::BitMath
            | Self::Project
            | Self::Unproject
            | Self::Determinant
            | Self::Svd
            | Self::Cartesian
            | Self::Polar
            | Self::CylinderPoint
            | Self::CylinderCoords => return algebra::evaluate(self, a, reserve),
            Self::MeshDensity
            | Self::GridNames
            | Self::GetGrid
            | Self::StoreGrid
            | Self::GridTransform
            | Self::GridBackground
            | Self::GridClip
            | Self::GridDeactivate
            | Self::GridActivate
            | Self::GridBoolean => return volume::evaluate(self, a, reserve),
            Self::Regions
            | Self::Borders
            | Self::AngleSmooth
            | Self::NormalSelect
            | Self::Follow
            | Self::Tangents
            | Self::UvSample
            | Self::Pack => return regions::evaluate(self, a, reserve),
            Self::Pencil
            | Self::EditPencil
            | Self::PencilLayer
            | Self::PencilCurves
            | Self::PencilFills
            | Self::PencilPaths => return drawing::evaluate(self, a, reserve),
            Self::GuideInfo
            | Self::Shrinkwrap
            | Self::DeformGuides
            | Self::GuideBlend
            | Self::InterpolateGuides
            | Self::PointsToCurves
            | Self::PointsToCurvesInfo
            | Self::CurveOfPoint
            | Self::PointsOfCurve
            | Self::OffsetPoint
            | Self::CurveTopology => return guides::evaluate(self, a, reserve),
            Self::Join
            | Self::Materials
            | Self::MaterialMask
            | Self::ReplacePaint
            | Self::Separate
            | Self::GroupFaces
            | Self::Collection
            | Self::EditCollection
            | Self::CollectionPlacement => return collection::evaluate(self, a, reserve),
            Self::Effector | Self::Forces => return dynamics::evaluate(self, a, reserve),
            Self::MapRange
            | Self::ScalarCurve
            | Self::VectorCurve
            | Self::ColorCurve
            | Self::Gamma
            | Self::Blackbody
            | Self::Ramp
            | Self::Pattern
            | Self::RadialTile => return fields::evaluate(self, a, reserve),
            Self::Spline | Self::EditSpline | Self::HandleSelection => {
                return splines::evaluate(self, a, reserve);
            }
            Self::Prune | Self::Expand => return volume::evaluate(self, a, reserve),
            Self::CurveNormals => return curves::evaluate(self, a, reserve),
            Self::Network
            | Self::Vertices
            | Self::MeshLine
            | Self::MeshCircle
            | Self::NetworkCurves => return network::evaluate(self, a, reserve),
            Self::Bevel => return bevel::evaluate(self, a, reserve),
            Self::MaterialIndex | Self::SetMaterialIndex | Self::Shading | Self::SetFaceSet => {
                return shading::evaluate(self, a, reserve);
            }
            Self::ModelMeshes | Self::BoneInfo | Self::ImageInfo => {
                return assets::evaluate(self, a, reserve);
            }
            Self::GlyphCurves | Self::FillContours => return modeling::evaluate(self, a, reserve),
            Self::Cloud | Self::CloudRadius | Self::CloudType | Self::SampleCloud => {
                return cloud::evaluate(self, a, reserve);
            }
            Self::SoundFrequencies => return spectrum::evaluate(self, a, reserve),
            Self::JoinBundle | Self::StoreBundle | Self::GetBundle | Self::BundlePaths => {
                return bundle::evaluate(self, a, reserve);
            }
            Self::Bake | Self::Restore => return bake::evaluate(self, a, reserve),
            Self::ViewportTransform
            | Self::Pointer
            | Self::LinearGizmo
            | Self::DialGizmo
            | Self::TransformGizmo => return handles::evaluate(self, a, reserve),
            Self::Strands | Self::Hair => return strands::generate(self, a, reserve),
            Self::Grid | Self::Subdivide | Self::Extrude | Self::Realize | Self::Sweep => {
                return geometry::evaluate(self, a, reserve);
            }
            Self::Density | Self::Iso => return volume::evaluate(self, a, reserve),
            Self::Simulate => return dynamics::solve(a, reserve),
            Self::Distribute => {
                return scatter::distribute(a, reserve);
            }
            Self::Mesh
            | Self::Transform
            | Self::Cube
            | Self::Prism
            | Self::Sphere
            | Self::Dot
            | Self::Line
            | Self::Torus
            | Self::Cone
            | Self::Cylinder => {}
        }
        if self == Self::Mesh {
            use super::mesh_shader::{Generator, Stage};
            if args.contains_key("texture") && args.contains_key("fragment") {
                return Err(
                    "Mesh3D cannot combine texture= with fragment=; call texture.sample(uv=...) inside fragment=".into(),
                );
            }
            let gen_fields: OrdMap<_, _> = Generator::COUNTS
                .into_iter()
                .chain(Generator::STAGES.map(Stage::parameter))
                .filter_map(|k| args.get(k).map(|v| (k.to_owned(), v.clone())))
                .collect();
            if !gen_fields.is_empty() {
                if ["points", "triangles", "normals", "uvs"]
                    .iter()
                    .any(|k| args.contains_key(*k))
                {
                    return Err(
                        "use GPU mesh generation arguments or explicit mesh geometry".into(),
                    );
                }
                let g = Generator::read(&Value::Record(gen_fields))?;
                reserve(point_cost(
                    g.vertex_count as usize + g.triangle_count as usize,
                ))?;
                let mut out = args.clone();
                out.insert("generator".into(), g.value());
                return mesh_value(Value::List(Vec::new().into()), out);
            }
            let (points, tris, normals, uvs) = (
                a.req("points")?,
                a.req("triangles")?,
                a.opt_list("normals")?,
                a.opt_list("uvs")?,
            );
            reserve(point_cost(
                points.list()?.len()
                    + tris.list()?.len()
                    + normals.map_or(0, |l| l.len())
                    + uvs.map_or(0, |l| l.len()),
            ))?;
            let positions = read_points::<3>(points, Unit::Length)?;
            if mesh_triangles(tris, positions.len())?.is_empty() {
                return Err("Mesh3D requires at least one triangle".into());
            }
            if normals.is_some_and(|n| n.len() != positions.len()) {
                return Err("Mesh3D requires one normal per vertex".into());
            }
            if uvs.is_some_and(|u| u.len() != positions.len()) {
                return Err("Mesh3D requires one UV coordinate per vertex".into());
            }
            return mesh_value(points.clone(), args.clone());
        }
        if self == Self::Transform {
            return transform(
                a.req("object")?,
                trs_model_matrix(args, "Transform3D")?,
                reserve,
            );
        }
        let textured = args.contains_key("texture");
        if matches!(self, Self::Cube | Self::Prism) {
            let size = if self == Self::Cube {
                [a.positive_f64("size", 120.)?; 3]
            } else {
                let s = read_vector(a.req("size")?, Unit::Length)?;
                if s.iter().any(|&side| side <= 0.) {
                    return Err("Prism dimensions must be positive".into());
                }
                s
            };
            if textured {
                reserve(point_cost(60))?;
                let [hx, hy, hz] = size.map(|s| s / 2.);
                let faces = [
                    (
                        [
                            [-hx, -hy, -hz],
                            [-hx, hy, -hz],
                            [hx, hy, -hz],
                            [hx, -hy, -hz],
                        ],
                        [0., 0., -1.],
                        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
                    ),
                    (
                        [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]],
                        [0., 0., 1.],
                        [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                    ),
                    (
                        [
                            [-hx, -hy, -hz],
                            [hx, -hy, -hz],
                            [hx, -hy, hz],
                            [-hx, -hy, hz],
                        ],
                        [0., -1., 0.],
                        [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                    ),
                    (
                        [[hx, hy, -hz], [-hx, hy, -hz], [-hx, hy, hz], [hx, hy, hz]],
                        [0., 1., 0.],
                        [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                    ),
                    (
                        [
                            [-hx, hy, -hz],
                            [-hx, -hy, -hz],
                            [-hx, -hy, hz],
                            [-hx, hy, hz],
                        ],
                        [-1., 0., 0.],
                        [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                    ),
                    (
                        [[hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz], [hx, -hy, hz]],
                        [1., 0., 0.],
                        [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                    ),
                ];
                let (mut points, mut normals, mut uvs, mut tris) = (
                    Vec::with_capacity(24),
                    Vec::with_capacity(24),
                    Vec::with_capacity(24),
                    Vec::with_capacity(12),
                );
                for (quad, normal, quad_uvs) in faces {
                    let base = points.len();
                    points.extend(quad);
                    normals.extend([normal; 4]);
                    uvs.extend(quad_uvs);
                    tris.extend([[base, base + 1, base + 2], [base, base + 2, base + 3]]);
                }
                let mut style = args.clone();
                style.insert("normals".into(), vector_list(&normals, Unit::Number)?);
                style.insert("uvs".into(), vector_list(&uvs, Unit::Number)?);
                return object(&points, &tris, &style);
            }
            reserve(point_cost(20))?;
            let points: [[f64; 3]; 8] = std::array::from_fn(|i| {
                std::array::from_fn(|ax| {
                    if i & (1 << ax) == 0 {
                        -size[ax] / 2.
                    } else {
                        size[ax] / 2.
                    }
                })
            });
            let tris: Vec<_> = [
                [0, 2, 3, 1],
                [4, 5, 7, 6],
                [0, 1, 5, 4],
                [2, 6, 7, 3],
                [0, 4, 6, 2],
                [1, 3, 7, 5],
            ]
            .into_iter()
            .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
            .collect();
            return object(&points, &tris, args);
        }
        let segments = a.usize_in(
            "samples",
            3,
            MAX_RESOLUTION,
            if self == Self::Dot { 12 } else { 24 },
        )?;
        let radius = a.positive_f64(
            "radius",
            match self {
                Self::Dot => 6.,
                Self::Line => 2.,
                _ => 60.,
            },
        )?;
        let (mut points, mut triangles) = (Vec::new(), Vec::new());
        if matches!(self, Self::Sphere | Self::Dot | Self::Torus) {
            let (torus, smooth) = (self == Self::Torus, a.bool_or("smooth", false)?);
            let rows = a.usize_in("v_samples", 3, MAX_RESOLUTION, (segments / 2).max(3))?;
            let tube = if torus {
                a.positive_f64("tube_radius", 20.)?
            } else {
                0.
            };
            let cols = segments + usize::from(textured);
            reserve(point_cost(
                cols * (rows + 1) * (3 + usize::from(smooth) + usize::from(textured)),
            ))?;
            let offset = if self == Self::Dot {
                DVec3::from_array(read_vector(a.req("point")?, Unit::Length)?)
            } else {
                DVec3::ZERO
            };
            let (mut normals, mut uvs) = (Vec::new(), Vec::new());
            let mut rings = Vec::new();
            for v in 0..=rows {
                if torus && v == rows && !textured {
                    rings.push(0);
                    break;
                }
                let pole = !torus && (v == 0 || v == rows);
                let (rad, vert) = if torus {
                    let (sin, cos) = (TAU * (v % rows) as f64 / rows as f64).sin_cos();
                    (cos, sin)
                } else if pole {
                    (0., if v == 0 { 1. } else { -1. })
                } else {
                    (PI * v as f64 / rows as f64).sin_cos()
                };
                let (ring, z) = if torus {
                    (radius + tube * rad, tube * vert)
                } else {
                    (radius * rad, radius * vert)
                };
                rings.push(points.len());
                for u in 0..if pole && !textured { 1 } else { cols } {
                    let (sin, cos) = (TAU * (u % segments) as f64 / segments as f64).sin_cos();
                    points.push((offset + DVec3::new(ring * cos, ring * sin, z)).to_array());
                    if smooth {
                        normals.push([rad * cos, rad * sin, vert]);
                    }
                    if textured {
                        uvs.push([u as f64 / segments as f64, v as f64 / rows as f64]);
                    }
                }
            }
            let vertex = |v: usize, u: usize| {
                rings[v]
                    + if !torus && !textured && (v == 0 || v == rows) {
                        0
                    } else {
                        u % cols
                    }
            };
            for v in 0..rows {
                for u in 0..segments {
                    let (a, b, c, d) = (
                        vertex(v, u),
                        vertex(v, u + 1),
                        vertex(v + 1, u + 1),
                        vertex(v + 1, u),
                    );
                    if torus {
                        triangles.extend([[a, b, c], [a, c, d]]);
                    } else {
                        if v != 0 {
                            triangles.push([a, c, b]);
                        }
                        if v + 1 != rows {
                            triangles.push([a, d, c]);
                        }
                    }
                }
            }
            let mut style = args.clone();
            if smooth {
                style.insert("normals".into(), vector_list(&normals, Unit::Number)?);
            }
            if textured {
                style.insert("uvs".into(), vector_list(&uvs, Unit::Number)?);
            }
            return object(&points, &triangles, &style);
        }
        let (center, height, rot) = if self == Self::Line {
            let start = DVec3::from_array(read_vector(a.req("start")?, Unit::Length)?);
            let end = DVec3::from_array(read_vector(a.req("end")?, Unit::Length)?);
            let dir = (end - start)
                .try_normalize()
                .ok_or("Line3D requires distinct endpoints")?;
            (
                (start + end) / 2.,
                start.distance(end),
                DQuat::from_rotation_arc(DVec3::Z, dir),
            )
        } else {
            (
                DVec3::ZERO,
                a.positive_f64("height", 130.)?,
                DQuat::IDENTITY,
            )
        };
        let cone = self == Self::Cone;
        let pose = |x, y, z| (center + rot * DVec3::new(x, y, z)).to_array();
        let (bottom, top) = (-height / 2., height / 2.);
        if textured {
            let cols = segments + 1;
            reserve(point_cost(cols * 8 + 4))?;
            let mut uvs = Vec::new();
            for (z, v_coord) in [(bottom, 1.0), (top, 0.0)] {
                let r = if cone && z == top { 0.0 } else { radius };
                for i in 0..cols {
                    let (sin, cos) = (TAU * (i % segments) as f64 / segments as f64).sin_cos();
                    points.push(pose(r * cos, r * sin, z));
                    uvs.push([i as f64 / segments as f64, v_coord]);
                }
            }
            for u in 0..segments {
                let (a, b) = (u, u + 1);
                if cone {
                    triangles.push([a, b, cols + u]);
                } else {
                    triangles.extend([[a, b, b + cols], [a, b + cols, a + cols]]);
                }
            }
            for &(z, v_sign, flip) in [(bottom, 1.0, true), (top, -1.0, false)]
                .iter()
                .take(if cone { 1 } else { 2 })
            {
                let cap_center = points.len();
                points.push(pose(0., 0., z));
                uvs.push([0.5, 0.5]);
                let ring = points.len();
                for i in 0..segments {
                    let (sin, cos) = (TAU * (i % segments) as f64 / segments as f64).sin_cos();
                    points.push(pose(radius * cos, radius * sin, z));
                    uvs.push([0.5 + 0.5 * cos, 0.5 + v_sign * 0.5 * sin]);
                }
                for i in 0..segments {
                    let next = (i + 1) % segments;
                    triangles.push(if flip {
                        [cap_center, ring + next, ring + i]
                    } else {
                        [cap_center, ring + i, ring + next]
                    });
                }
            }
            let mut style = args.clone();
            style.insert("uvs".into(), vector_list(&uvs, Unit::Number)?);
            return object(&points, &triangles, &style);
        }
        reserve(point_cost(segments * 6 + 2))?;
        for z in [bottom, top].into_iter().take(if cone { 1 } else { 2 }) {
            for i in 0..segments {
                let (sin, cos) = (TAU * (i % segments) as f64 / segments as f64).sin_cos();
                points.push(pose(radius * cos, radius * sin, z));
            }
        }
        let base = points.len();
        points.extend([pose(0., 0., bottom), pose(0., 0., top)]);
        if !cone {
            push_quad_ring(&mut triangles, 0, segments, segments);
        }
        for a in 0..segments {
            let b = (a + 1) % segments;
            triangles.push([base, b, a]);
            triangles.push(if cone {
                [a, b, base + 1]
            } else {
                [base + 1, a + segments, b + segments]
            });
        }
        object(&points, &triangles, args)
    }
}

fn object(points: &[[f64; 3]], triangles: &[[usize; 3]], args: &ArgMap) -> Result<Value, String> {
    let mut args = args.clone();
    args.insert("triangles".into(), triangle_list(triangles));
    mesh_value(vector_list(points, Unit::Length)?, args)
}

fn mesh_value(points: Value, mut args: ArgMap) -> Result<Value, String> {
    args.entry("lit".into()).or_insert(Value::Bool(true));
    series_value("mesh", points, 0, &args)
}
