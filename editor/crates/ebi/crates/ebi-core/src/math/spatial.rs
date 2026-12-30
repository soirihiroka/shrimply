//! World-space meshes, solid geometry and transformations shared by 3D scenes.
mod algebra;
mod arcs;
mod assets;
pub(crate) mod attributes;
mod bake;
mod batch_rows;
mod bevel;
mod blend;
mod blur;
mod bundle;
mod cloud;
mod collection;
mod compare;
mod context;
mod control_shapes;
mod curve_fields;
mod curve_info;
mod curve_properties;
mod curve_read;
mod curves;
mod drawing;
mod dynamics;
mod elements;
mod face_sites;
mod factorization;
pub mod field_context;
mod field_domain;
mod fields;
mod fillet;
mod geometry;
mod geometry_bounds;
mod geometry_domain;
mod grid_fields;
mod grid_frame;
mod groom;
mod guides;
mod handles;
mod instances;
mod join;
mod list;
mod logic;
mod lookup;
mod map_range;
mod mapping;
mod matrices;
mod mesh_query;
mod modeling;
mod named;
mod network;
mod numeric;
mod nurbs;
mod orientation;
mod palette;
mod placements;
mod points;
mod poisson;
mod propagate;
mod radial;
mod rasterize;
mod read_geometry;
mod regions;
mod restore;
mod rotate_hair;
mod rotations;
mod scale_elements;
mod shading;
mod sockets;
mod spectrum;
mod splines;
mod transform_geometry;

mod gabor;
mod patterns;
mod random_field;
mod scatter;
mod scatter_frames;
mod statistics;
mod strands;
mod surface;
mod switch;
mod texture;
mod topology;
mod typed_grid;
mod vector_math;
mod volume;
mod voronoi;
mod voxel_context;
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
pub use grid_frame::grid_basis;
use imbl::OrdMap;
use panko::{DMat4, DQuat, DVec3, EulerRot};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
pub use volume::{grid_size, voxel_count};

pub fn density_type() -> Type {
    Type::record([("density", volume::field_type()), ("extinction", NUM)])
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RayGrid {
    pub source: std::sync::Arc<Value>,
    pub grid: std::sync::Arc<panko::math::landscape::DensityGrid>,
}

pub fn density_grid(input: &Value) -> Result<RayGrid, String> {
    let a = Args::new(input.fields()?);
    let scale = a.f64("extinction")?;
    let field = Args::new(a.req("density")?.fields()?);
    let (size, n) = grid_size(field)?;
    if scale < 0.
        || !scale.is_finite()
        || field.f64("background")? != 0.
        || field.list("active")?.len() != n
    {
        return Err("ray_grid requires nonnegative extinction, zero exterior density and one active flag per voxel".into());
    }
    let grid = panko::math::landscape::DensityGrid {
        origin: read_vector::<3>(field.req("origin")?, Unit::Length)?.map(|x| x as f32),
        basis: grid_basis(field)?.map(|basis| basis.map(|axis| axis.map(|x| x as f32))),
        spacing: field.positive_f64("spacing", 0.)? as f32,
        size: size.map(|n| n as u32),
        samples: volume::read_values(field, n)?
            .into_iter()
            .map(|v| (v * scale) as f32)
            .collect(),
    };
    grid.validate()?;
    Ok(RayGrid {
        source: std::sync::Arc::new(input.clone()),
        grid: std::sync::Arc::new(grid),
    })
}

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
        PickInfo => ("PickInstancesInfo3D", "Pick mesh or model batches and gather source point indices, prototype slots and fields."),
        PickStrandInfo => ("PickStrandInstancesInfo3D", "Pick strand batches and gather source point indices, prototype slots and fields."),
        PickInstances => ("PickInstances3D", "Place the mesh or model selected by each signed index and batch by prototype."),
        PickStrandInstances => ("PickStrandInstances3D", "Place the strand profile group selected by each signed index and batch by prototype."),
        StrandInstances => ("StrandInstances3D", "Place a shared analytic strand profile batch on points or affine transforms."),
        Instances => ("InstanceOnPoints3D", "Place an object on points with optional local Z alignment and per-point scales."),
        LandscapeSample => ("SampleLandscape3D", "Project sites or world points onto the implicit bed and sample footprint normals."),
        Distribute => ("DistributeOnFaces3D", "Sample a triangle mesh by weighted area, returning stable surface coordinates and normals."),
        Resample => ("ResampleCurve3D", "Space points evenly by distance along a polyline."),
        Sweep => ("CurveToMesh3D", "Sweep circular profiles along a 3D curve with a parallel-transport frame."),
        Density => ("PointsToVolume3D", "Sample compact radial point kernels into an X-fastest density field."),
        Iso => ("VolumeToMesh3D", "Extract an indexed isosurface from a scalar grid using surface nets."),
        Simulate => ("SimulatePoints3D", "Advance points with per-point forces, drag, floor collisions and XPBD distance constraints."),
        Hull => ("ConvexHull3D", "Construct a convex hull around a world-space point cloud."),
        Boolean => ("MeshBoolean3D", "Combine two closed oriented triangle meshes by union, intersection or difference."),
        Raycast => ("Raycast3D", "Return surface hits with source indices, distances, normals and face coordinates."),
        Proximity => ("GeometryProximity3D", "Project query points to grouped points, edges or faces."),
        NearestSurface => ("SampleNearestSurface3D", "Sample typed fields at the nearest point on each matching surface."),
        CornersOfEdge => ("CornersOfEdge3D", "Find a ranked outgoing corner and incidence count for each edge."),
        CornersOfFace => ("CornersOfFace3D", "Find a ranked corner and corner count for each face."),
        CornersOfVertex => ("CornersOfVertex3D", "Find a ranked incident corner and count for each vertex."),
        EdgesOfVertex => ("EdgesOfVertex3D", "Find a ranked incident edge and count for each vertex."),
        EdgesOfCorner => ("EdgesOfCorner3D", "Read both the outgoing and incoming edge at each corner."),
        FaceOfCorner => ("FaceOfCorner3D", "Read the face and local position of each corner."),
        VertexOfCorner => ("VertexOfCorner3D", "Read the vertex of each corner."),
        OffsetCornerInFace => ("OffsetCornerInFace3D", "Step around the face of each corner with signed offsets."),
        ScaleElements => ("ScaleElements3D", "Scale connected regions of selected faces or edges about their shared centers."),
        Topology => ("MeshTopology3D", "Read triangle connectivity, edge lengths and angles, face areas, normals, and islands."),
        Paths => ("ShortestEdgePaths3D", "Find a minimum-cost route to any endpoint along mesh edges."),
        Flip => ("FlipFaces3D", "Reverse the winding of selected faces."),
        Delete => ("DeleteFaces3D", "Remove selected triangles and unused vertices."),
        SplitEdges => ("SplitEdges3D", "Disconnect triangle fans along selected edges."),
        Split => ("SplitFaces3D", "Detach selected triangles by duplicating their vertices."),
        SetPosition => ("SetPosition3D", "Replace or offset selected mesh, network, point or curve positions."),
        Smooth => ("SmoothGeometry3D", "Smooth selected positions by iterated neighbor averaging."),
        Blur => ("BlurAttribute3D", "Diffuse numeric or color values over neighboring mesh or curve elements."),
        GridField => ("FieldToGrid3D", "Evaluate one or more typed voxel fields on a finite lattice or an existing grid topology."),
        SdfPoints => ("PointsToSdfGrid3D", "Compute signed distances to a union of spheres in points."),
        SdfMesh => ("MeshToSdfGrid3D", "Compute signed distances to an oriented solid mesh in points."),
        Poisson => ("GridSolvePoisson3D", "Solve the discrete Poisson equation with value, gradient or mixed boundaries on active voxels."),
        Rasterize => ("RasterizePoints3D", "Deposit scalar, vector and velocity fields onto a common grid with a compact kernel."),
        SampleGrid => ("SampleGrid3D", "Sample a typed grid at world positions with a chosen interpolation kernel."),
        GridPoints => ("GridToPoints3D", "Extract voxel centers above a threshold."),
        ScatterVolume => ("DistributeInVolume3D", "Scatter points by nonnegative grid density."),
        CombineGrid => ("SdfGridBoolean3D", "Combine equal-lattice signed distance grids or scalar fields."),
        FilterGrid => ("FilterGrid3D", "Apply mean, median, Laplacian, morphology, offset, curvature flow, fillet or Poisson relaxation."),
        Gradient => ("GridGradient3D", "Differentiate a sampled scalar field with respect to position."),
        Curl => ("GridCurl3D", "Compute the curl of a sampled vector field."),
        Divergence => ("GridDivergence3D", "Compute the divergence of a sampled vector field."),
        Advect => ("AdvectGrid3D", "Transport a scalar field by semi-Lagrangian backtracing."),
        Arc => ("Arc3D", "Sample an arc by angles or through three positions."),
        ArcInfo => ("ArcInfo3D", "Sample an arc and return its plane, circle and cyclic state."),
        CircleInfo => ("CurveCircleInfo3D", "Return the circle controls, plane, center and radius."),
        CurveLine => ("CurveLine3D", "Build a line by endpoints or a direction and length."),
        Quadrilateral => ("Quadrilateral3D", "Create the four ordered controls of a closed quadrilateral."),
        Quadratic => ("QuadraticBezier3D", "Evaluate a quadratic curve from three points."),
        StarInfo => ("StarCurveInfo3D", "Return a twisted star with a mask identifying its outer tips."),
        BezierSegment => ("BezierSegment3D", "Make an editable cubic segment from absolute or relative handles."),
        FilletCurves => ("FilletCurves3D", "Round selected controls of open or cyclic curves with polyline or Bezier fillets."),
        Circle => ("CurveCircle3D", "Create a closed circle from a radius or three points."),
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
        Store => ("StoreNamedAttribute3D", "Store a named field on a selected geometry domain."),
        Remove => ("RemoveNamedAttribute3D", "Remove a named geometry field."),
        Rename => ("RenameAttribute3D", "Rename a geometry field without changing its domain."),
        Names => ("AttributeNames3D", "Return the names of the fields carried by geometry."),
        HasAttribute => ("HasNamedAttribute3D", "Test whether a named geometry attribute exists."),
        Attribute => ("NamedAttribute3D", "Read a named field, optionally adapting its domain by incidence."),
        EvaluateDomain => ("EvaluateOnDomain3D", "Convert a typed field between geometry domains."),
        Gather => ("SampleIndex3D", "Gather values by zero-based indices with optional clamping or an explicit fallback."),
        Enable => ("EnableOutput3D", "Expose a typed optional value when a procedural output is enabled."),
        SampleAttribute => ("SampleAttribute3D", "Interpolate a mesh field at barycentric surface coordinates."),
        FieldStatistics => ("FieldStatistics3D", "Broadcast component-wise statistics to every element of each signed group."),
        Statistics => ("AttributeStatistic3D", "Compute sum, mean, variance, median, extrema and standard deviation."),
        Accumulate => ("AccumulateField3D", "Compute inclusive and exclusive sums within each group."),
        Bounds => ("BoundingBox3D", "Compute axis-aligned bounds of geometry or a point set."),
        Principal => ("PrincipalComponents3D", "Compute covariance axes and variances in descending order."),
        Nearest => ("SampleNearest3D", "Find nearest points within groups, excluding self in same-set queries."),
        Cluster => ("ClusterByDistance3D", "Group by representative radius or connected distance and return centroids and source IDs."),
        MergePoints => ("MergePoints3D", "Merge selected points by group ID and reduce their fields."),
        MergeDistance => ("MergeByDistance3D", "Weld nearby vertices and discard collapsed and duplicate faces."),
        BoxSelection => ("BoxSelection3D", "Select points inside an axis-aligned box."),
        SphereSelection => ("SphereSelection3D", "Select points inside a sphere."),
        Compare => ("Compare3D", "Compare scalar, vector or color fields to build a selection."),
        Math => ("Math3D", "Evaluate scalar math on broadcast fields."),
        Clamp => ("Clamp3D", "Limit a numeric field using per-row bounds."),
        FloatToInt => ("FloatToInt3D", "Convert a float field into signed integers with a rounding mode."),
        BooleanMath => ("BooleanMath3D", "Combine Boolean selections row by row."),
        IntegerMath => ("IntegerMath3D", "Evaluate signed integer field operations."),
        BitMathField => ("BitMath3D", "Combine bits, shift or rotate signed integer fields."),
        VectorMath => ("VectorMath3D", "Evaluate vector math on XYZ fields."),
        CombineXYZ => ("CombineXYZ3D", "Assemble an XYZ field from components."),
        SeparateXYZ => ("SeparateXYZ3D", "Split vectors into three scalar fields."),
        GetVectorComponent => ("GetVectorComponent3D", "Read one component per vector by signed index."),
        Switch => ("Switch3D", "Choose between two typed values or fields."),
        IndexSwitch => ("IndexSwitch3D", "Select a typed branch by integer index."),
        Menu => ("Menu3D", "Create symbolic menu keys for a scalar or field."),
        MenuSwitch => ("MenuSwitch3D", "Choose by menu key and expose a selection mask per branch."),
        FilterList => ("FilterList3D", "Split values and fields by selection, preserving source indices."),
        SortList => ("SortList3D", "Order selected list entries by group and weight."),
        GetListItem => ("GetListItem3D", "Read one or several items with a typed fallback and validity."),
        CombineList => ("CombineList3D", "Combine homogeneous values or concatenate lists."),
        EvaluateAtIndex => ("EvaluateAtIndex3D", "Evaluate typed columns at indices, returning validity and neutral values for misses."),
        FieldToList => ("FieldToList3D", "Materialize typed columns and constants for a requested count."),
        InputTangent => ("CurveTangent3D", "Read unit tangents on polyline controls or average them per curve."),
        CurveLength => ("CurveLength3D", "Sum the lengths of all curves, including closing segments."),
        SplineLength => ("SplineLength3D", "Read per-spline arc lengths and control counts."),
        SplineParameter => ("SplineParameter3D", "Read arc factors, distances and indices across curves."),
        EndpointSelection => ("EndpointSelection3D", "Select a prefix and suffix of each spline."),
        InputRadius => ("Radius3D", "Read point or curve radii on their geometry domain."),
        InputTilt => ("CurveTilt3D", "Read tilt angles at controls or averaged over each curve."),
        InputCyclic => ("SplineCyclic3D", "Read closed spline flags on curves or points."),
        SetCurveRadius => ("SetCurveRadius3D", "Set selected curve control radii."),
        SetCurveTilt => ("SetCurveTilt3D", "Set selected curve control tilts."),
        SetCyclic => ("SetSplineCyclic3D", "Open or close selected curves."),
        InputPosition => ("Position3D", "Read positions on a geometry domain."),
        InputNormal => ("Normal3D", "Read surface or curve normals on a geometry domain."),
        DomainSize => ("DomainSize3D", "Count points, edges, faces, corners, curves and instances in geometry."),
        InputIndex => ("Index3D", "Return the current row index on a geometry domain."),
        InputId => ("Id3D", "Read stable point or instance IDs, falling back to row indices."),
        SetId => ("SetId3D", "Assign signed IDs to selected points or instances."),
        CaptureAttribute => ("CaptureAttribute3D", "Attach typed fields to geometry for subsequent element operations."),
        DuplicateElements => ("DuplicateElements3D", "Copy selected elements with per-element amounts, returning source and copy indices."),
        SortElements => ("SortElements3D", "Stably sort selected elements by group and weight in selected slots."),
        SeparateGeometry => ("SeparateGeometry3D", "Split elements and their fields into selected and inverted results."),
        DeleteGeometry => ("DeleteGeometry3D", "Remove selected elements and carry their fields onto the survivors."),
        SortFaces => ("SortFaces3D", "Stably sort selected faces by weights and preserve domain attributes."),
        InstanceBounds => ("InstanceBounds3D","Compute world bounds of the local bounding box for every mesh instance."),
        Prototype => ("InstanceReference3D","Extract the shared object with its placement reset to identity."),
        InstanceInfo => ("InstanceInfo3D", "Read instance translations, rotations, scales and affine matrices."),
        InstancePoints => ("InstancesToPoints3D", "Extract selected instance origins, radii, fields, transforms and batch indices."),
        TranslateInstances => ("TranslateInstances3D","Translate selected instances in local or world coordinates."),
        RotateInstances => ("RotateInstances3D","Rotate selected instances around local or world pivots."),
        ScaleInstances => ("ScaleInstances3D","Scale selected instances about local or world centers."),
        EditInstances => ("TransformInstances3D", "Apply world or local transforms to selected placements."),
        SetInstances => ("SetInstanceTransforms3D", "Replace the placement matrices of a shared object."),
        Array => ("Array3D", "Place a regular row of objects along an offset."),
        RandomInstances => ("RandomizeTransforms3D", "Apply deterministic translation, rotation and uniform scale variation."),
        CurvesInfo => ("CurvesInfo3D", "Read lengths, spline parameters, point frames and endpoint masks across a curve set."),
        RestoreLengths => ("RestoreCurveSegmentLength3D","Restore segment lengths from reference positions with a controllable pin."),
        Redistribute => ("RedistributeCurvePoints3D","Redistribute curve points by length with optional feature weighting."),
        RotateHair => ("RotateHairCurves3D","Rotate curves about their roots with seeded angular variation."),
        RollHair => ("RollHairCurves3D","Roll hair along a moving frame with taper, depth and seeded orientation."),
        SmoothHair => ("SmoothHairCurves3D","Smooth controls along each strand with weighted iterations, tip locks and optional length restoration."),
        StraightenHair => ("StraightenHairCurves3D","Move controls toward a strand target with arc-length falloff and optional length restoration."),
        DisplaceHair => ("DisplaceHairCurves3D","Offset controls using shaped vector fields and optional surface normals."),
        FrizzHair => ("FrizzHairCurves3D","Apply seeded offsets in each local curve frame and return the resulting displacements."),
        Groom => ("GroomHair3D", "Smooth, straighten, rotate, displace or twist guides with optional segment-length restoration."),
        Braid => ("BraidHair3D", "Create interleaved plaits around a polyline using a parallel-transport frame."),
        HairProfile => ("SetHairCurveProfile3D", "Shape radii along editable guides by arc length for analytic strand rendering."),
        Ribbon => ("HairToMesh3D", "Render editable guide curves as tapered ribbon meshes with longitudinal UVs."),
        Icosphere => ("Icosphere3D", "Subdivide an icosahedron and project to a sphere."),
        FillCurve => ("FillCurve3D", "Tessellate a planar 3D polygon with the Ika path tessellator."),
        Dual => ("DualMesh3D", "Connect face centers around each vertex of a closed manifold."),
        LoopSurface => ("SubdivisionSurface3D", "Apply Loop subdivision to a triangle surface."),
        MeshPoints => ("MeshToPoints3D", "Sample vertices, edge midpoints, face centers or corners with radii and typed fields."),
        EdgeCurvesInfo => ("MeshToCurvesInfo3D", "Extract edge chains or face loops with cyclic flags, vertex indices and point fields."),
        EdgeCurves => ("MeshToCurves3D", "Trace connected selected edges into ordered maximal polylines."),
        ScaleFaces => ("ScaleFaces3D", "Scale selected triangles around their centers, separating their vertices."),
        Normals => ("SetMeshNormals3D", "Set explicit point normals or derive smooth or flat shading."),
        Unwrap => ("BoxProjectUV3D", "Create per-face box-projection UV coordinates on a triangle mesh."),
        EulerRotations => ("EulerRotations3D", "Convert XYZ angle rows to XYZW rotations in a fixed-axis order."),
        RotationsToEuler => ("RotationsToEuler3D", "Convert XYZW rotations to XYZ angle rows."),
        AxisAngleRotations => ("AxisAngleRotations3D", "Make rotations from axis vectors and angles."),
        RotationsToAxisAngle => ("RotationsToAxisAngle3D", "Extract axes and angles from rotation rows."),
        QuaternionToRotation => ("QuaternionToRotation3D", "Normalize quaternion components into XYZW rotation rows."),
        RotationToQuaternion => ("RotationToQuaternion3D", "Separate XYZW rotations into four component fields."),
        AlignRotations => ("AlignRotations3D", "Align an axis with a target vector around a fixed or automatic pivot."),
        AxesToRotations => ("AxesToRotations3D", "Construct rotations from primary and secondary axis fields."),
        InvertRotations => ("InvertRotations3D", "Invert each unit quaternion."),
        MixRotations => ("MixRotations3D", "Interpolate rotation fields on the shortest arc with optional factor clamping."),
        ComposeRotations => ("ComposeRotations3D", "Apply a second rotation in global or local space."),
        RotateVectors => ("RotateVectors3D", "Apply quaternion rotations to vector rows."),
        CombineMatrix => ("CombineMatrix3D", "Build homogeneous matrices from sixteen component fields in column order."),
        SeparateMatrix => ("SeparateMatrix3D", "Extract sixteen fields from four-column matrices."),
        CombineTransforms => ("CombineTransforms3D", "Compose translation, rotation and scale fields into homogeneous matrices."),
        SeparateTransforms => ("SeparateTransforms3D", "Extract translation, rotation and nonnegative axis lengths."),
        MultiplyMatrices => ("MultiplyMatrices3D", "Multiply corresponding homogeneous matrices in a times b order."),
        TransposeMatrices => ("TransposeMatrices3D", "Transpose each four-column matrix."),
        InvertMatrices => ("InvertMatrices3D", "Return inverse matrices and an invertibility mask."),
        MatrixDeterminants => ("MatrixDeterminants3D", "Calculate the determinant of each four-column matrix."),
        MatrixSvdFields => ("MatrixSvdFields3D", "Factor each linear part into U, singular values and V."),
        TransformPoints => ("TransformPoints3D", "Transform points with translation and no perspective division."),
        ProjectPoints => ("ProjectPoints3D", "Project points by dividing XYZ by the magnitude of W."),
        TransformDirections => ("TransformDirections3D", "Transform vectors with no translation or normalization."),
        InstanceMatrices => ("InstanceMatrices3D", "Convert homogeneous affine transforms to compact placement matrices."),
        HomogeneousMatrices => ("HomogeneousMatrices3D", "Extend compact placement matrices with a homogeneous row."),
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
        GridTransform => ("SetGridTransform3D", "Set the affine index-to-world matrix or change individual lattice components without resampling."),
        GridBackground => ("SetGridBackground3D", "Change the exterior and inactive voxel value."),
        GridClip => ("ClipGrid3D", "Keep active voxels in an axis-aligned region."),
        GridDeactivate => ("DeactivateVoxels3D", "Deactivate selected voxels."),
        GridActivate => ("VoxelizeGrid3D", "Activate all voxels in a finite grid."),
        GridBoolean => ("GridTopologyBoolean3D", "Combine the active regions of aligned grids."),
        Regions => ("EdgesToFaceGroups3D", "Flood connected face groups across edges outside a boundary mask."),
        Borders => ("FaceGroupBoundaries3D", "Return an edge mask separating different face groups."),
        AngleSmooth => ("SmoothByAngle3D", "Split sharp edges into separate shading fans and recompute smooth normals."),
        NormalSelect => ("NormalSelection3D", "Select triangle normals in a cone."),
        PathSelection => ("EdgePathsToSelection3D", "Select network or mesh edges visited by successor paths."),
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
        GuideMap => ("CreateGuideIndexMap3D", "Select spaced roots per group and map each strand to its nearest selected guide."),
        Clump => ("ClumpHairCurves3D", "Clump editable strands around transported guide curves with shaped falloff and optional segment restoration."),
        GuideInfo => ("HairAttachmentInfo3D", "Locate curve roots on a mesh with reusable face and barycentric coordinates."),
        Shrinkwrap => ("ShrinkwrapHair3D", "Wrap selected strands to nearest faces, optionally preserving the roots."),
        DeformGuides => ("DeformCurvesOnSurface3D", "Move guides with a deforming mesh using face anchors and orthogonal frames."),
        CurveToPoints => ("CurveToPoints3D", "Sample evaluated curves by count or spacing with tangent frames, instancing transforms and interpolated fields."),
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
        MixColor => ("MixColor3D", "Blend scene-linear color fields while preserving high dynamic range."),
        LinearRamp => ("LinearColorRamp3D", "Sample scene-linear RGB, HSV or HSL color stops with independent alpha."),
        LinearGamma => ("LinearGamma3D", "Apply a per-row power to scene-linear colors and retain alpha."),
        CombineColor => ("CombineColor3D", "Combine RGB, HSV or HSL fields and alpha into scene-linear colors."),
        SeparateColor => ("SeparateColor3D", "Separate scene-linear colors into RGB, HSV or HSL fields and alpha."),
        LinearRgbCurve => ("LinearRgbCurves3D", "Map scene-linear channels through combined and individual curves."),
        VectorMapRange => ("VectorMapRange3D", "Remap XYZ fields between independent component ranges."),
        MapRange => ("MapRange3D", "Remap scalar values between two ranges with optional clamping and easing."),
        ScalarCurve => ("FloatCurve3D", "Apply a linear or Bézier transfer curve to a numeric field."),
        VectorCurve => ("VectorCurves3D", "Apply independent transfer curves to XYZ components."),
        ColorCurve => ("RgbCurves3D", "Apply independent transfer curves to RGB channels while retaining opacity."),
        Gamma => ("Gamma3D", "Raise each RGB channel to a nonnegative exponent."),
        Blackbody => ("Blackbody3D", "Approximate peak-normalized visible sRGB for temperatures in Kelvin."),
        Ramp => ("ColorRamp3D", "Sample an evenly spaced or nonuniform color ramp across a numeric field."),
        GaborTexture => ("GaborTexture3D", "Sample oriented 2D or 3D Gabor noise, phase and intensity at points."),
        GradientTexture => ("GradientTexture3D", "Evaluate a gradient at each texture coordinate."),
        BrickTexture => ("BrickTexture3D", "Sample staggered bricks and smooth mortar with a row-dependent width."),
        CheckerTexture => ("CheckerTexture3D", "Select between two color fields on alternating three-dimensional cells."),
        MagicTexture => ("MagicTexture3D", "Sample a recursively distorted color pattern."),
        HashValue => ("HashValue3D", "Derive signed integer IDs from typed values and a seed."),
        RandomFloat => ("RandomFloat3D", "Sample a scalar range for each stable ID."),
        RandomInt => ("RandomInt3D", "Sample inclusive integer bounds for each stable ID."),
        RandomVector => ("RandomVector3D", "Sample three independent ranges for each stable ID."),
        RandomBool => ("RandomBool3D", "Test per-ID probabilities against deterministic samples."),
        VoronoiTexture => ("VoronoiTexture3D", "Sample cell features, colors and nearest positions in one to four dimensions."),
        WhiteTexture => ("WhiteNoiseTexture3D", "Sample independent white noise and linear color at one to four coordinates."),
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
        SampleCurves => ("SampleCurves3D", "Query positions, frames and fields by factor or distance on indexed curves or across their combined length."),
        ResampleCurves => ("ResampleCurves3D", "Redistribute selected curves by count or length while interpolating their point fields."),
        TrimCurves => ("TrimCurves3D", "Clip selected curves by arc length or factor, including intervals across a cyclic seam."),
        DivideCurves => ("SubdivideCurves3D", "Subdivide selected curves with uniform or per-edge cuts, interpolating point fields."),
        ReverseCurves => ("ReverseCurves3D", "Reverse the point order and fields of selected curves."),
        DivideSpline => ("SubdivideSpline3D", "Insert controls along an editable spline, splitting cubic handles and transferring its fields."),
        TrimSpline => ("TrimSpline3D", "Keep an arc-length interval, preserving editable spans or converting trimmed NURBS to poly."),
        ResampleSpline => ("ResampleSpline3D", "Build an editable poly spline from evaluated points or equal-distance samples."),
        ReverseSpline => ("ReverseSpline3D", "Reverse an editable spline and exchange its incoming and outgoing handles."),
        GridInfo => ("GridInfo3D", "Read a typed grid’s index-to-world transform, axis lengths, basis and background."),
        GridPointsInfo => ("GridToPointsInfo3D", "Extract active voxel centers, typed values, XYZ coordinates and flat indices."),
    }
}

const LEN: Type = Type::Numeric(Unit::Length);
const NUM: Type = Type::Numeric(Unit::Number);
const MAX_RESOLUTION: usize = 96;
type ArgMap = OrdMap<String, Value>;

/// Parse optional uniform scalar or `[sx, sy, sz]` non-uniform positive 3D scale.
pub fn read_scale_vec3(args: &ArgMap, label: &str) -> Result<DVec3, String> {
    scale_vec3(Args::new(args).opt("scale"), label)
}

fn scale_vec3(value: Option<&Value>, label: &str) -> Result<DVec3, String> {
    let scale = match value {
        None => return Ok(DVec3::ONE),
        Some(v @ (Value::List(_) | Value::Array { .. })) => read_vector(v, Unit::Number)?,
        Some(v) => [super::to_f64(v.number()?.value)?; 3],
    };
    if !scale.iter().all(|&v| v.is_finite() && v > 0.) {
        return Err(format!(
            "{label} scale components must be finite and positive"
        ));
    }
    Ok(DVec3::from_array(scale))
}

/// Build an affine `DMat4` from optional `translation`, `rotation` (XYZ degrees), and `scale`.
pub fn trs_model_matrix(args: &ArgMap, label: &str) -> Result<DMat4, String> {
    trs_with_scale(args, read_scale_vec3(args, label)?)
}

fn trs_with_scale(args: &ArgMap, scale: DVec3) -> Result<DMat4, String> {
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
    cubic_sample(a, b, c, d, t).0
}

// Both quantities come from the two points of the penultimate de Casteljau
// row. The chord is one third of the derivative in the original parameter.
fn cubic_sample(a: DVec3, b: DVec3, c: DVec3, d: DVec3, t: f64) -> (DVec3, DVec3) {
    let mid = b.lerp(c, t);
    let l = a.lerp(b, t).lerp(mid, t);
    let r = mid.lerp(c.lerp(d, t), t);
    (l.lerp(r, t), r - l)
}

fn push_quad_ring(tris: &mut Vec<[usize; 3]>, start: usize, next: usize, segments: usize) {
    for u in 0..segments {
        let (a, b) = (start + u, start + (u + 1) % segments);
        let (c, d) = (next + u, next + (u + 1) % segments);
        tris.extend([[a, b, d], [a, d, c]]);
    }
}

fn box_object(lo: DVec3, hi: DVec3, args: &ArgMap) -> Result<Value, String> {
    let points: [[f64; 3]; 8] = std::array::from_fn(|i| {
        std::array::from_fn(|ax| if i & (1 << ax) == 0 { lo[ax] } else { hi[ax] })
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
    object(&points, &tris, args)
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

pub(crate) fn selection_type() -> Type {
    Type::union_of([Type::Bool, Type::list(Type::Bool)])
}

pub(crate) fn checked_result(
    op: Op,
    args: &std::collections::BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    if propagate::supports(op) {
        if args.contains_key("geometry") {
            return propagate::checked_result(op, args, result);
        }
        if propagate::requires_object(op) && !args.contains_key("object") {
            return Err("supply object or geometry".into());
        }
    }
    match op {
        Op::CornersOfEdge
        | Op::CornersOfFace
        | Op::CornersOfVertex
        | Op::EdgesOfVertex
        | Op::EdgesOfCorner
        | Op::FaceOfCorner
        | Op::VertexOfCorner
        | Op::OffsetCornerInFace
        | Op::Topology
        | Op::Paths
        | Op::Follow
        | Op::PathSelection
        | Op::ScaleElements => mesh_query::checked_result(op, args, result),
        Op::Transform => transform_geometry::checked_result(args, result),
        Op::Bounds if args.contains_key("geometry") => {
            geometry_bounds::checked_result(args, result)
        }
        Op::Bounds if !args.contains_key("points") || args.contains_key("use_radius") => {
            Err("supply points or geometry. use_radius requires geometry".into())
        }
        Op::EvaluateDomain => geometry_domain::checked_result(args),
        Op::Store | Op::Remove | Op::Rename | Op::Names | Op::Attribute | Op::HasAttribute => {
            named::checked_result(op, args, result)
        }
        Op::CurveOfPoint
        | Op::PointsOfCurve
        | Op::OffsetPoint
        | Op::CurveTopology
        | Op::InputTangent
        | Op::CurveLength
        | Op::SplineLength
        | Op::SplineParameter
        | Op::EndpointSelection
        | Op::CurvesInfo => curve_read::checked_result(op, args, result),
        Op::InputRadius
        | Op::InputTilt
        | Op::InputCyclic
        | Op::SetCurveRadius
        | Op::SetCurveTilt
        | Op::SetCyclic
        | Op::CloudRadius => curve_properties::checked_result(op, args, result),
        Op::InputPosition | Op::InputNormal => read_geometry::checked_result(op, args, result),
        Op::Join | Op::Separate => join::checked_result(op, args, result),
        Op::DomainSize | Op::InputIndex | Op::InputId | Op::SetId => {
            context::checked_result(op, args, result)
        }
        Op::GridField | Op::GridPointsInfo => grid_fields::checked_result(op, args),
        Op::GridInfo
        | Op::SampleGrid
        | Op::SampleVoxel
        | Op::GridTransform
        | Op::GridClip
        | Op::GridActivate
        | Op::GridDeactivate
        | Op::GridBackground
        | Op::GridBoolean => typed_grid::sample_result(op, args, result),
        Op::Rasterize | Op::Density | Op::SdfPoints => rasterize::checked_result(op, args, result),
        Op::FilletCurves => fillet::checked_result(args, result),
        Op::TranslateInstances
        | Op::ScaleInstances
        | Op::RotateInstances
        | Op::EditInstances
        | Op::SetInstances
        | Op::RandomInstances => {
            let (single, many) = match &args["object"] {
                Type::List(item, _) => (item.as_ref(), true),
                item => (item, false),
            };
            let ty = match single {
                Type::Record(record) if record.contains_key("profiles") => {
                    StrandInstances::ty(true)
                }
                Type::Record(_) => Series::ty(),
                other => other.clone(),
            };
            Ok(if many { Type::list(ty) } else { ty })
        }
        Op::InstancePoints | Op::PickInfo | Op::PickStrandInfo => {
            let Type::Record(mut output) = result else {
                unreachable!()
            };
            if let Some(fields) = args.get("fields") {
                output.insert(
                    "fields".into(),
                    Type::Record(elements::field_record("fields", fields)?),
                );
            }
            Ok(Type::Record(output))
        }
        Op::HairProfile => {
            let guide = args.contains_key("wind_guide");
            if guide != args.contains_key("wind_factors") {
                return Err("provide wind_guide and wind_factors together".into());
            }
            Ok(super::projection::Landscape::profile_type(guide))
        }
        Op::VectorMath | Op::CombineXYZ | Op::SeparateXYZ | Op::GetVectorComponent => {
            vector_math::checked_result(op, args, result)
        }
        Op::Switch | Op::IndexSwitch | Op::Menu | Op::MenuSwitch => {
            switch::checked_result(op, args)
        }
        Op::FilterList | Op::SortList | Op::GetListItem | Op::CombineList => {
            list::checked_result(op, args)
        }
        Op::Gather | Op::EvaluateAtIndex | Op::FieldToList => lookup::checked_result(op, args),
        Op::CaptureAttribute
        | Op::DuplicateElements
        | Op::SortElements
        | Op::SeparateGeometry
        | Op::DeleteGeometry => elements::checked_result(op, args),
        Op::MeshPoints | Op::EdgeCurvesInfo | Op::Vertices => {
            network::checked_result(op, args, result)
        }
        Op::Nearest if args.contains_key("geometry") => points::checked_nearest(args, result),
        Op::MergePoints | Op::Nearest => {
            if ["mesh", "network", "points"]
                .into_iter()
                .filter(|k| args.contains_key(*k))
                .count()
                != 1
            {
                return Err("choose exactly one of mesh, network or points".into());
            }
            let surface = !args.contains_key("points");
            if op == Op::Nearest {
                if surface && !args.contains_key("queries") {
                    return Err("mesh or network nearest requires queries".into());
                }
                if !surface && args.contains_key("domain") {
                    return Err("domain requires mesh or network".into());
                }
                return Ok(result);
            }

            let Type::Record(mut out) = result else {
                unreachable!()
            };
            if surface {
                out.insert("network".into(), network::ty());
            }
            if let Some(fields) = args.get("fields") {
                let types = elements::field_record("fields", fields)?;
                for ty in types.values() {
                    if let Type::List(item, _) = ty {
                        attributes::Kind::infer(item)?;
                    }
                }
                out.insert("fields".into(), Type::Record(types));
            }
            if args.contains_key("point_ids") {
                out.insert("point_ids".into(), Type::list(NUM));
            }
            Ok(Type::Record(out))
        }
        Op::SetPosition => {
            let mut sources = ["mesh", "network", "points", "curves"]
                .into_iter()
                .filter(|k| args.contains_key(*k));
            let (Some(key), None) = (sources.next(), sources.next()) else {
                return Err("choose exactly one of mesh, network, points or curves".into());
            };
            propagate::check_position_options(args, key)?;
            if key == "mesh" {
                return Ok(result);
            }
            Ok(match key {
                "network" => network::ty(),
                "curves" => Type::list(points_type(3, Unit::Length)),
                _ => points_type(3, Unit::Length),
            })
        }
        Op::Blur => blur::checked_result(args),
        Op::FieldStatistics | Op::Statistics | Op::Accumulate => {
            statistics::checked_result(op, args)
        }
        Op::SampleAttribute => attributes::checked_result(op, args),
        Op::Raycast | Op::NearestSurface | Op::UvSample | Op::Proximity | Op::Distribute => {
            surface::checked_result(op, args, result)
        }
        Op::SampleCurves
        | Op::CurveToPoints
        | Op::TrimCurves
        | Op::DivideCurves
        | Op::ReverseCurves
        | Op::ResampleCurves
        | Op::PointsToCurvesInfo => curve_fields::checked_result(op, args, result),
        Op::GuideBlend
        | Op::BezierSegment
        | Op::Spline
        | Op::EditSpline
        | Op::TrimSpline
        | Op::ReverseSpline
        | Op::DivideSpline
        | Op::ResampleSpline => guides::checked_result(args, result),
        _ => bundle::checked_result(op, args, result),
    }
}

impl Op {
    /// All deferred inputs observe the same unmodified geometry, even on write operations.
    pub fn field_inputs(
        self,
        socket: &str,
        args: Args<'_>,
        request: &Type,
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        let mut held = 0usize;
        let charge = |mut cost: NativeCost| {
            cost.bytes = held.saturating_add(cost.bytes.max(cost.output_bytes));
            held = held.saturating_add(cost.output_bytes);
            reserve(cost)
        };
        if self.voxel_fields() {
            return voxel_context::project(args, request, charge);
        }
        let domain = self
            .field_domain(socket, args)?
            .ok_or_else(|| format!("{}.{socket} requires a geometry field context", self.name()))?;
        field_context::project(args.req("geometry")?, domain, request, charge)
    }

    pub fn check_field(self, source: Option<&Type>, request: &Type) -> Result<(), String> {
        if self.voxel_fields() {
            voxel_context::check(source, request)
        } else {
            field_context::check(source.ok_or("field functions require geometry")?, request)
        }
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        let (pt, paint) = (Type::vec(LEN, 3), crate::Paint::ty());
        let mut params = match self {
            Self::EulerRotations
            | Self::RotationsToEuler
            | Self::AxisAngleRotations
            | Self::RotationsToAxisAngle
            | Self::QuaternionToRotation
            | Self::RotationToQuaternion
            | Self::AlignRotations
            | Self::AxesToRotations
            | Self::InvertRotations
            | Self::MixRotations
            | Self::ComposeRotations
            | Self::RotateVectors => return rotations::signature(self),
            Self::CombineMatrix
            | Self::SeparateMatrix
            | Self::CombineTransforms
            | Self::SeparateTransforms
            | Self::MultiplyMatrices
            | Self::TransposeMatrices
            | Self::InvertMatrices
            | Self::MatrixDeterminants
            | Self::MatrixSvdFields
            | Self::TransformPoints
            | Self::ProjectPoints
            | Self::TransformDirections
            | Self::InstanceMatrices
            | Self::HomogeneousMatrices => return matrices::signature(self),
            Self::Compare => return compare::signature(),
            Self::Math | Self::Clamp | Self::FloatToInt => return numeric::signature(self),
            Self::BooleanMath | Self::IntegerMath | Self::BitMathField => {
                return logic::signature(self);
            }
            Self::VectorMath | Self::CombineXYZ | Self::SeparateXYZ | Self::GetVectorComponent => {
                return vector_math::signature(self);
            }
            Self::Switch | Self::IndexSwitch | Self::Menu | Self::MenuSwitch => {
                return switch::signature(self);
            }
            Self::FilterList | Self::SortList | Self::GetListItem | Self::CombineList => {
                return list::signature(self);
            }
            Self::Gather | Self::EvaluateAtIndex | Self::FieldToList => {
                return lookup::signature(self);
            }
            Self::CurveOfPoint
            | Self::PointsOfCurve
            | Self::OffsetPoint
            | Self::CurveTopology
            | Self::InputTangent
            | Self::CurveLength
            | Self::SplineLength
            | Self::SplineParameter
            | Self::EndpointSelection
            | Self::CurvesInfo => return curve_read::signature(self),
            Self::InputRadius
            | Self::InputTilt
            | Self::InputCyclic
            | Self::SetCurveRadius
            | Self::SetCurveTilt
            | Self::SetCyclic
            | Self::CloudRadius => return curve_properties::signature(self),
            Self::InputPosition | Self::InputNormal => return read_geometry::signature(self),
            Self::Join | Self::Separate => return join::signature(self),
            Self::DomainSize | Self::InputIndex | Self::InputId | Self::SetId => {
                return context::signature(self);
            }
            Self::CaptureAttribute
            | Self::DuplicateElements
            | Self::SortElements
            | Self::SeparateGeometry
            | Self::DeleteGeometry => return elements::signature(self),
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
            Self::Cloud | Self::CloudType | Self::SampleCloud => {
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
            Self::EdgeCurvesInfo
            | Self::MeshPoints
            | Self::Network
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
                let packed = typed_grid::grid_type(NUM, true);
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

            Self::BezierSegment
            | Self::Spline
            | Self::EditSpline
            | Self::ReverseSpline
            | Self::DivideSpline
            | Self::TrimSpline
            | Self::ResampleSpline
            | Self::HandleSelection => {
                return splines::signature(self);
            }
            Self::GaborTexture => return gabor::signature(self),
            Self::GradientTexture
            | Self::BrickTexture
            | Self::CheckerTexture
            | Self::MagicTexture => return patterns::signature(self),
            Self::HashValue
            | Self::RandomFloat
            | Self::RandomInt
            | Self::RandomVector
            | Self::RandomBool => return random_field::signature(self),
            Self::VoronoiTexture => return voronoi::signature(self),
            Self::WhiteTexture => return texture::white_signature(),
            Self::MixColor => return blend::signature(),
            Self::LinearRamp | Self::LinearGamma | Self::CombineColor | Self::SeparateColor => {
                return palette::signature(self);
            }
            Self::MapRange | Self::VectorMapRange => return map_range::signature(self),
            Self::ScalarCurve | Self::VectorCurve | Self::ColorCurve | Self::LinearRgbCurve => {
                return mapping::signature(self);
            }
            Self::Gamma | Self::Blackbody | Self::Ramp | Self::Pattern | Self::RadialTile => {
                return fields::signature(self);
            }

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

            Self::Materials
            | Self::MaterialMask
            | Self::ReplacePaint
            | Self::GroupFaces
            | Self::Collection
            | Self::EditCollection
            | Self::CollectionPlacement => return collection::signature(self),

            Self::PointsToCurves | Self::PointsToCurvesInfo => {
                let points = points_type(3, Unit::Length);
                let mut params = vec![
                    ("points", points.clone(), self == Self::PointsToCurves),
                    ("groups", Type::list(NUM), false),
                    ("weights", Type::list(NUM), false),
                ];
                if self == Self::PointsToCurvesInfo {
                    params.push(("geometry", Type::Unknown, false));
                }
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
            Self::CurveToPoints
            | Self::SampleCurves
            | Self::ResampleCurves
            | Self::ReverseCurves
            | Self::TrimCurves
            | Self::DivideCurves
            | Self::GuideMap
            | Self::Clump
            | Self::GuideInfo
            | Self::Shrinkwrap
            | Self::DeformGuides
            | Self::GuideBlend
            | Self::InterpolateGuides => {
                let curves = Type::list(points_type(3, Unit::Length));
                let mut params = vec![("curves", curves.clone(), true)];
                let field_columns = || {
                    let fields = Type::list(Type::list(NUM));
                    let columns = [
                        ("curve_fields", Type::Unknown, false),
                        ("point_fields", Type::Unknown, false),
                    ];
                    (fields, columns)
                };
                if matches!(
                    self,
                    Self::CurveToPoints
                        | Self::SampleCurves
                        | Self::ResampleCurves
                        | Self::ReverseCurves
                        | Self::TrimCurves
                        | Self::DivideCurves
                ) {
                    let (fields, columns) = field_columns();
                    params.extend(columns);
                    if matches!(self, Self::CurveToPoints | Self::ResampleCurves) {
                        params.extend([
                            ("count", NUM, false),
                            ("counts", Type::list(NUM), false),
                            ("length", LEN, false),
                            ("lengths", Type::list(LEN), false),
                        ]);
                    }
                    let attributes = [
                        ("cyclic", Type::list(Type::Bool)),
                        ("radii", Type::list(LEN)),
                        ("tilts", Type::list(Type::angle())),
                    ];
                    params.extend(attributes.clone().map(|(k, t)| (k, t, false)));
                    let mut output =
                        vec![("curve_fields", fields.clone()), ("point_fields", fields)];
                    let as_points = matches!(self, Self::CurveToPoints | Self::SampleCurves);
                    output.extend(
                        attributes
                            .into_iter()
                            .filter(|(key, _)| !as_points || *key != "cyclic"),
                    );
                    if as_points {
                        params.push(("rotation_order", Type::String, false));
                        if self == Self::SampleCurves {
                            params.extend([
                                ("factors", Type::list(NUM), false),
                                ("distances", Type::list(LEN), false),
                                ("curve_indices", Type::list(NUM), false),
                            ]);
                            output.push(("valid", Type::list(Type::Bool)));
                        }
                        output.extend([
                            ("points", points_type(3, Unit::Length)),
                            ("tangents", points_type(3, Unit::Number)),
                            ("normals", points_type(3, Unit::Number)),
                            ("matrices", instance_matrices_type()),
                            ("rotations", points_type(3, Unit::Angle)),
                            ("factors", Type::list(NUM)),
                            ("distances", Type::list(LEN)),
                            ("curve_indices", Type::list(NUM)),
                        ]);
                    } else {
                        output.push(("curves", curves));
                        params.push(("selection", Type::list(Type::Bool), false));
                        match self {
                            Self::ResampleCurves => {
                                params.push(("keep_last_segment", Type::Bool, false))
                            }
                            Self::DivideCurves => params.extend([
                                ("cuts", NUM, false),
                                ("edge_cuts", Type::list(NUM), false),
                            ]),
                            Self::TrimCurves => params.extend([
                                ("starts", Type::list(NUM), false),
                                ("ends", Type::list(NUM), false),
                                ("start_distances", Type::list(LEN), false),
                                ("end_distances", Type::list(LEN), false),
                            ]),
                            _ => {}
                        }
                    }
                    params[0].2 = false;
                    params.push(("geometry", Type::Unknown, false));
                    return (params, Type::record(output));
                }
                if matches!(self, Self::GuideMap | Self::Clump) {
                    params.extend([
                        ("guide_selection", Type::list(Type::Bool), false),
                        ("guide_distance", LEN, false),
                        ("groups", Type::list(NUM), false),
                    ]);
                    if self == Self::GuideMap {
                        return (
                            params,
                            Type::record([
                                ("indices", Type::list(NUM)),
                                ("selection", Type::list(Type::Bool)),
                                ("guides", curves),
                            ]),
                        );
                    }
                    params.extend([
                        ("guide_indices", Type::list(NUM), false),
                        ("factor", NUM, false),
                        ("shape", NUM, false),
                        ("distance_threshold", LEN, false),
                        ("distance_falloff", LEN, false),
                        ("tip_spread", LEN, false),
                        ("clump_offset", LEN, false),
                        ("seed", NUM, false),
                        ("preserve_length", Type::Bool, false),
                    ]);
                    return (params, curves);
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
                        let (fields, columns) = field_columns();
                        params.extend(columns);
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
            Self::Tangents => {
                return (
                    vec![("mesh", Series::ty(), true)],
                    Type::record([
                        ("u", points_type(3, Unit::Number)),
                        ("v", points_type(3, Unit::Number)),
                    ]),
                );
            }
            Self::Pack => vec![("mesh", Series::ty(), true), ("margin", NUM, false)],

            Self::GridNames | Self::GetGrid | Self::StoreGrid => {
                let grids = Type::list(volume::named_grid_type());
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
            Self::GridInfo => {
                return (
                    vec![("volume", typed_grid::any_grid(), true)],
                    grid_frame::info_type(NUM),
                );
            }
            Self::GridTransform
            | Self::GridBackground
            | Self::GridClip
            | Self::GridDeactivate
            | Self::GridActivate
            | Self::GridBoolean => {
                let mut params = vec![("volume", typed_grid::any_grid(), true)];
                match self {
                    Self::GridTransform => params.extend([
                        ("origin", pt, false),
                        ("spacing", LEN, false),
                        ("basis", grid_frame::basis_type(), false),
                        ("transform", matrices::matrix_type(), false),
                    ]),
                    Self::GridBackground => {
                        params.push(("background", typed_grid::any_item(), true))
                    }
                    Self::GridClip => params.extend([("min", pt.clone(), true), ("max", pt, true)]),
                    Self::GridDeactivate => params.push(("selection", selection_type(), true)),
                    Self::GridBoolean => params.extend([
                        ("operation", Type::String, true),
                        ("other", typed_grid::any_grid(), true),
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
            Self::Poisson => return poisson::signature(),
            Self::Rasterize => return rasterize::signature(),
            Self::RestoreLengths | Self::Redistribute => return restore::signature(self),
            Self::RotateHair | Self::RollHair => return rotate_hair::signature(self),
            Self::SmoothHair | Self::StraightenHair | Self::DisplaceHair | Self::FrizzHair => {
                return groom::signature(self);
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
                use strands::field_type as field;
                return (
                    vec![
                        ("curves", Type::list(points_type(3, Unit::Length)), true),
                        ("radius", field(LEN), false),
                        ("radii", Type::list(LEN), false),
                        ("replace_radius", field(Type::Bool), false),
                        ("shape", field(NUM), false),
                        ("factor_min", field(NUM), false),
                        ("factor_max", field(NUM), false),
                        ("color", Type::Color, false),
                        ("selection", field(Type::Bool), false),
                        ("wind_guide", points_type(3, Unit::Length), false),
                        ("wind_factors", Type::list(NUM), false),
                    ],
                    super::projection::Landscape::profile_type(false),
                );
            }
            Self::Ribbon => vec![
                ("curves", Type::list(points_type(3, Unit::Length)), true),
                ("width", LEN, true),
                ("taper", NUM, false),
                ("axis", Type::vec(NUM, 3), false),
            ],

            Self::InstancePoints
            | Self::InstanceInfo
            | Self::EditInstances
            | Self::TranslateInstances
            | Self::ScaleInstances
            | Self::RotateInstances
            | Self::RandomInstances
            | Self::SetInstances => return instances::signature(self),
            Self::InstanceBounds
            | Self::Prototype
            | Self::Array
            | Self::StrandInstances
            | Self::PickInfo
            | Self::PickStrandInfo
            | Self::PickStrandInstances
            | Self::PickInstances
            | Self::Instances => {
                let info = matches!(self, Self::PickInfo | Self::PickStrandInfo);
                let pick = info || matches!(self, Self::PickInstances | Self::PickStrandInstances);
                let strands = matches!(
                    self,
                    Self::StrandInstances | Self::PickStrandInstances | Self::PickStrandInfo
                );
                let prototype = if strands {
                    Type::list(super::projection::Landscape::strand_type())
                } else {
                    Series::ty()
                };
                let mut params = if pick {
                    vec![
                        ("prototypes", Type::list(prototype), true),
                        ("indices", Type::list(NUM), true),
                    ]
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
                    Self::Instances
                    | Self::StrandInstances
                    | Self::PickInstances
                    | Self::PickStrandInstances
                    | Self::PickInfo
                    | Self::PickStrandInfo => {
                        let scales =
                            Type::union_of([Type::list(NUM), points_type(3, Unit::Number)]);
                        params.extend([
                            ("points", points_type(3, Unit::Length), false),
                            ("normals", points_type(3, Unit::Number), false),
                            ("scales", scales, false),
                            ("rotations", points_type(3, Unit::Angle), false),
                        ]);
                        if strands || pick {
                            params.push(("matrices", matrices.clone(), false));
                        }
                        if pick {
                            params.push(("selection", selection_type(), false));
                        }
                    }
                    Self::Array => params.extend([("count", NUM, true), ("offset", pt, true)]),
                    _ => unreachable!(),
                }
                let placement = pick || strands || self == Self::Instances;
                if placement || self == Self::Array {
                    params.push(("colors", Type::list(Type::Color), false));
                }
                if placement {
                    params.push(("rotation_order", Type::String, false));
                }
                if self == Self::Instances {
                    // Append the new option to preserve positional point calls.
                    params.push(("matrices", matrices, false));
                }
                let batch = if strands {
                    StrandInstances::ty(true)
                } else {
                    Series::ty()
                };
                if info {
                    params.push(("fields", Type::Unknown, false));
                    params.push(("geometry", Type::Unknown, false));
                    return (
                        params,
                        Type::record([
                            ("batches", Type::list(batch)),
                            ("indices", Type::list(NUM)),
                            ("prototype_indices", Type::list(NUM)),
                            ("copy_indices", Type::list(NUM)),
                        ]),
                    );
                }
                return (params, if pick { Type::list(batch) } else { batch });
            }

            Self::MergeDistance => vec![("mesh", Series::ty(), true), ("distance", LEN, true)],
            Self::Bounds
            | Self::Principal
            | Self::Nearest
            | Self::Cluster
            | Self::MergePoints
            | Self::BoxSelection
            | Self::SphereSelection => {
                let geometry = matches!(self, Self::Nearest | Self::MergePoints | Self::Bounds);
                let mut params = vec![("points", points_type(3, Unit::Length), !geometry)];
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
                        params.extend([
                            ("queries", points_type(3, Unit::Length), false),
                            ("groups", Type::list(NUM), false),
                            ("sample_groups", Type::list(NUM), false),
                        ]);
                        Type::record([
                            ("indices", Type::list(NUM)),
                            ("distances", Type::list(LEN)),
                            ("has_neighbor", Type::list(Type::Bool)),
                        ])
                    }
                    Self::Cluster | Self::MergePoints => {
                        if self == Self::Cluster {
                            params.push(("distance", LEN, true));
                        }
                        params.extend([
                            ("groups", Type::list(NUM), false),
                            ("selection", selection_type(), false),
                        ]);
                        let source = if self == Self::Cluster {
                            params.push(("mode", Type::String, false));
                            "cluster_ids"
                        } else {
                            params.extend([
                                ("fields", Type::Unknown, false),
                                ("point_ids", Type::list(NUM), false),
                            ]);
                            "indices"
                        };
                        Type::record([
                            ("points", points_type(3, Unit::Length)),
                            ("ids", Type::list(NUM)),
                            ("sizes", Type::list(NUM)),
                            (source, Type::list(NUM)),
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
                if self == Self::Bounds {
                    params.extend([
                        ("geometry", Type::Unknown, false),
                        ("use_radius", Type::Bool, false),
                    ]);
                } else if geometry {
                    params.extend([
                        ("network", network::ty(), false),
                        ("mesh", Series::ty(), false),
                    ]);
                }
                if self == Self::Nearest {
                    params.push(("domain", Type::String, false));
                    params.push(("geometry", Type::Unknown, false));
                }
                return (params, output);
            }

            Self::Store
            | Self::Remove
            | Self::Rename
            | Self::Names
            | Self::Attribute
            | Self::HasAttribute => return named::signature(self),
            Self::EvaluateDomain => return geometry_domain::signature(),
            Self::SampleAttribute => return attributes::signature(self),
            Self::FieldStatistics | Self::Statistics | Self::Accumulate => {
                return statistics::signature(self);
            }
            Self::Blur => return blur::signature(),
            Self::Enable => {
                return (
                    vec![
                        ("enabled", Type::Bool, true),
                        ("value", Type::Unknown, true),
                    ],
                    Type::opt(Type::Unknown),
                );
            }
            Self::Arc | Self::Circle | Self::ArcInfo | Self::CircleInfo => {
                return arcs::signature(self);
            }
            Self::Quadrilateral | Self::CurveLine | Self::Quadratic => {
                return control_shapes::signature(self);
            }
            Self::Spiral | Self::Star | Self::StarInfo => return radial::signature(self),
            Self::Fillet | Self::FilletCurves => return fillet::signature(self),
            Self::Bezier
            | Self::Nurbs
            | Self::Trim
            | Self::CurveInfo
            | Self::Reverse
            | Self::DivideCurve
            | Self::SampleCurve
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
                    Self::DivideCurve => params.push(("cuts", NUM, false)),
                    Self::Resample => params.push(("count", NUM, true)),
                    _ => {}
                }
                return (params, points_type(3, Unit::Length));
            }

            Self::GridField | Self::GridPointsInfo => return grid_fields::signature(self),
            Self::MeshDensity | Self::SdfPoints | Self::SdfMesh | Self::Density => {
                let mut params = vec![
                    ("origin", pt.clone(), true),
                    ("spacing", LEN, true),
                    ("basis", grid_frame::basis_type(), false),
                    ("size", Type::vec(NUM, 3), true),
                ];
                match self {
                    Self::MeshDensity => params.extend([
                        ("mesh", Series::ty(), true),
                        ("density", NUM, false),
                        ("falloff", LEN, false),
                    ]),
                    Self::SdfMesh => params.push(("mesh", Series::ty(), true)),
                    _ => params.extend([
                        ("points", points_type(3, Unit::Length), false),
                        ("radius", strands::field_type(LEN), false),
                        ("geometry", Type::Unknown, false),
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
                let input = if matches!(
                    self,
                    Self::SampleGrid | Self::SampleVoxel | Self::VoxelIndex
                ) {
                    typed_grid::any_grid()
                } else {
                    volume::field_type()
                };
                let mut params = vec![("volume", input, true)];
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
                            ("points", points_type(3, Unit::Length), false),
                            ("background", typed_grid::any_item(), false),
                            ("geometry", Type::Unknown, false),
                            ("domain", Type::string_choices(context::DOMAINS), false),
                        ]);
                        result = Type::list(NUM);
                    }
                    Self::GridPoints => {
                        params.push(("threshold", NUM, false));
                        result = points_type(3, Unit::Length);
                    }
                    Self::ScatterVolume => {
                        params.extend([
                            ("count", NUM, false),
                            ("seed", NUM, false),
                            ("mode", Type::string_choices(["random", "grid"]), false),
                            ("density", NUM, false),
                            ("threshold", NUM, false),
                            ("spacing", Type::vec(LEN, 3), false),
                        ]);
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
                        ("velocities", typed_grid::vectors(LEN), false),
                        ("duration", Type::duration(), true),
                        ("background", NUM, false),
                    ]),
                    Self::Gradient => result = points_type(3, Unit::Number),
                    Self::Curl | Self::Divergence => {
                        params.push(("vectors", typed_grid::vectors(NUM), true));
                        if self == Self::Curl {
                            result = points_type(3, Unit::Number);
                        }
                    }
                    _ => unreachable!(),
                }
                if matches!(self, Self::SampleGrid | Self::Advect) {
                    params.push(("interpolation", volume::interpolation_type(), false));
                }
                if self == Self::Advect {
                    params.extend([
                        ("scheme", volume::Scheme::ty(), false),
                        ("limiter", volume::Limiter::ty(), false),
                        ("velocity", pt, false),
                    ]);
                }
                return (params, result);
            }

            Self::CornersOfEdge
            | Self::CornersOfFace
            | Self::CornersOfVertex
            | Self::EdgesOfVertex
            | Self::EdgesOfCorner
            | Self::FaceOfCorner
            | Self::VertexOfCorner
            | Self::OffsetCornerInFace => return mesh_query::signature(self),
            Self::ScaleElements => return scale_elements::signature(),
            Self::Topology | Self::Paths | Self::Follow | Self::PathSelection => {
                return topology::signature(self);
            }
            Self::SetPosition
            | Self::Smooth
            | Self::Flip
            | Self::Delete
            | Self::Split
            | Self::SplitEdges => {
                let mut params = vec![
                    ("mesh", Series::ty(), self != Self::SetPosition),
                    ("selection", selection_type(), self == Self::Delete),
                ];
                if self == Self::SetPosition {
                    params.extend([
                        ("positions", points_type(3, Unit::Length), false),
                        ("offsets", points_type(3, Unit::Length), false),
                    ]);
                }
                if self == Self::Smooth {
                    params.extend([("iterations", NUM, false), ("factor", NUM, false)]);
                }
                params
            }

            Self::Hull => vec![("points", points_type(3, Unit::Length), true)],
            Self::Boolean => vec![
                ("mesh", Series::ty(), true),
                ("other", Series::ty(), true),
                ("operation", Type::String, true),
            ],
            Self::Raycast | Self::Proximity | Self::NearestSurface | Self::UvSample => {
                let mut params = vec![("mesh", Series::ty(), false)];
                let Type::Record(mut result) = scatter::samples_type() else {
                    unreachable!()
                };
                if self == Self::UvSample {
                    params.extend([
                        ("uvs", points_type(2, Unit::Number), true),
                        ("source_uvs", points_type(2, Unit::Number), false),
                        ("uv_domain", Type::String, false),
                        ("overlap", Type::String, false),
                    ]);
                    result.remove("normals");
                } else {
                    params.extend([
                        ("points", points_type(3, Unit::Length), true),
                        ("max_distance", LEN, false),
                    ]);
                    result.insert("distances".into(), Type::list(LEN));
                    if self == Self::Raycast {
                        params.extend([
                            ("directions", strands::field_type(Type::vec(NUM, 3)), false),
                            ("lengths", strands::field_type(LEN), false),
                        ]);
                    } else {
                        params.extend([
                            ("groups", strands::field_type(NUM), false),
                            ("sample_groups", strands::field_type(NUM), false),
                        ]);
                    }
                }
                params.push(("keep_misses", Type::Bool, false));
                result.insert("valid".into(), Type::list(Type::Bool));
                if self == Self::Proximity {
                    params.push(("target", Type::String, false));
                    result.insert("indices".into(), Type::list(NUM));
                } else {
                    params.extend([
                        ("domain", Type::String, false),
                        ("values", Type::Unknown, false),
                        ("interpolation", Type::String, false),
                    ]);
                }
                params.push(("network", network::ty(), false));
                params.push(("geometry", Type::Unknown, false));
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
            Self::LandscapeSample => {
                let controls = Type::vec(NUM, 4);
                return (
                    vec![
                        ("sites", points_type(2, Unit::Number), false),
                        ("scale", LEN, true),
                        ("path", controls.clone(), true),
                        ("slope", controls.clone(), true),
                        ("ray_bed", controls, false),
                        ("normal_radius", LEN, false),
                        ("points", points_type(3, Unit::Length), false),
                        ("offsets", points_type(3, Unit::Length), false),
                        ("geometry", Type::Unknown, false),
                    ],
                    Type::record([
                        ("points", points_type(3, Unit::Length)),
                        ("normals", points_type(3, Unit::Number)),
                    ]),
                );
            }
            Self::Distribute => {
                let Type::Record(mut fields) = scatter::samples_type() else {
                    unreachable!()
                };
                fields.insert("rotations".into(), points_type(3, Unit::Angle));
                return (
                    vec![
                        ("mesh", Series::ty(), false),
                        ("count", NUM, false),
                        ("weights", Type::list(NUM), false),
                        ("min_distance", LEN, false),
                        ("seed", NUM, false),
                        ("selection", selection_type(), false),
                        ("density", strands::field_type(NUM), false),
                        ("density_factors", strands::field_type(NUM), false),
                        ("smooth", Type::Bool, false),
                        ("rotation_order", Type::String, false),
                        ("geometry", Type::Unknown, false),
                        ("network", network::ty(), false),
                        ("mode", Type::string_choices(["random", "poisson"]), false),
                        ("density_max", NUM, false),
                        ("density_domain", Type::String, false),
                        ("selection_domain", Type::String, false),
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
            Self::Transform => return transform_geometry::signature(),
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
        if self == Self::Mesh {
            params.push(("opaque", Type::Bool, false));
        }
        if self == Self::SortFaces {
            params.push(("groups", Type::list(NUM), false));
        }
        if self == Self::SetPosition {
            let points = points_type(3, Unit::Length);
            params.extend([
                ("network", network::ty(), false),
                ("points", points.clone(), false),
                ("curves", Type::list(points), false),
                ("offset", Type::vec(LEN, 3), false),
                ("geometry", Type::Unknown, false),
            ]);
        }
        (params, Series::ty())
    }

    pub fn evaluate(
        self,
        args: &ArgMap,
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        // Field projection, retained playback and eager evaluation all use
        // the same dispatcher. Keep the hundreds of kernels out of each caller.
        self.evaluate_reserved(args, &mut reserve)
    }

    fn evaluate_reserved(
        self,
        args: &ArgMap,
        mut reserve: &mut dyn FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        let resolved;
        let args = if args.contains_key("geometry")
            && matches!(
                self,
                Self::Rasterize | Self::SampleGrid | Self::Density | Self::SdfPoints
            ) {
            resolved = rasterize::resolve(self, Args::new(args), &mut reserve)?;
            &resolved
        } else {
            args
        };
        let a = Args::new(args);
        if args.contains_key("geometry") && propagate::supports(self) {
            return propagate::evaluate(self, a, reserve);
        }
        match self {
            Self::CurveOfPoint
            | Self::PointsOfCurve
            | Self::OffsetPoint
            | Self::CurveTopology
            | Self::InputTangent
            | Self::CurveLength
            | Self::SplineLength
            | Self::SplineParameter
            | Self::EndpointSelection
            | Self::CurvesInfo => return curve_read::evaluate(self, a, reserve),
            Self::InputRadius
            | Self::InputTilt
            | Self::InputCyclic
            | Self::SetCurveRadius
            | Self::SetCurveTilt
            | Self::SetCyclic
            | Self::CloudRadius => return curve_properties::evaluate(self, a, reserve),
            Self::InputPosition | Self::InputNormal => {
                return read_geometry::evaluate(self, a, reserve);
            }
            Self::Join | Self::Separate => return join::evaluate(self, a, reserve),
            Self::DomainSize | Self::InputIndex | Self::InputId | Self::SetId => {
                return context::evaluate(self, a, reserve);
            }
            Self::EulerRotations
            | Self::RotationsToEuler
            | Self::AxisAngleRotations
            | Self::RotationsToAxisAngle
            | Self::QuaternionToRotation
            | Self::RotationToQuaternion
            | Self::AlignRotations
            | Self::AxesToRotations
            | Self::InvertRotations
            | Self::MixRotations
            | Self::ComposeRotations
            | Self::RotateVectors => return rotations::evaluate(self, a, reserve),
            Self::CombineMatrix
            | Self::SeparateMatrix
            | Self::CombineTransforms
            | Self::SeparateTransforms
            | Self::MultiplyMatrices
            | Self::TransposeMatrices
            | Self::InvertMatrices
            | Self::MatrixDeterminants
            | Self::MatrixSvdFields
            | Self::TransformPoints
            | Self::ProjectPoints
            | Self::TransformDirections
            | Self::InstanceMatrices
            | Self::HomogeneousMatrices => return matrices::evaluate(self, a, reserve),
            Self::Compare => return compare::evaluate(a, reserve),
            Self::Math | Self::Clamp | Self::FloatToInt => {
                return numeric::evaluate(self, a, reserve);
            }
            Self::BooleanMath | Self::IntegerMath | Self::BitMathField => {
                return logic::evaluate(self, a, reserve);
            }
            Self::VectorMath | Self::CombineXYZ | Self::SeparateXYZ | Self::GetVectorComponent => {
                return vector_math::evaluate(self, a, reserve);
            }
            Self::Switch | Self::IndexSwitch | Self::Menu | Self::MenuSwitch => {
                return switch::evaluate(self, a, reserve);
            }
            Self::FilterList | Self::SortList | Self::GetListItem | Self::CombineList => {
                return list::evaluate(self, a, reserve);
            }
            Self::Gather | Self::EvaluateAtIndex | Self::FieldToList => {
                return lookup::evaluate(self, a, reserve);
            }
            Self::CaptureAttribute
            | Self::DuplicateElements
            | Self::SortElements
            | Self::SeparateGeometry
            | Self::DeleteGeometry => return elements::evaluate(self, a, reserve),
            Self::Nearest if a.get("geometry").is_some() => {
                return points::nearest_geometry(a, reserve);
            }
            Self::Nearest
                if a.opt("points").is_none() && a.str_or("domain", "point")? != "point" =>
            {
                return surface::evaluate(self, a, reserve);
            }
            Self::Hull
            | Self::Boolean
            | Self::Raycast
            | Self::Proximity
            | Self::NearestSurface
            | Self::UvSample => {
                return surface::evaluate(self, a, reserve);
            }
            Self::CornersOfEdge
            | Self::CornersOfFace
            | Self::CornersOfVertex
            | Self::EdgesOfVertex
            | Self::EdgesOfCorner
            | Self::FaceOfCorner
            | Self::VertexOfCorner
            | Self::OffsetCornerInFace => return mesh_query::evaluate(self, a, reserve),
            Self::ScaleElements => return scale_elements::evaluate(a, reserve),
            Self::Topology
            | Self::Paths
            | Self::Follow
            | Self::PathSelection
            | Self::Flip
            | Self::Delete
            | Self::Split
            | Self::SplitEdges
            | Self::SetPosition
            | Self::Smooth
            | Self::SortFaces => return topology::evaluate(self, a, reserve),
            Self::Blur => return blur::evaluate(a, reserve),
            Self::GridField | Self::GridPointsInfo => {
                return grid_fields::evaluate(self, a, reserve);
            }
            Self::SdfPoints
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
            Self::Arc | Self::Circle | Self::ArcInfo | Self::CircleInfo => {
                return arcs::evaluate(self, a, reserve);
            }
            Self::Quadrilateral | Self::CurveLine | Self::Quadratic => {
                return control_shapes::evaluate(self, a, reserve);
            }
            Self::Spiral | Self::Star | Self::StarInfo => {
                return radial::evaluate(self, a, reserve);
            }
            Self::Fillet | Self::FilletCurves => return fillet::evaluate(self, a, reserve),
            Self::Resample
            | Self::Bezier
            | Self::Nurbs
            | Self::Trim
            | Self::SampleCurve
            | Self::CurveInfo
            | Self::Reverse
            | Self::DivideCurve => return curves::evaluate(self, a, reserve),
            Self::Store
            | Self::Remove
            | Self::Rename
            | Self::Names
            | Self::Attribute
            | Self::HasAttribute => return named::evaluate(self, a, reserve),
            Self::EvaluateDomain => return geometry_domain::evaluate(a, reserve),
            Self::Transform => return transform_geometry::evaluate(a, reserve),
            Self::Bounds if a.get("geometry").is_some() => {
                return geometry_bounds::evaluate(a, reserve);
            }
            Self::SampleAttribute | Self::Enable => return attributes::evaluate(self, a, reserve),
            Self::FieldStatistics | Self::Statistics | Self::Accumulate => {
                return statistics::evaluate(self, a, reserve);
            }
            Self::Bounds
            | Self::Principal
            | Self::Nearest
            | Self::Cluster
            | Self::MergePoints
            | Self::MergeDistance
            | Self::BoxSelection
            | Self::SphereSelection => return points::evaluate(self, a, reserve),
            Self::PickInstances
            | Self::PickStrandInstances
            | Self::PickInfo
            | Self::PickStrandInfo => {
                return instances::pick(self, a, reserve);
            }
            Self::InstancePoints => return placements::to_points(a, reserve),
            Self::InstanceInfo
            | Self::EditInstances
            | Self::TranslateInstances
            | Self::ScaleInstances
            | Self::RotateInstances
            | Self::SetInstances
            | Self::RandomInstances => return instances::edit(self, a, reserve),
            Self::Instances
            | Self::StrandInstances
            | Self::InstanceBounds
            | Self::Prototype
            | Self::Array => return instances::evaluate(self, a, reserve),
            Self::Poisson => return poisson::evaluate(a, reserve),
            Self::Rasterize => return rasterize::evaluate(a, reserve),
            Self::RestoreLengths | Self::Redistribute => {
                return restore::evaluate(self, a, reserve);
            }
            Self::RotateHair | Self::RollHair => return rotate_hair::evaluate(self, a, reserve),
            Self::SmoothHair | Self::StraightenHair | Self::DisplaceHair | Self::FrizzHair => {
                return groom::evaluate(self, a, reserve);
            }
            Self::Groom | Self::Braid | Self::Ribbon | Self::HairProfile => {
                return strands::evaluate(self, a, reserve);
            }
            Self::Icosphere
            | Self::FillCurve
            | Self::Dual
            | Self::LoopSurface
            | Self::EdgeCurvesInfo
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
            | Self::GridInfo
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
            | Self::Tangents
            | Self::Pack => return regions::evaluate(self, a, reserve),
            Self::Pencil
            | Self::EditPencil
            | Self::PencilLayer
            | Self::PencilCurves
            | Self::PencilFills
            | Self::PencilPaths => return drawing::evaluate(self, a, reserve),
            Self::CurveToPoints
            | Self::SampleCurves
            | Self::ResampleCurves
            | Self::ReverseCurves
            | Self::TrimCurves
            | Self::DivideCurves
            | Self::PointsToCurvesInfo => return curve_fields::evaluate(self, a, reserve),
            Self::GuideMap
            | Self::Clump
            | Self::GuideInfo
            | Self::Shrinkwrap
            | Self::DeformGuides
            | Self::GuideBlend
            | Self::InterpolateGuides
            | Self::PointsToCurves => return guides::evaluate(self, a, false, reserve),
            Self::Materials
            | Self::MaterialMask
            | Self::ReplacePaint
            | Self::GroupFaces
            | Self::Collection
            | Self::EditCollection
            | Self::CollectionPlacement => return collection::evaluate(self, a, reserve),
            Self::Effector | Self::Forces => return dynamics::evaluate(self, a, reserve),
            Self::GaborTexture => return gabor::evaluate(self, a, reserve),
            Self::GradientTexture
            | Self::BrickTexture
            | Self::CheckerTexture
            | Self::MagicTexture => return patterns::evaluate(self, a, reserve),
            Self::HashValue
            | Self::RandomFloat
            | Self::RandomInt
            | Self::RandomVector
            | Self::RandomBool => return random_field::evaluate(self, a, reserve),
            Self::VoronoiTexture => return voronoi::evaluate(self, a, reserve),
            Self::WhiteTexture => return texture::white(a, reserve),
            Self::MixColor => return blend::evaluate(a, reserve),
            Self::LinearRamp | Self::LinearGamma | Self::CombineColor | Self::SeparateColor => {
                return palette::evaluate(self, a, reserve);
            }
            Self::MapRange | Self::VectorMapRange => return map_range::evaluate(self, a, reserve),
            Self::ScalarCurve | Self::VectorCurve | Self::ColorCurve | Self::LinearRgbCurve => {
                return mapping::evaluate(self, a, reserve);
            }
            Self::Gamma | Self::Blackbody | Self::Ramp | Self::Pattern | Self::RadialTile => {
                return fields::evaluate(self, a, reserve);
            }
            Self::BezierSegment
            | Self::Spline
            | Self::EditSpline
            | Self::ReverseSpline
            | Self::DivideSpline
            | Self::TrimSpline
            | Self::ResampleSpline
            | Self::HandleSelection => {
                return splines::evaluate(self, a, reserve);
            }
            Self::Prune | Self::Expand => return volume::evaluate(self, a, reserve),
            Self::CurveNormals => return curves::evaluate(self, a, reserve),
            Self::MeshPoints
            | Self::Network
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
            Self::Cloud | Self::CloudType | Self::SampleCloud => {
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
            Self::LandscapeSample => return scatter::landscape(a, reserve),
            Self::Distribute => {
                return scatter::distribute(a, reserve);
            }
            Self::Mesh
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
            let half = DVec3::from_array(size) * 0.5;
            return box_object(-half, half, args);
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
