#!/usr/bin/env python3
"""Frozen quality comparison: Google ViSQOL v3.3.3 audio mode, AAC-LC."""
import csv
import hashlib
import importlib.util
import json
import sys
import tempfile
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location(
    "aac_benchmark", ROOT / "vendor/libcodec/shrimply-aac/benchmark.py"
)
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)

ENCODERS = ("shrimply", "libfdk_aac")
BRACKETS = (48, 64, 80, 96, 128, 160, 192, 224, 256, 320)
MATCHED = (64_000, 96_000, 128_000, 192_000, 256_000)


def main():
    encoder, visqol, model = [Path(arg).resolve() for arg in sys.argv[1:4]]
    files = [Path(arg).resolve() for arg in sys.argv[4:]]
    assert len(files) == 6, files
    assert {file.stem for file in files} == {"32", "36", "43", "55", "65", "68"}
    rows = []
    with tempfile.TemporaryDirectory(prefix="aac-visqol-") as folder:
        raw, adts, reference_wav, decoded_raw, decoded_wav, score_csv = (
            Path(folder) / name for name in
            ("source.f32", "output.aac", "reference.wav", "decoded.f32", "decoded.wav", "score.csv")
        )
        # Calibrate one joint L/R delay per codec on independent broadband PCM.
        delays = bench.calibrate_delays(encoder, raw, adts, ENCODERS)
        pcm = ("-f", "f32le", "-ar", str(bench.RATE), "-ac", "2")
        for file in files:
            reference = np.asarray(bench.decode(file), dtype="<f4")
            assert len(reference) == 8 * bench.RATE, (file, len(reference))
            data = reference.tobytes()
            raw.write_bytes(data)
            bench.ffmpeg(*pcm, "-i", raw, "-c:a", "pcm_s16le", reference_wav)
            for bitrate in BRACKETS:
                for codec in ENCODERS:
                    bench.run(*bench.encode_command(encoder, raw, adts, codec, bitrate * 1000))
                    lag, decoded = bench.align(reference, bench.decode(adts), delays[codec])
                    decoded_raw.write_bytes(decoded.astype("<f4").tobytes())
                    bench.ffmpeg(*pcm, "-i", decoded_raw, "-c:a", "pcm_s16le", decoded_wav)
                    score_csv.unlink(missing_ok=True)
                    # Omit --use_speech_mode: the default is the audio model.
                    bench.run(visqol, "--reference_file", reference_wav,
                              "--degraded_file", decoded_wav,
                              "--similarity_to_quality_model", model,
                              "--results_csv", score_csv)
                    with score_csv.open(newline="") as handle:
                        score = float(next(csv.DictReader(handle))["moslqo"])
                    assert np.isfinite(score), (file, codec, bitrate, score)
                    rows.append(dict(
                        item=file.stem, pcm_sha256=hashlib.sha256(data).hexdigest(),
                        encoder=codec, target_bps=bitrate * 1000,
                        duration_seconds=len(reference) / bench.RATE,
                        payload_bps=8 * bench.payload_size(adts) / (len(reference) / bench.RATE),
                        delay_samples=lag, visqol_moslqo=score,
                    ))
                    print(f"{file.stem} {codec} {bitrate} kb/s: {score:.6f}", file=sys.stderr)
    matched = [row for row in bench.matched_rates(rows)
               if row["interpolated_at_bps"] in MATCHED]
    report = dict(
        description="Frozen current encoder; six predeclared unused SQAM tracks, 4-12 second excerpts.",
        source_commit=bench.run("git", "rev-parse", "HEAD").decode().strip(),
        source_tree=bench.run("git", "rev-parse", "HEAD:vendor/libcodec/shrimply-aac/src").decode().strip(),
        sample_rate=bench.RATE, encoders=list(ENCODERS), target_brackets_kbps=list(BRACKETS),
        fdk_version="3.0.0", fdk_vbr=0, fdk_afterburner=1, profile="AAC-LC stereo",
        visqol_version="v3.3.3", visqol_mode="audio",
        visqol_model_sha256=hashlib.sha256(model.read_bytes()).hexdigest(),
        comparison="Log-payload-rate interpolation inside shared measured support only; no extrapolation.",
        calibrated_delay_samples=delays,
        ffmpeg=bench.run("ffmpeg", "-version").decode().splitlines()[:2],
        rows=rows, matched_rates=matched,
    )
    print(json.dumps(report, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
