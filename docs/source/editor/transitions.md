# Transitions

Intros and outros animate a single clip's start or end (including over lower
tracks or transparency). Cut transitions bridge two touching clips on the same
track.

![Drag a top corner inward for an intro or outro. Click the top of the cut to add a transition between clips.](../img/editor-transitions.svg)

## Timeline handles and gestures

Move the pointer along the top edge of a clip. A crosshair appears at the
corners and where two clips meet.

1. Drag inward from the top-left corner for an intro or the top-right corner
   for an outro. Drag the handle to adjust the duration.
2. To add a cut transition, click the top of the cut where two clips meet.
   Remove any intro or outro at that cut first. At an empty cut, drag left for
   an outro or right for an intro.
3. Drag either outer handle to resize the transition evenly on both sides of
   the cut. Drag the top edge between the handles to move the cut.
4. Click the shaded area below the handles to inspect the transition.
   Open **Source** in the Inspector to play an isolated A/B preview (showing A
   and B cards, stroke replay, text morphing, or audio A/B meters).
5. To remove a transition, drag its handle back to the clip edge or the cut
   until the duration reaches zero. Do not press <kbd>Delete</kbd>,
   <kbd>Backspace</kbd>, or <kbd>D</kbd> while a transition is selected, as
   delete shortcuts remove the clip itself.

## Linked and unlinked motion cuts

Six visual cut transitions (Whip Pan, Crash Zoom, Spin, Bounce Push, Flip, and
Glitch) are motion presets that expose a **Linked** toggle in the Inspector:

- When Linked is on (the default), the outgoing and incoming clips share
  matching motion and curves.
- Turn Linked off to give the outgoing and incoming clips different motion
  presets and curves (for instance, spinning the outgoing clip out while
  bouncing the incoming clip in).
- While Linked is off, the Outgoing and Incoming menus list only those six
  motion presets. Turn Linked back on to switch back to standard blends such as
  Cross Fade or Wipe.

## Visual intros and outros

Intros and outros are available on all visual clips except 3D (`OBJ` and
Gaussian Splatting), caption, and comment items. Each end of a clip keeps its
own settings.

| Clips | Available kinds | Notes |
| --- | --- | --- |
| All visual clips | Fade, Slide, Slide + Fade, Whip, Drop, Rise, Pop, Zoom + Blur, TV On / TV Off, Flip, Glitch, Wipe, Iris, Clock Wipe, Zoom, Spin, Blur, Pixelate, Dissolve, Triangular Fold, Origami, Streak Wipe, Grid | Pop and Drop add spring or bounce; Whip adds directional blur; Zoom + Blur picks a focus point; Grid reveals with circles, squares, diamonds, or hexagons (set Direction strength to 0% to animate all cells together). |
| Text clips | Morph | Animates by letter or by word. |
| Paint clips | Drawing | Replays strokes with stroke overlap, length timing, and fill reveal options. |
| Vector clips (Text, Shape, Paint, SVG, vectorized Image) | Write / Unwrite, Create, Facet Assembly, Coalesce, Contour Current, Soft Refraction, Morphological Resolve, Living Fill, Reverse Diffusion / Diffusion | Choose Sequential or Simultaneous ordering across paths. |

## Cut transitions and audio fades

| Category | Kinds |
| --- | --- |
| Visual: standard | Cross Fade, Fade Through Color, Wipe, Morph, Iris, Clock Wipe, Dissolve, Slide, Push, Zoom |
| Visual: motion presets | Whip Pan (direction, motion blur), Crash Zoom (strength), Spin (rotation), Bounce Push (direction), Flip (perspective), Glitch (strength) |
| Audio: intro and outro | Fade with selectable interpolation curve |
| Audio: cut transition | Equal Power or Linear |
