#!/usr/bin/env python3
"""Local CLI for testing Open Yukkuri vocal-tract TTS using compute-server/.venv."""
import argparse
from fractions import Fraction
from pathlib import Path
import sys
import time

import numpy as np
import soundfile

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "src"))

from api.tts.yukkuri import CHARACTER_SAMPLE_RATES, OpenYukkuriSynthesizer, SynthesisParams, VOICE_PRESETS


def main() -> None:
    p = argparse.ArgumentParser(description="Synthesize speech with Open Yukkuri TTS")
    p.add_argument("text", help="Text to synthesize")
    p.add_argument("-o", "--output", type=Path, default=Path("open_yukkuri.wav"), help="Output WAV path")
    p.add_argument("-l", "--lang", default="auto", choices=["auto", "ja", "en", "zh", "es", "fr", "de", "it", "ko", "ru", "ipa"])
    p.add_argument("-v", "--voice", default="f1", choices=list(VOICE_PRESETS))
    p.add_argument("-c", "--character", default="classic", choices=list(CHARACTER_SAMPLE_RATES))
    p.add_argument("--speed", type=float, default=1.0, help="Speed factor (0.25..5.0)")
    p.add_argument("--duration", type=float, default=None, help="Target duration in seconds")
    p.add_argument("--pitch", type=float, default=1.0, help="Pitch multiplier (0.4..2.5)")
    p.add_argument("--accent", type=float, default=1.0, help="Intonation strength (0.0..2.0)")
    p.add_argument("--timbre", type=float, default=1.0, help="Vocal tract scale (0.7..1.4)")
    p.add_argument("--breathiness", type=float, default=0.05, help="Breathiness (0.0..0.5)")
    p.add_argument("--show-phonemes", action="store_true", help="Print parsed IPA/pitch events")
    args = p.parse_args()

    synth = OpenYukkuriSynthesizer()
    t0 = time.perf_counter()
    events = synth.phonemize(args.text, args.lang)
    if args.show_phonemes:
        print("Phonemes:", " ".join(f"{e.symbol}({e.pitch_st:+.1f})" for e in events))
    params = SynthesisParams(
        voice=args.voice,
        character=args.character,
        speed_factor=Fraction(args.speed).limit_denominator(1000),
        duration=Fraction(args.duration).limit_denominator(1000) if args.duration is not None else None,
        pitch=args.pitch,
        accent=args.accent,
        timbre=args.timbre,
        breathiness=args.breathiness,
    )
    wav, sr, used_speed = synth.synthesize_events(events, params)
    dt_ms = (time.perf_counter() - t0) * 1000.0
    args.output.parent.mkdir(parents=True, exist_ok=True)
    soundfile.write(args.output, wav, sr, subtype="PCM_16")
    dur = len(wav) / sr
    rms_db = 20.0 * np.log10(float(np.sqrt(np.mean(wav * wav))) + 1e-12)
    peak_db = 20.0 * np.log10(float(np.max(np.abs(wav))) + 1e-12)
    print(f"Wrote {args.output} ({dur:.2f}s @ {sr} Hz, speed={float(used_speed):.3f}x, rms={rms_db:.1f} dBFS, peak={peak_db:.1f} dBFS) in {dt_ms:.1f} ms")


if __name__ == "__main__":
    main()
