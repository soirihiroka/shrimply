# Voxel scenes

```ebi-demo-open
let ground = VoxelMaterial(color=Color("#446b55"))
let house = VoxelMaterial(color=Color("#e5a389"))
let tower = VoxelMaterial(color=Color("#7aabda"))
let world = VoxelGrid(size=[24,16,24])
    .fill(min=[1,0,1], max=[23,2,23], material=ground)
    .fill(min=[4,2,5], max=[12,8,14], material=house)
    .fill(min=[14,2,11], max=[19,13,17], material=tower)
mut yaw = 0deg
let scene = VoxelScene(volume=world, yaw=yaw)
<Animation>{scene}{animate(yaw, to=360deg, duration=5s, ease="linear")}</Animation>
```

Change a block's bounds or material. The camera makes a full turn so you can see the result from all sides.

## Constructing blocks

Use `VoxelGrid(size=[x,y,z])` to create a volume, then `fill` to place blocks. Each edit returns a new grid.

Coordinates use voxel cells. Bounds are minimum-inclusive and maximum-exclusive.
The axes are +X right, +Y up, and +Z toward the front camera. `fill`, `set`,
`erase`, and `get` validate coordinates. Cells accept a `Color` directly or
a shared `VoxelMaterial`. Partial transparency is unsupported; textures may
contain opaque or fully transparent cutout texels.

## Three-dimensional layout

`VoxelBox` is a layout container, not a rendered cuboid. `VoxelPart` places a
voxel grid inside it. Children can flow along any of the three axes. Containers
support intrinsic sizing, definite cell sizes, parent-relative percentages,
gaps, symmetric per-axis padding, cross-axis alignment, and space distribution.
This layout is independent of camera orientation and output pixel dimensions.

```ebi-demo
fn solid(size: List<Number, 3>, color: Color): VoxelGrid {
    return VoxelGrid(size=size).fill(min=[0,0,0], max=[100%,100%,100%], material=color)
}
let house = solid([14,8,12], Color("orange3"))
let farm = solid([16,2,16], Color("green3"))
let tower = solid([8,20,8], Color("blue3"))
let layout = <VoxelBox
    size={[80,40,60]} flow="x" gap={4} padding={[2,1,2]}
    justify="between" align={["start","start","center"]}
>
    <VoxelPart volume={house}/>
    <VoxelBox flow="z" gap={3}>
        <VoxelPart volume={farm}/>
        <VoxelPart volume={tower}/>
    </VoxelBox>
</VoxelBox>
let scene = VoxelScene(layout=layout)
<Animation>{scene}</Animation>
```

`size` has three components, each a cell count, percentage, or `"auto"`.
Animated sizes, gaps, and padding are floored to whole cells at each sampled
frame. Grid dimensions and cell indices themselves remain strictly integral.
Percentages use the parent's inner extent after padding. An automatic parent
cannot derive its size from a child that needs that same parent's percentage
size: give that axis a definite size. Layout overflow is an error.

`justify` supports `"start"`, `"center"`, `"end"`, `"between"`,
`"around"`, and `"evenly"`. `align` gives independent X/Y/Z alignment;
flow-axis placement comes from `justify`. Padding is either one cell count or
three symmetric per-axis counts.

Absolute children do not consume flow space. Their `at` coordinates reference
the parent, while `anchor` references the child. The final origin is floored
once to the voxel lattice. The child must fit completely inside the container.
Numeric and percentage anchors and offsets retain their exact fractional
values until that final snap, including alignment and space distribution.

```ebi
<VoxelPart volume={house} position_mode="absolute"
    at={[50%,0%,50%]} anchor={[50%,0%,50%]} offset={[0,4,0]}/>
```

Layout configuration accepts signals. Camera-only animation preserves the
resolved voxel data; changing layout recomputes placement. `VoxelScene` accepts
exactly one of `volume` and `layout`. Use its camera properties rather than
2D position, rotation, or scale.

Placement is planned before rendering. Native layout scenes retain a shared asset
plus an integer origin for each instance; they do not flatten or copy all cells.
A bounded spatial index resolves overlaps in authored order, and cutout holes
continue to the next instance. Camera and lighting changes retain the same scene
source. Placement changes update metadata and changed page-table entries while
reusing uploaded asset bricks. Cache entries do not retain revision history.

Explicit grid composition with `grid.place_many(...)` produces a new immutable
grid when callers need voxel edits on the combined result. This is distinct from
`Instances(...)`, which retains reusable assets for rendering.

## Geometry and framing assertions

Assertions are pure and fail with a source location, layout paths, offending
cell or projected corner, and a suggested repair.

```ebi
let house_part = <VoxelPart volume={house}/>
let tree_part = <VoxelPart volume={tree} absolute at={[40,0,0]}/>
let world = <VoxelBox size={[80,40,60]}>{house_part}{tree_part}</VoxelBox>
world.assert_disjoint(house_part, tree_part)
world.assert_within(house_part, world)
let scene = VoxelScene(layout=world, check_framing=true, frame_margin=2%)
scene.assert_framed(margin=2%)
<Animation>{scene}</Animation>
```

`assert_disjoint` tests occupied cells after a bounding-box broad phase, so a
part inside an empty room is valid. `assert_within` checks allocated bounds.
A selector matches every occurrence of the same immutable part recipe; use
distinct placement recipes when occurrences need separate checks.

`assert_framed` checks the constructor's camera snapshot against the external
output viewport. `check_framing=true` additionally enforces the contract at
every sampled camera during voxel export and inspection. Margin is measured
as a percentage of each image dimension. This catches animated cropping instead
of assuming that a successful initial snapshot proves the whole animation.

The static linter reports `V101` for provably repeated absolute part recipes
in one container, without loading assets or evaluating the scene. Voxel parts
merge into one cell field, so overlapping parts overwrite cells instead of
creating depth-buffer z-fighting. Use explicit disjointness assertions for
broader intersections that static syntax cannot prove.

## Block texture packs

Voxel materials use the same [Texture](images-and-textures.md) values as ordinary 2D
images. Textures can be authored entirely in Ebi:

```ebi
let grain = Noise(seed=42, axes="xy", scale=3, octaves=3).remap(-1,1,0,1)
let texture = Texture(size=[16,16], field=grain,
    colors=[Color("#514635"),Color("#A78A56")])
let leaves = Texture(size=[16,16], field=grain,
    colors=[Color("#264E36"),Color("#71904C")],
    mask=Noise(seed=9,axes="xy",scale=1).add(0.4))
let exact = Texture(size=[2,1], pixels=[Color("red"),Color("transparent")])
let wood = VoxelMaterial(texture=texture)
```

`Texture` supports continuous RGBA for 2D images. Voxel surfaces require
opaque or binary cutout alpha; material construction reports the offending
face and texel if partial alpha remains. Use `texture.cutout(threshold=0.5)`
after filtering foliage, or material `transmission` for physical glass/water.

Read PNG textures through the ordinary watched asset API. Materials can use one
texture, separate top/side/bottom textures, or individual left/right/front/back
textures. This supports the directory structure used by Minecraft resource
packs without depending on Minecraft or its assets.

```ebi
let grass = VoxelMaterial(
    top=read<Texture>("assets/minecraft/textures/block/grass_block_top.png"),
    side=read<Texture>("assets/minecraft/textures/block/grass_block_side.png"),
    bottom=read<Texture>("assets/minecraft/textures/block/dirt.png")
)
```

Textures use nearest sampling. A material's color tints its texture; the default
is white. `emission` adds emitted light in path-traced mode. A changed PNG is
a source dependency and triggers the existing hot-reload machinery. The first
renderer version requires a consistent tile size within a scene.

## Inspection and rendering

```console
ebi voxel inspect base.ebi --time 2s --json
ebi voxel inspect base.ebi --time 2s --views front,right,top,isometric --output /tmp/base-views
ebi voxel pick base.ebi --time 2s --view front --width 640 --height 360 --pixel 320,180 --json
ebi voxel render base.ebi --time 2s --mode flat --output /tmp/base.png
ebi voxel video base.ebi --mode path-traced --samples 32 --bounces 4 --output /tmp/base.mp4
ebi voxel watch base.ebi --time 2s --mode flat --output /tmp/base-preview.png
```

Named views include `front`, `back`, `left`, `right`, `top`, `bottom`, and `isometric`. Use `--output` with `inspect` to save views side by side. Use flat mode for quick previews and path-traced mode for rendered lighting. Increase samples to reduce noise or bounces to add indirect light.

## Procedural fields and reusable assets

Use `Noise` for terrain or texture variation, and `Instances` to place a reusable asset at several positions.

```ebi-demo
let hills = (Noise(seed=42, kind="fbm", scale=24, octaves=4, axes="xz")
    .multiply(3).add(12))
let basin = (Distance(center=[32,0,32], axes="xz")
    .divide(24).pow(2).multiply(8).add(5))
let heights = hills.min(basin)
let terrain = (VoxelGrid(size=[64,32,64])
    .heightmap(heights, Color("dark3"))
    .surface(Color("green3"), depth=2))
let tree = (VoxelGrid(size=[5,8,5])
    .fill([2,0,2], [3,5,3], Color("orange5"))
    .fill([0,4,0], [5,8,5], Color("green4")))
let trees = Instances(
    asset=tree, positions=terrain.surface_points(step=16), size=[64,32,64]
)
let world = <VoxelBox size={[64,32,64]}>
    <VoxelPart volume={terrain} absolute/>
    {trees}
</VoxelBox>
let scene = VoxelScene(layout=world)
<Animation>{scene}</Animation>
wait(2s)
```

Noise kinds are `"value"`, `"gradient"`, `"fbm"`, `"ridged"`, and
`"cellular"`. Samples are continuous and lie within -1 to 1; `scale` is
the feature size in cells. Defaults are seed 0, fBm, scale 32, four octaves,
persistence 0.5, and lacunarity 2. Fractal modes support one to eight octaves.
`axes` accepts `"xy"`, `"xz"`, `"yz"`, or `"xyz"` (the default).
Use `axes="xz"` for terrain height and climate masks. `Distance(center=..., axes="xz")` gives a radial field in that plane.

`Density(value=...)` creates a constant field. `Density(axis="y")` creates
a coordinate field, with optional `scale` and `offset`. Fields support
`add`, `subtract`, `multiply`, `divide`, `min`, `max`, `pow`,
`abs`, `negate`, `clamp`, `smoothstep`, and `remap`. Binary operations accept a Number
or another field. `translate([x,y,z])`, `scale(number_or_three_components)`,
and `warp(seed=..., scale=..., strength=..., axes="xyz")` transform the sample domain.
Warp strength is displacement in cells. A planar warp uses planar noise and
leaves the excluded coordinate unchanged; for example, `axes="xz"` bends
a shoreline without changing height. `smoothstep(min=0,max=1)` maps values
to 0..1 with flat endpoint tangents and saturates outside finite `min < max`.
It is useful for blending elevation fields and scatter probabilities:

```ebi
let moisture = (Noise(seed=7, axes="xz", scale=48)
    .warp(seed=23, axes="xz", scale=64, strength=12)
    .smoothstep(min=-0.25, max=0.3))
```

`sample([x,y,z])` queries one point without rasterizing a grid.
Periodic patterns use the same fields: `floor()`, `fract()`, `sin()`,
`cos()`, and `mod(value)`. Fract returns the nonnegative fractional part;
mod uses a nonnegative Euclidean remainder and rejects a zero divisor.
Trigonometric fields use radians. For example,
`Density(axis="x").divide(4).floor().mod(2)` alternates four-cell stripes.

`heightmap(field, material)` fills from Y=0 up to each clamped, floored height,
sampling X/Z at cell centers. `density(field, material, threshold=0)` fills
cells where the field meets the threshold, optionally within `min`/`max`
bounds. `carve(field, threshold=0, min=..., max=...)` removes cells under
the same selection rule and uses that same chunk-batched rasterizer. This
supports caves, arches, and channels without editing one voxel per DSL call.
`flood(level=..., material=...)` fills only empty cells below an
integer waterline, preserving terrain and leaving cells at or above it unchanged.
It fills enclosed empty spaces too; it does not simulate connected fluid flow.
`surface(material, depth=1, mask=...)` recolors existing top layers without
filling caves. Its optional Density mask selects columns only when sampling
`[x+0.5, top, z+0.5]` is positive; omitting it selects every occupied column.
For example, `mask=Density(axis="y").subtract(17)` keeps beds below the
17-cell waterline unpainted.
`scatter(material, density=..., seed=..., step=1)` places one
cell immediately above selected surface columns; density accepts a Number or
field and is clamped to 0..1. This is useful for densely scattered foliage
without constructing one layout node per plant. Cross-card foliage is not a
support surface, so layered flower scatters replace a grass card in the same
cell instead of stacking plants in the air. Surface painting and point
selection share this definition of the supporting terrain surface.

Use `surface_points(step=4, seed=0, jitter=0, density=1)` to find positions above the terrain. Set `mask` to restrict placement or `max_slope` to avoid steep spots. Pass the points to `Instances(asset=tree, positions=points, size=world_size)`. Use `place_many` if you need to merge the placements into a single grid.

`Random(seed=...)` is stateless: `rng.number(index, min=0, max=1)`,
`rng.integer(index, min=..., max=...)`, and
`rng.chance(index, probability=...)` always produce the same indexed result.
Ranges include `min` and exclude `max`. Inserting an unrelated random call
does not move the sequence. Seeds and indices are nonnegative 64-bit integers.

For dense ground cover, use `scatter`.

## Lighting

Adjust `--sun-strength` or `--environment-strength` to change the lighting, and use `--exposure` to brighten or darken the foreground. Increase `--sun-diameter` for softer shadows.

- `--shadows off|hard|soft` controls key-light shadows. Flat previews default to no shadows, and path tracing defaults to soft shadows.
- `--ao off|local|ray-traced` controls ambient occlusion. Use `local` to add contact shading to a flat preview.

## Physical water, glass, and foliage

Opaque cubes remain the default. Binary texture alpha cuts holes for leaves,
windows, and plants. Physical transparency uses `transmission` rather than
partially transparent coverage:

```ebi
let water = VoxelMaterial(
    transmission=1, ior=1.333, roughness=0.025,
    attenuation_color=Color("#65BDCA"), attenuation_distance=12,
    wave_strength=0.055, wave_length=9, wave_speed=0.7
)
let glass = VoxelMaterial(transmission=1, ior=1.5, roughness=0.02)
let grass = VoxelMaterial(texture=read<Texture>("grass.png"),geometry="cross")
```

Set `attenuation_color` and `attenuation_distance` to tint light passing through a material. Use `geometry="cross"` for flat foliage cards, and `texture.cutout(threshold=0.5)` to turn filtered alpha into fully opaque or transparent texels.

## Multiple lights and environment

```ebi
mut brightness = 200
sig lamp = PointLight(position=[50%,12,25%],color=Color("#FFC37D"),
    intensity=brightness,radius=1.2)
let sun = SunLight(direction=[-0.4,0.8,0.5],intensity=2,diameter=5deg)
let sky = Environment(top=Color("#6D9DD8"),horizon=Color("#C5DDE9"),
    ground=Color("#475B43"),intensity=0.7,visible=true)
let scene = VoxelScene(volume=world,lights=[sun,lamp],environment=sky)
```

Omit `lights` to keep the default sun or pass `lights=[]` to turn it off. Place a point light near an emissive block to light its surroundings. Bind light parameters to signals to animate them.

## Camera recipes and curves

```ebi
let route = Curve(points=[[120%,60%,120%],[100%,40%,90%],[20%,30%,80%]])
let targets = Curve(points=[[50%,25%,50%],[45%,30%,50%],[40%,25%,45%]])
mut progress = 0
sig shot = Camera(path=route,progress=progress,target=targets.at(progress),fov=50deg)
let scene = VoxelScene(volume=world,camera=shot)
<Animation>{scene}</Animation>
animate(progress,to=1,duration=6s,ease="smootherstep")
```

Coordinates are ordinary fixed-size Lists. Numbers denote cells; percentages
resolve against each world dimension. `Curve(points=...)` supports 2D and 3D
Lists, linear or centripetal interpolation, and optional closed paths. Normalized
`.at(progress)` follows distance along the geometric curve. Open paths hold their
endpoints; closed paths wrap.
A camera with `path` follows its tangent when no target is supplied; an explicit
target can be static or driven by its own curve. `look_ahead` chooses a forward
framing distance. `Camera(position=...,target=...)` defines a direct shot;
`OrbitCamera(target=...,radius=...,azimuth=...,elevation=...)` defines an orbit.
Bind the camera to a signal to animate it.

`.pan([right,up])` translates the eye and target in screen space,
`.offset([x,y,z])` translates in world space, and `.dolly(distance)` moves the eye
toward its target. `.zoom(factor)` changes lens framing, `.roll(angle)` rotates
the view, and `.look_at(target)` sets framing. `.dolly_zoom(distance)` compensates
the lens to retain target-plane size. Dolly motion cannot cross the target.
Camera configuration rejects conflicting legacy fitted-camera arguments such as
`camera=...` together with `yaw=...`.

## Animation and the survival-base example

```ebi
mut yaw = 0deg
let scene = VoxelScene(layout=layout, yaw=yaw)
<Animation>{scene}</Animation>
animate(yaw, to=180deg, duration=6s, ease="linear")
```

The examples generate their original textures directly in Ebi. No external
asset generator is required:

```console
ebi voxel inspect crates/ebi/examples/voxel_survival.ebi --time 1s --output /tmp/survival-views
ebi voxel video crates/ebi/examples/voxel_survival.ebi --width 1280 --height 720 --mode path-traced --samples 32 --bounces 4 --output /tmp/survival.mp4
ebi voxel video crates/ebi/examples/voxel_valley.ebi --width 1280 --height 720 --mode path-traced --samples 64 --bounces 4 --output /tmp/valley.mp4
```

The independent renderer currently accepts one mounted `VoxelScene` per
output. Mixing it with 2D layers is rejected explicitly.

## Image reconstruction and sampling

Use `--reconstruction spatial` for individual frames and `temporal` for smoother path-traced playback. Use `off` to see the unfiltered result. Raise `--samples` if the render is noisy.
