# Video

This clip begins half a second into the source and loops as the scene plays. Drag the timeline backward to seek, or edit **Playback speed** to change how fast the source advances.

```ebi-demo-open
let source = "https://cdn.jsdelivr.net/gh/mdn/shared-assets@bce59dcddb61940e27bb690b1298b1b311a4a7cf/videos/flower.mp4"
let speed = reflect(1.0, label="Playback speed")

<Video src={source} width={340pt} offset={500ms} rate={clamp(speed, 0.25, 3)} loop={true} rounded-lg/>
wait(7s)
```

The demo uses MDN's flower clip. [Original video](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/video#try_it)

## Timing and sources

The clip starts when its layer appears. `offset` selects the starting point in the source. A `rate` of `1` plays at the source speed and `0.5` plays at half speed. Use `loop=true` to repeat the clip. With looping off, the last frame holds for the rest of the layer. `Video` contributes the clip's pictures to the scene. Add audio separately in Shrimply.

Use a path relative to the scene for a local file. For a remote clip in the browser, use a seekable HTTPS URL that allows cross-origin requests and exposes the `Content-Range` response header.

## Style a clip

Set `fit="cover"` for a centered crop and use the same border and opacity controls as `Image`. Add `effects` to adjust the rendered clip.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```
