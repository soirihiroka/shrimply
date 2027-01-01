//! Audio constructors use the same Ika layout as visual actions.
use super::*;
use crate::prelude::{ArgMap, Parameter};
use ebi_core::audio::{Bus, Effect, Equalizer, Event, Mode, Source, Voice};
use ebi_core::math::audio::physical::{self, Driver, Hole, Instrument, Vowel};

fn component(
    out: &mut Vec<Builtin>,
    name: &'static str,
    doc: &'static str,
    params: Vec<Parameter>,
) -> Type {
    let ty = Type::record(params.iter().map(|p| (p.name, p.ty.clone())));
    out.push(Builtin::pure(
        name,
        doc,
        params,
        ty.clone(),
        |_, args, _| Ok(Value::Record(args.clone())),
    ));
    ty
}

pub(super) fn register(out: &mut Vec<Builtin>) {
    let tempo = component(
        out,
        "Tempo",
        "A change in quarter notes per minute at an absolute beat.",
        params!["beat":Type::number(),"bpm":Type::number()],
    );
    let mode = component(
        out,
        "ResonantMode",
        "A resonance with frequency in Hz, time to decay by 60 dB and signed gain.",
        params!["hz":Type::number(),"decay":Type::duration(),"gain":Type::number()],
    );
    let effects = Type::union_of([
        component(
            out,
            "Convolution",
            "Convolve a bus with a mono or stereo 48 kHz impulse response.",
            params!["impulse":Type::Animation,"mix":Type::number()],
        ),
        component(
            out,
            "Equalizer",
            "Parametric band or shelf, frequency in Hz and gain in dB.",
            params!["shape":Type::string_choices(["bell","low_shelf","high_shelf"]),"hz":Type::number(),"db":Type::number(),"q":Type::number()],
        ),
        component(
            out,
            "Compressor",
            "Linked stereo peak compressor, with a bus sidechain when specified.",
            params!["threshold":Type::number(),"ratio":Type::number(),"attack":Type::duration(),"release":Type::duration(),"makeup":Type::number()],
        ),
        component(
            out,
            "Fader",
            "Stereo level and balance. A curve follows note or mix time.",
            params!["level":Type::union_of([Type::number(),Type::curve(Type::number())]),"pan":Type::number()],
        ),
        component(
            out,
            "Chorus",
            "Stereo modulation in Hz, depth in milliseconds.",
            params!["chorus_hz":Type::number(),"depth_ms":Type::number(),"mix":Type::number()],
        ),
        component(
            out,
            "Resonate",
            "Excite a parallel bank of damped resonances.",
            params!["modes":Type::list(mode),"mix":Type::number()],
        ),
        component(
            out,
            "AudioFilter",
            "A resonant filter with fixed or keyframed frequency in Hz.",
            params!["filter":Type::string_choices(["lowpass","highpass"]),"cutoff":Type::union_of([Type::number(),Type::curve(Type::number())]),"q":Type::number()],
        ),
        component(
            out,
            "Echo",
            "Delayed signal with cross-channel feedback.",
            params!["delay":Type::duration(),"feedback":Type::number(),"mix":Type::number()],
        ),
        component(
            out,
            "RingMod",
            "Multiply by a cosine at the given frequency in Hz.",
            params!["ring_hz":Type::number(),"mix":Type::number()],
        ),
        component(
            out,
            "Wavefold",
            "Drive into a periodic triangular transfer function.",
            params!["fold":Type::number()],
        ),
    ]);
    let bus_args = params!["name":Type::String,"effects":Type::list(effects.clone()),?"output":Type::String,?"aux":Type::String,?"send":Type::number(),?"sidechain":Type::String];
    let bus = Type::record(bus_args.iter().map(|p| (p.name, p.ty.clone())));
    out.push(Builtin::pure(
        "Bus",
        "Shared processor chain with optional output, auxiliary send and sidechain source.",
        bus_args,
        bus.clone(),
        |_, args, _| {
            let mut values = args.clone();
            for k in ["output", "aux", "sidechain"] {
                values.entry(k.into()).or_insert(Value::String("".into()));
            }
            values.entry("send".into()).or_insert(Value::scalar(0));
            Ok(Value::Record(values))
        },
    ));
    let common = || {
        params![
            ?"route":Type::list(bus.clone()),
            ?"gain":Type::number(), ?"pan":Type::number(), ?"pitch":Type::number(),
            ?"pitch_curve":Type::curve(Type::number()), ?"gain_curve":Type::curve(Type::number()),
            ?"bend":Type::number(), ?"glide":Type::duration(), ?"vibrato":Type::number(),
            ?"rate":Type::number(), ?"attack":Type::duration(), ?"decay":Type::duration(),
            ?"sustain":Type::number(), ?"release":Type::duration(), ?"cutoff":Type::number(),
            ?"drive":Type::number(), ?"send":Type::number(), ?"effects":Type::list(effects.clone()),
        ]
    };
    let hole = component(
        out,
        "ToneHole",
        "Finger hole at a fractional bore position from the mouth. Opening is a fraction of exposed area.",
        params!["position":Type::number(),"diameter_mm":Type::number(),"opening":Type::union_of([Type::number(),Type::curve(Type::number())])],
    );
    let vowel = Type::string_choices(["a", "e", "i", "o", "u", "neutral"]);
    for (name, driver, extra, doc) in [
        (
            "Drum",
            Driver::Strike(36),
            params![?"quality":Type::string_choices(["realtime","studio"])],
            "Strike a drum by MIDI key. Adjust tension, mass, radius, contact, head coupling, wires, overhead microphones and render quality.",
        ),
        (
            "StringVoice",
            Driver::Pick,
            params![?"driver":Type::string_choices(["pick","hammer","bow"])],
            "Simulate a stiff string with selectable contact, pickup, losses and excitation.",
        ),
        (
            "WindVoice",
            Driver::Jet,
            params![?"driver":Type::string_choices(["jet","reed","lip"]),?"holes":Type::list(hole)],
            "Couple a jet, moving reed or lips to a bidirectional bore with optional tone holes.",
        ),
        (
            "VocalVoice",
            Driver::Vocal(Vowel::A, Vowel::A),
            params![?"vowel":vowel.clone(),?"to_vowel":vowel,?"articulation":Type::curve(Type::number())],
            "Drive a variable-area oral tract with pressure-driven vocal folds.",
        ),
    ] {
        let mut inputs = if name == "Drum" {
            params!["key":Type::number(),?"duration":Type::duration(),?"choke":Type::curve(Type::number())]
        } else {
            params!["note":Type::number(),"duration":Type::duration(),?"motion":Type::curve(Type::number())]
        };
        inputs.extend(extra);
        inputs.push(opt("seed", Type::number()));
        inputs.extend(
            driver
                .parameters()
                .iter()
                .map(|p| opt(p.name, Type::number())),
        );
        inputs.extend(common());
        out.push(Builtin::pure(name, doc, inputs, Type::Animation, construct));
    }
    let measurement = Type::record([
        ("name", Type::String),
        ("value", Type::number()),
        ("gradient", Type::number()),
    ]);
    let take = Type::record([("target", Type::Animation), ("initial", Type::Animation)]);
    let fit_result = Type::record([
        ("voice", Type::Animation),
        ("initial_loss", Type::number()),
        ("loss", Type::number()),
        ("parameters", Type::list(measurement)),
    ]);
    register_builtins! {out;
        pure "beat_time"("beat":Type::number(),"tempo":Type::list(tempo),?"swing":Type::number())
            -> Type::duration(), beat_time, "Get the time of a fractional beat under a tempo map, optionally swinging the offbeat.";
        pure "fit_voice"("target":Type::Animation,"initial":Type::Animation,"parameters":Type::list(Type::String),?"iterations":Type::number(),?"takes":Type::list(take))
            -> fit_result, fit_voice, "Fit shared controls to one or more dry physical notes and 48 kHz WAV targets. Use zero iterations for the loss and its gradients.";
        pure "Synth"("note":Type::number(),"duration":Type::duration(),
            ?"wave":Type::string_choices(["sine","triangle","saw","pulse","noise","pluck"]),
            ?"harmonics":Type::list(Type::number()), ?"width":Type::number(), ?"damping":Type::number(),
            ?"tables":Type::list(Type::list(Type::number())), ?"morph":Type::curve(Type::number()),
            ?"fm_curve":Type::curve(Type::number()), ?"fm":Type::number(), ?"ratio":Type::number(), ?"seed":Type::number(), ..common())
            -> Type::Animation, construct, "Synthesize a MIDI note with a fractional pitch, a plucked string or oscillator, envelope, glide, FM, vibrato, tone, overdrive, pan and room send.";
        source "WavSample"("src":Type::String, ?"duration":Type::duration(), ?"looping":Type::Bool,?"stretch":Type::number(),?"grain":Type::duration(), ..common())
            -> Type::Animation, construct, "Play a mono or stereo PCM WAV. Pitch is in semitones and changes playback speed. Set a duration to trim or extend a looping sample.";
        access "Arrange"("intro":Type::Animation,"phrases":Type::list(Type::Animation),"ending":Type::Animation,?"duration":duration_type())
            -> Type::Animation, construct, "Keep the intro and ending, cycling through complete musical phrases to fit the requested duration. Use match_parent to resize with the host.";
    }
}

fn construct(name: &str, args: &ArgMap, mut context: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let source = match name {
        "Arrange" => {
            let mut total = Fraction::from(0);
            for section in sections(a)? {
                let plan = as_plan(section)?;
                let plan::Extent::Finite(d) = plan.measure().map_err(|e| e.to_string())? else {
                    return Err("Arrange needs finite sections".into());
                };
                total = math::timeline_end(total, d)?;
            }
            return sized_effect(
                name,
                args.clone(),
                total,
                Default::default(),
                Default::default(),
            );
        }
        "Drum" | "StringVoice" | "WindVoice" | "VocalVoice" => {
            let driver = match name {
                "Drum" => Driver::Strike(
                    u8::try_from(a.usize_or("key", 36)?)
                        .ok()
                        .filter(|&k| k <= 127)
                        .ok_or("drum key must be 0..127")?,
                ),
                "VocalVoice" => {
                    let vowel = |v: &str| match v {
                        "a" => Ok(Vowel::A),
                        "e" => Ok(Vowel::E),
                        "i" => Ok(Vowel::I),
                        "o" => Ok(Vowel::O),
                        "u" => Ok(Vowel::U),
                        "neutral" => Ok(Vowel::Neutral),
                        _ => Err("unknown vowel"),
                    };
                    if a.opt("to_vowel").is_some() != a.opt("articulation").is_some() {
                        return Err(
                            "provide both to_vowel and articulation for a transition".into()
                        );
                    }
                    let from = a.str_or("vowel", "a")?;
                    Driver::Vocal(vowel(from)?, vowel(a.str_or("to_vowel", from)?)?)
                }
                _ => {
                    match a.str_or("driver", if name == "StringVoice" { "pick" } else { "jet" })? {
                        "pick" => Driver::Pick,
                        "hammer" => Driver::Hammer,
                        "bow" => Driver::Bow,
                        "jet" => Driver::Jet,
                        "reed" => Driver::Reed,
                        "lip" => Driver::Lip,
                        _ => return Err("unknown physical excitation".into()),
                    }
                }
            };
            if matches!(driver, Driver::Pick | Driver::Hammer) && a.opt("motion").is_some() {
                return Err("motion requires a bow, breath or vocal driver".into());
            }
            let reference_hz = physical::frequency(a.f64_in("note", 0., 127., 69.)?);
            let params = driver
                .parameters()
                .iter()
                .map(|p| {
                    let default = if p.name == "length_mm" {
                        physical::bore_length(driver, reference_hz)
                    } else {
                        p.default
                    };
                    a.f64_in(p.name, p.min, p.max, default)
                })
                .collect::<Result<_, _>>()?;
            let mut holes = Vec::new();
            if let Some(items) = a.opt_list("holes")? {
                if items.len() > 12 {
                    return Err("at most 12 tone holes per bore".into());
                }

                for item in items {
                    let h = Args::new(item.fields()?);
                    let position = h.f64_in("position", 0.01, 0.99, 0.5)?;
                    let (opening, opening_curve) = if matches!(h.req("opening")?, Value::Curve(_)) {
                        context.charge_work(math::audio::CONTROL_SEGMENTS + 1)?;
                        (0., controls(h, "opening", 0.0..=1.0)?)
                    } else {
                        (h.f64_in("opening", 0., 1., 1.)?, None)
                    };
                    holes.push(Hole {
                        position,
                        diameter_mm: h.f64_in("diameter_mm", 0.5, 30., 6.)?,
                        opening,
                        opening_curve,
                    });
                }
            }
            let instrument = Instrument {
                driver,
                studio: a.str_or("quality", "realtime")? == "studio",
                params,
                reference_hz,
                holes: holes.into(),
                articulation: controls(a, "articulation", 0.0..=1.0)?,
                motion: if matches!(driver, Driver::Strike(_)) {
                    controls(a, "choke", 0.0..=1.0)?
                } else {
                    controls(
                        a,
                        "motion",
                        if driver == Driver::Bow {
                            -2.0..=2.0
                        } else {
                            0.0..=2.0
                        },
                    )?
                },
            };
            instrument.validate()?;
            Source::Physical(instrument)
        }
        "WavSample" => {
            let Value::Animation(asset) = a.req("asset")? else {
                return Err("missing WAV asset".into());
            };
            let Node::Sound { voice, .. } = asset.node.as_ref() else {
                return Err("invalid WAV asset".into());
            };
            voice.source.clone()
        }
        _ if a.opt("tables").is_some() => {
            let tables = a.list("tables")?;
            if !(1..=32).contains(&tables.len()) {
                return Err("supply 1..32 wavetables".into());
            }
            let cycles = tables
                .iter()
                .map(|v| {
                    let points = v.list()?;
                    if !(2..=4096).contains(&points.len()) {
                        return Err("a wavetable needs 2..4096 amplitudes".into());
                    }
                    context.charge_work(points.len())?;
                    amplitudes(points)
                })
                .collect::<Result<_, _>>()?;
            Source::Tables {
                cycles,
                morph: controls(a, "morph", 0.0..=1.0)?,
            }
        }
        _ if a.opt("harmonics").is_some() => {
            let h = a.list("harmonics")?;
            if !(1..=64).contains(&h.len()) {
                return Err("use 1..64 harmonic amplitudes".into());
            }
            Source::Harmonics(amplitudes(h)?)
        }
        _ => match a.str_or("wave", "sine")? {
            "sine" => Source::Sine,
            "triangle" => Source::Triangle,
            "saw" => Source::Saw,
            "pulse" => Source::Pulse,
            "noise" => Source::Noise,
            "pluck" => Source::Pluck,
            _ => return Err("unknown oscillator".into()),
        },
    };
    if ["wave", "harmonics", "tables"]
        .iter()
        .filter(|k| a.opt(k).is_some())
        .count()
        > 1
    {
        return Err("choose only one of wave, harmonics or tables".into());
    }
    if a.opt("morph").is_some() && a.opt("tables").is_none() {
        return Err("morph requires tables".into());
    }
    if a.opt("fm").is_some() && a.opt("fm_curve").is_some() {
        return Err("choose either fm or fm_curve".into());
    }
    let lanes = [
        "pitch_curve",
        "gain_curve",
        "morph",
        "fm_curve",
        "motion",
        "choke",
        "articulation",
    ]
    .iter()
    .filter(|k| a.opt(k).is_some())
    .count();
    context.charge_work(lanes * (math::audio::CONTROL_SEGMENTS + 1))?;
    let mut route = Vec::new();
    if let Some(items) = a.opt_list("route")? {
        if items.len() > 16 {
            return Err("at most 16 bus definitions per route".into());
        }
        for item in items {
            let b = Args::new(item.fields()?);
            let name = b.str("name")?;
            let aux = b.str("aux")?;
            let send = b.f64_in("send", 0., 4., 0.)? as f32;
            if name.trim().is_empty() || name.len() > 128 {
                return Err("bus names require 1..128 bytes".into());
            }
            if aux.is_empty() && send != 0. {
                return Err("a bus send requires an aux destination".into());
            }
            route.push(Bus {
                name: name.into(),
                effects: processors(b, &mut context)?,
                output: b.str("output")?.into(),
                aux: aux.into(),
                send,
                sidechain: b.str("sidechain")?.into(),
            })
        }
    }
    sound(args, source, processors(a, &mut context)?, route.into())
}

fn amplitudes(points: &Values) -> Result<Arc<[f32]>, String> {
    points
        .iter()
        .map(|v| {
            let x = math::to_f64(v.number()?.value)?;
            if x.abs() > 4. {
                return Err(String::from("amplitude must be in -4..4"));
            }
            Ok(x as f32)
        })
        .collect()
}

fn controls(
    a: Args<'_>,
    key: &str,
    range: std::ops::RangeInclusive<f32>,
) -> Result<Option<Arc<[f32]>>, String> {
    match a.opt(key) {
        None => Ok(None),
        Some(Value::Curve(curve)) => math::audio::control_points(curve, range).map(Some),
        _ => Err(format!("{key} needs Curve<Number>")),
    }
}

fn processors(a: Args<'_>, context: &mut Context<'_>) -> Result<Box<[Effect]>, String> {
    let mut delay_total = Fraction::from(0);
    let Some(items) = a.opt_list("effects")? else {
        return Ok(Box::default());
    };
    if items.len() > 8 {
        return Err("at most 8 effects per voice".into());
    }
    items
        .iter()
        .map(|item| {
            let fx = Args::new(item.fields()?);
            let num = |key, lo, hi| fx.f64_in(key, lo, hi, lo).map(|x| x as f32);
            let mix = || num("mix", 0., 1.);
            Ok(if let Some(asset) = fx.opt("impulse") {
                if a.opt("name").is_none() {
                    return Err("Convolution belongs on a shared Bus".into());
                }
                let Node::Sound { voice, .. } = as_plan(asset)?.node.as_ref() else {
                    return Err("expected an impulse WAV".into());
                };
                let Source::Sample {
                    frames,
                    revision,
                    rate,
                    ..
                } = &voice.source
                else {
                    return Err("expected an impulse WAV".into());
                };
                if *rate != audio::RATE || frames.len() > audio::RATE as usize * 6 {
                    return Err("use a 48 kHz impulse up to six seconds".into());
                }
                Effect::Convolution {
                    revision: revision.clone(),
                    impulse: frames.clone(),
                    mix: mix()?,
                }
            } else if let Some(shape) = fx.opt_str("shape")? {
                Effect::Eq {
                    shape: match shape {
                        "bell" => Equalizer::Bell,
                        "low_shelf" => Equalizer::LowShelf,
                        "high_shelf" => Equalizer::HighShelf,
                        _ => return Err("unknown EQ shape".into()),
                    },
                    hz: num("hz", 20., 20000.)?,
                    q: num("q", 0.1, 20.)?,
                    db: num("db", -36., 36.)?,
                }
            } else if fx.opt("threshold").is_some() {
                let time = |key| {
                    let d = fx.fraction(key, Unit::Duration)?;
                    if d <= 0.into() || d > 10.into() {
                        Err("compressor time must be positive and at most 10s".to_owned())
                    } else {
                        Ok(d)
                    }
                };
                Effect::Compressor {
                    threshold: num("threshold", -100., 0.)?,
                    ratio: num("ratio", 1., 100.)?,
                    attack: time("attack")?,
                    release: time("release")?,
                    makeup: num("makeup", -48., 48.)?,
                }
            } else if let Some(level) = fx.opt("level") {
                let (gain, curve) = if matches!(level, Value::Curve(_)) {
                    context.charge_work(math::audio::CONTROL_SEGMENTS + 1)?;
                    (1., controls(fx, "level", 0.0..=8.0)?)
                } else {
                    (num("level", 0., 8.)?, None)
                };
                Effect::Fader {
                    gain,
                    curve,
                    pan: num("pan", -1., 1.)?,
                }
            } else if fx.opt("chorus_hz").is_some() {
                Effect::Chorus {
                    rate: num("chorus_hz", 0.01, 20.)?,
                    depth: num("depth_ms", 0., 11.)?,
                    mix: mix()?,
                }
            } else if let Some(list) = fx.opt_list("modes")? {
                if !(1..=64).contains(&list.len()) {
                    return Err("Resonate needs 1..64 modes".into());
                }
                context.charge_work(list.len())?;
                let modes = list
                    .iter()
                    .map(|item| {
                        let m = Args::new(item.fields()?);
                        let decay = math::audio::frame(m.fraction("decay", Unit::Duration)?)?;
                        if !(1..=i64::from(audio::RATE) * 60).contains(&decay) {
                            return Err(String::from(
                                "ResonantMode decay must be positive and at most 60s",
                            ));
                        }
                        Ok(Mode {
                            decay_frames: decay as u32,
                            hz: m.f64_in("hz", 20., 20000., 440.)? as f32,
                            gain: m.f64_in("gain", -4., 4., 1.)? as f32,
                        })
                    })
                    .collect::<Result<_, String>>()?;
                Effect::Bank { modes, mix: mix()? }
            } else if let Some(filter) = fx.opt_str("filter")? {
                let (cutoff, sweep) = match fx.req("cutoff")? {
                    Value::Curve(c) => {
                        context.charge_work(math::audio::CONTROL_SEGMENTS + 1)?;
                        let points = math::audio::control_points(c, 20.0..=20000.0)?;
                        (points[0], Some(points))
                    }
                    _ => (num("cutoff", 20., 20000.)?, None),
                };
                Effect::Filter {
                    high: filter == "highpass",
                    cutoff,
                    sweep,
                    q: num("q", 0.1, 20.)?,
                }
            } else if fx.opt("delay").is_some() {
                let delay = fx.fraction("delay", Unit::Duration)?;
                delay_total = math::timeline_end(delay_total, delay)?;
                if delay <= 0.into() || delay_total > 1.into() {
                    return Err("use positive echo delays totaling at most 1s".into());
                }
                Effect::Echo {
                    delay,
                    feedback: num("feedback", -0.98, 0.98)?,
                    mix: mix()?,
                }
            } else if fx.opt("ring_hz").is_some() {
                Effect::Ring {
                    hz: num("ring_hz", 0., 20000.)?,
                    mix: mix()?,
                }
            } else {
                fx.req("fold")?;
                Effect::Fold(num("fold", 0., 64.)?)
            })
        })
        .collect()
}

pub(crate) fn sound(
    args: &ArgMap,
    mut source: Source,
    effects: Box<[Effect]>,
    route: Box<[Bus]>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let time = |key, default| {
        crate::timing::Timing {
            default,
            ..Default::default()
        }
        .value(a.get(key))
    };
    let ms = |n: u64| Fraction::new(n, 1000u64);
    let num = |key, min, max, default| a.f64_in(key, min, max, default).map(|x| x as f32);
    let pitch = num("pitch", -48., 48., 0.)?;
    let (base, natural, gain) = if let Source::Sample {
        rate,
        frames,
        looping,
        grains,
        ..
    } = &mut source
    {
        *looping = a.bool_or("looping", false)?;
        let length = if a.opt("stretch").is_some() || a.opt("grain").is_some() {
            let stretch = if a.opt("stretch").is_some() {
                a.fraction("stretch", Unit::Number)?
            } else {
                1.into()
            };
            if stretch < Fraction::new(1u64, 16u64) || stretch > 16.into() {
                return Err("stretch must be between 1/16 and 16".into());
            }
            let window = time("grain", ms(70))?;
            if window < ms(4) || window > ms(500) {
                return Err("grain must be between 4 and 500ms".into());
            }
            *grains = Some(audio::Grains { stretch, window });
            math::arithmetic(
                "*",
                math::audio::sample_duration(frames.len(), *rate, 0.)?,
                stretch,
            )?
        } else {
            math::audio::sample_duration(frames.len(), *rate, pitch)?
        };
        (0., length, std::f32::consts::SQRT_2)
    } else if let Source::Physical(Instrument {
        driver: Driver::Strike(key),
        params,
        ..
    }) = &source
    {
        (
            69.,
            ms((f64::from(math::audio::drum::tail(*key)) * params[2]).ceil() as u64),
            0.42,
        )
    } else {
        (num("note", 0., 127., 69.)?, 0.into(), 0.2)
    };
    let duration = time("duration", natural)?;
    if duration <= 0.into() {
        return Err("audio duration must be positive".into());
    }
    let drum = source.drum_key().is_some();
    let v = Voice {
        route,
        effects,
        fm_curve: controls(a, "fm_curve", 0.0..=32.0)?,
        pitch_curve: controls(a, "pitch_curve", -48.0..=48.0)?,
        gain_curve: controls(a, "gain_curve", 0.0..=8.0)?,
        source,
        pitch: base + pitch,
        bend: num("bend", -48., 48., 0.)?,
        glide: a
            .opt("glide")
            .map(|_| time("glide", duration))
            .transpose()?,
        vibrato: num("vibrato", 0., 12., 0.)?,
        rate: num("rate", 0., 100., 5.)?,
        gain: num("gain", 0., 8., gain.into())?,
        pan: num("pan", -1., 1., 0.)?,
        attack: time("attack", if drum { ms(0) } else { ms(2) })?,
        decay: time("decay", ms(100))?,
        sustain: num("sustain", 0., 1., 1.)?,
        release: time("release", ms(8))?,
        cutoff: num("cutoff", 20., 24000., 20000.)?,
        drive: num("drive", 0., 64., 0.)?,
        send: num("send", 0., 2., 0.)?,
        width: num("width", 0.01, 0.99, 0.25)?,
        damping: num("damping", 0., 1., 0.35)?,
        fm: num("fm", 0., 32., 0.)?,
        ratio: num("ratio", 0.001, 32., 1.)?,
        seed: u32::try_from(a.usize_or("seed", 1)?).map_err(|_| "seed must fit u32")?,
    };
    if (v.fm != 0. || v.fm_curve.is_some()) && matches!(v.source, Source::Pluck | Source::Noise) {
        return Err("FM requires a periodic oscillator".into());
    }
    Ok(note(v, duration))
}

fn note(v: Voice, duration: Fraction) -> Value {
    Value::Animation(Arc::new(plan::Animation::new(Node::Sound {
        voice: Arc::new(v),
        duration,
    })))
}

fn take(args: Args<'_>) -> Result<physical::Take<'_>, String> {
    let Node::Sound {
        voice: initial,
        duration,
    } = as_plan(args.req("initial")?)?.node.as_ref()
    else {
        return Err("initial must be a single physical note".into());
    };
    let Node::Sound { voice: target, .. } = as_plan(args.req("target")?)?.node.as_ref() else {
        return Err("target must be a WavSample".into());
    };
    Ok(physical::Take {
        initial,
        target: &target.source,
        duration: *duration,
    })
}

fn fit_voice(_: &str, args: &ArgMap, mut context: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let mut takes = vec![take(a)?];
    if let Some(extra) = a.opt_list("takes")? {
        if extra.len() > 7 {
            return Err("provide at most seven additional takes".into());
        }
        for item in extra {
            takes.push(take(Args::new(item.fields()?))?);
        }
    }
    let names = a
        .list("parameters")?
        .iter()
        .map(Value::string)
        .collect::<Result<Vec<_>, _>>()?;
    let iterations = a.usize_or("iterations", 48)?;
    for t in &takes {
        context.charge_work(t.work(iterations)?)?;
    }
    let fit = physical::fit_many(&takes, &names, iterations)?;
    let scalar = |x| math::functions::approximate(x).map(Value::scalar);
    let mut params = Vec::new();
    for (name, value, gradient) in fit.params {
        params.push(Value::record([
            ("name", Value::String(name.into())),
            ("value", scalar(value)?),
            ("gradient", scalar(gradient)?),
        ]));
    }
    Ok(Value::record([
        ("voice", note(fit.voice, takes[0].duration)),
        ("initial_loss", scalar(fit.initial_loss)?),
        ("loss", scalar(fit.loss)?),
        ("parameters", Value::List(params.into())),
    ]))
}

fn as_plan(value: &Value) -> Result<&plan::Animation, String> {
    if let Value::Animation(plan) = value {
        Ok(plan)
    } else {
        Err("expected an Audio plan".into())
    }
}
fn sections(a: Args<'_>) -> Result<impl Iterator<Item = &Value>, String> {
    let phrases = a.list("phrases")?;
    if phrases.is_empty() {
        return Err("Arrange needs at least one phrase".into());
    }
    Ok(std::iter::once(a.req("intro")?)
        .chain(phrases.iter())
        .chain(std::iter::once(a.req("ending")?)))
}

pub(super) fn arrange(args: &ArgMap, mut context: Context<'_>) -> Result<(), String> {
    let mut parts = Vec::new();
    let mut lengths = Vec::new();
    let mut budget = plan::MAX_PLAN_NODES;
    for section in sections(Args::new(args))? {
        let layout = as_plan(section)?
            .layout(None, budget)
            .map_err(|e| e.to_string())?;
        let duration = layout.duration.ok_or("Arrange needs finite sections")?;
        budget = budget
            .checked_sub(layout.placements.len())
            .ok_or("score exceeds layout budget")?;
        context.charge_work(layout.placements.len())?;
        let mut notes = Vec::new();
        for p in &layout.placements {
            match p.animation.node.as_ref() {
                Node::Sound { voice, .. } => notes.push(Event::at(p, voice.clone())?),
                Node::Hold(Some(_)) | Node::Container(_) | Node::Repeat { count: Some(_), .. } => {}
                _ => {
                    return Err(
                        "Arrange accepts notes, samples, rests and finite audio groups".into(),
                    );
                }
            }
        }
        parts.push(notes);
        lengths.push(duration);
    }
    let fit = math::audio::fit(&lengths, context.duration)?;
    for (index, offset) in fit.order {
        context.charge_work(parts[index].len() + 1)?;
        for event in &parts[index] {
            if context.animation.audio.len() >= plan::MAX_PLAN_NODES {
                return Err("score exceeds event budget".into());
            }
            context.animation.audio.push_back(event.placed(
                *context.cursor,
                offset,
                fit.scale,
                context.clip,
                context.cycle,
            )?);
        }
    }
    Ok(())
}

fn beat_time(_: &str, args: &ArgMap, mut context: Context<'_>) -> Result<Value, String> {
    let a = Args::new(args);
    let changes = a.list("tempo")?;
    context.charge_work(changes.len())?;
    let mut map = Vec::with_capacity(changes.len());
    for entry in changes {
        let b = Args::new(entry.fields()?);
        map.push((
            b.fraction("beat", Unit::Number)?,
            b.fraction("bpm", Unit::Number)?,
        ));
    }
    let swing = if a.opt("swing").is_some() {
        a.fraction("swing", Unit::Number)?
    } else {
        Fraction::new(1u64, 2u64)
    };
    math::audio::beat_time(a.fraction("beat", Unit::Number)?, swing, &map).map(Value::duration)
}
