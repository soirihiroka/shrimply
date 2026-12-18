# Presenter

The Ebi web preview automatically opens finite animations with `page()` stops as presentations. Use the arrows to change pages and the corner icon to toggle fullscreen.

* Playback starts on open and pauses at the first `page()` stop.
* <kbd>Right</kbd>, <kbd>Page Down</kbd>, or <kbd>Space</kbd> advances to the next stop.
* <kbd>Left</kbd> or <kbd>Page Up</kbd> jumps back to the previous stop (or returns to
  the last reached stop during a transition).
* <kbd>F11</kbd> toggles fullscreen and <kbd>Escape</kbd> exits fullscreen.

Place `page()` in the outer animation sequence wherever playback should
pause. The presenter also stops at the end of any animation after the last
`page()`. Ordinary Ebi rendering treats `page()` as zero duration. Use
`wait(duration)` for timed holds. Layers persist across pages, so hide or
animate out earlier elements when advancing.

```ebi-scene
scenes/presenter.ebi
```

From the CLI, render a single stop with `ebi render deck.ebi --page 1 --output slide.png`, or export every page in one pass with `ebi pages deck.ebi --output slides/`.
