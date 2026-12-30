# Making sound with Ebi

Use `ebi audio scene.ebi --output mix.wav` to synthesize stereo 16-bit PCM at 48 kHz. Use `--float` for a 32-bit floating-point WAV when processing the result further. By default both formats use a soft limiter above 0.7 amplitude (about −3 dBFS). Use `--float --unlimited` to preserve headroom above full scale. Lower the gains to leave headroom for transients. Add `--duration 12.5s` to set a viewport, or `--json` for sample frames, event count and render time in microseconds. The CLI writes the result atomically. An audio device, GPU and external sample library are optional.

From the repository root, the Makefile builds the release CLI and sets up native media libraries. Paths are relative to the repository root.

```sh
make ebi-audio ARGS="editor/crates/ebi/examples/OdeToJoy.ebi --duration 39s --output OdeToJoy.wav"
make ebi-audio ARGS="editor/crates/ebi/examples/Airways.ebi --float --output Airways.wav"
make ebi-audio ARGS="editor/crates/ebi/examples/Synthesis.ebi --output Synthesis.wav"
```

The synthesis clock is 48 kHz. Choose `--sample-rate` 44100, 48000, 88200, 96000 or 192000 for delivery. A windowed sinc converter changes the final file rate. Integer WAV accepts `--bits 16` or `--bits 24` and optional deterministic triangular `--dither`. Use `--meter --json` to measure integrated LUFS, sample peak in dBFS and estimated 4× intersample peak in dBTP on the exported signal. Silence can return null. Leave margin for intersample peaks even with the soft limiter on.

## Play and edit in Shrimply

Drop an Ebi file on the timeline. A score with no visual layers appears on an audio track with a waveform. A scene with sound and visuals creates a grouped pair. The source stays editable. Use the clip's Source tab to edit it, or select a track's import command to place just the requested stream. The mixer synthesizes the score during playback and media export. Trimming the end sets the available duration for adaptive scores.

Choose **+ → Keyboard** on an audio track at an empty frame. The clip shows its notes at their relative pitches. Click it to name the clip, choose an instrument, set the tempo or change its audio effects. Double-click to open the piano roll. The name appears beside the back button and above the note preview on the parent timeline.

- Click a note to select it or click empty space to clear the selection. Drag from empty space to select notes with a rectangle. Hold Ctrl (Command on Mac) to add a rectangle or toggle individual notes. Ctrl+A (Command+A on Mac) selects all notes.
- Double-click empty space to insert a one-beat note. Drag a selected note to move the selection or drag either edge to trim it. The timeline magnet attracts nearby edges to visible grid lines and other notes. Hold Shift to invert the magnet during a gesture.
- Select one note to edit MIDI pitch, velocity, pan, start and length. A quarter note is 96 ticks. Right-click a note to remove it or press Delete to remove the selection. Copy, cut, paste and duplicate preserve the spacing between notes.
- Each pitch is a separate lane. Overwrite/Insert trims, splits or removes notes under the selection on that pitch. Block keeps a move at the last clear position and rejects overlapping trims. In New Track mode, a collision moves the edited selection into a separate keyboard clip on a new audio track, preserving pitch and timing. Trims stay on their original track and stop at other selected notes.
- Click the ruler to seek. Pan with the middle mouse button or use either scrollbar. The wheel follows the timeline axis, direction and speed settings. Shift switches axes. Ctrl (Command on Mac) or Alt with the wheel zooms around the pointer.
- Press Escape to clear the selection and see the instrument controls. Press Escape again or click the back arrow to return to the parent timeline.

On desktop, use the piano keys on the left or play the computer keyboard while the roll has focus. Hold Shift for a stronger attack. The physical key positions follow this layout.

| Range | Keys in chromatic order |
| --- | --- |
| C3 to B3 | Z S X D C V G B H N J M |
| C4 to E5 | Q 2 W 3 E R 5 T 6 Y 7 U I 9 O 0 P |

Linux, macOS and Windows listen for connected MIDI input ports while the roll is open. Note velocity, key release and the sustain pedal work on each channel. Playing a key auditions the sound. Click Record notes in the roll header to capture a take from the playhead. Click Stop or pause playback to add it in a single undo step. If a take overlaps existing notes on the same pitch, Overwrite/Insert replaces the covered sections. Block and New Track keep the take on a new audio track so the performance is preserved.

Choose **Drum kit** in the keyboard inspector for named percussion rows. Individual hits ring out on release until the end of the clip. A new hat closes the previous one. Use Q for kick, W for snare and 5 for a closed hat on the typing keyboard. The MIDI mapping starts at 35. The keyboard repeats pads 36–59 in two-octave blocks for other ranges.

## Compose in time

`Audio` uses the same temporal layout as [Animation](../../../../docs/source/ebi/animation.md). It accepts animations, notes, samples and rests. Both names refer to the same timeline type. Mix children in parallel by default or use `flow="sequence"` to concatenate them. Timing supports gap, stagger, padding, margins, offset, absolute positioning, justification, clipping, fixed durations and parent sizing. Top-level statements play in order.

```ebi
fn pick(note: Number): Audio {
    return Synth(note, 410ms, wave="pluck", width=0.17, damping=0.32,
        attack=1ms, release=49ms, drive=0.7, cutoff=5400, send=0.32)
}

let strum = <Audio stagger={17ms}>
    {pick(45)}{pick(52)}{pick(57)}{pick(60)}{pick(64)}
</Audio>

<Audio flow="sequence" gap={80ms}>
    {strum.repeat(2)}
    {wait(110ms)}
    {Synth(45, 650ms, harmonics=[1, 0.44, 0.24, 0.1], vibrato=0.12)}
    {wait(420ms)}
</Audio>
```

Releases fit inside each note. Leave a final rest for the room tail. A repeating plan can run indefinitely with `.repeat(forever)` and a finite CLI viewport. A viewport on its own can crop or pad a fixed score. Use `Arrange` to change the score itself.

Use `beat_time(beat, [Tempo(0, 108), Tempo(16, 116)], swing=0.56)` for an absolute time in the song. Beat positions start at zero and measure quarter notes. This map plays four bars of 4/4 at 108 BPM, then switches to 116 BPM. Swing gives the first eighth 56% of each quarter. For 6/8 start each bar three quarters apart. The tempo map must start at zero and increase in beat order. Time arithmetic stays rational.

## Fit music to a cut

```ebi
fn phrase(pitches: List<Number>): Audio {
    return Audio(flow="sequence", children=pitches.map(fn(n: Number): Audio {
        return Synth(n, 250ms, wave="pluck", send=0.2, release=38ms)
    }))
}

Arrange(
    intro=phrase([48, 55]),
    phrases=[phrase([60, 64, 67, 64]), phrase([62, 65, 67, 71])],
    ending=phrase([60, 48]),
    duration="match_parent"
)
```

Supply the length with `--duration`. The first and last groups play once. The middle list plays in order and cycles as needed. Every phrase boundary is an allowed jump to the ending. Ebi chooses the closest complete prefix, preferring the longer one on a tie. It scales absolute note starts and gates by the remaining duration ratio while preserving synthesizer pitch. The same input and duration produce the same choices. Shorter phrases allow more exits and smaller tempo changes.

Use finite, self-contained audio groups inside the arrangement. A phrase must have positive length. Very short targets can squeeze the intro and ending together with no middle. A fixed duration such as `duration=12s` also works. Omitting it uses one pass of the supplied sections. A compiled plan can be resized with `Prepared::relayout`. Layout works in rational time and rounds boundaries once at the audio sample grid.

## Voices

`Synth(note, duration)` takes a MIDI note number from 0 to 127, with fractional tuning. A4 is 69. The output oscillator frequency is capped at 21,600 Hz. The plucked string has an 8 Hz lower limit on downward bends. Create an instrument by wrapping one or several voices in a function. Audio is mixed in floating point with a stereo room send and a soft limiter above approximately −3 dB.

| Control | Meaning |
| --- | --- |
| `wave` | `"sine"` (default), `"saw"`, `"pulse"`, `"triangle"`, `"noise"`, or `"pluck"` |
| `harmonics` | Supply 1–64 signed amplitudes, starting at the fundamental, in place of a wave. Partials above Nyquist are omitted. |
| `width`, `damping` | Pulse duty or string pick position from 0.01 to 0.99. String feedback damping from 0 to 1. |
| `fm`, `ratio` | Phase modulation depth in radians and modulator frequency ratio for periodic oscillators. |
| `seed` | Repeatable noise and string excitation. |
| `pitch`, `bend`, `glide` | Initial semitone shift, additional semitone change and time taken to reach it. Glide defaults to the resolved note length. |
| `vibrato`, `rate` | Vibrato depth in semitones and frequency in Hz. |
| `attack`, `decay`, `sustain`, `release` | Durations for the first two stages and final fade. Sustain is the remaining level from 0 to 1. |
| `gain`, `pan` | Linear level and equal-power position from −1 (left) through 0 to 1 (right). |
| `cutoff`, `drive`, `send` | Low-pass frequency in Hz, saturation amount and room send level. |
| `pitch_curve`, `gain_curve` | Keyframed semitone offset and amplitude multiplier. Each curve spans the note and follows its duration on resize. |

Curves are compiled into 128 linearly interpolated intervals per note. Pitch modulation and the mix limiter use CPU SIMD. The renderer pulls blocks with persistent oscillator, string, filter and room state. It supports up to 512 simultaneous voices and 100,000 scheduled triggers.

```ebi
let bend = Curve(keys=[Keyframe(0ms, 0), Keyframe(120ms, 7), Keyframe(1s, -12)])
Synth(57, 1s, pitch_curve=bend, fm=1.8, ratio=2.02, vibrato=0.15, release=180ms)
```

## WAV playback

`WavSample("pluck.wav", pitch=12)` loads an existing mono or stereo PCM WAV relative to the script. The decoded audio is shared. Use `WavSample("bed.wav", duration=8s, looping=true)` to cycle a file. Samples support the same pitch, envelope, pan, tone, drive and room controls. Pitch changes playback rate, so an octave up halves the natural length. An explicit duration gates playback. A longer gate leaves silence after an unlooped sample.

The [Ode to Joy arrangement](../examples/OdeToJoy.ebi) sets the [public-domain melody from Beethoven’s Ninth Symphony](https://imslp.org/wiki/Symphony_No.9,_Op.125_(Beethoven,_Ludwig_van)) for flute, reed, picked strings and hammered bass. The same flute settings can drive different pitches and durations. Change its phrase list to control the permitted exits, or change its instrument functions to redesign the sound.

Set `stretch=1` to keep the original length when transposing a sample, or `stretch=1.5` for 50% longer. This enables waveform-aligned overlapping Hann grains, with independent pitch and transport. Choose `grain=70ms` (default) or 4–500 ms. Short grains can soften attacks and extreme ratios can produce audible modulation. Omitting both options keeps ordinary rate-based playback.

## Shared buses and stems

[Little Steps](../examples/Studio.ebi) is an eight-bar example. Each `route` lists the input bus first, then any additional bus definitions. Every named bus has one shared effect chain for the entire mix. Multiple notes may reference the same definition. Bus names are local to the score. Conflicting definitions, unresolved destinations and feedback cycles fail before rendering.

```ebi
let kick = Bus("kick", [Equalizer("bell", 220, -2, 0.8)])
let bass = Bus("bass", [Compressor(-20, 4, 4ms, 120ms, 0)], sidechain="kick")
let room = Bus("room", [Echo(130ms, 0.3, 1)])
let kit = Bus("kit", [Fader(0.9, 0)], aux="room", send=0.15)
Audio(children=[
  Drum(36, route=[kick]),
  Drum(42, route=[kit, room]),
  StringVoice(40, 1s, route=[bass]),
  wait(2s),
])
```

Use `output` to route to another bus, or omit it for the master. `aux` receives a post-effect copy scaled by `send`. The compressor uses its sidechain bus after that bus's effects. Voice-level `send` still goes to the built-in room before bus processing. A shared effect decays beyond the last voice until the score ends. Leave room for its tail.

Render with `ebi audio examples/Studio.ebi --output drums.wav --stem drums --float --unlimited`. The stem includes its own effects and upstream buses. Sidechains still run. Returns and the built-in room are excluded unless routed into the selected bus. For additive stems, select only the buses that feed the master directly and use named returns instead of the built-in room.

| Processor | Controls |
| --- | --- |
| `Equalizer(shape, hz, db, q)` | Bell, low shelf or high shelf using `"bell"`, `"low_shelf"` or `"high_shelf"`. |
| `Compressor(threshold, ratio, attack, release, makeup)` | Linked stereo peak detector. Threshold and makeup in dB. |
| `Fader(level, pan)` | Linear gain or a curve over the note or entire mix. Balance from −1 to 1. |
| `Chorus(chorus_hz, depth_ms, mix)` | Stereo modulated delay with depth up to 11 ms. |
| `Convolution(WavSample("room.wav"), mix)` | Bus only. Raw 48 kHz mono or stereo response, up to 6 seconds each and 12 seconds in total. Uses a direct head and partitioned FFT tail. |

## Designing an instrument

A note can drive a chain of up to eight processors with `effects=[...]`. This works on both `Synth` and `WavSample`. Ebi applies the built-in tone and drive, then the attack, decay, sustain, gain curve and stereo pan. Effects run in list order before release, output gain and room send. Each note has independent state. To let an effect ring, give the note a long duration, a short decay and zero sustain. The final release fades the entire chain within the note.

Use an instrument function to design a family of sounds. This example drives five resonances with a short noise burst. The input `hz` tunes the entire bar. The higher partials die out faster, and raising `hardness` from 0 to 1 brings them forward. A fixed seed keeps the strike itself identical so the difference comes from the resonator. The oscillator note number has no effect on white noise.

```ebi
fn bar(hz: Number, hardness: Number): Audio {
    let modes = [1, 2.76, 5.4, 8.93, 13.34].map(fn(r: Number): ResonantMode {
        return ResonantMode(hz * r, 1600ms / r, 0.22 / (1 + r * (1 - hardness)))
    })
    return Synth(60, 1700ms, wave="noise", attack=0ms, decay=3ms, sustain=0,
        seed=31, gain=0.52, effects=[Resonate(modes, 1)])
}
Audio(stagger=450ms, children=[bar(330, 0.3), bar(392, 0.6), bar(494, 0.9)])
```

| Processor | Parameters |
| --- | --- |
| `Resonate(modes, mix)` | Supply 1–64 `ResonantMode(hz, decay, gain)` values. Each decays by 60 dB over its given time, up to 60 s. Gain can be negative. Use small gains on sustained inputs, which excite each mode repeatedly. |
| `AudioFilter(filter, cutoff, q)` | Choose `"lowpass"` or `"highpass"`. Cutoff accepts a frequency in Hz or a curve from 20 to 20,000 Hz. Q ranges from 0.1 to 20. Filter coefficients update every eight samples. |
| `Echo(delay, feedback, mix)` | Stereo delay with feedback to the opposite channel. Pan the note off-center to hear the repeats switch sides. Feedback ranges from −0.98 to 0.98. Delays must be positive and total at most 1 s per voice. |
| `RingMod(ring_hz, mix)` | Multiply by a cosine to produce sum and difference frequencies. |
| `Wavefold(fold)` | Multiply by a factor from 0 to 64, then reflect levels at ±1. Place a filter after it to soften bright overtones. |

Mix ranges from 0 (dry) to 1 (processed). Four stereo modes run in parallel with CPU SIMD. Strong folding, abrupt table shapes and deep FM can alias at high pitches. The engine renders at the output rate.

### Timbre over time

Use `tables` in place of `wave` or `harmonics`. Supply 1–32 single cycles, each with 2–4096 equally spaced amplitudes. The first point follows the last, so omit a repeated endpoint. Ebi interpolates within cycles and between neighboring cycles. By default the note scans all tables in order. Use a `morph` curve from 0 to 1 to hold, reverse or revisit any shape. For a changing modulation index, give a periodic source `fm_curve` in radians from 0 to 32 in place of `fm`.

```ebi
let shapes = [[0,1,0,-1], [1,1,-1,-1]]
let scan = Curve(keys=[Keyframe(0ms, 0), Keyframe(1s, 1), Keyframe(2s, 0)])
Synth(45, 2s, tables=shapes, morph=scan, attack=20ms, release=80ms,
    effects=[AudioFilter("lowpass", 2300, 0.8), Echo(250ms, 0.35, 0.2)])
```

The [20-second listening example](../examples/Synthesis.ebi) compares a dry strike, wood and a bell at 0, 1 and 2 s. A plucked chord plays at 4.5 s and again through a resonant body at 7 s. Electric keys start at 9.5 s, a wavetable sweep at 13 s and a folded, ring-modulated melody at 16 s.

## Physical instruments

[Instruments.ebi](../examples/Instruments.ebi) plays six phrases, four seconds each. The guitar uses one picked voice per string and a shared body design. The piano layers three detuned strings under each key. The bowed string varies contact speed. The flute, clarinet and horn share a breath gesture. The examples use no recordings.

`StringVoice`, `WindVoice` and `VocalVoice` support the pitch, envelope, tone, placement and effect controls of `Synth`. The bow, wind and vocal models run at 96 kHz with a 63-tap low-pass filter before conversion to 48 kHz. The string tracks 48 modes and retunes every eight output samples. A `motion` curve supplies normalized bow velocity from −2 to 2 or a breath multiplier from 0 to 2. Negative velocity reverses the bow. Its default is 1. Use `gain_curve` to change loudness independently of the excitation.

### Drums

[The kit](../examples/Drums.ebi) plays individual strikes. [Touch](../examples/Touch.ebi) compares controls in pairs. Each hit is synthesized from a membrane or plate model with a coupled resonator, a short contact impulse and stochastic energy in damped modes. Six independently moving snare wires make intermittent contact with the resonant head. Impact forces feed back into the head and drive a band of higher wire modes. A soft stroke may leave some wires untouched. In kicks, snares and toms the relative motion of the two heads compresses an air cavity. The air moves through a lossy vent and pushes back on both heads. The plates exchange energy between pairs of bending modes, with stronger coupling on louder strokes. These are reduced models with hand-tuned ratios and losses. They do not require recordings.

```ebi
Drum(38, 700ms, velocity=0.9, tension=1.12, radius=0.96, position=0.38,
    hardness=0.62, coupling=0.32, wires=0.88, tone=0.54, seed=17)
```

| Key | Voice |
| --- | --- |
| 35, 36 | Kicks |
| 37, 38, 39, 40 | Rim, snare, clap, second snare |
| 41, 43, 45, 47, 48, 50 | Toms from low to high |
| 42, 44, 46 | Closed, pedal and open hi-hat |
| 49, 51, 52, 53 | Crash, ride, China, bell |
| 54, 55, 56, 57, 58, 59 | Tambourine, splash, cowbell, second crash, shaker, second ride |

[StudioDrums](../examples/StudioDrums.ebi) is an optional acoustic rock kit. Run it to hear 13 articulations at three velocities or import it as in [Pocket](../examples/Pocket.ebi). `kit.hit(pad, velocity, pan, seed)` returns one synthesized strike. The seed varies the contact point, and the velocity shapes the response. Pad 40 plays a rimshot and 47 shares the rack tom settings with 48. Other pads without a preset use the standard `Drum` voice.

The preset was tuned against isolated strikes from [DrumGizmo’s CrocellKit 1.1](https://www.drumgizmo.org/wiki/doku.php?id=kits:crocellkit), recorded at JBOSound ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)). It loads no recordings. Edit the drum parameters and EQ in each branch to change the sound.

`Drum` defaults to `quality="realtime"` for keyboard use. [StudioDrums](../examples/StudioDrums.ebi) selects `"studio"` inside `hit`. Change the local `quality` binding once to switch the whole kit. Studio runs the mechanical model at 96 kHz and filters it down to the same 48 kHz timeline. It uses 112 bending modes and 128 scattering modes for the hats, crashes, splashes, China and ride bow. The ride bell has its own smaller bank. The two settings have different mode densities and noise sequences, so their waveforms can differ even with the same seed.

```ebi
Drum(36, quality="studio", air_load=0.42, port_hz=76,
    overhead=0.22, mic_height=1.1, mic_spacing=0.8, velocity=0.91)
```

The overhead pair points down at the kit. Each capsule receives a delayed direct path plus floor and side-wall reflections from a 4.6 m wide room. Drum keys have fixed lateral positions. Spreading the pair changes arrival times and levels. Setting the spacing to zero gives coincident capsules. The close signal remains at the note onset. With only overheads, allow for propagation time when trimming the end. The model covers early reflections. Use a bus or room send for a longer reverberant tail.

Omit the duration to use a natural gate. An explicit duration can shorten it. Vary `seed` and `velocity` on repeated hits. Use `Audio(stagger=...)` for overlapping tails. For a given key, pitch follows √(tension / mass) / radius. Fitting all three simultaneously is ambiguous.

| Controls | Range and effect |
| --- | --- |
| `velocity`, `tone` | 0–1 for strike energy and brightness. |
| `tension`, `mass`, `radius` | Relative tension and mass per area 0.25–4, radius 0.5–2. |
| `position`, `hardness` | Strike radius and contact hardness, 0–1. |
| `ring`, `damping` | Decay scale 0.1–4 and high-mode damping 0–1. |
| `coupling`, `shell_ratio` | Energy transfer 0–1 and shell pitch multiplier 0.25–4. |
| `air_load`, `port_hz` | Pressure coupling 0–1 and vent resonance 25–400 Hz on kicks, snares and toms. Set the load to zero to disconnect the cavity. |
| `overhead` | Crossfade from close pickup at 0 to overhead pair at 1. The default is 0. |
| `mic_height`, `mic_spacing` | Height above the kit 0.35–3 m and capsule spacing 0–2 m. Defaults are 1.15 m and 0.86 m. |
| `wires` | Wire loading on a snare and secondary noise and scattering level on other pads, 0–2. |
| `wire_gap`, `wire_tension` | On snares 38 and 40, set relative clearance from 0–1 and relative tension from 0.2–4. |
| `rim` | Excite the rim on a snare, rim or tom from 0–1. |
| `flex` | Adjust bending mode coupling and energy transfer on repeated cymbal strikes from 0–1. |
| `grip`, `choke` | Set continuous pressure from 0–1 with `grip`. Use a `choke` curve from 0–1 to apply or release a hand or pedal during a stroke. High modes damp faster. |

[Acoustics.ebi](../examples/Acoustics.ebi) pairs a loose and a close wire setting, then plays a rim accent. The second crash uses a brief choke. Releasing pressure does not restore the sound. A new hit on a ringing cymbal exchanges motion with it. Ride 51 and bell 53 strike the same plate. A new hat closes any earlier hat on its input bus. Send separate kits to separate input buses to keep these interactions independent.

```ebi
let hand = Curve(keys=[
  Keyframe(0ms,0), Keyframe(440ms,0), Keyframe(458ms,1),
  Keyframe(550ms,1), Keyframe(600ms,0), Keyframe(1600ms,0),
])
Drum(49,1600ms,flex=0.8,choke=hand,seed=71)
```

Use `fit_voice` on a single stroke to fit the scalar controls. Keep the choke curve fixed. For wire clearance, choose a strike that actually makes contact. An inactive contact has a zero local derivative.

### String controls

```ebi
StringVoice(52, 2s, driver="pick", position=0.16, pickup=0.31,
    stiffness=0.00009, loss=1.78, damping=0.26, hardness=0.84,
    attack=1ms, release=110ms)
```

| Control | Meaning |
| --- | --- |
| `driver` | `"pick"` initializes string displacement. `"hammer"` supplies a velocity impulse. `"bow"` feeds a nonlinear friction force back into the modes from their velocity at the contact point. |
| `position` | Excitation point along the string, 0.015–0.985. Picking at the middle suppresses even partials. |
| `pickup` | Observation point along the string, 0.01–0.99. A vibration node at this point makes a partial inaudible. |
| `stiffness` | Inharmonicity coefficient B from 0 to 0.01. Partial k has frequency f₁ × k × √((1 + Bk²) / (1 + B)). A stiffer string stretches the upper partials without changing the fundamental. |
| `loss` | Fundamental amplitude decay rate per second, 0.08–60. An unforced mode loses 60 dB in about 6.91 / loss seconds. |
| `damping` | Additional high-frequency losses, 0–1. |
| `hardness` | Narrows the excitation region as it rises from 0 to 1. On bowed strings it also changes the slip threshold. |

Use `coupling` (0–1) to transfer energy to a sympathetic string tuned with `unison_cents` (−40 to 40). `contact_ms` (0–15) softens the attack and `force` (0.01–2) scales excitation. Each string voice includes an eight-mode body. The bridge transfers motion in both directions. Body frequencies stay fixed as the player changes pitch. Pick, hammer and bow have separate body tunings. Each note has its own body state.

| Control | Meaning |
| --- | --- |
| `bridge` | Coupling strength from 0–1, default 0.46. Use zero to hear the string in isolation. |
| `body_scale` | Relative body size from 0.5–2. Doubling the size halves the body mode frequencies. |
| `body_decay` | Multiplier on body decay times from 0.25–4. |

The final two chords of [Acoustics.ebi](../examples/Acoustics.ebi) compare an isolated string bank with a connected bridge. Keep `bridge` positive when fitting body size or decay.

### Wind controls

[Airways.ebi](../examples/Airways.ebi) opens with two breath pressures on a single bore design. The gain compensates for the louder upper register. From 3 to 7 seconds, two holes open and close without restarting the jet. No pitch curve drives these changes.

```ebi
let finger = Curve(keys=[Keyframe(0ms, 0), Keyframe(900ms, 0), Keyframe(950ms, 1), Keyframe(2s, 1)])
WindVoice(69, 2s, driver="jet", pressure=0.85, embouchure=0.28,
    length_mm=384, diameter_mm=16, holes=[ToneHole(0.8, 9, finger)],
    attack=30ms, release=85ms, gain=0.5)
```

The bore carries pressure waves in both directions. Each change of cross section scatters waves according to pressure continuity and volume flow. The open end reflects an inverted, filtered wave. Sound comes from the radiation at the end and open holes. The returning pressure drives the next excitation, so an instrument can speak late, change register or stop sounding altogether.

| Control | Meaning |
| --- | --- |
| `driver` | A `"jet"` convects a disturbance to an edge with a pressure-dependent delay. Edge splitting and vortex loss feed the bore. A `"reed"` or `"lip"` uses a damped mass-spring valve and a pressure-dependent Bernoulli flow. Increasing pressure closes the reed and opens the lips. |
| `pressure` | Normalized breath strength, 0.01–2, multiplied by `motion`. Start near 0.8. |
| `embouchure` | Edge offset, reed sensitivity or resting lip gap, 0–1. |
| `closure` | More closure reduces leakage at the valve or restricts the jet opening, 0–1. |
| `air` | Seeded turbulence, 0–1. Use 0 to hear the deterministic excitation. |
| `resonance`, `flare` | Lower wall losses and greater effective radiation radius respectively, 0–1. |
| `length_mm` | Centerline length, 30–12000 mm. The default estimates the tube length for the requested note, including a nominal end correction. Explicit length sets the bore independently of the requested note. |
| `diameter_mm`, `taper` | Inlet diameter, 4–60 mm, and outlet to inlet diameter ratio, 0.35–4. The linear taper is approximated at section midpoints. |
| `bend_degrees` | Cumulative curvature, 0–1080 degrees, approximated by additional loss. Include any curved sections in the centerline length. |
| `response` | Scale jet travel time or the natural frequency of the mechanical valve by 0.45–2. |

Use `wall_loss` (0.25–4) for bore attenuation and `radiation` (0.2–3) for the effective outlet correction. The nominal note sets the reed or lip resonance scale. Pitch automation transposes by changing the travel time and the valve frequency. Fingerings and pressure can pull the resulting pitch away from equal temperament. Use `length_mm` for the bore and `response` for the excitation to tune them independently.

Use up to 12 `ToneHole(position, diameter_mm, opening)` entries in increasing order. Position is a fraction of length from the inlet (0.01–0.99), diameter is 0.5–30 mm and opening is the exposed area fraction (0–1 or a curve). Holes split the bore into sections and vent through a lumped air mass. Without holes there are four sections. Leave at least 7.15 mm per section, including at both ends. Extreme bends saturate at the two-sample minimum delay or the storage limit for a 12 m tube.

These are reduced acoustic models with calibrated dimensionless excitation and loss coefficients. They approximate one-dimensional propagation, without computational fluid dynamics, individual bend reflections or a detailed bell shape. The design draws on [jet drive in recorders](https://research.tue.nl/en/publications/sound-production-in-recorder-like-instruments-ii-a-simulation-mod/), [coupled wind oscillators](https://www.sciencedirect.com/science/article/pii/S1474667015305747) and [tone-hole scattering](https://caml.music.mcgill.ca/lib/exe/fetch.php?media=publications%3Amohonk97_tonehole.pdf).

### Vocal controls

```ebi
let shape = Curve(keys=[Keyframe(0ms, 0), Keyframe(500ms, 0), Keyframe(1500ms, 1), Keyframe(2s, 1)])
VocalVoice(51, 2s, vowel="a", to_vowel="i", articulation=shape,
    pressure=0.8, adduction=0.6, tract_mm=170, gain=0.5, release=110ms)
```

[Airways.ebi](../examples/Airways.ebi) plays five sustained oral vowels starting at 7 seconds, followed by a connected vowel transition at 12 seconds. The note sets the vocal folds' mechanical frequency scale. Lung pressure, elastic restoring force, damping, contact and pressure from the vocal tract drive a single oscillator. Velocity offsets the two margins of the glottis to approximate a traveling mucosal wave. The folds can vibrate even with `air=0`.

| Control | Meaning |
| --- | --- |
| `pressure`, `motion`, `air` | Same normalized pressure, breath curve and turbulence controls as the winds. |
| `adduction` | Brings the folds closer together as it increases from 0 to 1. |
| `tract_mm` | Length of the ten-section oral waveguide, 125–215 mm. |
| `vowel` | Approximate oral area profile, one of `"a"`, `"e"`, `"i"`, `"o"`, `"u"` or `"neutral"`. |
| `to_vowel`, `articulation` | Provide both to continuously interpolate areas from the first shape (0) to the second (1). |
| `jaw`, `tongue`, `rounding` | Adjust jaw opening, tongue constriction and lip rounding around the preset shape, 0–1 with 0.5 neutral. |

Adjust `velum` (0–1) to open the nasal branch at the fourth tract junction, and `nasal_mm` (65–150) for its length. Use `voicing` (0–1) for fold flow and `frication` (0–1) for turbulent noise near the front of the mouth. Vowels are approximate. There is no automatic text or consonant sequencer. See [Titze on vocal fold oscillation](https://pubmed.ncbi.nlm.nih.gov/3372869/) and [vocal tract area functions](https://pmc.ncbi.nlm.nih.gov/articles/PMC2677276/).

## Fitting isolated recordings

`fit_voice` is native Ebi. It starts from one physical note, differentiates the waveform with respect to the selected controls and returns the best dry voice found. Use an isolated 48 kHz mono or stereo WAV aligned to the start of the note. The target reads raw PCM from the start of the file, downmixed to mono. Playback settings on the target do not affect the measurement. The fitting window is the initial voice's duration, from 256 frames through 4 s. The recording must cover that window.

```ebi
let guess = StringVoice(57, 420ms, driver="pick",
    stiffness=0.00018, position=0.18, loss=1.7, gain=0.2)
let fitted = fit_voice(WavSample("target.wav"), guess,
    parameters=["stiffness", "position", "loss", "gain"], iterations=80)
fitted.voice
```

Render with `ebi audio fit.ebi --output recovered.wav`. To inspect estimates with `ebi run fit.ebi --json`, replace the last line with the following return statement.

```ebi
return {before:fitted.initial_loss, after:fitted.loss, parameters:fitted.parameters}
```

Add up to seven more takes to fit one set of parameters across playing strengths. Every take uses the same driver and drum key. The optimizer shares only the named controls and starts them at the first voice’s values. It preserves each take’s other settings, including its seed, velocity and duration. The returned voice is the first voice with the best shared controls. Record the takes with consistent gain if their relative dynamics matter.

```ebi
let result = fit_voice(WavSample("soft.wav"),
  Drum(36, 180ms, velocity=0.38, seed=41),
  parameters=["air_load", "port_hz", "ring", "damping"],
  takes=[{
    target: WavSample("hard.wav"),
    initial: Drum(36, 180ms, velocity=0.95, seed=47)
  }], iterations=12)
result.voice
```

Each entry reports a name, value and loss gradient at the returned solution. Use `iterations=0` for derivatives at your starting point. Select up to eight continuous controls. This includes drum, string, wind or vocal scalar parameters plus `"gain"` and `"note"`. Keep the driver, seed, envelope, vowel choices, curves and tone holes fixed. For winds, `"note"` is the effective transposed pitch relative to the original bore design. Reuse `fitted.voice`, or keep the original note and supply `pitch` equal to the fitted note minus that original note. To infer the tube length directly, fit `"length_mm"` while keeping pitch fixed. Use a short, aligned target. The loss can change sharply across register boundaries. The derivatives are local, with piecewise behavior at delay indices and contact transitions. Start with an audible, centered note near the correct pitch. Apply bends, vibrato, drive, effects and room sends after fitting. The optimizer defaults to 48 iterations, with a maximum of 256 subject to the host's native work budget.

For a dense studio cymbal, start with one 200 ms strike and 12 iterations. A full second at 48 iterations exceeds the default native work budget. The work adds up across takes. Reduce the duration or iteration count when fitting several recordings.

The renderer and differentiator share the same physical equations. The fitting path propagates up to eight forward derivatives through excitation, fractional delays, pressure feedback, scattering and vibration. It differentiates normalized magnitude and log-magnitude errors through overlapping 512-, 2,048- and 8,192-sample Hann windows using the adjoint FFT. The log spectrum uses inverse-frequency weights with a 300 Hz offset so the top octaves do not dominate by bin count. A second term compares log RMS in 2 ms blocks to capture the attack and decay. Adam minimizes the mean loss over takes. The loss uses a mono fold-down and cannot directly assess stereo width. Fit mic position locally with a nonzero overhead level. Several parameter combinations can sound similar. In particular, reflected contact positions can produce similar spectra. The result is an acoustic estimate. It cannot uniquely identify the construction of an instrument.

The approach draws on [differentiable modal synthesis](https://arxiv.org/html/2505.05940v1), [plucked-string modeling](https://caml.music.mcgill.ca/lib/exe/fetch.php?media=publications%3Amansour_stringmodellingpt1_aauwa_2016.pdf), [bowed-string interaction](https://www.ee.columbia.edu/~dpwe/classes/e6820-2004-01/papers/Smith92-pmudw.pdf) and [wind instrument radiation](https://caml.music.mcgill.ca/lib/exe/fetch.php?media=publications%3Aicmc99_scavone.pdf). Ebi uses a reduced modal model for strings. [MIT’s computational violin](https://www.nature.com/articles/s44384-026-00049-6) instead models a specific instrument and its surrounding air with finite elements.

## Research behind the controls

- [Jaffe and Smith on extending the Karplus–Strong algorithm](https://musicweb.ucsd.edu/~trsmyth/papers/KSExtensions.pdf) motivated the fractional string delay, pick position and damping controls. [Smith on body modeling](https://www.dsprelated.com/freebooks/pasp/Body_Modeling.html) explains why the body response can stay fixed as the string pitch changes.
- [Van den Doel and Pai on modal synthesis](https://www.persianney.com/kvdoelcsubc/publications/modalpaper.pdf) model a sounding object through separately driven damped modes. The example uses hand-tuned modes. These illustrate the method without claiming to measure a particular instrument.
- [Chowning on FM synthesis](https://aes.org/publications/elibrary/elibrary-page/?id=1954) motivates the changing modulation index. Ebi implements phase modulation with a sinusoidal modulator. [Bristow-Johnson on wavetable synthesis](https://www.musicdsp.org/en/latest/_downloads/e2efef95ecbb4921981cc2f7658569d3/Wavetable-101.pdf) describes interpolating between cycles to vary timbre.
- [DDSP](https://arxiv.org/abs/2001.04643) and [string-specific guitar synthesis](https://researchdiscovery.drexel.edu/esploro/outputs/conferenceProceeding/A-Differentiable-Acoustic-Guitar-Model-for/991021227641304721) show how separately controllable pitched components, noise and room response support expressive sound. Ebi exposes these controls directly to scripts and requires no trained weights.

## Measuring rendering speed

The CLI reports score preparation separately from audio rendering. For a WAV export, divide `frames / sample_rate` by `render_micros / 1000000` to get the rendering speed relative to playback. This includes the mix and file write. It does not establish that a live audio callback will always meet its deadline.

To stress the resonator bank, try 16, 64, 128 and 256 simultaneous voices. Each voice drives 64 stereo modes with an independent noise stream. Run several times with `--json` and compare medians at the same system load.

```ebi
let voices = 128
let modes = range(64).map(
  fn (i: Number): ResonantMode {
    return ResonantMode(80 + 41 * i, 3s, 0.0009)
  },
)
Audio(
  children = range(voices).map(
    fn (i: Number): Audio {
      return Synth(30, 2s, wave = "noise", seed = i + 18, gain = 0.015, effects = [Resonate(modes, 1)])
    },
  ),
)
```

The current implementation runs on CPU SIMD. The best candidate for GPU work is a large bank of independent modes, where parallel computation can offset synchronization and data transfer. [Real-Time Modal Synthesis of Crash Cymbals](https://www.dafx.de/paper-archive/2019/DAFx2019_paper_48.pdf) explores this design. The [GPGPU Audio Benchmark Framework](https://dafx.de/paper-archive/2024/papers/DAFx24_paper_56.pdf) also measures callback latency, which matters for live playback.
