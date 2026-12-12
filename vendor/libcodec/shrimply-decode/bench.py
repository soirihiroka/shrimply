"""Run locally from this directory after make. Uses only the Python standard library."""

import argparse
import csv
import functools
import itertools
import hashlib
import struct
import http.server
import os
from pathlib import Path
import queue
import shutil
import subprocess
import tempfile
import threading

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "target/h264"
WEB = OUT / "browser-run"
MODES = [
    "ffmpeg",
    "split",
    "fused",
    "sparse",
    "compact",
    "paired",
    "pipeline",
    "cached",
    "simd",
    "gpu_dc",
    "scatter",
    "optimized",
    "browser",
    "browser_grain",
]
PAIRS = {
    5: ("ffmpeg", "compact"),
    6: ("ffmpeg", "pipeline"),
    8: ("original", "simd"),
    9: ("simd", "gpu_dc"),
    10: ("gpu_dc", "scatter"),
    11: ("original", "optimized"),
    12: ("chromium", "chromium_wgpu"),
    13: ("chromium", "chromium_gpu_grain"),
}
SIZES = {"1080": (1920, 1080), "2160": (3840, 2160), "small": (320, 180)}


CODECS = ["h264", "hevc", "vp8", "vp9", "av1"]


def encode(name, w, h, args):
    key = f"aud=1:repeat-headers=1:keyint={args.gop}:min-keyint={args.gop}:scenecut=0:bframes=0:ref=1"
    if args.codec == "h264":
        params = (
            key + ":weightp=0:8x8dct=0:constrained-intra=1:"
            f"no-deblock=1:slices=6:cabac={int(not args.cavlc)}"
        )
        opts = ["libx264", "-preset", "veryfast", "-crf", "22", "-x264-params", params]
    elif args.codec == "hevc":
        params = (
            key
            + ":open-gop=0:pools=4:frame-threads=1:wpp=1:sao=1:ctu=32:log-level=error"
        )
        opts = ["libx265", "-preset", "ultrafast", "-crf", "25", "-x265-params", params]
    elif args.codec == "av1":
        opts = [
            "libaom-av1",
            "-cpu-used",
            "8",
            "-usage",
            "realtime",
            "-g",
            str(args.gop),
            "-keyint_min",
            str(args.gop),
            "-tiles",
            "2x2",
            "-lag-in-frames",
            "0",
            "-crf",
            "35",
        ]
        if not args.no_grain:
            opts += ["-aom-params", "film-grain-test=1"]
    else:
        opts = (
            ["libvpx", "-slices", "4"]
            if args.codec == "vp8"
            else ["libvpx-vp9", "-tile-columns", "2", "-row-mt", "1"]
        )
        opts += [
            "-g",
            str(args.gop),
            "-keyint_min",
            str(args.gop),
            "-auto-alt-ref",
            "0",
            "-lag-in-frames",
            "0",
            "-deadline",
            "realtime",
            "-cpu-used",
            "6",
            "-b:v",
            str(w * h * 5),
        ]
    source = (
        ["-i", args.source, "-vf", f"scale={w}:{h}"]
        if args.source
        else ["-f", "lavfi", "-i", f"testsrc2=s={w}x{h}:r=60"]
    )
    subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            *source,
            "-an",
            "-frames:v",
            str(args.frames),
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            *opts,
            "-threads",
            "6",
            "-f",
            "ivf" if args.codec in ("vp8", "vp9", "av1") else args.codec,
            "-y",
            WEB / name,
        ],
        check=True,
    )
    data = (WEB / name).read_bytes()
    if args.codec in ("vp8", "vp9", "av1"):
        count = struct.unpack_from("<I", data, 24)[0]
    else:
        aud = 9 if args.codec == "h264" else 70
        count = data.count(bytes([0, 0, 0, 1, aud]))
    if count != args.frames:
        raise ValueError("Unexpected frame count")
    print(name, len(data), hashlib.sha256(data).hexdigest(), flush=True)


def browser(name, params):
    replies = queue.Queue()

    class Handler(http.server.SimpleHTTPRequestHandler):
        def end_headers(self):
            self.send_header("Cross-Origin-Opener-Policy", "same-origin")
            self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
            super().end_headers()

        def log_message(self, *args):
            pass

        def do_POST(self):
            result = self.rfile.read(int(self.headers["Content-Length"])).decode()
            self.send_response(200)
            self.end_headers()
            replies.put(result)

    handler = functools.partial(Handler, directory=WEB)
    with (
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server,
        tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile,
    ):
        threading.Thread(target=server.serve_forever, daemon=True).start()
        url = f"http://127.0.0.1:{server.server_port}/index.html?{name}," + ",".join(
            map(str, params)
        )
        chrome = os.getenv("CHROME", "chromium-browser")
        command = [
            chrome,
            "--user-data-dir=" + profile,
            "--ozone-platform=x11",
            "--window-position=-2000,-2000",
            "--no-first-run",
            "--disable-background-networking",
            "--disable-accelerated-video-decode",
            "--disable-renderer-backgrounding",
            "--disable-background-timer-throttling",
            "--enable-unsafe-webgpu",
            "--enable-logging=stderr",
            "--enable-features=Vulkan",
            "--use-angle=vulkan",
            "--ignore-gpu-blocklist",
            url,
        ]
        with (
            (OUT / "browser.log").open("w") as log,
            subprocess.Popen(command, stderr=log) as proc,
        ):
            try:
                while True:
                    response = replies.get(timeout=1800)
                    if response.startswith("adapter"):
                        print(response, flush=True)
                    else:
                        return response
            finally:
                proc.terminate()
                proc.wait(timeout=10)
                server.shutdown()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--codec", choices=CODECS, default="h264")
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--source", type=Path)
    source.add_argument(
        "--fixture",
        "--annex-b",
        dest="fixture",
        type=Path,
        help="One trusted fixture previously encoded by this benchmark",
    )
    parser.add_argument("--frames", type=int, default=60)
    parser.add_argument("--gop", type=int, default=12)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--seeks", type=int, default=12)
    parser.add_argument("--sizes", nargs="+", choices=SIZES, default=["1080", "2160"])
    parser.add_argument(
        "--modes",
        type=int,
        nargs="+",
        choices=range(len(MODES)),
        default=None,
    )
    parser.add_argument(
        "--threads", type=int, nargs="+", choices=range(1, 7), default=[1, 6]
    )
    parser.add_argument("--runtime", choices=["native", "wasm", "both"], default="both")
    parser.add_argument(
        "--no-grain", action="store_true", help="AV1 control without film grain"
    )
    parser.add_argument(
        "--av1-delay",
        type=int,
        choices=range(7),
        default=0,
        help="dav1d parallel frames for both legs (0 auto, 1 low latency)",
    )
    parser.add_argument(
        "--av1-stock", action="store_true", help="Bypass custom AV1 WASM SIMD kernels"
    )
    parser.add_argument("--cavlc", action="store_true")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.output is None:
        args.output = OUT / (
            "results.csv" if args.codec == "h264" else f"{args.codec}.csv"
        )
    if args.modes is None:
        args.modes = range(5) if args.codec == "h264" else [5]
    if (args.no_grain or args.av1_delay or args.av1_stock) and args.codec != "av1":
        parser.error("--no-grain, --av1-delay and --av1-stock apply to AV1")
    if set(args.modes) & {12, 13}:
        if (
            args.codec != "av1"
            or args.runtime != "wasm"
            or args.av1_delay
            or args.av1_stock
        ):
            parser.error(
                "Browser mode requires --codec av1 --runtime wasm without dav1d overrides"
            )
        # Chromium controls its own thread count. Only validation uses six.
        args.threads = [6]
    elif args.codec != "h264" and (args.cavlc or set(args.modes) - {0, 4, 5, 7}):
        parser.error(
            "Only software, compact, paired and cached modes apply to other codecs"
        )
    if min(args.gop, args.frames, args.rounds, args.seeks) < 1:
        parser.error("GOP, frame, round and seek counts must be positive")
    if 6 in args.modes and args.runtime != "native":
        parser.error("Pipeline uses a native upload thread. Pass --runtime native")
    if max(args.modes) >= 5 and len(args.modes) != 1:
        parser.error("Paired mode must run alone")
    if args.fixture and len(args.sizes) != 1:
        parser.error("Provide the --sizes value matching the fixture")
    WEB.mkdir(exist_ok=True)
    shutil.copyfile("index.html", WEB / "index.html")
    with args.output.open("w") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(
            [
                "height",
                "runtime",
                "threads",
                "decoder",
                "test",
                "frames",
                "round_or_workers",
                "us_or_upload_bytes",
                "target_or_digest",
            ]
        )
        for size in args.sizes:
            w, h = SIZES[size]
            ext = "264" if args.codec == "h264" else args.codec
            name = f"{args.output.stem}-{h}.{ext}"
            if args.fixture:
                if args.fixture.resolve() != WEB / name:
                    shutil.copyfile(args.fixture, WEB / name)
            else:
                encode(name, w, h, args)
            expected = None
            for runtime in ["native", "wasm"]:
                if args.runtime not in ["both", runtime]:
                    continue
                for threads, mode in itertools.product(args.threads, args.modes):
                    print(
                        h,
                        runtime,
                        "auto" if mode in (12, 13) else threads,
                        MODES[mode],
                        flush=True,
                    )
                    params = [
                        w,
                        h,
                        mode,
                        threads,
                        args.rounds,
                        args.seeks,
                        CODECS.index(args.codec),
                        args.av1_delay,
                        int(args.av1_stock),
                    ]
                    if runtime == "native":
                        report = subprocess.check_output(
                            [
                                OUT / "rust/release/shrimply-decode",
                                WEB / name,
                                *map(str, params),
                            ],
                            text=True,
                        )
                    else:
                        report = browser(name, params)
                    if not report.startswith("verified"):
                        raise RuntimeError(report)
                    rows = list(csv.reader(report.splitlines()))
                    signature = rows[0][-1]
                    if expected is not None and signature != expected:
                        raise RuntimeError("Playback digest differs")
                    expected = signature
                    for row in rows:
                        decoder = MODES[mode]
                        if mode in PAIRS:
                            decoder = PAIRS[mode][not row[0].startswith("base_")]
                            row[0] = row[0].removeprefix("base_")
                        if args.codec != "h264":
                            decoder = (
                                args.codec
                                + "_"
                                + (
                                    ("grain" if args.codec == "av1" else "filter")
                                    if decoder == "compact"
                                    else decoder
                                )
                            )
                        writer.writerow(
                            [
                                h,
                                runtime,
                                0 if mode in (12, 13) else threads,
                                decoder,
                                *row,
                            ]
                        )
                        if row[0] == "grain":
                            print(f"{row[1]} GPU grain frames", flush=True)
                            if not args.fixture and int(row[1]) != (
                                0 if args.no_grain else args.frames
                            ):
                                raise ValueError("Unexpected active film grain count")
                        if row[0] == "play":
                            print(
                                round(int(row[1]) * 1e6 / int(row[3]), 2),
                                "fps",
                                flush=True,
                            )
                    file.flush()


if __name__ == "__main__":
    main()
