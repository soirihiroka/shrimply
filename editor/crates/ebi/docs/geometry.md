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

[Red Gate](../examples/RedGate.ebi) rises from a sandbar to a view through a rock arch. It uses the same two material networks and imports an [Ebi score](../examples/RedGateSound.ebi). For NVIDIA GPUs, see [OptiX and camera motion](#optix-and-camera-motion) for sampling settings. The following commands generate the picture with NVENC and synthesize the audio separately. Use an FFmpeg build with AAC support to combine the two streams.

```sh
ebi video examples/RedGate.ebi --encoder h264_nvenc --width 1280 --height 720 --fps 30 --output picture.mp4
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

Ebi builds the landscape acceleration tree in still air, using eight groups of centroids along the longest axis to estimate the traversal cost of each split. Smaller or highly unbalanced groups use a median split. The renderer keeps one tree layout in the `landscape_index` cache, at four bytes per node, subject to the recording byte limit. A change to the seed, scatter counts, bed, path, slope, blocks or trees replaces it. Wind changes reuse the layout. Within the same byte limit, the renderer also retains one four-byte terrain height per rock, blade root and tree root. If only the layout fits, it recomputes heights on demand. The renderer regenerates field positions and recomputes the leaf and parent bounds from the bottom up. Explicit strands and their placements build separate trees.

Each analytic bounding volume hierarchy (BVH) node occupies 32 bytes. The traversal keeps all six bounds at full precision. A second fragment pass filters diffuse illumination by depth and normal before tone mapping. It preserves direct illumination and albedo. Three temporary RGBA16Float layers require 24 bytes per pixel. Set `IKA_PROFILE_RAYS=1` to report field and node counts, tile count, cumulative submission and wait time, and the slowest tile. The timings include driver overhead and exclude the final diffuse resolve. At very high magnification, floating-point precision, intersection tolerances and finite ray budgets still apply. These primitives do not generate mesh or collision data.

Use [FractalTree](../examples/FractalTree.ebi) to inspect the trunk at 4×. Set `focus` to `[0pt, 0pt, 146pt]` and `magnification` to 1 to inspect the canopy. Thick stems use a tapered solid swept along a quadratic curve. Distances to the two closest sites of an irregular 3D point field determine where the bark splits. Each smaller level rotates its coordinates and warps them around the larger cracks. These cuts change the surface for camera and shadow rays. Grass uses two folded, tapered ribbons along a curved midrib.

To inspect one leaf, use `focus = [0pt, -11.83pt, 151.71pt]` and set `magnification` to 5, 20, 80 or 320. Broad leaves grow from a narrow stalk into a cupped and twisted blade. For a sufficiently small ray footprint, camera and shadow rays intersect a solid with a thicker midrib. Each level of a 3D cellular field folds the next, smaller level around its walls. The displacements move both faces of the blade. The renderer fades back to a quadratic surface between 3.5% and 16% of the blade radius per pixel. Detail stops at the ray footprint or the precision of the position. The fragment shader subdivides the visible vein intervals along the blade for grass and across the parent ribs for broad leaves. The finest fibers and veins change shading. They do not change the blade silhouette.

Shadow rays accumulate colored transmission through each blade. Camera rays composite up to three translucent layers over the next hit. Water reflections and indirect rays shade the first blade only. Backlighting approximates scattering within a thin sheet.

## Ray tracing and materials

Use `renderer="ray_tracing"` in a desktop `Scene3D`. Ebi sends the scene to Ika through wgpu. For triangle meshes the Slang compute shader uses hardware ray queries on supported devices and a two-level GPU acceleration structure otherwise. Set `IKA_PROFILE_RAYS=1` to print the selected traversal method, resolution, samples, source triangle count, placements and volume count for each dispatch.

- `ray_light` takes a camera-space XYZ direction towards the light followed by intensity. `ray_sun` and `ray_sky` take linear RGB multipliers for the key light and environment. `ray_sun_radius` controls shadow softness. The default angular radius is approximately 0.266 degrees. Set it to zero for a directional point source or try `1deg` for softer penumbrae.
- `ray_exposure` adjusts the linear radiance in stops before the ACES filmic approximation. One stop doubles radiance. The display output is sRGB.
- `ray_samples` accepts 1 to 256 samples per pixel. The default is 16 with a shifted Hammersley pattern. `ray_bounces` adds zero to two indirect rays. Ambient fill applies at the last bounce.
- Use `ray_haze` for a constant linear RGB haze color followed by extinction per point of perspective ray travel. Use `ray_volume` for spatially varying density and shadowed light shafts. A density grid can coexist with volume kernels. Both replace `ray_haze`.

### Adaptive landscape sampling

Add these attributes to a perspective `Scene3D` or `Plot3D` that uses `ray_landscape`.

```ebi
ray_samples={16}
ray_adaptive={{min_samples = 8, threshold = 0.025}}
```

The renderer uses either the minimum or the full sample count at each pixel. Choose an integer `min_samples` from 4 through `ray_samples` and a positive `threshold` up to 1. Lower thresholds send more pixels to the full budget. The threshold estimates noise per displayed RGB channel on a 0 to 1 scale. It cannot guarantee a maximum image error. Thin silhouettes, rare highlights and penumbrae can be missed by a small pilot. Raise the minimum when inspecting them in motion.

A pilot uses half the minimum rounded down, up to four rays. Mixed hit and miss samples go to the full budget. Otherwise the shader compares the estimated standard error of each channel with the threshold. The GPU records the selected budget in the pilot guide and skips excess paths in the next pass. An independently shifted second set supplies the rest of the rays. Each pilot ray keeps a fixed weight of `1 / ray_samples` regardless of the allocation. Radiance and indirect-light guides accumulate in linear space. A separate pass accumulates each pixel in sample order before the diffuse filter runs.

Adaptive sampling requires fragment storage writes. It uses two digitally shifted Sobol sequences. To measure the effect of reducing the budget, compare a minimum of 8 against a minimum of 16 at the same cap of 16. These settings use the same four pilot rays. Omitting `ray_adaptive` restores the original fixed sequence. The extra passes can cost more than they save on noisy shots or very small budgets.

Parallel sampling assigns one production path to each fragment. Each path advances the random sequence directly to its assigned sample. A tile retains 64 bytes per possible camera path plus a 20-byte header and three disposable half-float color attachments. The maximum capacity is 32,768 paths on hardware and 4,096 on a software device. The buffers are reused across tiles. Fixed sampling uses this path from eight samples upward when storage limits and pipeline validation permit. Smaller fixed budgets and adapters without writable storage use the single-pass fragment loop.

### OptiX and camera motion

For a six-second, 30 fps perspective landscape such as [Red Gate](../examples/RedGate.ebi), replace the sample count with these attributes.

```ebi
ray_samples={1}
ray_optix={0.03}
ray_history={floor(time * 180)}
```

`ray_optix` is the fraction of original radiance to retain, from 0 for full denoising to 1 for all original light. Omit it to disable OptiX. Add `ray_optix_upscale={true}` to trace at half width and half height and reconstruct at the requested resolution. Both output dimensions must then be even. Thin features can disappear at the lower trace resolution.

`ray_history` enables temporal filtering after OptiX and before tone mapping. Use an integer from 0 to 16777215. The example uses normalized shot time. Start each cut at zero, then increment by one per output frame. One renderer retains one previous landscape. A repeated or skipped frame number, a change to the terrain inputs, landscape seed, unit scale, strand topology, resolution or reconstruction scale discards history. Omit the attribute for independent stills.

At one sample per pixel the Slang pass adjusts the jittered depth to the output ray using the surface tangent plane. It projects hits through the previous camera, tracks sky directions separately and rejects incompatible depths. Neighborhood statistics in compressed light limit history reuse. A six-tap filter on each axis preserves gradients as the camera moves. A symmetric correction reduces contrast loss on fractional shifts and vanishes at pixel centers. The filter gives more weight to new samples on high-contrast edges and more weight to history on nearly uniform surfaces. For a single primary sample per pixel, Ebi also retains the last frame’s plant geometry on the GPU. Ika follows the same parameter on each curve, including changes to the placement transform and the wind-driven fold of a grass blade. Keep prototypes and their internal curve order stable. Without IDs each placement is identified by its row. Changing batch sizes resets history. Reset it explicitly when reordering equal-sized batches.

For animated placements set `ray_strand_ids` to one unique signed 64-bit integer per placement in flattened batch order. A retained animation can change `ray_strand_instances` and the corresponding IDs together. At one sample per pixel the renderer maps each ID to its previous transform through changes in count and order. Newly visible IDs and IDs moving to another prototype reject their old motion. With multiple samples per pixel there is no single surface to track, so changes to ID order or batch sizes discard history. A stable ID should never be reused for another plant. For picks from a fixed point list use `ray_strand_ids={plants.indices}`. For a changing point list, put permanent IDs in a field before picking and use that output field instead.

The single-sample motion pass requires six fragment storage buffers and uses 32 extra bytes per traced pixel for displacement and projected strand geometry. Ika projects both ends of each visible strand segment onto the trace grid with separate radii for depth and taper. It estimates coverage within a pixel from nearby hits, stopping at the projected ends. For a curved twig or seed stalk the pass limits the tangent segment to the distance where its parabolic deviation reaches one eighth of a trace pixel. At a mixed silhouette, motion can follow the foreground while the history depth records the visible surface. Background taps lose weight as the stem covers more of the pixel. The clipping range includes the current estimate of the mixed color so a thin stem can survive a change of sampling phase. The temporal pass limits the previous color to the range of nearby depth-compatible taps, then clips it against the current neighborhood. When the outer filter taps lose support, the shader shifts toward the depth-compatible portion of the inner four taps. Without a compatible inner sample it uses the current frame. A sample near the output pixel contributes more than a sample between rays. This is a local approximation. Very fine tips can still disappear if every ray misses them.

After accumulating history, the display pass compares luminance along four axes through each pixel. It smooths most strongly along the axis with the least variation and uses the surrounding range to bound the final contrast adjustment. The resulting display colors stay out of subsequent frames.

These options require a native Linux build with the repository's OptiX headers and CUDA headers under `$CUDA_HOME/include` (default `/usr/local/cuda/include`). The Vulkan and CUDA devices must match and support opaque file descriptor sharing. Ika uses the patched wgpu Vulkan backend to exchange GPU buffers with OptiX. An unsupported configuration returns an error. The Ebi video CLI pipes finished frames to FFmpeg. With an NVENC-enabled FFmpeg, select `--encoder h264_nvenc` for GPU video encoding.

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

Pass `ray_grid={{ density = cloud, extinction = 0.001 }}` to trace a scalar field directly. Extinction is per point at unit density. Ebi uploads sample values as an R32Float 3D texture. The shader interpolates across all stored samples, including inactive interior values, and fades to zero over one grid step at the boundary. The shader maps both camera and shadow rays into index space while preserving distance in world units. Two Gauss samples integrate the cubic density along each straight cell crossing. A selected scattering point estimates lighting, so scattered radiance can still be noisy. The same `ray_scatter` applies to the grid and kernels. The grid needs zero background, 2–256 samples per axis, at most 262,144 total, plane spacings of at least 0.001pt, edge lengths at most 1,000,000pt, sufficient single-precision coordinate resolution and extinction times density in [0, 10,000]. [Red Gate](../examples/RedGate.ebi) advects a plume across the arch.

Hardware video encoding remains the default. When space on the GPU is tight, `--encoder libx264` uses FFmpeg's CPU encoder and keeps rendering on the GPU. This requires the standalone CLI and a build of FFmpeg that provides libx264.

## Scatter and instancing

Use `SampleLandscape3D` to anchor an object to the procedural bed. Pass the same `scale`, `path`, `slope` and optional `ray_bed` as the landscape. Supply either `sites` (east and north pairs in landscape units) or `points` (world positions in lengths). A site maps to `[-north, east, elevation] * scale`. A world point projects vertically from its XY position. Its input height is ignored. Optional `offsets` contain one XYZ vector in lengths per input. X and Y shift the sampling location. Z raises or lowers the root relative to the sampled bed. The result contains scene-space `.points` in lengths and upward unit `.normals`.

In [Red Gate](../examples/RedGate.ebi), an editable Catmull–Rom curve follows the shoreline. Its eight controls carry XYZ growth, color and a Boolean planting mask. `SampleCurves3D` samples these fields at the same factors as the planting positions. An additional planting site sits near the camera. After `SetPosition3D` spreads the shoots, `SampleNearest3D` measures the gap to each shoot’s closest neighbor. `FieldStatistics3D` groups gaps by planting site. The local gap, group mean and moisture sampled from Voronoi and Gabor fields affect each shoot’s height. `SampleLandscape3D` supplies the root elevations and surface normals. Changing the curve moves the riverbank sedges while the foreground site stays fixed.

```ebi
let bank = SampleLandscape3D(
  sites = [[-2.77, 6.93], [-2.63, 7.04], [-2.51, 7.12]],
  scale = 100pt, path = [-2.65, 1.51, 0.387, -3.12],
  slope = [0.007, 2.1, 0.079, 0.04],
  ray_bed = [0.039, 0.493, 0.43, 0.035], normal_radius = 8pt,
)
```

The sampler estimates contact with at most three iterations over six displacement octaves. It excludes loose grains, water, plants and stones. The rendered surface resolves finer detail per ray. Sink the roots slightly to cover the difference. The normal uses secants across the root footprint. The radius defaults to the bed feature size and increases when needed to keep the sample coordinates distinct in single precision.

`PickInstances3D` selects from a list of mesh prototypes. `PickStrandInstances3D` selects from a list of profile lists. Both take one signed integer in `indices` per point. Indices wrap in either direction, so `-1` picks the last prototype. The optional Boolean `selection` and placement fields refer to the original points. Each used prototype produces one batch, in prototype order, preserving point order within it. Pass the mesh batches to `series` or the strand batches to `ray_strand_instances`.

```ebi
let groups = PickStrandInstances3D(
  prototypes = [[tuft], [rush, spike]], indices = [0, -1, 0],
  points = bank.points, normals = bank.normals, scales = [0.72, 0.84, 1.03],
)
```

`PickInstancesInfo3D` and `PickStrandInstancesInfo3D` return the same groups in `.batches`. Each flattened placement has an original point index in `.indices`, the original prototype slot in `.prototype_indices`, and a zero-based placement within the selected prototype in `.copy_indices`. Supply a record of point columns in `fields` to gather them in placement order, including repeated rows for prototypes with multiple placements.

`InstancesToPoints3D` accepts a single mesh, model or strand batch or a homogeneous list of batches. It returns `.points`, `.radii`, `.colors`, `.matrices`, flattened `.indices` and `.batch_indices`. Positions default to the translations in the matrices and colors default to white. Use `positions` to replace point locations independently of the original transforms. Set `radius` or per-placement `radii` to override the default 0.05 pt. Signed radii survive conversion. The `selection` mask filters all outputs including optional `fields`.

```ebi
let blade = SetHairCurveProfile3D(
  curves = [[[0pt, 0pt, 0pt], [1pt, 0pt, 9pt]]], radius = 0.2pt,
)
let plants = PickStrandInstancesInfo3D(
  prototypes = [[blade], [blade]], indices = [1, 0, -1],
  points = [[1pt, 0pt, 0pt], [2pt, 0pt, 0pt], [3pt, 0pt, 0pt]],
  fields = { exposed = [true, false, true] },
)
let bent = RotateInstances3D(
  object = plants.batches, selection = plants.fields.exposed,
  rotation = [8deg, 0deg, 0deg],
)
let lifted = TranslateInstances3D(
  object = bent, translation = [0pt, 0pt, 1pt], local = false,
)
let tips = InstancesToPoints3D(
  object = lifted, selection = plants.fields.exposed,
  fields = { source = plants.indices },
)
{ roots = tips.points, ids = tips.fields.source }
```

The two selected roots are now at (1, 0, 1) and (3, 0, 1) pt and retain source indices 0 and 2.

[Red Gate](../examples/RedGate.ebi) places young shoots, mature tufts and flowering rushes in three batches. Each flowering rush shares a stalk and a spray of 29 kernels with the other rushes. Both pickers and the single-prototype operations `InstanceOnPoints3D` and `StrandInstances3D` accept positive uniform or XYZ scales, optional Euler rotations and opaque tints. For full affine placements, supply `matrices` in place of points and their orientation and scale fields. A placement matrix left-multiplies the existing mesh prototype transforms. Use a picker for per-site selection or a potentially empty result.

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

### Scatter on a surface and in a volume

Use `DistributeOnFaces3D` with `geometry` holding a mesh or an edge network with triangles. A direct `network` input or an explicit `mode` on a direct `mesh` also uses these distribution rules. Ebi seeds each triangle separately from its index and a signed 32-bit `seed`. Editing the random density elsewhere preserves a triangle’s sample stream. Reordering faces changes the seeds.

- In `mode = "random"`, the expected number of points on a triangle is its area in square points times its average selected corner density. The default `density` is 10. Within each triangle the positions are uniform. Negative field values clamp to zero.
- In `mode = "poisson"`, Ebi first generates proposals over all faces at `density_max` (default 10). It enforces `min_distance` in 3D, including across neighboring faces, before applying the interpolated `density_factors` and selection. A site removed by this last step can still block a neighbor. The default factor is 1. The proposal budget is 262,144 and at most 16,384 sites can survive.
- Supplying `min_distance`, `density_max` or `density_factors` selects Poisson mode when the mode is omitted. Otherwise the default is random. The density field (or Poisson factor) and `selection` accept constants or columns. Their independent `density_domain` and `selection_domain` default to `"corner"`. Other choices are `"point"`, `"edge"` or `"face"`. A constant false selection gives no sites in both modes. In the tested Blender 5.3 build, random distribution with a constant density ignored this particular mask.
- Read `points`, `ids`, `radii` (0.05pt), `faces`, `barycentric`, `normals` and `rotations`. Captured numeric, vector, Boolean and color columns from vertices, corners and faces propagate to `fields`. Edge columns do not propagate. With `smooth = true` (default), Ebi interpolates the angle-weighted vertex normals of the full surface. False uses flat triangle normals. Mixed sharp edges and custom split normals are unsupported. At the poles Ebi chooses negative X for the horizontal reference and near a pole the roll can differ from Blender.

```ebi
let bank = {
  network = EdgeNetwork3D(
    points = [[0pt,0pt,0pt], [2pt,0pt,0pt], [2pt,2pt,0pt], [0pt,2pt,0pt]],
    triangles = [[0,1,2], [2,3,0]],
  ),
  point_fields = { wet = [0.3,0.6,0.9,1] },
  face_fields = { region = [11,23] },
}
fn wetness(sample: { attributes: { wet: List<Number> } }): List<Number> {
  return sample.attributes.wet
}
let sites = DistributeOnFaces3D(
  geometry = bank, mode = "poisson", seed = -9, density_max = 9,
  min_distance = 0.41pt, density_domain = "point", density_factors = wetness,
)
let fog = RasterizePoints3D(
  geometry = sites, values = wetness, kernel = "linear",
  origin = [0pt,0pt,-0.5pt], size = [5,5,3], spacing = 0.5pt,
)
let mist = DistributeInVolume3D(volume = fog, density = 24, seed = 91)
{
  sites = sites.ids, regions = sites.fields.region, suspended = len(mist),
  at_faces = SampleGrid3D(volume = fog, geometry = bank, domain = "face"),
}
```

This example returns eight sites and 16 suspended points. The region numbers stay on the sites. The grid contains the accumulated wetness. Sampling the grid on the original faces evaluates it at the two centroids.

Direct `mesh` calls without a mode or new domain controls retain the original weighted sampler. Use either a target `count` or scalar `density` in samples per square point. Face selection and per-face weights control the proposal areas. Use `density_factors` for one interpolated value from 0 to 1 per vertex. The minimum distance can reduce the count. Normals use authored vertex shading when present unless `smooth = false`. In both samplers `rotations` aligns local Z to the surface, keeps X horizontal and makes Y point uphill. Use `normals` alone to request shortest-arc alignment instead.

### Place instances

Keep the batch intact for rendering. The indexed raster path draws one shared mesh with per-instance transforms. Ray tracing shares one triangle range per source mesh. Devices with ray queries use bottom-level geometry and top-level placements. The fallback traverses a two-level bounding volume hierarchy on the GPU. GPU-generated positions and indices require readback for ray tracing. A nonempty batch has a primary model and zero or more additional transforms. Use `InstanceInfo3D` to inspect all placements, `InstanceReference3D` to obtain the local prototype, and `InstanceBounds3D` to transform its local bounding box.

`TranslateInstances3D`, `RotateInstances3D` and `ScaleInstances3D` edit placements without expanding geometry. Pass one `translation`, XYZ `rotation` or signed nonzero `scale`, or a column in `translations`, `rotations` or `scales`. Rotation takes a `pivot` or `pivots`, scaling a `center` or `centers`. Both default to the origin of the chosen space. The Boolean inputs `selection` and `local` default to true and accept per-placement lists. Local rotation turns about the normalized placement axes, including on scaled or sheared placements. World pivots and centers are absolute positions.

Instance edits and `InstanceInfo3D` also accept homogeneous batch lists in flattened placement order. A masked matrix replacement preserves all unselected rows. Only an unmasked single batch may change length during replacement.

`TransformInstances3D` accepts a selection and per-placement transforms. Local transforms compose on the right. World rotations and scales act around each origin. `SetInstanceTransforms3D` accepts four columns per affine matrix, with numeric XYZ translation in the last column. A full affine may include shear. Separating shear into XYZ scale and rotation raises an error.

Use `rotation_order = "XYZ"` to match Blender’s default Euler rotation. The letters give the order of rotations around fixed axes. The angle vector always stores X, Y and Z in that order. All six permutations are available. The default `"ZYX"` preserves Ebi’s earlier quaternion product. Set the same order when reading rotations back. Equivalent angles may differ by full turns or at a singularity.

The option applies to `DistributeOnFaces3D`, `EulerRotation3D`, `RotationToEuler3D`, `CombineTransform3D`, `Transform3D`, `InstanceOnPoints3D`, `StrandInstances3D`, `PickInstances3D`, `PickStrandInstances3D`, both pickers with info, `TransformInstances3D`, `RandomizeTransforms3D` and `InstanceInfo3D`.

Use `colors` on `InstanceOnPoints3D`, `Array3D`, `SetInstanceTransforms3D` or `TransformInstances3D` to multiply the material by an opaque tint per placement. A white base shows the tints directly. Tints use linear RGB8 on the GPU. `TransformInstances3D` honors the selection mask. Repeating a tinted batch keeps the existing colors unless new ones are supplied. Use `InstanceReference3D` to recover an uncolored prototype. Realization into a single material rejects colored placements.

Use `RealizeInstances3D` before editing the topology of repeated explicit meshes. It builds one mesh and uses a single material. All inputs must agree on the presence of normals and UVs. Realization combines named fields across prototypes. A missing field contributes zeros, including transparent black for colors. For the same name on different domains, the first applicable domain wins in the order corner, point, edge, face. Conflicting element types produce an error. Keep different materials in separate batches. For animation, compute static prototypes, topology and distributions outside frame-dependent expressions.

Use `JoinGeometry3D` to concatenate object lists, including batches and pencil paths. `SeparateComponents3D` partitions the result. `Collection3D` gives the objects IDs and a selection mask. `SetCollection3D` edits the mask and `TransformCollection3D` moves the selected objects together. Pass the resulting `.objects` to the Scene3D series input. `MaterialSelection3D` and `ReplaceMaterial3D` work on base paint per object. Use `SplitToInstances3D` to separate face groups before painting.

### Capture attributes and reuse geometry

`CaptureAttribute3D` attaches one record of typed columns to a geometry value. The captured values belong to this branch of the script. They leave named mesh attributes untouched. Pass the result as `geometry` to another capture, duplication, sort, deletion or separation. Each operation carries the surviving columns, IDs and curve flags forward. Source indices and duplicate indices belong to just the operation that produced them.

```ebi
let samples = CaptureAttribute3D(
  elements = [5, 7, 4, 1, 2],
  selection = [true, false, true, false, true],
  fields = { weight = [5, 7, 4, 1, 2] },
)
let pairs = DuplicateElements3D(geometry = samples, amount = 2)
let sorted = SortElements3D(geometry = pairs, weights = pairs.fields.weight)
{ a = sorted.elements, after = sorted.fields.weight }
```

The first two pairs have weight zero because their original sites were unselected. Sorting by the captured weight produces `[7,7,1,1,2,2,4,4,5,5]`. Equal weights keep source order.

Use `fields` for elements, curves, mesh faces or placements. Use `point_fields` for curve controls. For a network, use explicit `point_fields`, `edge_fields`, `face_fields` or `corner_fields` so the next edit can change domains. Each list must match its domain size. A Boolean `selection` or a mask on the new domain only affects the new columns. Missing numeric values become zero, colors transparent black, strings empty and Booleans false. Captures share unmasked columns. A duplicate column name fails. After separation, pass either `.selection` or `.inverted` as `geometry`.

### Keep point identity through placement and motion

Use `geometry` to carry captured columns and IDs through position edits, landscape projection, curve conversion and instancing. `DomainSize3D(geometry = g)` reports `point_count`, `edge_count`, `face_count`, `corner_count`, `curve_count` and `instance_count`. Missing domains have size zero. `Index3D` reads the current row number. `Id3D` reads the stored point or instance ID, falling back to the current index. Select a domain with `domain` set to `"point"`, `"edge"`, `"face"`, `"corner"`, `"curve"` or `"instance"`. Placements default to the instance domain. Other inputs default to points.

`SetId3D(geometry = g, ids = values, selection = mask)` accepts a signed integer or a column. On first assignment unselected rows get zero. Mesh point IDs live in the named `id` attribute. Sorting, filtering and position changes preserve IDs. Duplicating instances drops their IDs, so capture a parent ID in an ordinary field before duplication if needed.

```ebi
let p = CaptureAttribute3D(
  points = [[1pt, 0pt, 0pt], [2pt, 0pt, 0pt], [3pt, 0pt, 0pt]],
  fields = { label = ["a", "b", "c"] }, ids = [12, -7, 20],
)
let q = SetPosition3D(geometry = p, offset = [0pt, 0pt, 1pt])
let hair = SetHairCurveProfile3D(curves = [[[0pt,0pt,0pt], [0pt,0pt,1pt]]], radius = 0.1pt)
let planted = PickStrandInstancesInfo3D(
  geometry = q, prototypes = [[hair], [hair]], indices = [1, 0, 1],
  fields = { wind = [0.2, 0.4, 0.1] },
)
let raised = SetPosition3D(
  geometry = planted, selection = [true, false, false], offset = [0pt, 0pt, 2pt],
)
let ordered = SortElements3D(geometry = raised, weights = raised.fields.wind)
let sites = InstancesToPoints3D(geometry = ordered, selection = [true, false, true])
{ roots = sites.points, ids = Id3D(geometry = sites), label = sites.fields.label }
```

The returned labels are `["c", "b"]` with IDs `[20, -7]`. The second point in the input belongs to the first prototype batch, so raising the first placement moves that point to a height of 3pt. Sorting can split a batch into several runs. Each run shares its original prototype. The placement APIs accept `geometry` in place of `object`. Edits preserve the number of rows. `SetPosition3D` changes the world-space origin while retaining orientation and scale. `InstanceInfo3D` and `InstancesToPoints3D` expose the corresponding point fields.

For `PickInstancesInfo3D` and `PickStrandInstancesInfo3D`, supply points in `geometry` and optionally one complete placement matrix per point. A selected point contributes one row per copy of its prototype. All copies inherit the source ID. Tint defaults to the point colors. Radius and tilt travel with the placements. Ebi preserves radius automatically where Blender needs a separate captured field. An explicit radius in `InstancesToPoints3D` overrides it.

Use `PointsToCurvesInfo3D(geometry = g)` to transfer point columns into `point_fields` and point IDs into `point_ids` in the same sorted order as the curve controls. Colors become `point_fields.color`. Use `geometry` on `ReverseCurves3D`, `TrimCurves3D`, `SubdivideCurves3D`, `ResampleCurves3D`, `CurveToPoints3D` and `SampleCurves3D` to keep the columns with the curves. On conversion back to points, curve columns and interpolated control columns share `fields`. If both domains have IDs, curve IDs become `fields.curve_id`. Conflicting names fail. The legacy calls with separate curve and field arguments keep their separate outputs.

### Join captured geometry and read the result

Join two records with the same component to get another record of that type. A mixed join puts each component under `components`. Pass that result directly to another join or use `SeparateComponents3D` to get the available components by name.

```ebi
let a = {
  curves = [[[0pt, 0pt, 0pt], [0pt, 0pt, 2pt]]],
  fields = { growth = [0.7] },
}
let b = {
  curves = [[[3pt, 0pt, 0pt], [3pt, 1pt, 0pt]]],
  point_fields = { growth = [0.1, 0.4] },
}
let stems = JoinGeometry3D(geometry = a, other = b)
let tips = EndpointSelection3D(geometry = stems, start_size = 0, end_size = 1)
let bent = SetCurveTilt3D(geometry = stems, tilt = 15deg, selection = tips)
let roots = { points = [[0pt, 0pt, 0pt]] }
let bed = JoinGeometry3D(geometry = bent, other = roots)
let parts = SeparateComponents3D(geometry = bed)
{
  growth = parts.curves.point_fields.growth,
  lengths = SplineLength3D(geometry = parts.curves).lengths,
  tilt = CurveTilt3D(geometry = parts.curves),
  roots = Position3D(geometry = parts.points),
}
```

The first spline’s growth of 0.7 applies to both controls. The result has growth values of 0.7, 0.7, 0.1 and 0.4. Only the last control of each spline receives the tilt.

- Each component keeps left-to-right row order. Named fields on different curve domains move to controls. Network fields use the highest of face, edge, point and corner in that order. A field may appear on only one domain of each input. Compatible numeric fields promote to the wider type, and scalar or vector colors promote to linear RGB with opaque alpha.
- Missing numeric fields and IDs fill with zero. A missing curve radius column fills with 1pt when the other side supplies radii. A direct `Radius3D` read with no such column returns zero. `SetCurveRadius3D` and `SetPointRadius3D` retain signed values on captured geometry. Physical point clouds require nonnegative radii.
- The component keys are `mesh`, `network`, `points`, `curves`, `elements`, `instances` and `strands`. Mesh and strand placements retain their prototypes in `batches`. A mesh and an edge network remain separate. Joining two realized meshes requires matching materials and compatible normals and UVs. Use the object list form to retain distinct materials.
- `Position3D` and `Normal3D` read scene-space fields. Use `domain = "corner", true_normal = true` for geometric corner normals. Nearly opposing triangle normals can yield different normalized directions from Blender’s approximate angle weights.
- Use `CurveLength3D` for a total and `SplineLength3D` for `lengths` and `counts`. `CurveTangent3D`, `SplineParameter3D`, `CurveTilt3D`, `Radius3D` and `SplineCyclic3D` support `domain = "point"` or `"curve"` on evaluated polylines. `CurvesInfo3D(geometry = stems)` reads the combined fields. `SetSplineCyclic3D` edits the flags per spline.

### Named attributes, transforms and bounds

The following stem has a mean radius of `5/16pt`. Moving its base to X = 1pt gives a minimum X of `1/2pt` and a maximum Z of `17/8pt` including the tips.

```ebi
let stem = { curves = [[[0pt, 0pt, 0pt], [0pt, 0pt, 2pt]]] }
let tapered = StoreNamedAttribute3D(
  geometry = stem, name = "radius", values = [0.5pt, 0.125pt],
)
let placed = Transform3D(geometry = tapered, translation = [1pt, 0pt, 0pt])
let radii = NamedAttribute3D(geometry = placed, name = "radius")
let widths = EvaluateOnDomain3D(
  geometry = placed, domain = "point", target = "curve", values = radii,
)
let bounds = BoundingBox3D(geometry = placed, use_radius = true)
{ mean_radius = widths, lo = bounds.min, hi = bounds.max }
```

Use `geometry` for a single captured component with `AttributeNames3D`, `HasNamedAttribute3D`, `NamedAttribute3D`, `StoreNamedAttribute3D`, `RenameAttribute3D` and `RemoveNamedAttribute3D`. Use literal names, including `new_name` when renaming. Read a stored column with its inferred type or request a conversion with `data_type`. Direct mesh reads default to float. Specify a typed fallback for missing data. A masked store adapts the old values to the requested domain and type before replacing the selected rows. New numeric rows start at zero. Ebi color channels stay within the display range.

The built-in columns `id`, `radius`, `tilt` and `cyclic` use native geometry storage where supported. A unitless radius uses points and a unitless tilt uses radians. Physical cloud radius edits update the Gaussian matrices. `EvaluateOnDomain3D` accepts a captured component in place of its individual data arrays. It preserves units when averaging scalar and vector fields. Curve fields broadcast to controls.

`Transform3D(geometry = ...)` works on individual or joined components. Supply a translation, XYZ rotation and scale, or one affine `matrix`. The transform updates positions and placement matrices and preserves the original instance prototypes. Curve radii and tilts remain independent of scale.

`BoundingBox3D(geometry = ...)` reports direct bounds in `.min` and `.max`, excluding instances. A missing point or curve radius contributes `0.01pt` when radius expansion is enabled. Direct geometry produces an optional box in `.geometry.mesh`. Instanced geometry produces `.geometry.batches` with one local box per prototype and the original placements. A mixed result separates these under `.geometry.components.mesh` and `.geometry.components.instances`.

### Rotation and matrix fields

The field APIs return one row per transform. Pass one constant vector, rotation or matrix to broadcast it over all rows. An outer list of one row is still a column and must match the other columns in length. Empty inputs produce empty result columns.

In this example each plant starts at a fixed position, tilts to match its bank normal, then bends in a common wind direction. Transforming the origin returns the original root position in points. Transforming a direction drops the translation.

```ebi
let roots = [[1pt, 2pt, 3pt], [4pt, 5pt, 6pt]]
let tilt = AlignRotations3D(vectors = [[0, 1, 1], [1, 0, 1]])
let gust = AxisAngleRotations3D(axes = [1, 0, 0], angles = [2deg, 4deg])
let rotated = ComposeRotations3D(first = tilt, second = gust)
let rigid = CombineTransforms3D(translations = roots, rotations = rotated)
let packed = InstanceMatrices3D(matrices = rigid)
let restored = HomogeneousMatrices3D(matrices = packed)
{
  origins = TransformPoints3D(matrices = restored, points = [0, 0, 0]),
  normals = TransformDirections3D(matrices = restored, vectors = [0, 0, 1]),
  inverse = InvertMatrices3D(matrices = restored),
}
```

**Orientation.** Quaternions use XYZW order. `QuaternionToRotation3D(x = ..., y = ..., z = ..., w = ...)` normalizes the components and maps a zero quaternion to identity. `RotationToQuaternion3D(rotations = ...)` returns four columns `.x`, `.y`, `.z`, `.w`. `EulerRotations3D(angles = ...)` and `RotationsToEuler3D(rotations = ...)` accept the six fixed-axis orders. The field default is `"XYZ"`. Select `rotation_order = "ZYX"` to reproduce the legacy single-rotation default.

`AxisAngleRotations3D` takes `axes` and typed `angles`. `RotationsToAxisAngle3D` returns those fields, retaining the quaternion sign. The axis at identity is Y, negated for a negative quaternion pole. The older singular `RotationToAxisAngle3D` returns the shortest angle. `ComposeRotations3D` applies `second` in world space by default. Set `local = true` for local axes. `MixRotations3D(first = ..., second = ..., factor = ...)` follows the shorter arc. Set `clamp = false` to extrapolate. `InvertRotations3D` and `RotateVectors3D` accept `rotations`. Supply `vectors` to the latter.

`AlignRotations3D` accepts starting `rotations`, target `vectors` and a `factor` per row. Choose an `axis` from `"X"`, `"Y"`, `"Z"` and a `pivot` from those axes or `"AUTO"`. `AxesToRotations3D` uses `primary` and `secondary` direction fields, with `primary_axis = "Z"` and `secondary_axis = "X"` by default. A repeated primary and secondary axis gives identity.

**Matrices.** Each matrix has four columns of four numbers. `CombineMatrix3D(c4r1 = [2, 5])` builds two identity matrices translated along X by 2 and 5. Component names run from `c1r1` through `c4r4`. `SeparateMatrix3D` returns one column per name. Use `MultiplyMatrices3D(a = ..., b = ...)` to apply B first and then A. `TransposeMatrices3D` and `MatrixDeterminants3D` take `matrices`. `InvertMatrices3D` returns `.matrices` and `.invertible`. Check the mask before using an inverse. Singular rows contain identity.

`CombineTransforms3D` takes `translations` (numbers or lengths in points), XYZW `rotations` and XYZ `scales`. `SeparateTransforms3D` returns numeric translations, quaternion rotations and nonnegative column lengths. Shear and reflection information can be lost. For the full linear part, `MatrixSvdFields3D` returns `.u`, `.s` and `.v`. Reconstruct it as U times a diagonal matrix of S times the transpose of V. Singular vector signs can change in pairs, and repeated singular values admit different bases.

`TransformPoints3D` takes numeric `points`. `TransformDirections3D` takes `vectors` and preserves scale. `ProjectPoints3D` divides the resulting XYZ by the magnitude of W and returns a zero triple at W zero. The older singular `ProjectPoint3D` uses signed W and rejects W zero. `InstanceMatrices3D` requires a last row of [0, 0, 0, 1] and emits four XYZ columns for mesh and strand placement. Use `HomogeneousMatrices3D` to restore the omitted row. Actual instance placement still requires an invertible linear part.

### Math on fields

A constant supplies every row. All columns must have the same length, including empty columns. A flat XYZ triple on a vector input supplies one constant vector. A list of triples supplies a column. Constant-only calls still return one row. These operations evaluate complete columns eagerly.

```ebi
let light = [0.2, 0.6, 0.9]
let moisture = Math3D(operation = "multiply_add", a = light, b = -0.65, c = 0.8, clamp = true)
let conditions = CombineXYZ3D(x = light, y = moisture, z = 1)
let vigor = VectorMath3D(operation = "dot_product", a = conditions, b = [0.36, 0.41, 0.23])
let live = Compare3D(operation = "greater_than", a = vigor, b = 0.6)
Switch3D(condition = live, if_true = vigor, if_false = moisture, layout = "fields")
```

- `Math3D` takes `a`, `b` and `c` as needed. Set `clamp = true` for output in [0, 1]. `Clamp3D` takes the value in `a` and bounds in `b` and `c`. The default `minmax` applies the lower then upper bound. Use `range` to accept either order. `FloatToInt3D` supports `round`, `floor`, `ceiling` and `truncate`. Float operations use single precision. Ebi rejects nonfinite outputs.
- `VectorMath3D` takes a literal operation. `length`, `distance` and `dot_product` return numbers. Other modes return XYZ rows. Use `scale` for a scalar factor. `CombineXYZ3D(x = [1, 2], unit = 100pt)` creates two length triples. With the same positive unit, `SeparateXYZ3D(vectors = roots, unit = 100pt)` returns numeric columns under `.x`, `.y` and `.z`. `GetVectorComponent3D` accepts a zero-based `index` per row and returns zero outside 0–2. Use `unit = 1deg` for rotation inputs.
- `Compare3D` returns Boolean rows. Choose `data_type` from `float`, `int`, `string`, `vector` and `rgba`. Floating equality and inequality accept `epsilon`. Colors compare RGB and support `brighter` and `darker`. Vectors support `mode` values `element`, `length`, `average`, `dot_product` (threshold `c`) and `direction` (threshold `angle` in radians or an angle value).
- Combine masks with `BooleanMath3D`. `IntegerMath3D` and `BitMath3D` use signed 32-bit fields. For `shift` and `rotate`, a negative `b` moves bits right. Field shifts fill with zero. The scalar `bit_math` keeps its arithmetic right shift.

### Fields evaluated on the consuming geometry

Pass a pure function to a field input alongside `geometry`. Use a plural input such as `indices` to run once on a whole column. Use a singular input such as `index` to run per row. The function's single record parameter declares what it reads. Ebi projects those inputs in the current order before any writes or selection changes. The assembled result must fit the ordinary input type and domain length. A column function may return a constant wherever that input allows broadcasting.

```ebi
fn growth(c: { indices: List<Number>, attributes: { wet: List<Number> } }): List<Number> {
  return Math3D(operation = "multiply_add", a = c.attributes.wet, b = 2, c = c.indices)
}
let bank = { points = [[0pt,0pt,0pt], [1pt,0pt,0pt]], fields = { wet = [0.25, 0.75] } }
let roots = StoreNamedAttribute3D(geometry = bank, name = "start", values = growth)
let shoots = DuplicateElements3D(geometry = roots, amount = [2,1])
let current = StoreNamedAttribute3D(geometry = shoots, name = "end", values = growth)
{ start = current.fields.start, end = current.fields.end }
```

The stored values follow their parent to give `[0.5, 0.5, 2.5]`. The second use of `growth` reads the new indices and gives `[0.5, 1.5, 3.5]`. The scatter example above uses `wetness` both on network vertices and on the resulting sites.

| Parameter member | Supplied input |
| --- | --- |
| `domain`, `count` | Current domain name and row count |
| `indices`, `ids` | Current row numbers and stable IDs with the same fallback as `Id3D` |
| `positions`, `normals` | Scene positions in points and unitless normals |
| `tangents`, `radii`, `tilts`, `cyclic`, `endpoints` | Corresponding geometry readers on supported components |
| `attributes` | Record of named, variable-length typed columns. Missing attributes get typed defaults. |
| `exists` | Record of Boolean values indicating whether each named attribute exists |
| `geometry` | The input component with its supplied record schema, for further geometry queries |

A callback can supply a complete record to `fields`, `point_fields` or other supported column inputs. Put the computation in the function body and return the record of lists. `FieldToList3D` materializes a field record without editing geometry. `EvaluateOnDomain3D` evaluates on the source domain and then converts the result. A curve's point domain flattens its controls in spline order. On a network, scatter defaults to corners and accepts separate density and selection domains. The [socket rules](../crates/ebi-core/src/math/spatial/field_domain.rs) list supported inputs and overrides.

#### Working per row

A row function reads any combination of `index`, `id`, `position`, `normal`, `radius`, `tilt`, `tangent`, `endpoint`, `cyclic: Bool` and `attribute` on supported domains. Ask for a single value per named attribute, as in `attribute: { wet: Number }`. It can also read `count`, `domain`, `geometry` and `exists`. Keep whole-column inputs in a separate function.

Supply a row function for a whole record to collect one column per returned member. Alternatively, combine individual functions and immediate lists in the same record. The example skips the first point so the weight calculation never divides by zero.

```ebi
fn marked(c: { index: Number }): Bool { return c.index > 0 }
fn rank_weight(c: { index: Number }): Number { return 1 / c.index }
fn height(c: { position: List<Length, 3> }): Length {
  return c.position[2]
}
let bank = { points = [[0pt,0pt,0pt], [1pt,0pt,4pt], [2pt,0pt,7pt]] }
let ranked = CaptureAttribute3D(
  geometry = bank, fields = { weight = rank_weight, z = height, alive = [true,true,true] },
  selection = marked,
)
ranked.fields
```

The result contains `weight = [0, 1, 1/2]`, `z = [0pt, 4pt, 7pt]` and `alive = [false, true, true]`. Each function sees the original index even when earlier rows are skipped. Siblings see the same original geometry. To read a newly captured column, pass the result to another operation.

Only row functions on inputs whose consumer discards unselected rows can skip work. Projection still gathers complete input columns. For example, duplication skips unselected amounts while blur needs neighboring values and scatter density can use a different domain from the mask. Skipped outputs require a neutral value supported by the field type. Matrices use identity. Arbitrary objects and variable-length list items may lack a default. Whole-column functions run once even with an empty mask.

For animation, use a fixed helper with a straight-line body. [Red Gate](../examples/RedGate.ebi) captures each gust on the current instances. Its `bend` function reads the gust and gain on each stem, and `pivot` reads the original root. Bind other live parameters by name directly at the socket or inside a literal field record. Ebi retains the body and its live inputs for playback. Constant inputs can fold during preparation. Ordinary field evaluation also accepts anonymous functions. Each operation currently takes one component at a time.

### Field lookup, lists and choices

A column is a list with one entry per row. Wrap each vector in a row when supplying a vector field.

- `FieldToList3D(fields = {width = [3,4,5], live = true}, count = 2)` returns `{width = [3,4], live = [true,true]}`. Columns need at least the requested count. A negative count yields empty lists.
- `EvaluateAtIndex3D(fields = sorted.fields, indices = [4, -1, 9])` returns `.fields.weight` equal to `[2,0,5]` and `.valid` equal to `[true,false,true]`. Supply `values` instead for one column. Signed indices outside the list produce neutral values. `GetListItem3D` also supports an explicit `fallback` for the values and accompanying `fields`. Even one index gives a one-row list.
- `CombineList3D` accepts `values` as individual items or `lists` to concatenate one level. `FilterList3D` splits `values` into `.selection` and `.inverted`. `SortList3D` orders selected slots by signed `groups` then `weights`. Each result carries `.values`, `.indices` and any supplied `.fields`.
- `Switch3D` chooses between `if_true` and `if_false` using `condition`. `IndexSwitch3D` selects from `items` by zero-based `index`. `MenuSwitch3D(menu = Menu3D(value = ["rush", "tuft"]), items = {tuft = 0, rush = 1})` returns `.value` equal to `[1,0]` and a Boolean column per key under `.selected`. Unknown keys leave all masks false.
- A scalar selector chooses a whole value. Lists of selectors broadcast whole branches unless `layout = "fields"` pairs each selector with the corresponding row in every branch. Indexed and keyed switches accept a `default` for misses. Supply one for opaque values or where a vector needs a special identity such as a rotation. Script keys are stable identifiers. Ebi evaluates all branches before selection.

### Sample and accumulate on captured geometry

Pass `geometry` with an optional `domain` to `FieldToList3D`, `EvaluateAtIndex3D` or `SampleIndex3D`. The domain determines how many values a field needs. Omit `count`. A scalar or label fills the whole domain. Lists must have exactly one entry per row. Both index operations accept one index or a list. `SampleIndex3D` returns the sampled column or record directly. With captured geometry a miss returns the neutral value, including when clamping an empty domain. Without geometry an out-of-range index requires a fallback or clamping. `EvaluateAtIndex3D` includes a validity mask.

Here `step.trailing` restarts at zero on each stem. Widths diffuse along adjacent controls and stay independent between stems. The last requested control is beyond the end of the second stem. Its validity flag is false.

```ebi
let bank = {
  curves = [
    [[0pt, 0pt, 0pt], [0pt, 0pt, 1pt], [1pt, 0pt, 3pt]],
    [[2pt, 0pt, 0pt], [2pt, 0pt, 4pt]],
  ],
  point_fields = { width = [4pt, 4pt, 1pt, 2pt, 0pt] },
}
let group = EvaluateOnDomain3D(
  geometry = bank, values = Index3D(geometry = bank, domain = "curve"),
  domain = "curve", target = "point",
)
let step = AccumulateField3D(geometry = bank, groups = group)
let smooth = BlurAttribute3D(geometry = bank, values = bank.point_fields.width)
let mean = FieldStatistics3D(geometry = bank, values = smooth, groups = group).mean
let picks = EvaluateAtIndex3D(
  geometry = bank, fields = { rank = step.trailing, mean = mean }, indices = [2, 4, 5],
)
{ rank = step.trailing, smooth = smooth, picks = picks }
```

`AccumulateField3D`, `FieldStatistics3D` and `AttributeStatistic3D` also accept captured geometry and a domain. Omitted values on captured geometry default to one for accumulation and zero for statistics. `.trailing` excludes the current item, `.leading` includes it and `.total` repeats the final value for the group. The accumulator adds numbers or vectors. Use `integer = true` for signed 32-bit wrapping sums. A list of four-column 4 × 4 matrices produces ordered products. Each group starts at identity, then multiplies its current product by the next matrix on the right.

### Duplicate, reorder and separate elements

Use `DuplicateElements3D` to grow several shoots at a site or several kernels at a point along a seed head. In [Red Gate](../examples/RedGate.ebi), the copy number controls the distance from the parent plant. Each shoot is projected onto the riverbed before the GPU batches are assembled.

```ebi
let plants = DuplicateElements3D(
  elements = [[0pt, 0pt, 0pt], [6pt, 2pt, 0pt], [11pt, 7pt, 0pt]],
  amount = [2, 1, 3], selection = [true, false, true],
  fields = { height = [28pt, 16pt, 35pt], mature = [false, true, true] },
)
let split = SeparateGeometry3D(
  geometry = plants, selection = plants.fields.mature,
)
```

Here `plants.indices` is `[0, 0, 2, 2, 2]` and `plants.duplicate_indices` is `[0, 1, 0, 1, 2]`. The three selected plants have heights in `split.selection.fields.height`. The two remaining plants are in `split.inverted`. The indices of each partition refer to the immediate input.

Each operation takes one geometry input. The result uses the same key. All four return `indices` and can carry a `fields` record with one list per attribute. Positions, IDs, units, nested lists, Booleans and colors are copied without interpolation. The output keeps each list's element type even for an empty selection.

| Input | Unit of selection | Output |
| --- | --- | --- |
| `elements` | One item in a typed list, such as a point or a spline record | List |
| `curves` | One polyline by default or one control with `domain = "point"` | List of curves and flat control `point_indices`. Optional `point_fields` use concatenated control order |
| `network` | One point, edge or triangle using `domain` | Indexed network plus source maps for points, edges, faces and corners |
| `mesh` | One indexed triangle | Optional mesh. Copies are disconnected. Sorting retains loose vertices. Deletion and separation remove unused vertices |
| `instances` | One affine placement of a mesh or model | Optional batch sharing the prototype |
| `strands` | One placement from `StrandInstances3D` | Optional batch sharing the profiles |

Mesh and placement outputs use `None` for an empty result. Use `unwrap` with a fallback when the next step requires a nonempty batch. A Boolean or a Boolean list can supply `selection`, which defaults to true. A list must match the input count.

- `DuplicateElements3D` emits only selected items, in source order. A signed integer `amount` or one integer per item gives the total number of copies. It defaults to one. Nonpositive counts emit no copies.
- `SortElements3D` sorts all selected items together by signed `groups`, then by `weights`. It writes into the selected slots and leaves other slots untouched. Ties preserve source order. Both lists default to zeros. `reverse` reverses the weight direction within each group.
- `SeparateGeometry3D` returns `selection` and `inverted` in source order. `DeleteGeometry3D` returns just the unselected items.

For Blender-compatible signed 32-bit identifiers, pass `ids` or use `point_ids` for curve controls. During point duplication the built-in ID uses the ordinal among selected inputs, counting zero-copy entries. When duplicating whole curves, each control uses its original ID as the seed. The first copy keeps the ID and later copies derive new ones from it and the copy index. Duplicating whole curves, faces or placements omits their element-level `ids`. Use an ordinary field such as `fields.source_id` for exact provenance. Use `network` for explicit edge operations. Grease Pencil layers remain unsupported here.

For `network`, use `EdgeNetwork3D(mesh = panel)` to extract world-space positions and triangle connectivity, or pass `points` with optional `edges` and `triangles`. Explicit edges keep their order. Missing triangle edges are appended. Pass attribute lists separately in `point_fields`, `edge_fields`, `face_fields` and `corner_fields` records. Use `point_ids` for signed IDs. Each result includes a network, even when empty. The four `*_indices` lists map back to input rows. `indices` and `fields` refer to the active domain, one of `"point"` (default), `"edge"` or `"face"`.

`DeleteGeometry3D` removes selected elements and their dependents. In default mode `"all"`, retaining faces keeps the points and edges they use, and retaining edges keeps their endpoints. Mode `"edge_face"` preserves all points. Mode `"only_face"` also preserves all edges. An absent domain passes the network through to both separation outputs. A scalar selection retaining everything in mode `"all"` preserves loose elements too. A list evaluates connectivity even if all entries agree.

`ShortestEdgePaths3D` uses edge order for costs. With direct `mesh` or `network` input, the default cost is edge length and unreachable points return −1. For captured `geometry`, the default cost is one per edge, negative costs clamp to zero and lengths accumulate at single precision. Unreachable points and endpoints both point to themselves with zero cost. Keep the endpoint selection if you need to distinguish them. Both `ends` and `starts` accept vertex indices, a Boolean mask or a single Boolean. With no ends nothing is reachable. With no starts every point is a potential start. With network input, `EdgePathsToCurves3D` follows each distinct start in point order and stops before a repeat or invalid successor. `EdgePathsToSelection3D` marks the union of traversed edges, including a cycle's closing edge. Separate that mask before tracing curves to avoid drawing shared stems twice.

```ebi
let plant = EdgeNetwork3D(
  points = [[0pt,0pt,0pt], [0pt,0pt,3pt], [-1pt,0pt,5pt], [1pt,0pt,6pt], [2pt,0pt,1pt]],
  edges = [[0,1], [1,2], [3,1], [0,4], [4,3]],
)
let paths = ShortestEdgePaths3D(network = plant, ends = [0], costs = [2,2,3,4,3])
let selected = EdgePathsToSelection3D(network = plant, next = paths.next, starts = [2,3])
let stems = SeparateGeometry3D(
  network = plant, domain = "edge", selection = selected,
  point_fields = {width = [0.2pt,0.14pt,0.04pt,0.06pt,0.08pt]},
).selection
let branches = MeshToCurvesInfo3D(network = stems.network, point_fields = stems.point_fields)
{curves = branches.curves, width = branches.point_fields.width, cyclic = branches.cyclic}
```

`EvaluateOnDomain3D` and `BlurAttribute3D` accept the same network. A network has indexed triangles, loose edges and isolated points. It carries no materials or named attributes internally.

For `curves`, supply `cyclic` to carry one Boolean per curve. With `domain = "point"`, selections and copy counts follow the flattened control order. `indices` always refers to source curves and `point_indices` to source controls. Separation and deletion join retained controls across gaps and drop empty curves. Each duplicated control produces a one-point curve with the original curve's fields. Sorting controls leaves the curves unchanged, as in Blender 5.3.

```ebi
let cut = SeparateGeometry3D(
  curves = [[[0pt, 0pt, 0pt], [1pt, 2pt, 0pt], [3pt, 3pt, 0pt]]],
  domain = "point", cyclic = [false], selection = [true, false, true],
  point_fields = {width = [2pt, 1pt, 0.5pt]},
)
cut.selection
```

The selected curve has widths `[2pt, 0.5pt]` and control indices `[0, 2]`. The inverted curve contains just the middle point.

### Split mesh edges

`SplitEdges3D(mesh = surface, selection = seams)` takes a Boolean mask in `MeshTopology3D` edge order. Omitting the mask splits every edge. The operation duplicates vertices where the selected edges divide incident triangles into disconnected fans. A single marked edge can leave a closed fan connected around both endpoints. The indexed triangle representation identifies edges by endpoint pair. It cannot store parallel edges with the same endpoints. Corner and face fields keep their original order. Duplicated points and edges inherit their source attributes.

### Convert mesh elements to curves or points

Supply a mesh or network directly or pass its captured record as `geometry` to `MeshToCurvesInfo3D` or `MeshToPoints3D`. Both use world-space mesh positions and accept a Boolean `selection` or one flag per source element. The default selects everything.

`MeshToCurvesInfo3D` traces selected edges in `mode = "edges"`. Each chain runs between endpoints or junctions. Each branch gets a copy of its junction control. A chain that returns to its starting junction keeps both endpoints and stays open. A component where every vertex has two selected edges forms a closed curve. Isolated vertices produce no curves. Use `mode = "faces"` to trace each selected triangle independently in winding order. Each entry in `cyclic` marks a closed curve in `curves`. A closed curve stores its first control only once. The older `MeshToCurves3D` and `EdgeNetworkToCurves3D` return only polylines and repeat the first control to close a loop.

With captured geometry, use a literal `mode` when the output depends on face fields or IDs. Face loops retain the selected face columns on the spline and map each face corner to a control. Edge chains adapt fields to vertices before splitting at junctions. A captured point ID follows each copy of the vertex. Mesh conversions use the stored point attribute `id` when present and otherwise assign indices. A network without IDs can stay anonymous.

The flat `point_indices` list maps controls back to input vertices. Pass `point_fields` as a record of lists, one value per vertex, to gather those values in control order as in the branch example above. Each curve can have up to 16,384 controls.

`MeshToPoints3D` returns `points`, `radii` and `indices` in source order. The `domain` sets the source elements and default positions.

| Domain | Position |
| --- | --- |
| `"point"` (default) | Vertex position, including isolated vertices |
| `"edge"` | Midpoint, including loose edges |
| `"face"` | Triangle centroid |
| `"corner"` | Position of the corner's vertex, repeated for each incident triangle |

Override `positions` with one position per source element. Supply `radius` as a length or one length per source element. The default is `0.05pt`. Negative values clamp to zero. Both lists follow the full domain before selection. The result can contain zero to 16,384 points.

Pass `fields` on the chosen domain or specify `point_fields`, `edge_fields`, `face_fields` and `corner_fields` separately. Use unique names across the records. Ebi converts fields from other domains with the rules of `EvaluateOnDomain3D` before selection, so unselected neighbors still contribute. Cross-domain conversion supports numeric scalars and vectors of two to four components, Booleans and colors. The result merges supplied columns into `fields`. A captured input supplies its typed columns automatically. For other attributes stored inside the mesh, use `NamedAttribute3D` and pass the results explicitly.

`PointsToVertices3D(geometry = cloud, selection = mask)` preserves the selected point IDs and captured fields on a network with no edges or faces. The point cloud radius does not transfer to the vertices.

```ebi
let wire = EdgeNetwork3D(
  points = [[0pt,0pt,0pt], [2pt,0pt,0pt], [2pt,4pt,0pt]],
  edges = [[0,1], [1,2]],
)
let samples = MeshToPoints3D(
  network = wire, domain = "edge", radius = [0.5pt,1pt],
  point_fields = {heat = [0,2,8]},
)
let cloud = PointCloud3D(points = samples.points, radii = samples.radii)
{centers = cloud.points, heat = samples.fields.heat}
```

The two midpoints receive heat values `1` and `5` from their endpoints.

## Assets and particles

Load models with `Model3D` and use `ModelMeshes3D` for a list of editable triangle meshes in model space. Pass `pose` to sample a skin, optionally with `dual_quat = true`. Use `BoneInfo3D` for names, parents and pose transforms. Materials carry their base paint and UV texture where supported. Binary and ASCII STL inputs weld exact vertex matches and use the triangle winding for normals. Use `ImageInfo3D` for texture dimensions.

`PointCloud3D` accepts zero to 16,384 centers. Pass a shared `radius` (default `1pt`) or a list of `radii`. `SetPointRadius3D` requires one of these inputs and accepts a Boolean `selection` or one flag per point. A list of radii covers the entire cloud. Negative radii clamp to zero. Zero-radius particles retain their indices and attributes and contribute nothing to `SamplePointCloud3D`. Sampling an empty cloud returns zero for every query.

`SetPointCloudType3D` switches between spherical `"points"` and oriented `"gaussian"` kernels. For a Gaussian kernel, each positive axis scale in `scales` multiplies the radius to set a standard deviation. Euler angles in `rotations` orient the axes. `SamplePointCloud3D` sums opacity over overlapping kernels, truncating Gaussian tails at four standard deviations. Individual opacity values range from 0 to 1 and the sum can exceed 1. The cloud's `matrices` can position a shared unit prototype via `SetInstanceTransforms3D`. Filter out zero-radius points before instancing and skip the call when none remain. The instance API requires at least one invertible matrix and rejects singular transforms. Instances use the prototype material. Opacity and colors remain separate lists.

Use `read<PointCloud3D>("cloud.ply")` for positions and Gaussian data. Gzip SPZ versions 1–3 and Zstandard SPZ version 4 without extensions use the same type. Both imports preserve file coordinates. Both formats retain the base color and omit view-dependent coefficients. PLY import discards faces. Use `read<List<Row>>` for typed CSV data and `read<String>` for text.

## Bake a reusable asset

A producer script can return a typed snapshot as its final expression.

```ebi
let tile = Grid3D(columns = 2, rows = 2, size = [45pt, 60pt])
let copies = Array3D(object = tile, count = 3, offset = [55pt, 0pt, 0pt])
BakeGeometry3D(objects = [copies])
```

Run `ebi bake tiles.ebi --output tiles.json`. In a second script, load the snapshot using `RestoreGeometry3D(cache = read<BakeGeometry3D>("tiles.json"))`. Pass the resulting list to `Scene3D`. The file keeps transforms, named attributes, normals, UVs, tints and explicit geometry. The cache tags colors to distinguish them from four-component vectors. Use the same Ebi version for writing and reading new typed caches. Baking rejects shaders, textures, model references and non-solid paint. Use `ModelMeshes3D` first to extract untextured model geometry. For point simulation or scalar fields, bake the typed data directly and use the corresponding schema with `read<T>`. Regenerate the file after changing the producer.

## Meshes and fields

[Facets](../examples/Facets.ebi) builds an extruded star, smooths its surface using Loop subdivision and constructs an inner dual mesh. Explicit meshes store triangles, positions, optional per-vertex UVs and normals. Duplicate vertices at UV seams. Corner `3 * face + j` belongs to local vertex `j` of that triangle and its outgoing edge.

`MeshTopology3D(mesh = panel)` numbers edges at first encounter and puts the smaller endpoint index first. `MeshTopology3D(network = wire)` keeps explicit edge order and endpoint direction. Networks can have up to 16,384 points, 16,384 triangles and 49,152 distinct undirected edges, including triangle sides. The full adjacency table allows at most 256 incident triangles per edge. For captured meshes and networks use `MeshTopology3D(geometry = group)`.

### Traverse corners and resize connected regions

Pass `geometry`, `mesh` or `network` to a mesh query. With no `indices` the result follows the source domain. A scalar index can be paired with several ranks or offsets. Each query returns one row per requested index.

- `CornersOfFace3D`, `CornersOfVertex3D`, `CornersOfEdge3D` and `EdgesOfVertex3D` return `indices` and `totals`. Rank zero is the first item. A rank of −1 picks the last. When `weights` are given, sort in ascending order on the result domain, before picking by `sort_indices`. Equal weights keep index order. Empty and out-of-range groups yield zero for both outputs. Check the count before using index zero.
- `EdgesOfCorner3D` returns `next` and `previous` edge indices in face winding order. `FaceOfCorner3D` returns `faces` and local `offsets`. `VertexOfCorner3D` returns a list of vertex indices. `OffsetCornerInFace3D` wraps signed `offsets` within each triangle. Invalid input corners give zero on every output.
- `ScaleElements3D` works on captured geometry. Use `domain = "edge"` or the default `"face"`. Selected elements sharing a vertex belong to one region. The region uses mean `scale` and mean `centers`, defaulting to element centroids. Supplying `axes` restricts motion to the normalized average direction, with +X for a zero average. These three inputs accept either one value or a value per element. Unselected faces sharing moved vertices also deform. Authored normals refresh at vertices of affected faces. Singular model transforms require recomputing the whole normal column.

The following example uses the highest corner of each triangle as a destination. It follows the shortest path from vertex 4, narrows its edges along X and reads the last control of the resulting curve.

```ebi
let bed = {
  network = EdgeNetwork3D(
    points = [[0pt,0pt,0pt], [4pt,0pt,0pt], [0pt,2pt,0pt], [4pt,2pt,0pt], [6pt,2pt,0pt]],
    triangles = [[0,1,2], [2,1,3]], edges = [[3,4]],
  ),
  point_ids = [70, 71, 72, 73, 74],
  corner_fields = { height = [2, 4, 1, 6, 9, 7] },
}
let peaks = CornersOfFace3D(geometry = bed, weights = bed.corner_fields.height, sort_indices = -1)
let tips = VertexOfCorner3D(geometry = bed, indices = peaks.indices)
let route = ShortestEdgePaths3D(geometry = bed, ends = tips)
let seams = EdgePathsToSelection3D(geometry = bed, starts = [4], next = route.next)
let ridge = ScaleElements3D(geometry = bed, domain = "edge", selection = seams, axes = [1,0,0], scale = 0.75)
let trace = EdgePathsToCurves3D(geometry = ridge, starts = [4], next = route.next)
{
  tips = tips, seams = seams, ids = Id3D(geometry = ridge),
  curves = trace, last = PointsOfCurve3D(geometry = { curves = trace }, sort_indices = -1),
}
```

| Domain | Outputs |
| --- | --- |
| Point | `neighbors`, `vertex_edges`, `vertex_corners`, `vertex_edge_count`, `vertex_face_count` and `loose_points` (no incident edges) |
| Edge | `edges`, `lengths`, `edge_corners` and `edge_face_count`. The `loose_edges`, `boundary` and `manifold` masks test for exactly zero, one and two incident faces respectively |
| Face | `face_edges`, distinct `face_neighbors`, `face_neighbor_count`, `areas`, `centers` and `face_normals` |
| Corner | `corner_angles` in triangle order |

`angles` and `signed_angles` give unsigned and signed dihedral angles. Both are zero unless exactly two triangles share the edge. The signed angle is positive for a convex fold under outward winding. `islands` gives one connected component index per point. Each isolated point counts toward `island_count`.

`normals` weights incident face normals by area. `vertex_normals` weights them by corner angle and uses the normalized position for vertices without faces, or zero at the origin. Degenerate triangles on networks use a +Z face normal. The mesh input rejects degenerate faces.

```ebi
let panel = Grid3D(columns = 2, rows = 2, size = [120pt, 80pt])
let painted = StoreNamedAttribute3D(mesh = panel, name = "density", values = [0, 0, 1, 1])
let weights = NamedAttribute3D(mesh = painted, name = "density", domain = "face")
let seeds = DistributeOnFaces3D(mesh = painted, count = 20, weights = weights, seed = 4)
let values = SampleAttribute3D(mesh = painted, values = [0, 0, 1, 1], faces = seeds.faces, barycentric = seeds.barycentric)
```

Named attributes are homogeneous lists on the point, edge, face or corner domain. Use a literal `data_type` of `"float"` (default), `"bool"`, `"float2"`, `"vector"` (three components), `"float4"` or `"color"` when reading a field. Alternatively, supply a typed `fallback` for a missing attribute. Direct mesh reads require matching types. Use `HasNamedAttribute3D` for an existence check. A store with a Boolean `selection` keeps unselected values after adapting them to the destination domain. For a new field those rows start at zero.

```ebi
let gust = StoreNamedAttribute3D(
  mesh = panel, name = "wind", values = [[1, 0], [2, 1], [0, 2], [1, 1]],
)
let wind = NamedAttribute3D(mesh = gust, name = "wind", data_type = "float2")
let spread = BlurAttribute3D(mesh = gust, values = wind, iterations = 2, weight = 0.75)
let mean = AttributeStatistic3D(values = spread).mean
```

`EvaluateOnDomain3D` averages incident numeric components and interpolates colors in linear light. Face selections spread to any incident point or edge. An edge also selects both of its endpoints. Other Boolean conversions require all incident elements, with loose vertices unselected. `SampleAttribute3D` accepts all four domains and interpolates using barycentric weights. For an edge field each corner uses its two incident edges. `AttributeStatistic3D` and `AccumulateField3D` handle scalars and vectors component by component. Statistics use population variance and return zeros for an empty selection. Grouped prefix sums accept signed integer IDs.

`BlurAttribute3D` accepts scalar, vector and color columns. Pass a mesh, a network or a list of curves with optional per-curve `cyclic` flags. Curve point values follow the concatenated controls. Corners exchange values through both their triangle and their vertex. Whole curves, unconnected points and instances retain their values. A captured component supplied as `geometry` carries its own cyclic flags. By default each step gives the receiving element weight 1 and each neighbor `weight = 1`. Use `weights` to vary neighbor influence per receiving element. If the total weight is nonpositive the result is zero or opaque black. **For the earlier default use `factor = 0.5`** to move halfway toward the neighbor mean. Choose only one of `weight`, `weights` and `factor`. Unselected rows stay fixed and still contribute to nearby rows.

Sorting, splitting, deleting and flipping faces remap the four domains. Subdivision interpolates point and corner values linearly and copies face values. A new interior edge averages its two parent edges. Extrusion copies cap and wall values from the source region. Vertical edges average the incident source edges. Boolean, dual and hull operations can lose fields. Keep the original mesh and use `SampleNearestSurface3D` to transfer its fields to new points.

### Neighborhoods and grouped fields

Move four shoots together, measure their spacing and merge close roots. Only the first two roots form a pair. The third is within range of the second, but outside the first root's radius.

```ebi
let roots = [[0pt,0pt,0pt], [1pt,0pt,0pt], [2pt,0pt,0pt], [8pt,0pt,0pt]]
let moved = SetPosition3D(points = roots, offset = [0pt,0pt,3pt])
let spacing = SampleNearest3D(points = moved)
let clumps = ClusterByDistance3D(points = moved, distance = 1pt, mode = "representative")
let light = FieldStatistics3D(values = [2, 4, 9, 1], groups = clumps.cluster_ids)
let plants = MergePoints3D(
  points = moved, groups = clumps.cluster_ids,
  fields = {height = light.mean, fertile = [false, true, false, true]},
)
let widths = EvaluateOnDomain3D(
  curves = [moved], domain = "point", target = "curve", values = light.mean,
)
{spacing = spacing, clumps = clumps, light = light, plants = plants, widths = widths}
```

The source IDs are `[0, 0, 2, 3]`, the per-shoot means are `[3, 3, 9, 1]` and the merged heights are `[3, 9, 1]`. Omitting `mode` gives connected clusters and joins the first three roots.

- `SetPosition3D` takes one of `points`, `curves`, `network`, `mesh` or `geometry`. Apply optional replacement `positions` followed by a shared `offset` or per-point `offsets`. Per-point inputs cover the entire original domain, including rows outside the Boolean selection. Curve rows follow concatenated control points. Each curve must be nonempty. `EvaluateOnDomain3D` broadcasts a curve value to its controls and uses the mean in the reverse direction. A Boolean curve value requires every control to be selected.
- `SampleNearest3D` skips the source point itself unless you supply separate `queries`. Use `groups` on the source and `sample_groups` on external queries. Omitted IDs default to zero. A missing match has `has_neighbor = false`, distance zero and index −1 for a self query or zero for an external query. Ties prefer the lowest index. Blender can choose another equidistant element.
- `SampleNearest3D(geometry = ...)` returns the hit IDs in `.ids` and gathers typed captured columns into `.fields`. The ID defaults to the domain index when absent. Use `.has_neighbor` to distinguish a miss from a valid ID of zero. Read internally stored mesh attributes separately with `NamedAttribute3D`. Ebi also supports control points, per-curve mean positions and instance origins as nearest sources. These correspond to converting those positions to points in Blender. Edge, face and corner queries need explicit query positions.
- For `mesh` or `network`, supply `queries` and choose `domain` from `"point"` (default), `"edge"`, `"face"` or `"corner"`. Corner queries first choose the nearest triangle, then its nearest vertex. Supply one group ID per face in this case. `GeometryProximity3D` also accepts a network, including its loose edges.
- `FieldStatistics3D` repeats the statistics of each group on its input rows. Signed integer group IDs need not be contiguous. Use scalars or vectors with two to four components. Variance is a number or numeric vector in squared base units. Standard deviation, sums, differences and locations retain the input units. Read `count`, `sum`, `mean`, `median`, `min`, `max`, `range`, `variance` or `standard_deviation`. For one selected population use `AttributeStatistic3D`.
- `ClusterByDistance3D` partitions selected points by group. In `"representative"` mode the first unclaimed point claims its neighbors using single-precision distances, matching Blender at radius boundaries. In `"connected"` mode the search continues through each neighbor. Unselected points stay separate. Read `cluster_ids` for root indices and `ids` for compact indices into `points` and `sizes`.
- `MergePoints3D` combines selected rows with equal group IDs. Omit `groups` to keep each point separate. Supply attribute columns explicitly in `fields`. Numeric components and linear colors average, and any true input sets a Boolean. Point lists keep unselected rows first, then groups in first-seen order. A mesh or network returns a welded `network` in source order, including surviving loose edges. Pass named attributes explicitly before welding. Optional `point_ids` keep the first ID on point lists and use rounded means for merged mesh or network vertices. Read `indices` for the first source row and `ids` for the input-to-output map.

### Surface queries

Pass a captured mesh or network as `geometry` to cast rays or sample by position or UV. A single lookup transfers the typed columns in `point_fields`, `edge_fields`, `corner_fields` and `face_fields` to the output `fields`. The mesh shorthand `fields` denotes face fields. Names must be unique across domains. Interpolation supports numbers with units, numeric vectors of length two through four, colors and Booleans. Supply an additional list or record as `values` for explicit sampling on one domain. Dynamic mesh attributes other than captured columns need explicit extraction.

```ebi
let bed = {
  network = EdgeNetwork3D(
    points = [[0pt,0pt,0pt], [2pt,0pt,0pt], [0pt,2pt,0pt]],
    edges = [[1,2], [0,2], [0,1]], triangles = [[0,1,2]],
  ),
  point_fields = { height = [1pt,3pt,5pt] },
  face_fields = { wet = [true] },
}
let hit = Raycast3D(geometry = bed, points = [[3pt,3pt,1pt], [0.5pt,0.5pt,1pt]])
let sites = PointsToVertices3D(geometry = hit, selection = hit.valid)
let buds = MeshToPoints3D(geometry = sites)
let loops = MeshToCurvesInfo3D(geometry = bed, mode = "faces")
{
  ids = buds.ids, heights = buds.fields.height, wet = loops.fields.wet,
  offsets = CurveOfPoint3D(geometry = loops).offsets,
}
```

The first ray misses. The retained vertex has query ID 1 and height 2.5pt. The closed loop has one wet face and control offsets 0, 1 and 2. With a captured input the default ray points along negative Z with a limit of 100pt. A direct mesh or network call requires directions. Direct nearest surface sampling requires `values`.

`GeometryProximity3D` also accepts a captured point cloud in `points` or a list of length vectors in `elements` inside `geometry`. Its only target in this case is the point domain. Red Gate measures the distance between each shoot and the nearest bank root this way. The resulting pigment field changes independently of the wind animation.

`GeometryProximity3D` projects onto the nearest `target` element (`"point"`, `"edge"` or the default `"face"`). Read the matched element from `indices`. Edges follow `MeshTopology3D` order. Only faces have normals and face indices. `SampleNearestSurface3D` also transfers fields from the closest triangle. Both operations support an integer `groups` list per target element and `sample_groups` per query. Both inputs accept an integer broadcast and default independently to group zero. Set `max_distance` to limit the search.

```ebi
let patch = Mesh3D(
  points = [[0pt,0pt,0pt], [1pt,0pt,0pt], [0pt,1pt,0pt]],
  triangles = [[0,1,2]],
)
let buds = SampleNearestSurface3D(
  mesh = patch, points = [[0.25pt,0.25pt,1pt], [0pt,0pt,1pt]],
  groups = [4], sample_groups = [4,9],
  values = {size = [1,3,5], active = [true,true,false]},
)
{sizes = buds.values.size, selection = buds.valid}
```

The example returns sizes 2.5 and 0 with selection flags true and false. A single list in `values` produces a list. A record transfers several columns in one spatial search. All columns use the same `domain`, one of `"point"` (default), `"edge"`, `"corner"` or `"face"`. Edge values first combine at each corner. Scalars, vectors and linear RGBA interpolate with the barycentric weights. A Boolean result is true at or above 0.5. Set `interpolation = "nearest"` for the closest triangle corner in world space. The returned `barycentric` coordinates still describe the actual contact.

`Raycast3D` accepts a single direction or one per origin and either `max_distance` or scalar or per-ray `lengths`. Zero directions and negative per-ray lengths miss. A ray starting on the face can hit at distance zero. Normals follow winding. Both `Raycast3D` and `SampleUvSurface3D` accept the same optional `values` and sampling settings.

`SampleUvSurface3D` reads mesh UVs by default. Supply `source_uvs` per triangle corner for seams or use `uv_domain = "point"` for a vertex override. Supply query coordinates in `uvs`. With `overlap = "first"` the lowest matching face wins. With `"reject"` two interior hits invalidate the query. Shared boundaries remain usable. Captured queries default to reject even in compact mode. Missing UVs on a captured input give misses. For direct input, dense queries default to reject and compact queries default to first.

Each output row carries the original query index in `ids`. Set `keep_misses = true` to preserve input order and length, then use `valid` for selection. Captured inputs and `SampleNearestSurface3D` use this mode by default. Missing indices are −1. Missing fields, positions, normals and weights are zero. A ray miss keeps its supplied distance limit. Other missing distances are zero. Compact results omit misses. These queries operate on explicit world-space triangles. For direct procedural terrain projection use `SampleLandscape3D`.

`PackUvIslands3D` places connected components in square cells, so split shared seams first. `SmoothByAngle3D` separates shading fans at hard edges. Solid mesh queries require a closed, consistently oriented mesh and use single-precision coordinates.

`TextureField3D` samples a scalar pattern at world positions. Remap samples with `MapRange3D` or `FloatCurve3D`. `VectorCurves3D` and `RgbCurves3D` operate per channel. `ColorRamp3D` maps scalar samples to colors. `Blackbody3D` approximates the visible spectrum in peak-normalized RGB with the [Wyman, Sloan and Shirley CIE fit](https://cwyman.org/papers/jcgt13_xyzApprox.pdf#page=5). The 2D functions `white_noise`, `voronoi_noise` and `gabor_noise` work in both CPU expressions and GPU mesh programs.

`MeshShading3D` reads face sets, smooth shading and UV splits. Supply triangle groups for a coplanarity test, or per-corner UVs to detect seams without splitting vertices. `SetFaceSet3D` assigns a group to selected triangles. `MeshBevel3D` cuts vertices or rounds edges on a closed convex mesh. `MeshLine3D`, `MeshCircle3D` and `PointsToVertices3D` produce edge networks. `EdgeNetwork3D` accepts optional triangles and reports loose vertices and edges. Trace the selected edges with `EdgeNetworkToCurves3D` before sweeping or drawing.

`SampleIndex3D` gathers typed list items, including records. Supply `clamp=true` or a matching `fallback` to handle out-of-range indices. `EnableOutput3D` returns an option. `SetMaterialIndex3D` assigns face slots. Use `MaterialIndex3D` to read the slots, then `SplitToInstances3D` with those groups and a palette to draw the materials separately.

`ViewportTransform3D` returns the affine view and centered projection matrices for an explicit camera. `PointerRay3D` takes a pixel position and region size measured from the bottom left. Its screen coordinates use Ebi's centered, Y-down convention. Linear, dial and transform gizmo functions evaluate an explicit drag between two screen positions. These functions have no dependency on a running editor. `RotationToAxisAngle3D` reports the shortest rotation.

## Texture fields and repeatable variation

The native texture operations evaluate a list of three-component coordinates at once. Specify all coordinates as numbers or all as lengths. Length coordinates are measured in points before multiplying by `scale`. Use one scale or one per point. A feature 100 points wide typically uses a scale near 0.01. The list operations run during Ebi scene evaluation. Rendering the resulting analytic instances uses the GPU. These fields do not install a new per-fragment material.

```ebi
let roots = [[0pt, 2pt, 3pt], [8pt, 1pt, 4pt], [1pt, 4pt, 2pt]]
let ids = HashValue3D(values = [14, 88, 17], seed = 901)
let drift = RandomVector3D(ids = ids, min = [-1, -1, 0], max = [1, 1, 0.5])
let soil = VoronoiTexture3D(
  points = roots, scale = 0.018, feature = "smooth_f1",
  detail = 1.5, normalize = true,
)
let wind = GaborTexture3D(
  points = roots, scale = 0.01, direction = drift,
  anisotropy = 0.8, frequency = 1.4,
)
let rate = MapRange3D(values = soil.distances, source = [0, 0.5], target = [0.95, 0.3])
let selected = RandomBool3D(ids = ids, seed = 391, probability = rate)
{ ids = ids, selected = selected, phases = wind.phases, centers = soil.positions }
```

`HashValue3D` returns signed 32-bit values. Set `kind` to `int` (default), `float`, `vector`, `color`, `string`, `rotation` or `matrix`. Vectors have three components. Color accepts Ebi colors or a linear RGBA tuple to retain the exact channel bits. Rotations use XYZW order. A matrix has four columns of four numbers each. Floating-point keys use single-precision bits. Hash collisions are possible. Use unique authored IDs for tracked instances.

`RandomFloat3D`, `RandomInt3D`, `RandomVector3D` and `RandomBool3D` consume signed integer `ids`. Supply a constant or per-row `seed`, `min`, `max` or Boolean `probability`. Vector bounds are three-component vectors. Integer bounds are inclusive and can be reversed. Repeated IDs with equal seeds and bounds give the same result even after culling. [Red Gate](../examples/RedGate.ebi) carries the IDs from `DuplicateElements3D` through the prototype picker to `ray_strand_ids`.

| Operation | Inputs and outputs |
| --- | --- |
| `WhiteNoiseTexture3D` | Independent floating-point samples. The first RGB channel equals `.values`. Default scale 1. |
| `VoronoiTexture3D` | Choose `feature` from `f1`, `f2`, `smooth_f1`, `distance_to_edge`, `n_sphere_radius`. Choose `metric` from `euclidean`, `manhattan`, `chebyshev` or `minkowski`. Outputs include `.distances`, `.positions`, `.w` and `.radii`. Inapplicable columns are empty. |
| `GaborTexture3D` | Set `dimensions = 2` and supply an `angle`, or use 3D with a `direction`. Frequency and anisotropy accept individual fields. Returns `.values`, `.phases` in turns and `.intensities`. For directions at a pole, Ebi uses zero azimuth. |
| `GradientTexture3D` | Modes are `linear`, `quadratic`, `easing`, `diagonal`, `spherical`, `quadratic_sphere` and `radial`. Default scale 1. |
| `MagicTexture3D` | Uniform integer depth from 0 to 10 and a distortion field. |
| `CheckerTexture3D` | Per-point `color1` and `color2` with a three-axis parity mask. |
| `BrickTexture3D` | Two colors and a mortar color, mortar size and smoothness, bias, width and row height. Offset and squash each have a row frequency. Degenerate bricks with negative mortar size use a bounded blend. |

Gradient, magic, checker and brick return `.factors`. They share `.colors` and `.rgb` with white noise and the first three Voronoi features. Display colors are clipped to the sRGB gamut. The three-component linear RGB values preserve signals outside that gamut. Default scale is 5 unless stated otherwise.

White noise and Voronoi accept `dimensions` 1 through 4. Use a scalar or per-row `w` for the single coordinate in 1D or the fourth coordinate in 4D. The point list always sets the row count. Voronoi accepts `detail` through 15 with fractional levels, `roughness`, `lacunarity`, `smoothness`, `randomness`, `exponent` and a uniform `normalize` flag. Singular exponents and degenerate octave frequencies fail explicitly where required. High-dimensional smooth searches cost more than single-cell queries.

## Map fields and shape color

Red Gate evaluates one row per plant at setup. The water supply at the roots controls a growth curve. Its output samples a palette from dry stalks to green leaves. Sun exposure controls the final mix. The GPU reads the resulting tint once per instance. To inspect the numeric fields independently, save the following expression and run `ebi bake colors.ebi --output colors.json`.

```ebi
let water = MapRange3D(
  values = [0.21, 0.34, 0.55], source = [0.2, 0.6], interpolation = "smoothstep",
)
let sap = FloatCurve3D(
  values = water, curve = [[0, 0], [0.42, 0.65], [1, 1]], interpolation = "auto_clamped",
)
let pigments = LinearColorRamp3D(
  values = sap, colors = [Color("#d89252"), Color("#ffde97"), Color("#82c29d")],
  interpolation = "b_spline",
)
let sun = MixColor3D(a = pigments.rgba, b = [1.3, 1.15, 0.88], mode = "multiply", factor = water)
let channels = SeparateColor3D(colors = sun.rgba, space = "hsv")
let linear = CombineColor3D(
  space = "hsv", first = channels.first, second = channels.second, third = channels.third,
)
{ material = linear.rgba, tints = linear.colors }
```

### Ranges and curves

- `MapRange3D(values = ...)` and `VectorMapRange3D(vectors = ...)` accept two bounds in `source` and `target`. Each vector bound has three components. Supply `from_min`, `from_max`, `to_min` and `to_max` for bounds that vary per row. Use one form per interval. Both intervals default to zero through one. A collapsed input interval returns the target start. Either interval may descend.
- The default interpolation is `"linear"`. With `"stepped"`, `steps` defaults to four and may vary per row or vector component. A zero step count returns the target start. Set `clamp = false` to extrapolate. The `"smoothstep"` and `"smootherstep"` modes always clamp.
- `FloatCurve3D` takes a `curve` of ordered numeric pairs. Use `x`, `y` and `z` for `VectorCurves3D`. For `RgbCurves3D` and `LinearRgbCurves3D`, the `combined` curve runs before `red`, `green` and `blue`. Omitted channels use the identity. The HDR operation returns opaque output. The typed operation keeps input alpha.
- Use `interpolation = "auto"`, `"auto_clamped"` or `"vector"` for a sampled Bézier mapping. Set `handles` on scalar curves or append `_handles` to each channel name for one mode per knot. Use at least two knots whose input coordinates remain distinct in single precision. A 257-entry table per channel is reused across all rows. Choose `extend = "horizontal"` to hold end values or `"extrapolated"` to follow the tangents. Scalar curves default to clipping the result to [0, 1] before applying `factor`. Use `clip = false` for unbounded scalar output. Factors can be fields and can extrapolate.
- Without curve options the original typed operations still use direct piecewise linear interpolation, horizontal extension and sRGB for colors. Supplying a factor, clip, extension, combined curve or handle list selects automatic handles by default. Set `interpolation = "linear"` explicitly for direct interpolation. `LinearRgbCurves3D` always works in linear light. It implements standard RGB curves. Custom black and white levels and film-like tone mapping are outside this operation.

### Color fields

Use `.rgba` between operations to keep signed linear RGB and alpha, including values above one. Use `.colors` to produce display-range Ebi colors. Acceptable inputs include a single Color, a numeric RGB or RGBA vector, or a list of the same kind. A single value broadcasts over a column. All columns must have equal length. Raw channels still have to fit Ebi's finite number range.

- `LinearColorRamp3D` accepts nondecreasing `positions` in [0, 1], evenly spaced by default. The `"rgb"` space offers `"linear"`, `"constant"`, `"ease"`, `"cardinal"` and `"b_spline"` interpolation. The two cubic modes clamp their outputs. For `"hsv"` or `"hsl"`, choose a `hue` path of `"near"`, `"far"`, `"cw"` or `"ccw"`. Alpha varies independently. Use `ColorRamp3D` for the earlier premultiplied palette with Oklab as its default.
- `MixColor3D` accepts `a`, `b` and `factor`. It clamps the factor by default. Set `clamp_factor = false` for extrapolation or `clamp_result = true` to limit all output channels. Only `"mix"` blends alpha. Other modes preserve the first alpha before output clamping. Modes include `mix`, `darken`, `multiply`, `burn`, `lighten`, `screen`, `dodge`, `add`, `overlay`, `soft_light`, `linear_light`, `difference`, `exclusion`, `subtract`, `divide`, `hue`, `saturation`, `color` and `value`.
- `SeparateColor3D` returns `first`, `second`, `third` and `alpha`. Pass them directly to `CombineColor3D`. The order follows `space`, one of `"rgb"`, `"hsv"` or `"hsl"`. Hue uses turns. HSL saturation is undefined when the minimum and maximum of unequal channels sum to zero or two. Ebi rejects nonfinite results.
- `LinearGamma3D` raises positive channels to a shared or per-row `gamma` and leaves zero, negative values and alpha intact. The earlier `Gamma3D` applies a nonnegative power in sRGB.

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

Use `CurveToPoints3D` to place instances at regular intervals along one or more evaluated curves.

```ebi
let row = CurveToPoints3D(
  curves = [path.points], count = 32,
  tilts = path.sample_tilts, radii = path.sample_radii,
)
let seeds = StrandInstances3D(profiles = [seed], matrices = row.matrices)
```

Omit the size for one sample per evaluated point. Supply either a positive `count` or a target `length` for even spacing along the polyline. Length mode uses one plus the floor of arc length divided by target length. Use `counts` or `lengths` for a different value per curve. A single sample uses the first point. Open paths include the last point when there are at least two samples. Closed paths omit the duplicated seam. By default, repeating the first point closes a path. Explicit `cyclic` flags preserve every input control, including coincident endpoints.

The result contains flat `points`, `curve_indices`, arc `distances`, normalized `factors`, interpolated `radii` and `tilts`, and unit `tangents` and `normals` where defined. Each unit-scale pose aligns local Z with the tangent and local X with the projected normal. A degenerate frame uses identity orientation. Use `matrices` directly or read Euler `rotations` in the requested `rotation_order` (default ZYX). Radius is a separate field. Supply scalar columns or a record of typed columns in `point_fields` or `curve_fields` to interpolate or repeat them on the output points. For example, `point_fields = {size = sizes, tint = colors}` returns `point_fields.size` and `point_fields.tint` with their respective types. Booleans use a threshold of 0.5 after interpolation. Input point columns follow curve order, including the repeated endpoint of an implicit loop. Attribute transfer is explicit.

### Curve primitives and rounded corners

`CurveLine3D(start = a, end = b)` gives two positions. With `direction` and a signed `length`, it normalizes the direction first. A zero direction leaves the endpoint at the start. `QuadraticBezier3D(start = a, middle = b, end = c, resolution = 16)` samples 16 equal parameter intervals. The middle position controls the curve. Set `passing = true` to put the curve through that position halfway along its parameter.

`Quadrilateral3D` returns four ordered corners. Use `mode = "rectangle"` with width and height, `"parallelogram"` with an additional offset, `"trapezoid"` with top and bottom widths, height and offset, `"kite"` with width and top and bottom heights, or supply `points` for the four positions. Pass `cyclic = true` to operations that close the loop.

`ArcInfo3D` and `CurveCircleInfo3D` return `.points`, `.center`, `.radius`, `.normal` and `.cyclic`. Choose radius and center or provide three positions in `points`. For arcs, use `start` with `sweep` in radius mode or use `offset` in three-point mode. Inversion subtracts a turn. A full sweep remains open with coincident endpoints. Use `connect_center = true` to add a closing point at the center. Three collinear inputs yield an empty circle or a straight arc. A near-collinear arc uses double precision to preserve the requested ends. `resolution` counts positions before adding the center. For the older `segments` convention, an open arc returns one extra endpoint. `Arc3D` and `CurveCircle3D` return only the point list and repeat the seam on closed curves.

`StarCurveInfo3D` returns distinct controls, an `outer_points` mask and a cyclic flag. The twist affects only the inner points. `StarCurve3D` repeats the first tip to close the list. `Spiral3D` takes `start_radius`, `end_radius`, `height`, `resolution` per rotation, fractional `rotations` and `reverse`. Positive rotations wind clockwise viewed from above by default. The interval count is the truncated product of resolution and rotations with at least one interval. Nonpositive rotations give an empty list. The older `radius`, `turns`, `segments` form uses total intervals and the opposite winding. [Red Gate](../examples/RedGate.ebi) takes every eighth point of a 21-step spiral to place grain tips.

`BezierSegment3D` returns an editable `Spline3D` with aligned handles. Supply absolute handle positions or use `mode = "offset"` with vectors relative to the respective endpoints. Radius, tilt and typed control fields pass through subsequent spline operations. A spline can now use more than 96 intervals per span within the total limit of 16,384 evaluated points.

```ebi
let star = StarCurveInfo3D(points = 5, inner_radius = 8pt, outer_radius = 14pt, twist = 7deg)
let rounded = FilletCurves3D(
  curves = [star.points], cyclic = star.cyclic, selection = star.outer_points,
  radius = 2pt, limit_radius = true, resolution = 5,
  point_fields = { tip = star.outer_points }, curve_fields = { species = [3] },
)
let stem = BezierSegment3D(
  start = [0pt, 0pt, 0pt], end = [1pt, 4pt, 20pt], mode = "offset",
  start_handle = [0pt, 0pt, 12pt], end_handle = [-2pt, -4pt, -2pt],
  radii = [1pt, 0.1pt], point_fields = { growth = [0, 1] },
)
let crown = ReverseSpline3D(spline = stem)
{
  tips = rounded.point_fields.tip, corners = rounded.point_indices,
  species = rounded.curve_fields.species, heights = crown.sample_fields.growth,
  base = crown.controls, radii = crown.radii,
}
```

`FilletCurves3D` accepts polylines with optional cyclic flags. Supply one radius, selection or polyline count for the group, per curve or per point. Use `mode = "bezier"` for cubic corners or `"poly"` for circular subdivisions. With `limit_radius = true`, neighboring corners share the available span in proportion to their requested trims. New controls inherit their source fields. The result includes grouped controls, flattened positions, handles and types, `.point_indices`, both sets of fields and an editable spline for each row in `.splines`. A corner meeting a coincident or nearly collinear neighbor can remain aligned where Blender records a free handle. Subsequent edits can differ. The single-list `FilletCurve3D` preserves its half-edge radius limit.

### Editing and sampling a group of curves

[Foxtail](../examples/Foxtail.ebi) trims a NURBS stem, blurs the sampled pigment and evaluates 161 candidate sites. A Boolean field leaves the collar bare. A vector field independently varies seed width, depth and length. `PickStrandInstances3D` shares two prototype groups across the 140 selected sites.

```ebi
let clipped = TrimCurves3D(
  curves = [path.points], radii = path.sample_radii, tilts = path.sample_tilts,
  starts = [0.05], ends = [0.98],
)
let sites = SampleCurves3D(
  curves = clipped.curves, cyclic = clipped.cyclic,
  radii = clipped.radii, tilts = clipped.tilts,
  factors = [0.04, 0.21, 0.29, 0.52, 0.67, 0.88],
)
```

Use either `factors` or `distances`. Without `curve_indices`, the lookup spans the combined arc length of all input curves, excluding the gaps between them. At a boundary the next nonzero segment wins. The final endpoint belongs to the last curve. With one index per query, each value is local to its chosen curve. Values clamp to the interval. With a single curve every index selects it. Otherwise out-of-range indices return `valid = false` for that row, with zero values and an identity transform. The returned factors and distances are local to the sampled curve. Queries retain their input order.

Each operation below takes `curves` and optional `cyclic`, `selection`, `radii`, `tilts`, `point_fields` and `curve_fields`. Selection has one Boolean per input curve. Unselected curves keep their controls. Results contain the same fields except selection. Pass `cyclic` on to the next operation because output loops store the seam point once. Each point field covers the concatenated controls and interpolates along each edge. Each curve column keeps one value per curve.

- `ResampleCurves3D` uses the same count and length inputs as `CurveToPoints3D`. In length mode it keeps at least two samples by default. Set `keep_last_segment = false` to allow a short curve to collapse to its first point.
- `TrimCurves3D` takes per-curve `starts` and `ends` as factors, or `start_distances` and `end_distances` as lengths. Missing bounds default to the full extent. A decreasing interval crosses a loop seam or produces a single point on an open path. A full turn opens the loop and includes both endpoints.
- `SubdivideCurves3D` accepts a uniform `cuts` or one `edge_cuts` entry per point. Each point controls its outgoing edge. The last entry of an open curve is unused.
- `ReverseCurves3D` reverses controls and point columns within each selected row. Use `ReverseSpline3D(spline = path)` for a single editable spline. It swaps incoming and outgoing Bézier handles and their types, reverses control attributes and reflects custom knot intervals. Its optional `selection` is a single Boolean.

#### Editing one spline

`Spline3D` and `SetSpline3D` accept `point_fields` as either a list of scalar columns or a record of named columns. Each column holds one value per control. Named fields accept numbers, two- to four-component unitless vectors, colors and Booleans. `sample_fields` exposes the same names and types at the evaluated positions. Cyclic evaluated rows repeat the first sample at the end. Masked edits must preserve names, types and column counts. Replace all columns in one unmasked edit or pass `point_fields = []` to clear them.

```ebi
let path = Spline3D(
  kind = "catmull_rom", controls = [[0pt, 0pt, 0pt], [5pt, 0pt, 2pt], [9pt, 2pt, 4pt]],
  point_fields = {
    tint = [Color("#786737"), Color("#e7b353"), Color("#f2da83")],
    growth = [[1, 1, 0.8], [1.2, 1, 1], [0.7, 0.8, 1.1]],
    active = [false, true, true],
  },
)
let row = ResampleSpline3D(spline = path, count = 12)
let planted = PickInstances3D(
  prototypes = [Cube(size = 0.3pt)], indices = range(12), points = row.points,
  scales = row.sample_fields.growth, colors = row.sample_fields.tint,
  selection = row.sample_fields.active,
)
```

Color fields interpolate in linear light. Catmull–Rom resampling keeps overshoot until the final color conversion. Public colors stay in [0, 1]. Use a four-component numeric field to carry out-of-range components across multiple edits. Boolean values become true at 0.5 and above at each evaluation stage. Unchanged control rows preserve their original values. When reading a saved spline containing named fields, declare its concrete record type. The default `read<Spline3D>` schema covers positional scalar columns.

```ebi
let finer = SubdivideSpline3D(spline = path, cuts = 2)
let middle = TrimSpline3D(spline = finer, start = 0.15, end = 0.85)
let samples = ResampleSpline3D(spline = middle, count = 32)
```

Each operation returns an editable spline, accepts a single Boolean `selection` and carries the point fields through the edit. The grouped operations above take evaluated polylines. Resolution affects any length lookup on a curved span.

- `SubdivideSpline3D` splits cubic Bézier handles. Pass either uniform `cuts` or `edge_cuts` with one value per control. Inserting controls can change the shape of Catmull–Rom and NURBS curves. Inserting controls into a custom knot vector resets the knot mode to normal.
- `TrimSpline3D` takes factors `start` and `end` or lengths `start_distance` and `end_distance`. The result is open. Bézier cuts retain control handles. Trimming a NURBS produces a poly spline from evaluated samples.
- `ResampleSpline3D` returns a poly spline. Pass `count` or `length` for equal arc spacing, or omit both to keep evaluated points. The length mode supports `keep_last_segment` as above.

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

The result contains `curves`, `radii` and an opaque `color`. Positions and radii are Ebi lengths. Set `radius`, `shape`, `factor_min`, `factor_max`, `replace_radius` or `selection` independently to a constant, a list per curve or a list per control point in concatenated curve order. The optional `radii` input is the existing profile, one length per curve or control. By default, selected controls multiply that profile by the taper factor. To start from `radius` instead, set `replace_radius = true`. Without `radii`, replacement is required and enabled by default. Unselected controls keep the existing profile or the unscaled `radius` (default `0.01pt`).

For a seed head or side branch, pass the parent polyline as `wind_guide` and one normalized arc position per child curve as `wind_factors`. Supply both or neither. Use the same guide and factors that positioned the child roots. These controls do not move the roots into place. The resulting profile carries `wind_offsets` as lengths. The renderer interpolates the parent controls’ wind displacement at each attachment, then bends each child relative to its moving root. The stalk and attached branches must share the same placement. This transfers translation from one parent without rotating the branch.

The shape uses distance along each curve. A shape of 0.5 tapers linearly, negative shapes reverse the taper and zero holds the maximum factor. The allowed shape range is −1 to 1. `factor_min` and `factor_max` remap the multiplier and default to 0 and 1.

`ray_wind` bends strands with increasing displacement towards the tips and keeps roots fixed. The scene accepts up to 16,384 controls across all profiles. A single control with positive radius gives a sphere. Segments with two zero radii contribute no surface. A bend is a rounded join between straight segments. Resample curved guides before profiling for a smoother silhouette.

### Instancing strand profiles

For a repeated clump, define all its profiles once. Supply a placement per root with optional uniform or XYZ scales, rotations, normal alignment and opaque color multipliers. Local Z aligns to each normal after the local rotation. [Seed heads](../examples/SeedHeads.ebi) uses a shared clump alongside two individually shaped heads.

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

Each prototype has one local acceleration tree. A single world-space tree indexes placements across all strand batches. Wind bends the prototype in local space before placement. The scene budget counts up to 16,384 source controls across all direct and instanced profiles and separately up to 16,384 placements. Overlapping clumps may require multiple tree visits per ray. For a few overlapping strands, direct `ray_strands` can trace faster.

### Clumping existing strands

`CreateGuideIndexMap3D` selects guides from a list of nonempty centerlines. Use `guide_selection` for eligible roots, integer `groups` to prevent cross-group attraction and `guide_distance` for minimum spacing within each group. Each group needs an eligible guide. The deterministic spacing pass accepts roots in input order. A nearest-neighbor search assigns other roots. The result contains `selection`, the selected `guides` and one original curve index per input curve in `indices`.

```ebi
let paths = HairCurves3D(
  roots = [[0pt, 0pt, 0pt]], count = 27, segments = 6,
  length = 38pt, clump_radius = 5pt, seed = 373,
)
let map = CreateGuideIndexMap3D(curves = paths, guide_distance = 2.2pt)
let clumped = ClumpHairCurves3D(
  curves = paths, guide_indices = map.indices,
  factor = 0.52, shape = 0.32, tip_spread = 1.5pt,
  preserve_length = true, seed = 19,
)
```

`ClumpHairCurves3D` samples the guide by normalized arc length and transports each strand's root offset along it. `factor` ranges from 0 to 1 and `shape` from −1 to 1. `distance_threshold` and `distance_falloff` control the reach from each guide root. `clump_offset` shifts a whole group and `tip_spread` varies individual strands. The seed uses Ebi's random sequence. Set `preserve_length` to restore the original segment lengths from root to tip. The output retains the input curve and point counts.

Supply either explicit `guide_indices` or the same selection arguments as the map operation. [Red Gate](../examples/RedGate.ebi) uses the latter for the two mature reed profiles. The tuft receives a small seeded frizz followed by smoothing. The taller shoots use redistributed controls, a small random rotation and a radius derived from each guide's length.

### Shape and measure hair guides

Pass evaluated polylines in root-to-tip order. Each position is a vector of three lengths. These operations work on controls and do not evaluate Bézier handles or NURBS weights. A field can be constant, one value per curve or a flat list in control order. Set `cyclic` once or per curve where supported. Rotate and roll require open guides.

```ebi
let stem = [[0pt, 0pt, 0pt], [1pt, 0pt, 5pt], [2pt, 0pt, 8pt], [4pt, 2pt, 11pt]]
let stalks = RedistributeCurvePoints3D(curves = [stem], feature_awareness = true)
let readout = CurvesInfo3D(curves = stalks)
let comb = StraightenHairCurves3D(curves = stalks, target = "tip", amount = 0.2)
let curled = RollHairCurves3D(
  curves = comb, roll_length = 4pt, roll_radius = 1.2pt, subdivision = 0,
)
let stems = RotateHairCurves3D(curves = curled, axis = [0, 0, 1], angle = 17deg)
let gust = DisplaceHairCurves3D(
  curves = stems, displace_vector = [2pt, 0pt, 0pt], factor = readout.factors,
)
let hair = FrizzHairCurves3D(curves = gust, distance = 0.12pt, seed = 97)
let smooth = SmoothHairCurves3D(curves = hair.curves, iterations = 2, lock_tips = true)
let fixed = RestoreCurveSegmentLength3D(
  curves = smooth, reference_positions = stem, pin_at_parameter = 0,
)
{ curves = fixed, lengths = CurvesInfo3D(curves = fixed).lengths, offsets = hair.offsets }
```

- `CurvesInfo3D` returns the total `length`, per-spline `lengths`, `counts`, `cyclic`, `curve_distances` and `curve_factors`. The flat control fields are `distances`, `factors`, `indices`, `curve_indices`, `tangents`, `normals` and `endpoints`. Use signed `start_size` and `end_size` per curve to change the endpoint mask.
- `RedistributeCurvePoints3D` keeps the control count. Set `feature_awareness` to favor bends. `RestoreCurveSegmentLength3D` reads flat `reference_positions` or `rest_positions`. Supply `selection`, `factor` and `pin_at_parameter` to control the correction.
- `StraightenHairCurves3D` defaults to the Blender 5.3 asset's root target. At full strength and zero shape this can collapse a guide. Use `target = "tip", preserve_length = false` for a line between the original endpoints. Restoring the original segment lengths can move the tip beyond the endpoint. Both straightening and smoothing support `amount`, `shape` and `preserve_length`. Smoothing also accepts `iterations`, `weight` and `lock_tips`.
- `DisplaceHairCurves3D` applies a vector field and an optional offset along explicit `surface_normals` using `surface_normal_distance`. Supply the three basis vectors and translation as four columns in `object_space`. Displacement uses only the basis vectors.
- `FrizzHairCurves3D` accepts `distance`, `seed` and optional integer `ids` per control. Use `cumulative_offset` for successive bends and `preserve_length` to restore spacing. Read `offsets` after restoration or pass `curves` to the next operation.
- `RotateHairCurves3D` accepts `axis` or `axes`, `angle`, `random_offset` and `lock_ends`. Set `random_offset = 0deg` for an exact angle. The default is 20 degrees. `RollHairCurves3D` accepts `roll_direction` or `roll_directions`, `roll_length`, `roll_radius`, `roll_depth`, `roll_taper`, `retain_overall_shape`, `variation_level`, `random_orientation` and `preserve_length`. Set `random_orientation = 0` to disable random roll orientation. Each subdivision level doubles segment count up to six levels, subject to the native geometry budget. For either operation supply one stable integer ID per curve in `ids` to preserve random variation after reordering.

The Blender 5.3 polyline comparisons include an unresolved precision difference for one tight roll. The largest coordinate difference there was 0.000184 pt. Input fields are explicit in Ebi. The operations do not infer scene objects or attached surfaces.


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

The first output strand has three controls. Its midpoint is `[1pt, 1pt, 3pt]`. The second strand has two controls. Each column in `curve_fields` maps one value per guide to one value per new strand. Each column in `point_fields` maps flattened guide controls to flattened output controls. Attributes use the same interpolation as positions. `closest_index` and `closest_weight` identify each strand’s strongest contributor and normalized weight. Use `InterpolateCurves3D` for positions alone.

Guide weights vary inversely with root distance. When more guides exist than the requested `neighbors` (default 4), the next closest guide sets the distance where influence falls to zero. Integer `guide_groups` and `point_groups` isolate neighborhoods. Each supplied `guide_up` or `point_up` vector must be nonzero. Matching control counts throughout a group give direct control-by-control blends. Otherwise Ebi rounds the weighted control count and resamples each guide by arc length. Repeated positions take the last control at that distance.

Missing groups and neighborhoods with all weights zero produce a single point at the requested root. An empty guide input produces no curves. In a mixed-count group, a one-point guide contributes its absolute position to every sample, including the root. This follows Blender 5.3 and can move a strand away from its attachment. Use two coincident controls for a guide that should contribute zero displacement.

`CurveTopology3D` returns flattened parent indices, offsets, starts, counts, and neighboring point indices. Use `geometry` to query captured curves and their cyclic flags, or supply `curves` and optional `cyclic` flags directly. A scalar flag applies to every curve. Captured weight rankings use single precision. Explicit curves retain exact fractional rankings. A scalar index can be repeated across several ranks or offsets. The following queries take optional zero-based `indices` and default to the full input domain.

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

Finite grids store origin, positive sample spacing, XYZ size, values, an active mask and a background value. X varies fastest. Generated inactive voxels normally hold the background value. Imported distance fields may carry distinct inactive interior samples. `StoreNamedGrid3D` and `GetNamedGrid3D` manage collections of scalar grids. Boolean operations require equal transforms and dimensions. SDF values are negative inside. To extract a solid use `VolumeToMesh3D(volume = field, threshold = 0, inside_below = true)` and leave an outside margin around it. Density fields use the opposite convention.

### Place a volume with a matrix

Use `SetGridTransform3D` to change where an existing field sits without resampling. As in [Blender’s Grid Info](https://docs.blender.org/manual/en/5.2/modeling/geometry_nodes/volume/read/grid_info.html), the transform takes integer voxel indices to sample centers. Ebi represents an affine transform with four columns. The first three give the displacements for one step along X, Y and Z in points. The last gives the location of voxel zero. Pass the whole matrix to replace the transform, or edit the `origin`, `spacing` and `basis` components individually.

```ebi
let bed = FieldToGrid3D(
  origin = [0pt, 0pt, 0pt], spacing = 1pt, size = [2, 2, 2],
  values = [0, 1, 2, 3, 4, 5, 6, 7],
)
let tilted = SetGridTransform3D(
  volume = bed,
  transform = [[0, 2, 0, 0], [-1, 0, 0, 0], [0.5, 0, 1, 0], [10, 4, 2, 1]],
)
let info = GridInfo3D(volume = tilted)
let probe = SampleGrid3D(volume = tilted, points = [[9.5pt, 6pt, 3pt]])
{ sample = probe, matrix = info.transform, exterior = info.background }
```

The query lands on voxel [1, 1, 1], returning [7]. `GridInfo3D` also returns the three physical step lengths as `voxel_size` and the dimensionless columns as `basis`. A new grid can take an optional `basis` directly. Multiply each column by the positive `spacing` length to get the corresponding displacement. Omitting the basis gives the identity. Supplying a full matrix sets `spacing` to 1pt. Singular or projective transforms fail.

`RasterizePoints3D`, point and mesh distance fields, clipping and world-space queries use the same transform. Gradients use its inverse transpose. Velocities are world vectors, so advection maps each displacement back to grid space. The Laplacian includes mixed derivatives under shear. Reflection also reverses surface-net winding. Local stencil operations such as erosion still use index neighborhoods.

### Fields on voxels

Supply `origin`, `size` and `spacing` for a new lattice, or pass `volume` to reuse another grid’s transform, resolution and active voxels. `FieldToGrid3D` returns a single grid for `values`, or one grid per named member of `fields`. Fields may be computed together as in [Blender’s Field to Grid](https://docs.blender.org/manual/en/latest/modeling/geometry_nodes/volume/operations/field_to_grid.html). Mix immediate columns and individual functions in a record when some data already exists.

```ebi
type V = List<Number, 3>
fn plume(c: { voxel: V, tile: Bool }): { load: Number, flow: V, live: Bool } {
  let z = c.tile ? 0 : c.voxel[2]
  return { load = z, flow = [1, 0, z], live = z > 0 }
}
let base = FieldToGrid3D(origin = [0pt, 0pt, 0pt], spacing = 2pt, size = [2, 2, 2])
let layers = FieldToGrid3D(volume = base, fields = plume)
let sites = GridToPointsInfo3D(volume = layers.live)
let middle = SampleGrid3D(volume = layers.flow, points = [[1pt, 1pt, 1pt]])
{ values = sites.values, order = sites.indices, velocity = middle }
```

The velocity sample is `[[1, 0, 1/2]]`. The point values alternate between false and true. The eight flat indices are `[0, 4, 2, 6, 1, 5, 3, 7]`. The following rules explain the two orders.

- **Grid storage** uses X first. `index` is the flat Ebi storage index, `voxel` the zero-based XYZ triple and `position` the sample center in lengths. The first center is `origin`. Use `voxel` for Blender’s Input Voxel Index. Its generic Index gave zero throughout the Blender 5.3 voxel comparisons.
- **Point output** follows OpenVDB leaf traversal, with Z varying fastest within each leaf. `GridToPointsInfo3D` includes every selected active voxel, including zero and false. Read `points`, `values`, `voxels` and `indices` together. Each dense voxel has `tiles = false` and `extents = 1`. The existing `GridToPoints3D` returns only centers above a scalar threshold in flat storage order.
- **Types** include numbers, Booleans, unitless XYZ vectors and length XYZ vectors. A Color field supplies linear RGB without alpha. `SampleGridIndex3D` preserves the item type and returns activity. `SampleGrid3D` interpolates vectors component by component. Boolean samples always use the nearest voxel.
- **Row inputs** also include `value` from the source volume, `active`, `tile` and `extent`. Use `indices`, `voxels`, `positions`, `values`, `activity`, `tiles` and `extents` for whole columns. Both forms accept `origin`, `spacing`, `basis`, `size`, `domain` and `count`. Selections on `FieldToGrid3D` can shrink the active region. Row callbacks skip inactive and excluded samples. Whole columns still have one value per storage slot.
- **Background** comes from an additional row when a row function generates a grid on an existing topology. That row has `active = false`, `tile = true`, `extent = 0`, `index = 0`, the source background as its value, and −2147483648 on all voxel axes. Its position is the transform of [−0.5, −0.5, −0.5]. Guard expressions that are undefined there. For explicit samples, pass `{samples = column, background = value}` to set an exterior value. Plain lists and new-lattice row functions default to a neutral background.
- **Limits** include finite affine transforms, integer sizes of at least two along every axis and dense storage. Sparse OpenVDB tiles, nonlinear transforms and arbitrary grid data types are outside this representation.

`DeactivateVoxels3D` accepts an active-row predicate. `GridTopologyBoolean3D` combines the masks of two aligned grids, keeping the first grid’s value type. `GridCurl3D` and `GridDivergence3D` accept a unitless vector grid, a dense column or a voxel function as `vectors`. Derivative and transport functions can read neighboring cells, so their vector callbacks run over the lattice.

For sampled inputs, `quantize(value, step)` rounds to the nearest multiple of a positive step with the same unit. Exact ties round away from zero. This bounds denominator growth before later arithmetic. For example, use `quantize(speed, 1pt / 65536)` for a length or `quantize(load, 1 / 65536)` for a scalar.

### Deposition, distribution and transport

Pass `geometry` instead of `points` to `RasterizePoints3D` or `SampleGrid3D` to use the current positions of a captured component. The optional `domain` chooses vertices, edges, faces, corners, controls, splines or instance origins using the same names as `Position3D`. Unsupported domains fail. Per-element input columns must follow the selected domain order.

`DistributeInVolume3D(volume = grid, density = 1, seed = 0)` returns length vectors. In random mode a voxel’s expected population is its nonnegative value times the product of its three step lengths in points times the density. The product follows the observed Blender scatter counts even on a sheared lattice, where it exceeds the geometric volume. The random sequence follows the grid’s active voxels in tree order, with Z fastest inside each leaf. For reproducibility keep the active mask, origin, transform and grid bounds fixed. The representation is one finite scalar grid. Sparse tiles and arbitrary imported index offsets can change ordering relative to an external sparse grid.

Use `mode = "grid"` or supply `spacing` or `threshold` to place points at regular intervals. The three absolute spacing components default to 0.3pt each. The lattice starts at the grid origin and follows the three grid axes. A site on a voxel boundary belongs to the higher index. Active voxels with values at least `threshold` (default 0.1) contribute. If any absolute spacing is below 0.0001 voxel widths, Ebi emits no sites, including mixed-sign spacing. This guard differs from Blender for some mixed signs. The result is limited to 16,384 sites. The original `count` and optional `seed` combination uses weighted voxel jitter.

Red Gate uses smaller vertical steps and a tilted basis to follow the canyon floor. It rasterizes an editable curve into a silt density grid, distributes a fixed set of airborne sites, samples the local density for wind speed and rasterizes their velocities. Its voxel functions taper the density with height and add a rolling eddy to the particle velocities. Both grids are prepared once. The animation advects the density through this fixed velocity field.

`RasterizePoints3D` deposits samples onto voxel centers. Supply a common scalar `values` (default 1) or one per point. The `kernel` can be `"constant"`, `"linear"` (default), `"quadratic"` or `"cubic"`. It sums weighted contributions and drops weights outside the lattice. With `vectors` (unitless triples), `velocities` (length triples per second) or both, the result contains `.volume` and the corresponding accumulated channels. A dense cluster can therefore produce a larger velocity.

```ebi
let particles = RasterizePoints3D(
  points = [[2pt, 2pt, 2pt], [3pt, 2pt, 2pt]], values = [1, 0.5],
  origin = [0pt, 0pt, 0pt], size = [7, 5, 5], spacing = 1pt, kernel = "cubic",
)
let cloud = AdvectGrid3D(
  volume = VoxelizeGrid3D(volume = particles), velocity = [1pt, 0pt, 0pt],
  duration = 1s, scheme = "bfecc",
)
let sample = SampleGrid3D(volume = cloud, points = [[3pt, 2pt, 2pt]])
let solve = GridSolvePoisson3D(volume = cloud, boundary = "fixed")
{ center = sample, converged = solve.success, residual = solve.relative_error }
```

Here the center sample is 1/3. `SampleGrid3D` and `AdvectGrid3D` take `interpolation` set to `"nearest"`, `"linear"` (default), `"quadratic"` or `"cubic"` and an optional exterior `background`. The two higher orders use smoothing B-splines. Halfway ties go up for nearest sampling and down for constant deposition.

`AdvectGrid3D` accepts uniform `velocity`, a `velocities` field or their sum. Pass a length-vector grid, a list or a voxel function for the local field. Supplying the grid itself checks origin, physical axis displacements and dimensions against the transported scalar grid. The uniform component extends outside the grid. The local component interpolates linearly against zero outside. Transport keeps the output mask fixed. Activate the travel region first with `VoxelizeGrid3D`. Choose `scheme` from `"semi_lagrangian"` (default), `"midpoint"`, `"rk3"`, `"rk4"`, `"maccormack"` or `"bfecc"`. The latter two correct a round trip. The `limiter` can clamp to the source neighborhood, revert to the first pass or allow overshoot using `"clamp"` (default), `"revert"` or `"none"`. These schemes can lose mass.

`GridSolvePoisson3D` solves Δu = f on active voxels. Read `.solution`, `.success`, `.iterations`, `.absolute_error` and `.relative_error`. The maximum residual uses the spacing-squared scaled system. Defaults are `max_iterations = 100`, `error_threshold = 0.001`, `threshold_mode = "relative"` (also `"absolute"`) and `boundary = "fixed"`. Choose `"gradient"` for the outward projection of `boundary_gradient` or `"mixed"` for interpolation from `boundary_value` at `boundary_factor = 0` to gradient at 1. All three controls default to zero. For varying inputs, provide `boundary_indices` with one signed XYZ index per distinct exterior neighbor and aligned lists. Check success before using the solution, especially with an incompatible pure gradient load. For sheared axes the solver includes edge neighbors for mixed derivatives. Supply fixed exterior values on those neighbors too. Nonzero gradient factors require orthogonal axes. Blender’s diagnostic grids are unavailable.

`PointsToSdfGrid3D` and `PointsToVolume3D` require `origin`, `spacing`, `size`, a nonempty list of up to 16,384 `points` and `radius`. Alternatively, provide captured `geometry` with `radii` or an explicit `radius` override. Use one length for all particles or one per point, for example `radius = samples.radii` with `points = samples.points`. Negative radii clamp to zero. Each grid dimension must be at least two.

- `PointsToSdfGrid3D` takes the minimum of `distance to center − radius` over all spheres. A zero radius gives distance to a point. Inside overlapping spheres the result can differ from the exact distance to the outer surface.
- `PointsToVolume3D` adds `max(0, 1 − (distance / radius)²)³` over positive radii. Overlapping particles can produce densities above one.

`VoxelIndex3D` converts flat indices to XYZ triples. `SampleGridIndex3D` gathers sample values and activity flags at those coordinates. Out-of-bounds samples return the background and a false flag.

Read a single OpenVDB grid with `read<FieldToGrid3D>("density.vdb")` or a named collection with `read<VolumeGrids3D>("fields.vdb")`. The reader supports float, double, signed 32-bit integer, Boolean and mask grids with invertible affine index transforms. External affine files use the length of the X step as the spacing unless an Ebi spacing tag is present. The basis retains rotation, nonuniform scale, shear and reflection. Imported data expands into a finite scalar lattice, using the active bounds unless Ebi extent metadata is present. Use trusted, small archives. The OpenVDB library decodes the sparse trees before Ebi checks the dense sample count. Baking either form with `ebi bake fields.ebi --output fields.vdb` writes double-precision grids. The single-grid form uses the name `density`. The collection form preserves unique names.

`PruneGrid3D` compresses consecutive values sharing the same active state. The default zero tolerance is lossless. A positive tolerance bounds each sample’s absolute difference from its run’s first value. Call `ExpandGrid3D` before editing or sampling. Noisy grids can grow in storage. For signed distances, `FilterGrid3D` supports `"mean_curvature"` for general smoothing and `"fillet"` for concave corners. Both use finite differences on the interior, leave the border fixed and accept `amount` from 0 to 1. Repeated steps can change the magnitude of the distance gradient.

`SimulatePoints3D` advances a bounded time interval with optional distance constraints, inverse masses, per-point accelerations, drag and floor collision. Pin vertices with zero inverse mass. Carry output points and velocities into the next call. Velocity, acceleration and displacement use length components, interpreted per second, per second squared, and in world units respectively.

Use `forces` for fixed per-point accelerations. Use `effectors` for a list of `Effector3D` wind, radial and vortex fields evaluated at the moving positions. Inspect the net acceleration with `SampleEffectors3D`. A positive effector radius limits its reach. Set `collider` to a closed mesh for swept contact. A positive particle radius sweeps a sphere. The solver resolves one mesh hit per particle per substep, so increase substeps for repeated impacts.

## Limits and comparison

Explicit meshes have a ceiling of 16,384 vertices and 16,384 triangles. An instance batch allows 16,384 transforms. Dense grids allow 262,144 samples. Evaluation work, generated values and GPU storage have independent budgets. These are upper bounds. Ray tracing accepts solid or textured meshes and generated geometry with final positions. Custom vertex and fragment programs require raster rendering.

The [operation inventory](geometry-nodes.csv) tracks the [Blender Geometry Nodes manual](https://docs.blender.org/manual/en/latest/modeling/geometry_nodes/index.html) by documentation path. It includes overview pages. A partial entry identifies a related Ebi capability with a narrower scope. Open entries have no mapped equivalent. Reference entries describe the manual itself. The [node inventory](geometry-node-types.csv) combines the local source inventory at revision `fea4184c17f0` with a runtime enumeration in Blender 5.3.1. The latter instantiated Geometry, Function, Shader and structural nodes in a GeometryNodeTree. Of the 368 identifiers inspected, 359 have partial mappings and 9 are open. The inventory does not verify socket semantics or graph equivalence. Ebi scripts cannot load Blender node trees. Major differences include eager list evaluation, triangle-based mesh topology, finite scalar grids, explicit simulation state, and the absence of Blender's interactive tool context.
