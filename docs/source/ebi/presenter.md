# Ebi Presenter

Open a finite 2D slide deck directly with `ebi-presenter deck.ebi`.

* Playback starts on open and pauses at the first `page()` stop.
* <kbd>Right</kbd>, <kbd>Page Down</kbd>, or <kbd>Space</kbd> advances to the next stop.
* <kbd>Left</kbd> or <kbd>Page Up</kbd> jumps back to the previous stop (or returns to
  the last reached stop during a transition).
* <kbd>F11</kbd> toggles fullscreen; <kbd>Escape</kbd> exits fullscreen.

Place `page()` in the outer animation sequence wherever playback should
pause. The presenter also stops at the end of any animation after the last
`page()`. Ordinary Ebi rendering treats `page()` as zero duration. Use
`wait(duration)` for timed holds. Layers persist across pages, so hide or
animate out earlier elements when advancing.

```ebi
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```

## Release archives

Tags beginning with `ebi-presenter-v` publish release archives to GitHub
Releases:

* **Linux (x86_64)**: targets Ubuntu 26.04 with GTK 4 and Pango 1.57
  (`libgtk-4-1`, `libpango-1.0-0`, `libpangocairo-1.0-0`).
* **macOS (Apple Silicon)**: includes native libraries in `lib/`; keep that
  directory beside the executable.
