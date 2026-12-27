"""Exercise real model eviction on an isolated Linux CUDA server with glibc."""

import argparse
import ctypes
import os
from pathlib import Path
import sys

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
    os.environ["SHRIMPLY_MODEL_IDLE_TTL_SECONDS"] = "1"

from fastapi.testclient import TestClient
import torch

from test_native_gpu import check_eviction, check_speech, ocr_preview, recognize_preview
from api import gpu, resource
from api.media import decode_audio, encode_wav
from main import create_app

MIB = 1024**2
WARMUP = 5


class Mallinfo2(ctypes.Structure):
    _fields_ = [(name, ctypes.c_size_t) for name in (
        "arena", "ordblks", "smblks", "hblks", "hblkhd", "usmblks", "fsmblks", "uordblks", "fordblks", "keepcost",
    )]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--voice", type=Path, help="also exercise IndexTTS 2.5 and its text emotion classifier")
    parser.add_argument("--cycles", type=int, default=12)
    args = parser.parse_args()
    if args.cycles <= WARMUP:
        parser.error(f"--cycles must exceed {WARMUP} warmup cycles")
    if not __debug__ or not torch.cuda.is_available():
        raise RuntimeError("Requires Python assertions and a visible CUDA GPU")

    mallinfo = ctypes.CDLL(None).mallinfo2
    mallinfo.restype = Mallinfo2
    torch.set_num_threads(2)
    preview = ocr_preview()
    voice = None
    if args.voice:
        rate, samples = decode_audio(args.voice, sample_rate=24_000, maximum_seconds=5)
        voice = encode_wav(samples.reshape(-1), rate)

    with TestClient(create_app("127.0.0.1")) as client:
        previous_id = 0
        for model in (("ocr", "index") if voice else ("ocr",)):
            baseline = None
            for cycle in range(1, args.cycles + 1):
                if model == "ocr":
                    recognize_preview(client, preview)
                else:
                    check_speech(client, "IndexTeam/IndexTTS-2.5", voice, precision="float16",
                                 emotion_mode="text", emotion_text="I am happy!")
                with resource.scheduler.lock:
                    worker_id, = (rec.id for rec in resource.scheduler.workers)
                    assert worker_id > previous_id
                    previous_id = worker_id
                check_eviction()
                assert not resource.scheduler.cancelled_ids, "successful jobs retained as cancellations"
                assert torch.cuda.memory_allocated() == torch.cuda.memory_reserved() == 0
                status = dict(line.split(":", 1) for line in Path("/proc/self/status").read_text().splitlines())
                rss = int(status["VmRSS"].split()[0]) * 1024
                threads = int(status["Threads"])
                fds = len(os.listdir("/proc/self/fd"))
                dictionaries = Path("/proc/self/maps").read_text().count("/dicdir/sys.dic")
                assert dictionaries <= 1, f"{dictionaries} UniDic mappings survived eviction"
                free = gpu.available_vram()
                info = mallinfo()
                assert info.uordblks, "Requires glibc malloc"
                heap = info.uordblks + info.hblkhd
                # Small Python objects live in pymalloc arenas and can grow without moving mallinfo2.
                blocks = sys.getallocatedblocks()
                assert blocks > 0, "Requires Python allocation tracking"
                print(
                    f"{model} {cycle} heap={heap / MIB:.3f} MiB blocks={blocks} RSS={rss / MIB:.1f} MiB "
                    f"threads={threads} fds={fds}", flush=True,
                )
                if cycle == WARMUP:
                    baseline = heap, rss, free, threads, fds, blocks
                elif baseline is not None:
                    initial_heap, initial_rss, initial_free, initial_threads, initial_fds, initial_blocks = baseline
                    # Fixed budgets for the whole run, independent of the cycle count.
                    # The safetensors mmap regression retained over 1,000 blocks per OCR reload.
                    assert blocks <= initial_blocks + 4096, "growing Python allocation count"
                    assert heap <= initial_heap + MIB, "growing heap"
                    assert rss <= initial_rss + 128 * MIB, "growing resident memory"
                    assert free >= initial_free - 16 * MIB, "retained GPU memory"
                    assert threads <= initial_threads + 1 and fds <= initial_fds, "thread or descriptor growth"


if __name__ == "__main__":
    main()
