# Ebi Presenter

In the Ebi web preview, choose **Present** to play a finite deck. Use **Fullscreen** to fill the display and **Done** to return to the timeline.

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

```ebi-demo-open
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
