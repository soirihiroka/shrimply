# Procedural geometry in Ebi

Ebi functions compose using ordinary typed values. Positions and distances use lengths such as `12pt`, rotations use angles such as `30deg`, and time uses durations such as `1s`. World Z points up. Indexing starts at zero.

Run these commands from the Ebi workspace after building the CLI.

```sh
target/release/ebi check examples/Meadow.ebi
target/release/ebi render examples/Meadow.ebi --output meadow.png --width 1280 --height 720
```

## Render a procedural landscape

[Sunpass](../examples/Sunpass.ebi) is a six-second shot. Keep its [material files](../examples/sunpass/README.md) alongside the script. Run these commands from the Ebi workspace with the standalone CLI and the project FFmpeg on your path.

```sh
ebi render examples/Sunpass.ebi --frame 90 --width 1920 --height 1080 --output pass.png
ebi video examples/Sunpass.ebi --encoder libx264 --fps 30 --width 1280 --height 720 --output pass.mp4
```

The camera moves forward and slightly right through an analytic landscape. No terrain, rock or plant triangles are generated. The standalone CLI uploads rock parameters, individual curved stems and leaves, and a bounding hierarchy. A fullscreen Slang fragment pass intersects camera and shadow rays with the terrain, eroded blocks and tapered curves. Rock and soil networks generate color, normal, occlusion, roughness and height channels directly at the hit point. The distant ranges are procedural horizon profiles, so they are suitable for distant views. The cloud cover is directional. Only the dust uses volumetric scattering.

[Red Gate](../examples/RedGate.ebi) rises from a sandbar to a view through a rock arch. It uses the same two material networks and imports an [Ebi score](../examples/RedGateSound.ebi). Generate the picture and audio separately. The video command exports silent H.264. Use an FFmpeg build with AAC support to combine the two streams.

```sh
ebi video examples/RedGate.ebi --encoder libx264 --width 1280 --height 720 --fps 30 --output picture.mp4
ebi audio examples/RedGate.ebi --meter --bits 24 --output RedGate.wav
ffmpeg -i picture.mp4 -i RedGate.wav -map 0:v -map 1:a -c:v copy -c:a aac -b:a 256k -af 'volume=-1dB,afade=t=out:st=5.80:d=0.20' -movflags +faststart RedGate.mp4
```

### Analytic landscape controls

Use `ray_landscape` on an empty perspective `Scene3D` with `renderer="ray_tracing"`. This path supports direct sunlight, diffuse interreflection and optional volumetric single scattering. Set `ray_bounces={1}` or `{2}` for cosine-weighted diffuse rays, including on surfaces seen through water. A ray that escapes integrates the sky. The final hit uses approximate sky fill. Omitting this property or setting it to zero uses direct lighting and fill only for landscapes. Use a signal for `ray_wind` in the range −1 to 1. The wind moves the curved blades and their seed heads together. Keep the placement seed constant for temporal stability.

| Field | Meaning |
| --- | --- |
| `scale` | Ebi length per landscape unit. At `100pt` a metre corresponds to 100 points. Landscape east, north and up map to world +Y, −X and +Z. |
| `path` | East offset, lateral amplitude, angular frequency per northward unit and phase in radians. |
| `slope` | Northward grade, bank start, bank grade and rise of the distant pass. |
| `blocks` | Up to 256 records. Each has a `center`, positive half-extents in `radius`, and `shape` containing strike in radians, lean, dip and erosion amount. |
| `scatter` | Integer counts of scree, fine grit, grass clumps and shrubs, up to 12000, 32000, 1600 and 800 respectively. Set all four to zero to inspect the bare terrain and cliff contacts. |
| `seed` | Integer from 0 through 16777215 that controls scatter. |
| `soil`, `rock` | Two sets of 280 learned coefficients for the [neural material decoders](../examples/sunpass/README.md). |

The enclosing `Scene3D` accepts these optional properties.

- `ray_bed={[0.035, 0.51, 0.65, 0]}` controls the ground. The four defaults give the starting feature size in landscape units, persistence, relief strength and soil fraction. Zero soil fraction gives pale loose sand. One gives darker soil with fewer loose grains. See [FractalBed](../examples/FractalBed.ebi).
- `ray_strata={[0.24, 0.47, 0.6, 0.55]}` controls rocks. The four defaults give fracture size, persistence, inward erosion strength and bedding anisotropy. See [FractalStone](../examples/FractalStone.ebi).
- For both materials, the feature size must be between 0.00001 and 1, persistence between 0.25 and 0.75, and the final two values between 0 and 1. Persistence specifies how much amplitude the next smaller level retains. Zero relief disables that material’s geometric fractal. The underlying landforms and shading remain.
- `ray_trees` accepts up to 24 sites as `[east, north, height, crown_radius]`. The height range is 0.2–30 and the crown radius range is 0.1–15 in landscape units. Each site grows a trunk, curved branches and leaf clusters. Wind affects the outer sprays.
- `ray_botany={[0.026, 0.006, 0.65, 0.55]}` sets the bark and leaf feature sizes in landscape units, then the bark and leaf detail strengths. Sizes must be positive and finite. Strengths range from 0 to 1. Bark strength cuts furrows into trunks and thicker branches and adjusts the shading of fine twigs. Leaf strength affects tree and shrub leaves as well as grass. It adjusts vein and fiber relief, pigmentation and light transmission. At zero strength the curved blade remains and the additional thickness and cell relief disappear. See the four independent strength settings at the top of [RedGate](../examples/RedGate.ebi).
- `ray_water` takes `[elevation, ripple_slope, extinction, seconds]`. Use a slope from 0 to 0.2 and an extinction coefficient from 0 to 100 per landscape unit. Zero extinction disables water. Animate seconds to propagate wave packets over the surface. The surface plane stays level. Its varying normals redirect reflected and refracted rays. Both rays include eye-to-water travel when filtering detail.

#### Surface detail across scales

Change `magnification` in the bed or stone example to compare 1×, 8×, 64× and 512× views of the same spot. Each fragment evaluates a continuous solid in three coordinates. The projected pixel footprint and the precision of world coordinates determine the smallest level. Distant detail fades before it falls below the sampling limit. There is no fixed geometry subdivision or precomputed texture resolution.

The bed is the zero crossing of the vertical distance to a broad bank minus a self-affine 3D field. Each level rotates and scales the position by 2.13, then warps the child coordinates using the parent value. Because elevation enters the recurrence, the field can change along a vertical ray. A geometric-series bound skips empty space above the bed. The ray tracer also intersects irregular, faceted grain solids near the surface. Their local search window limits accuracy at grazing angles. Placement of rocks and plant roots uses a bounded CPU approximation.

Stone uses a separate folded field. Successive reflections and changes in orientation generate intersecting fracture families. The same field cuts into the rock for camera and shadow intersections, darkens seams and varies mineral color and roughness. The field only removes material, keeping the result inside the existing acceleration bounds. Smaller mineral grains on surfaces use sparse 3D convolution. Meshes can opt into procedural shading with `ray_grain`, which leaves mesh silhouettes unchanged.

The analytic path submits one rectangular tile at a time and waits for it to finish. On hardware, each frame starts with a budget of 4,096 primary samples per tile. The budget adapts toward 16 ms and cannot exceed 32,768 samples. A two-second wait timeout stops further submissions for that frame. It cannot cancel a running tile. Software adapters use a fixed budget and wait for completion, including any first-use shader compilation.

Each analytic bounding volume hierarchy (BVH) node occupies 32 bytes. The traversal keeps all six bounds at full precision. A second fragment pass filters diffuse illumination by depth and normal before tone mapping. It preserves direct illumination and albedo. Three temporary RGBA16Float layers require 24 bytes per pixel. Set `IKA_PROFILE_RAYS=1` to report field and node counts, tile count, cumulative submission and wait time, and the slowest tile. The timings include driver overhead and exclude the final diffuse resolve. At very high magnification, floating-point precision, intersection tolerances and finite ray budgets still apply. These primitives do not generate mesh or collision data.

Use [FractalTree](../examples/FractalTree.ebi) to inspect the trunk at 4×. Set `focus` to `[0pt, 0pt, 146pt]` and `magnification` to 1 to inspect the canopy. Thick stems use a tapered solid swept along a quadratic curve. Distances to the two closest sites of an irregular 3D point field determine where the bark splits. Each smaller level rotates its coordinates and warps them around the larger cracks. These cuts change the surface for camera and shadow rays. Grass uses two folded, tapered ribbons along a curved midrib.

To inspect one leaf, use `focus = [0pt, -11.83pt, 151.71pt]` and set `magnification` to 5, 20, 80 or 320. Broad leaves grow from a narrow stalk into a cupped and twisted blade. For a sufficiently small ray footprint, camera and shadow rays intersect a solid with a thicker midrib. Each level of a 3D cellular field folds the next, smaller level around its walls. The displacements move both faces of the blade. The renderer fades back to a quadratic surface between 3.5% and 16% of the blade radius per pixel. Detail stops at the ray footprint or the precision of the position. The fragment shader subdivides the visible vein intervals along the blade for grass and across the parent ribs for broad leaves. The finest fibers and veins change shading. They do not change the blade silhouette.

Shadow rays accumulate colored transmission through each blade. Camera rays composite up to three translucent layers over the next hit. Water reflections and indirect rays shade the first blade only. Backlighting approximates scattering within a thin sheet.

## Ray tracing and materials

Use `renderer="ray_tracing"` in a desktop `Scene3D`. Ebi sends the scene to Ika through wgpu. For triangle meshes the Slang compute shader uses hardware ray queries on supported devices and a two-level GPU acceleration structure otherwise. Set `IKA_PROFILE_RAYS=1` to print the selected traversal method, resolution, samples, source triangle count, placements and volume count for each dispatch.

- `ray_light` takes a camera-space XYZ direction towards the light followed by intensity. `ray_sun` and `ray_sky` take linear RGB multipliers for the key light and environment. `ray_sun_radius` controls shadow softness. The default angular radius is approximately 0.266 degrees. Set it to zero for a directional point source or try `1deg` for softer penumbrae.
- `ray_exposure` adjusts the linear radiance in stops before the ACES filmic approximation. One stop doubles radiance. The display output is sRGB.
- `ray_samples` accepts 1 to 256 samples per pixel. The default is 16 with a shifted Hammersley pattern. `ray_bounces` adds zero to two indirect rays. Ambient fill applies at the last bounce.
- Use `ray_haze` for a constant linear RGB haze color followed by extinction per point of perspective ray travel. Use `ray_volume` for spatially varying density and shadowed light shafts. The two controls are mutually exclusive.

### Adaptive landscape sampling

Add these attributes to a perspective `Scene3D` or `Plot3D` that uses `ray_landscape`.

```ebi
ray_samples={16}
ray_adaptive={{min_samples = 8, threshold = 0.025}}
```

The renderer uses either the minimum or the full sample count at each pixel. Choose an integer `min_samples` from 4 through `ray_samples` and a positive `threshold` up to 1. Lower thresholds send more pixels to the full budget. The threshold estimates noise per displayed RGB channel on a 0 to 1 scale. It cannot guarantee a maximum image error. Thin silhouettes, rare highlights and penumbrae can be missed by a small pilot. Raise the minimum when inspecting them in motion.

A pilot uses half the minimum rounded down, up to four rays. Mixed hit and miss samples go to the full budget. Otherwise the shader compares the estimated standard error of each channel with the threshold. It groups similar budgets on the GPU within each tile. An independently shifted second set supplies the rest of the rays. Each pilot ray keeps a fixed weight of `1 / ray_samples` regardless of the allocation. Radiance and indirect-light guides accumulate in linear space. The shader restores pixel order before the diffuse filter runs.

Adaptive sampling requires fragment storage writes. It uses two digitally shifted Sobol sequences. To measure the effect of reducing the budget, compare a minimum of 8 against a minimum of 16 at the same cap of 16. These settings use the same four pilot rays. Omitting `ray_adaptive` restores the original fixed sequence. The extra passes can cost more than they save on noisy shots or very small budgets.

### Mesh material controls

Supply positions and normals in `generate_vertex` for ray-traced meshes. Custom mesh fragment callbacks require raster rendering. The traced layer composites as straight RGBA after rasterized children. Projected paths and points appear behind traced meshes regardless of depth. Model a path as a tube or ribbon if it must occlude a traced surface. The following options work on lit ray-traced meshes.

| Mesh argument | Interpretation |
| --- | --- |
| `ray_triplanar=[240pt,0.36pt]` | Tile size and luminance-derived relief height. The shader blends mirrored projections on three object-space planes. Requires a texture. Zero height disables bump mapping. |
| `ray_pbr=true` | Interpret a triplanar texture as a packed PBR atlas. Relief uses the height channel for view-dependent layer intersections, independent of the normal map. Zero height leaves the normal map active. |
| `ray_grain=[4pt,0.18pt]` | Procedural grain period and depth in object units. Works directly on a solid fill without UVs. Textured meshes require `ray_triplanar`. The shader filters grain finer than a pixel into roughness. |
| `ray_transmission=0.25` | Fraction of direct diffuse response on the opposite side of a thin sheet. Use for leaves and blades. |
| `ray_subsurface=8pt` | Mean free path for an isotropic random walk inside a closed solid. Base color supplies the scattering albedo. The walk uses Russian roulette and ends after at most 32 collisions. |
| `ray_ior=1.333` | Smooth Fresnel reflection over an opaque tinted base. Reflected rays use the bounce budget. This water surface model does not trace refraction through the base. |

Choose at most one of the last three options. For `Strands3D`, `droop` bends the ends down relative to the growth axis, `blade_twist` controls the variation in turns along a blade and `spikelets` adds that many seed-bearing branches to the upper 30 percent. Their attachment points follow the deformed stem.

Use `albedo.pbr_atlas(normal = normals, arm = arm, height = relief)` with matching power-of-two opaque 8-bit textures. The top row contains sRGB albedo and OpenGL normals. The lower row contains occlusion, roughness and metalness packed into RGB on the left and height on the right. Data maps default to linear input. Pass `normal_srgb = true` for normals that were already encoded as sRGB. The packer converts data for linear filtering on GPU upload.

## Volumetric light

[Stillwater](../examples/Stillwater.ebi) models a river, instanced trees and a layer of morning mist. Camera and ripples animate over six seconds. Each volume is a sum of up to 16 nonnegative, harmonically modulated Gaussian density kernels. This procedural representation draws on [Gabor Fields, SIGGRAPH 2026](https://arcanous98.github.io/projectPages/gaborVolumes.html). Ebi uses numerical integration along clipped Gaussian chords, screen-space filtering of transverse frequencies, and weighted selection of a shadow sample. Each ray segment evaluates direct single scattering and environment fill. It does not simulate multiple scattering between particles.

Each kernel record supplies world-space `center` and `sigma` vectors in lengths, `extinction` per point, a `wave` vector in radians per standard deviation, a `phase` in radians and a `contrast` from zero to one. Use zero contrast for a smooth envelope. `ray_scatter` takes RGB scattering albedo in [0,1] and Henyey–Greenstein anisotropy in [−0.98,0.98]. Positive anisotropy accentuates light entering from behind the scene. Rays reaching the background preserve the remaining transparency for compositing.

Hardware video encoding remains the default. When space on the GPU is tight, `--encoder libx264` uses FFmpeg's CPU encoder and keeps rendering on the GPU. This requires the standalone CLI and a build of FFmpeg that provides libx264.

## Scatter and instancing

```ebi
let ground = Grid3D(columns = 9, rows = 7, size = [240pt, 140pt])
let roots = DistributeOnFaces3D(mesh = ground, count = 60, min_distance = 9pt, seed = 7)
let pebble = Icosphere3D(radius = 4pt, subdivisions = 1, fill = Color("#c98156"))
let batch = InstanceOnPoints3D(object = pebble, points = roots.points, normals = roots.normals)
let varied = RandomizeTransforms3D(object = batch, seed = 18, scale_range = [0.4, 1.2])
<Scene3D w-full h-full renderer="ray_tracing" ray_samples={4}>
  {ground}
  {varied}
</Scene3D>
wait(1s)
```

`DistributeOnFaces3D` takes either a target `count` or a `density` in samples per square point. Face selection and per-face weights control the proposal areas. Use `density_factors` for a linearly interpolated value from 0 to 1 per vertex. The minimum distance can reduce the result count. Normals use interpolated vertex shading when present unless `smooth = false`. The `.rotations` output aligns local Z to each normal.

Keep the batch intact for rendering. The indexed raster path draws one shared mesh with per-instance transforms. Ray tracing shares one triangle range per source mesh. Devices with ray queries use bottom-level geometry and top-level placements. The fallback traverses a two-level bounding volume hierarchy on the GPU. GPU-generated positions and indices require readback for ray tracing. A nonempty batch has a primary model and zero or more additional transforms. Use `InstanceInfo3D` to inspect all placements, `InstanceReference3D` to obtain the local prototype, and `InstanceBounds3D` to transform its local bounding box.

`TransformInstances3D` accepts a selection and per-placement transforms. Local transforms compose on the right. World rotations and scales act around each origin. `SetInstanceTransforms3D` accepts four columns per affine matrix, with numeric XYZ translation in the last column. A full affine may include shear. Separating shear into XYZ scale and rotation raises an error.

Use `rotation_order = "XYZ"` to match Blender’s default Euler rotation. The letters give the order of rotations around fixed axes. The angle vector always stores X, Y and Z in that order. All six permutations are available. The default `"ZYX"` preserves Ebi’s earlier quaternion product. Set the same order when reading rotations back. Equivalent angles may differ by full turns or at a singularity.

The option applies to `EulerRotation3D`, `RotationToEuler3D`, `CombineTransform3D`, `Transform3D`, `InstanceOnPoints3D`, `StrandInstances3D`, `TransformInstances3D`, `RandomizeTransforms3D` and `InstanceInfo3D`.

Use `colors` on `InstanceOnPoints3D`, `Array3D`, `SetInstanceTransforms3D` or `TransformInstances3D` to multiply the material by an opaque tint per placement. A white base shows the tints directly. Tints use linear RGB8 on the GPU. `TransformInstances3D` honors the selection mask. Repeating a tinted batch keeps the existing colors unless new ones are supplied. Use `InstanceReference3D` to recover an uncolored prototype. Realization into a single material rejects colored placements.

Use `RealizeInstances3D` before editing the topology of repeated explicit meshes. It builds one mesh and uses a single material. The inputs must agree on the presence of normals, UVs and named fields with matching domains. Keep different materials in separate batches. For animation, compute static prototypes, topology and distributions outside frame-dependent expressions.

Use `JoinGeometry3D` to concatenate object lists, including batches and pencil paths. `SeparateComponents3D` partitions the result. `Collection3D` gives the objects IDs and a selection mask. `SetCollection3D` edits the mask and `TransformCollection3D` moves the selected objects together. Pass the resulting `.objects` to the Scene3D series input. `MaterialSelection3D` and `ReplaceMaterial3D` work on base paint per object. Use `SplitToInstances3D` to separate face groups before painting.

## Assets and particles

Load models with `Model3D` and use `ModelMeshes3D` for a list of editable triangle meshes in model space. Pass `pose` to sample a skin, optionally with `dual_quat = true`. Use `BoneInfo3D` for names, parents and pose transforms. Materials carry their base paint and UV texture where supported. Binary and ASCII STL inputs weld exact vertex matches and use the triangle winding for normals. Use `ImageInfo3D` for texture dimensions.

`PointCloud3D` stores centers, radii, axis scales, rotations, colors and opacities. Switch between `"points"` and `"gaussian"` with `SetPointCloudType3D` and use a selection with `SetPointRadius3D`. `SamplePointCloud3D` sums opacity over overlapping kernels, truncating Gaussian tails at four standard deviations. The cloud's `.matrices` can position a shared unit prototype via `SetInstanceTransforms3D`. This displays instances with the prototype material. Opacity and colors stay available as separate lists.

Use `read<PointCloud3D>("cloud.ply")` for positions and Gaussian data. Gzip SPZ versions 1–3 and Zstandard SPZ version 4 without extensions use the same type. Both imports preserve file coordinates. Both formats retain the base color and omit view-dependent coefficients. PLY import discards faces. Use `read<List<Row>>` for typed CSV data and `read<String>` for text.

## Bake a reusable asset

A producer script can return a typed snapshot as its final expression.

```ebi
let tile = Grid3D(columns = 2, rows = 2, size = [45pt, 60pt])
let copies = Array3D(object = tile, count = 3, offset = [55pt, 0pt, 0pt])
BakeGeometry3D(objects = [copies])
```

Run `ebi bake tiles.ebi --output tiles.json`. In a second script, load the snapshot using `RestoreGeometry3D(cache = read<BakeGeometry3D>("tiles.json"))`. Pass the resulting list to `Scene3D`. The file keeps transforms, named attributes, normals, UVs, tints and explicit geometry. Baking rejects shaders, textures, model references and non-solid paint. Use `ModelMeshes3D` first to extract untextured model geometry. For point simulation or scalar fields, bake the typed data directly and use the corresponding schema with `read<T>`. Regenerate the file after changing the producer.

## Meshes and fields

[Facets](../examples/Facets.ebi) builds an extruded star, smooths its surface using Loop subdivision and constructs an inner dual mesh. Explicit meshes store triangles, positions, optional per-vertex UVs and normals. Duplicate vertices at UV seams. `MeshTopology3D` enumerates each undirected edge at first encounter. Corner `3 * face + j` belongs to vertex `j` of that triangle and its outgoing edge.

```ebi
let panel = Grid3D(columns = 2, rows = 2, size = [120pt, 80pt])
let painted = StoreNamedAttribute3D(mesh = panel, name = "density", values = [0, 0, 1, 1])
let weights = NamedAttribute3D(mesh = painted, name = "density", domain = "face")
let seeds = DistributeOnFaces3D(mesh = painted, count = 20, weights = weights, seed = 4)
let values = SampleAttribute3D(mesh = painted, values = [0, 0, 1, 1], faces = seeds.faces, barycentric = seeds.barycentric)
```

Named attributes are eager scalar lists on the point, edge, face or corner domain. Domain conversion averages incident values. Selection masks have one Boolean per affected element. Sorting, splitting, deleting and flipping faces remap the four domains. Subdivision interpolates point and corner values linearly and copies face values. A new interior edge averages its two parent edges. Extrusion copies cap and wall values from the source region. Vertical edges average the incident source edges. Boolean, dual and hull operations can lose fields. Keep the original mesh and use `GeometryProximity3D` and `SampleAttribute3D` to transfer values to a different surface.

`Raycast3D` and `GeometryProximity3D` return only successful hits. Match them to queries with `ids`. `SampleUvSurface3D` uses the lowest face index on overlapping UVs. `PackUvIslands3D` places connected components in square cells, so split shared seams first. `SmoothByAngle3D` separates shading fans at hard edges. Solid mesh queries require a closed, consistently oriented mesh and use single-precision coordinates.

`TextureField3D` samples a scalar pattern at world positions. Remap samples with `MapRange3D` or `FloatCurve3D`. `VectorCurves3D` and `RgbCurves3D` operate per channel. `ColorRamp3D` maps scalar samples to colors. `Blackbody3D` approximates the visible spectrum in peak-normalized RGB with the [Wyman, Sloan and Shirley CIE fit](https://cwyman.org/papers/jcgt13_xyzApprox.pdf#page=5). The 2D functions `white_noise`, `voronoi_noise` and `gabor_noise` work in both CPU expressions and GPU mesh programs.

`MeshShading3D` reads face sets, smooth shading and UV splits. Supply triangle groups for a coplanarity test, or per-corner UVs to detect seams without splitting vertices. `SetFaceSet3D` assigns a group to selected triangles. `MeshBevel3D` cuts vertices or rounds edges on a closed convex mesh. `MeshLine3D`, `MeshCircle3D` and `PointsToVertices3D` produce edge networks. `EdgeNetwork3D` accepts optional triangles and reports loose vertices and edges. Trace the selected edges with `EdgeNetworkToCurves3D` before sweeping or drawing.

`SampleIndex3D` gathers typed list items, including records. Supply `clamp=true` or a matching `fallback` to handle out-of-range indices. `EnableOutput3D` returns an option. `SetMaterialIndex3D` assigns face slots. Use `MaterialIndex3D` to read the slots, then `SplitToInstances3D` with those groups and a palette to draw the materials separately.

`ViewportTransform3D` returns the affine view and centered projection matrices for an explicit camera. `PointerRay3D` takes a pixel position and region size measured from the bottom left. Its screen coordinates use Ebi's centered, Y-down convention. Linear, dial and transform gizmo functions evaluate an explicit drag between two screen positions. These functions have no dependency on a running editor. `RotationToAxisAngle3D` reports the shortest rotation.

## Curves and strokes

An editable curve is a list of positions. Repeat the first point at the end to close a sweep. Use `CurveToMesh3D` with a circular or custom profile, a radius, and optional radii and tilts per point. Consecutive points must be distinct. A zero radius at an open endpoint joins the entire ring to a single tip. A concave profile can have triangulated end caps. `CurveInfo3D` and `SampleCurve3D` use arc length along the sampled line.

Use `Spline3D` to retain editable controls. Its `kind` can be `"bezier"`, `"catmull_rom"`, `"nurbs"` or `"poly"`. A Bézier span with two facing vector handles evaluates as a straight segment. Supply one absolute left and right handle per control for manual editing. Handle types are `"auto"`, `"vector"`, `"aligned"` and `"free"`. Use `HandleTypeSelection3D` and pass a Boolean selection to `SetSpline3D`. Handle edits without a type switch automatic handles to free. Cyclic splines close automatically. The sampled output repeats the start point. `SetCurveNormal3D` returns a normal at every sample. Supply an initial vector to control the profile orientation or custom vectors to project onto the normal planes. Transport distributes twist over closed loops.

```ebi
let path = Spline3D(
  controls = [[-80pt, 0pt, 0pt], [0pt, 40pt, 60pt], [80pt, 0pt, 0pt]],
  radii = [2pt, 6pt, 2pt],
  tilts = [0deg, 30deg, 90deg],
)
let tube = CurveToMesh3D(
  points = path.points, radius = 2pt, sides = 5,
  radii = path.sample_radii, tilts = path.sample_tilts,
)
```

A quadratic rational curve can represent a circular arc exactly. This quarter circle changes just the middle control weight. Position, radius and tilt share the same basis. The evaluated points lie on the arc up to numeric precision. Straight segments between those samples approximate it.

```ebi
let corner = Spline3D(
  kind = "nurbs", order = 3, knot_mode = "endpoint", resolution = 8,
  controls = [[1pt, 0pt, 0pt], [1pt, 1pt, 0pt], [0pt, 1pt, 0pt]],
)
let arc = SetSpline3D(
  spline = corner, selection = [false, true, false],
  weights = [1, 0.7071067811865476, 1],
)
```

Read `arc.order`, `arc.weights` and `arc.knots` to inspect the control data. Order is degree plus one and ranges from 2 to 127, with a default of 4. Choose `normal` (default), `endpoint`, `bezier` or `endpoint_bezier` to generate knots. To use custom knots, pass a nondecreasing `knots` list of control count plus order entries. Cyclic knots need periodic intervals and an unclamped seam. Changing the order of a custom spline requires matching knots or a generated mode.

Each positive knot span contributes `resolution` segments. Generated splines with too few controls or incompatible Bézier topology fall back to the control polygon. Weights must be nonnegative. A sample with zero total weight has zero position, radius and tilt. The standalone `NurbsCurve3D` uses endpoint knots by default and returns `count` uniformly spaced parameter samples. [SeedHeads](../examples/SeedHeads.ebi) passes evaluated positions and radii directly to the strand renderer.

[Meadow](../examples/Meadow.ebi) distributes roots by area and grows seeded clumps of tapered grass. `HairCurves3D` returns editable centerlines. `GroomHair3D` can restore segment lengths after grooming. `HairToMesh3D` makes ribbons with longitudinal UVs. `Strands3D` builds ribbons directly. Both ribbon generators support `smooth = true` for area-weighted vertex normals. Each blade and each spikelet has its own vertices so shading never blends across gaps. [Braids](../examples/Braids.ebi) uses a transported frame along a Bezier curve and instances the result.

### Ray-traced strands

[Seed heads](../examples/SeedHeads.ebi) grows two layers of dry grass and gives individual seed heads a custom radius profile. Use `ray_strands={[profile]}` on a perspective `Scene3D` with `renderer="ray_tracing"` and `ray_landscape`. The shader traces round, tapered segments directly and uses the same surfaces for shadows. No ribbon mesh is required.

```ebi
let profile = SetHairCurveProfile3D(
  curves = [[[0pt, 0pt, -4pt], [0pt, 3pt, 15pt], [0pt, 9pt, 25pt]]],
  radius = 0.35pt,
  shape = 0.5,
  color = Color("#c69954"),
)
```

The result contains `curves`, `radii` and an opaque `color`. Positions and radii are Ebi lengths. Supply one radius per control in curve order to preserve an existing profile, or set `replace_radius = true` to start from the uniform `radius` (default `0.01pt`). With no `radii`, replacement is the default. The shape uses distance along each curve. A shape of 0.5 tapers linearly, negative shapes reverse the taper and zero holds the maximum factor. The allowed shape range is −1 to 1. `factor_min` and `factor_max` remap the multiplier and default to 0 and 1.

`ray_wind` bends strands with increasing displacement towards the tips and keeps roots fixed. The scene accepts up to 16,384 controls across all profiles. A single control with positive radius gives a sphere. Segments with two zero radii contribute no surface. A bend is a rounded join between straight segments. Resample curved guides before profiling for a smoother silhouette.

### Instancing strand profiles

For a repeated clump, define all its profiles once. Supply a placement per root with optional uniform scales, rotations, normal alignment and opaque color multipliers. Local Z aligns to each normal after the local rotation. [Seed heads](../examples/SeedHeads.ebi) uses a shared clump alongside two individually shaped heads.

```ebi
let patch = StrandInstances3D(
  profiles = [profile],
  points = [[0pt, -12pt, 0pt], [-10pt, 4pt, 0pt]],
  rotations = [[0deg, 5deg, -20deg], [8deg, 0deg, 40deg]],
  rotation_order = "XYZ",
  scales = [0.8, 1.2],
  colors = [Color("#e2e9bf"), Color("#fff4db")],
)
```

Pass `ray_strand_instances={[patch]}` to the landscape scene. For affine placement, replace the point and orientation arguments with `matrices`, one four-column matrix per placement. `InstanceInfo3D(...).matrices` uses the same format. The fourth column holds the translation in points. Nonuniform scale, shear and reflection work through inverse ray transforms and inverse-transpose normals. Singular matrices are rejected.

Each batch has one acceleration tree for the prototype and one for its placements. Wind bends the prototype in local space before placement. The scene budget counts up to 16,384 source controls across all direct and instanced profiles and separately up to 16,384 placements. Overlapping clumps may require multiple tree visits per ray. For a few overlapping strands, direct `ray_strands` can trace faster.

### Building and interpolating strands

`PointsToCurves3D` groups positions by integer ID in order of first appearance. Within each group, points follow increasing weight, with equal weights in input order. Omitting `groups` makes one curve. Omitting `weights` preserves point order within each curve. `PointsToCurvesInfo3D` also returns one group ID per curve and a flattened list of original point indices. Use it to carry other data through the sort.

```ebi
let guides = PointsToCurvesInfo3D(
  points = [[4pt, 8pt, 0pt], [0pt, 0pt, 1pt], [4pt, 0pt, 0pt], [0pt, 0pt, 0pt], [0pt, 0pt, 8pt]],
  groups = [31, -2, 31, -2, -2],
  weights = [2, 2, 1, 1, 3],
)
let widths = SampleIndex3D(values = [0, 0.8, 1, 1, 0], indices = guides.indices)
let strands = InterpolateCurvesInfo3D(
  curves = guides.curves,
  roots = [[1pt, 0pt, 0pt], [3pt, 0pt, 0pt]],
  curve_fields = [[0.7, 0.3]],
  point_fields = [widths],
)
strands
```

The first output strand has three controls. Its midpoint is `[1pt, 1pt, 3pt]`. The second strand has two controls. Each scalar column in `curve_fields` maps one value per guide to one value per new strand. Each column in `point_fields` maps flattened guide controls to flattened output controls. Attributes use the same interpolation as positions. `closest_index` and `closest_weight` identify each strand’s strongest contributor and normalized weight. Use `InterpolateCurves3D` for positions alone.

Guide weights vary inversely with root distance. When more guides exist than the requested `neighbors` (default 4), the next closest guide sets the distance where influence falls to zero. Integer `guide_groups` and `point_groups` isolate neighborhoods. Each supplied `guide_up` or `point_up` vector must be nonzero. Matching control counts throughout a group give direct control-by-control blends. Otherwise Ebi rounds the weighted control count and resamples each guide by arc length. Repeated positions take the last control at that distance.

Missing groups and neighborhoods with all weights zero produce a single point at the requested root. An empty guide input produces no curves. In a mixed-count group, a one-point guide contributes its absolute position to every sample, including the root. This follows Blender 5.3 and can move a strand away from its attachment. Use two coincident controls for a guide that should contribute zero displacement.

`CurveTopology3D` returns flattened parent indices, offsets, starts, counts, and neighboring point indices. An optional `cyclic` flag per curve wraps the neighbors. The following queries take optional zero-based `indices` and default to the full input domain.

- `CurveOfPoint3D` returns the parent `curves` and local `offsets` of selected controls.
- `PointsOfCurve3D` returns global point `indices` and `totals` for selected curves. Supply one signed `sort_indices` rank per query and optional `weights` per control. Ranks wrap within each curve, so -1 selects the last ranked point.
- `OffsetPointInCurve3D` takes signed `offsets` per query and optional `cyclic` flags per curve. Check `valid` before using the returned `indices`. A shift past an open curve can return an index on another curve because only the overall index range is clamped.

Inspect anchors with `HairAttachmentInfo3D`. For a deforming base mesh, use `DeformCurvesOnSurface3D` with identical face topology in both frames. `ShrinkwrapHair3D` projects strands to a surface.

The interpolation operations return control lists. Use `Spline3D` to evaluate a strand with Blender’s default 12 samples per segment. For example, the first strand above yields 25 points.

```ebi
let sampled = Spline3D(
  controls = unwrap(strands.curves[0], []),
  kind = "catmull_rom",
)
sampled.points
```

Catmull–Rom sampling repeats the end controls on open strands and wraps the controls on closed strands. A one-point strand returns its only control. A cyclic strand with multiple controls repeats the first sample at the end for Ebi sweeps. Radii and tilts use the same cubic weights as positions. Sharp changes can overshoot. For example, radii of `[10pt, 1pt, 1pt, 10pt]` reach `-0.125pt` between the two middle controls. Check for positive interior radii before passing samples to `CurveToMesh3D`.

Field transfer is explicit. The guide operations do not automatically inherit named attributes or mix arbitrary field types.

`CurvesToGreasePencil3D` appends stroke records to a flat drawing. Select by layer with `NamedLayerSelection3D` and edit or regroup selected strokes with `SetGreasePencil3D`. `GreasePencilPaths3D` returns raster paths for the Scene3D series input. Draw times accumulate across visible strokes. The optional `pressure` list contains normalized samples from 0 to 1 at equal intervals along the stroke. The renderer interpolates pressure at each control point and clips the profile with the path. Softness uses overlaid paths. [Crane](../examples/Crane.ebi) combines tapered Bezier strokes with a procedural background. Use `GreasePencilFills3D` to fill planar contours. A positive `fill_id` selects a one-based palette entry. Visible contours on the same layer with the same ID form a group. The even-odd rule leaves nested holes open. Combine these unlit meshes with the outline series using `JoinGeometry3D`. Use `GreasePencilToCurves3D` to recover centerlines for further modeling.

Use `StringToCurves3D(shaped = shape_text("OB", font_size = 96pt), tolerance = 0.3pt)` to get positioned glyph contours. `FillCurves3D` accepts these or other coplanar paths. For compound paths the largest normal component is positive regardless of which contour comes first. `Extrude3D` can add thickness.

## Records and animation controls

`JoinBundle3D` combines two records. Earlier keys win. `StoreBundleItem3D` and `GetBundleItem3D` take literal paths such as `"settings/profile/height"` so the type checker knows the result. `GetNestedBundlePaths3D` lists matching paths with an optional type filter and one wildcard. Use `"grass, sage".tag_filter(tags = ["sage"])` to test comma-separated tags.

`SampleSoundFrequencies3D` takes a finite Ebi audio plan and a list of durations. Call it once with all sample times. It returns summed single-sided FFT amplitudes for bins between `low` and `high` in Hz, in input order. Times outside the plan return zero. Windows are centered and zero-padded at the ends. Choose `mix`, `left` or `right` for the channel, a power of two from 128 through 32768 for `fft_size` and `hann`, `hamming`, `blackman` or `rectangular` for the window. The mixer runs at 48 kHz.

## Volumes and dynamics

Dense scalar grids store origin, positive sample spacing, XYZ size, values, an active mask and a background value. X varies fastest. Generated inactive voxels normally hold the background value. Imported distance fields may carry distinct inactive interior samples. `StoreNamedGrid3D` and `GetNamedGrid3D` manage collections of grids. Boolean operations require equal transforms and dimensions. SDF values are negative inside. To extract a solid use `VolumeToMesh3D(volume = field, threshold = 0, inside_below = true)` and leave an outside margin around it. Density fields use the opposite convention.

`VoxelIndex3D` converts flat indices to XYZ triples. `SampleGridIndex3D` gathers sample values and activity flags at those coordinates. Out-of-bounds samples return the background and a false flag.

Read a single OpenVDB grid with `read<FieldToGrid3D>("density.vdb")` or a named collection with `read<VolumeGrids3D>("fields.vdb")`. The reader supports float, double, signed 32-bit integer, Boolean and mask grids with positive, axis-aligned, uniform spacing. Imported data expands into a finite scalar lattice, using the active bounds unless Ebi extent metadata is present. Use trusted, small archives. The OpenVDB library decodes the sparse trees before Ebi checks the dense sample count. Baking either form with `ebi bake fields.ebi --output fields.vdb` writes double-precision grids. The single-grid form uses the name `density`. The collection form preserves unique names.

`PruneGrid3D` compresses consecutive values sharing the same active state. The default zero tolerance is lossless. A positive tolerance bounds each sample’s absolute difference from its run’s first value. Call `ExpandGrid3D` before editing or sampling. Noisy grids can grow in storage. For signed distances, `FilterGrid3D` supports `"mean_curvature"` for general smoothing and `"fillet"` for concave corners. Both use finite differences on the interior, leave the border fixed and accept `amount` from 0 to 1. Repeated steps can change the magnitude of the distance gradient.

`SimulatePoints3D` advances a bounded time interval with optional distance constraints, inverse masses, per-point accelerations, drag and floor collision. Pin vertices with zero inverse mass. Carry output points and velocities into the next call. Velocity, acceleration and displacement use length components, interpreted per second, per second squared, and in world units respectively.

Use `forces` for fixed per-point accelerations. Use `effectors` for a list of `Effector3D` wind, radial and vortex fields evaluated at the moving positions. Inspect the net acceleration with `SampleEffectors3D`. A positive effector radius limits its reach. Set `collider` to a closed mesh for swept contact. A positive particle radius sweeps a sphere. The solver resolves one mesh hit per particle per substep, so increase substeps for repeated impacts.

## Limits and comparison

Explicit meshes have a ceiling of 16,384 vertices and 16,384 triangles. An instance batch allows 16,384 transforms. Dense grids allow 262,144 samples. Evaluation work, generated values and GPU storage have independent budgets. These are upper bounds. Ray tracing accepts solid or textured meshes and generated geometry with final positions. Custom vertex and fragment programs require raster rendering.

The [operation inventory](geometry-nodes.csv) tracks the [Blender Geometry Nodes manual](https://docs.blender.org/manual/en/latest/modeling/geometry_nodes/index.html) by documentation path. It includes overview pages. A partial entry identifies a related Ebi capability with a narrower scope. Open entries have no mapped equivalent. Reference entries describe the manual itself. The [node inventory](geometry-node-types.csv) combines the local source inventory at revision `fea4184c17f0` with a runtime enumeration in Blender 5.3.1. The latter instantiated Geometry, Function, Shader and structural nodes in a GeometryNodeTree. Of the 368 identifiers inspected, 358 have partial mappings and 10 are open. The inventory does not verify socket semantics or graph equivalence. Ebi scripts cannot load Blender node trees. Major differences include eager list evaluation, triangle-based mesh topology, finite scalar grids, explicit simulation state, and the absence of Blender's interactive tool context.
