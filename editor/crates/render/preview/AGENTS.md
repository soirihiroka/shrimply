# Preview FPS readout

- Require an explicit user request to change the FPS readout. If other work would change it, ask the user for approval first and wait for their answer.
- The toolbar displays `1 / render time in seconds`. Use the worker's `render_elapsed` for the latest frame or canvas clear accepted by the preview. Time each render from the compositor call through completion, including when a request is reused. For example, a 20 ms render displays 50 FPS.
- Update the readout on each accepted render during playback, scrubbing, or paused editing. Keep the last measured value through idle periods, pauses, and seeks until another render is accepted. Use `--` only before the first valid timing sample.
- Keep this calculation in the shared preview toolbar so all native hosts use the same reading. Treat playback cadence, project frame rate, and performance aggregates as separate metrics.
