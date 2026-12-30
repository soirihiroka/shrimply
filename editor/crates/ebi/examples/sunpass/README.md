# Sunpass neural materials

Keep `soil.json` and `rock.json` beside one another in the `sunpass` folder next to the Ebi scene. Each file stores 280 learned numbers. The `soil` and `patina` presets in Neural.ebi adjust height, brightness, two color differences, occlusion, roughness and the two normal components in that order. The gains are folded into the input weights once during preparation. Rendering needs no source scans or baked material maps.

The Slang fragment shader evaluates the decoder at the 3D ray hit. The Slang surface shader evaluates a warped directional spectrum from the material scale down to the ray footprint. The smallest visible bands add irregular mineral grains using sparse convolution in 3D. The implicit bed carries separate faceted grains down to the visible scale. The shader folds unresolved slope variance into roughness. Zooming in reveals new detail until floating-point precision limits the sample position. The network produces linear RGB, occlusion, tangent normal XY, roughness and relative height. The last channel modulates shading. The analytic surface function determines the silhouette.

The fit learns how material channels vary together at a point. The shader defines the spatial structure. The model does not learn the shape of whole rocks or reproduce a scan at arbitrary resolution.

## Refit a material

The training references were [Gravel Ground 01](https://polyhaven.com/a/gravel_ground_01) and [Rock Face 03](https://polyhaven.com/a/rock_face_03) from [Poly Haven](https://polyhaven.com/license). Keep input scans outside the checkout. Use aligned RGB base color, OpenGL normal, packed AO/roughness/metallic and displacement files of equal dimensions. Pass `srgb` for sRGB-encoded normal components or `linear` for linear components. The supplied soil model used sRGB normals and rock used linear normals.

From the Ebi workspace, run the trainer with paths to your four local inputs and output file.

```sh
make train-material ARGS="$color $normal $arm $height linear examples/sunpass/rock.json"
```

The trainer samples matched pixels, transforms channel ranks to normal scores, removes linear correlation and optimizes a small network with Adam. The validation score measures channel reconstruction from latent values drawn from the scan. Judge the generated spatial pattern separately by rendering the scene.

The flat JSON array holds four consecutive row-major arrays of 128, 16, 128 and 8 floats. They specify an 8-input dense layer, its 16 biases, an 8-output dense layer and its 8 biases. The hidden layer uses ReLU. Ebi loads the weights as `List<Number, 280>`.

```sh
ebi render examples/Sunpass.ebi --width 1920 --height 1080 --frame 0 --output Sunpass.png
ebi video examples/Sunpass.ebi --width 1280 --height 720 --fps 30 --encoder libx264 --output Sunpass-720p.mp4
```
