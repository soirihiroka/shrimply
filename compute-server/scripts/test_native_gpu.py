"""Run real native CUDA jobs through the compute server's HTTP interface."""

import argparse
from concurrent.futures import ThreadPoolExecutor, wait
from hashlib import sha256
from io import BytesIO
import os
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from time import monotonic, sleep
from unittest.mock import patch
from uuid import uuid4

from fastapi.testclient import TestClient
import msgspec
import numpy as np
from PIL import Image, ImageDraw, ImageFont
import soundfile
import torch

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
    os.environ.update(SHRIMPLY_INFERENCE_BACKEND="native", SHRIMPLY_MODEL_IDLE_TTL_SECONDS="2")

from api import MESSAGE_PACK, STREAM_HEADER_BYTES, gpu, resource
from api.media import decode_audio, encode_wav
from api.sam2.protocol import ARCHIVE_MAGIC
from main import create_app


def post(client: TestClient, route: str, body: bytes, content_type: str = MESSAGE_PACK, *, error: str | None = None) -> list[dict]:
    job = str(uuid4())
    headers = {"Shrimply-Job-ID": job, "Content-Type": content_type}
    start = monotonic()
    with ThreadPoolExecutor(1) as pool:
        request = pool.submit(client.post, route, content=body, headers=headers)
        while wait([request], timeout=resource.HEARTBEAT_TIMEOUT_SECONDS // 3).not_done:
            if resource.scheduler.summary()["queued_jobs"]:
                # Tests run serially, so a queued job cannot make progress by waiting for a peer.
                client.delete(f"/compute/jobs/{job}")
                raise RuntimeError(f"{route} blocked on available memory or CPU slots")
            client.put(f"/compute/jobs/{job}/heartbeat")
        response = request.result()
    print(f"{route} {monotonic() - start:.3f}s, {gpu.available_vram() // 2**20} MiB free", flush=True)
    assert response.status_code == 200, response.content[:512]
    stream = BytesIO(response.content)
    events = []
    while header := stream.read(STREAM_HEADER_BYTES):
        assert len(header) == STREAM_HEADER_BYTES
        size = int.from_bytes(header, "little")
        payload = stream.read(size)
        assert len(payload) == size
        event = msgspec.msgpack.decode(payload)
        events.append(event)
    assert events
    terminal = events[-1]
    assert all(event["kind"] not in ("result", "error") for event in events[:-1])
    if error is None:
        assert terminal["kind"] == "result", terminal.get("message")
    else:
        assert terminal["kind"] == "error" and terminal["code"] == error, terminal.get("message")
    return events


def png(image: Image.Image) -> bytes:
    data = BytesIO()
    image.save(data, "PNG")
    return data.getvalue()


def ocr_preview() -> bytes:
    image = Image.new("RGB", (480, 128), "white")
    ImageDraw.Draw(image).text((32, 32), "Hello World", font=ImageFont.load_default(size=48), fill="black")
    return png(image)


def recognize_preview(client: TestClient, preview: bytes) -> list[dict]:
    lines = post(client, "/ocr", preview, "image/png")[-1]["lines"]
    text = "".join(token["text"] for line in lines for token in line["tokens"])
    assert text.lower().replace(" ", "") == "helloworld", text
    quad = np.asarray(lines[0]["quad"])
    assert quad.shape == (4, 2) and np.all((0 <= quad) & (quad <= 1))
    return lines


def check_ocr(client: TestClient, cache: Path) -> None:
    bad = client.post("/ocr", headers={"Shrimply-Job-ID": str(uuid4()), "Content-Type": "image/png"}, content=b"bad")
    assert bad.status_code == 400 and not resource.scheduler.summary()["workers"]
    preview = ocr_preview()
    lines = recognize_preview(client, preview)
    with resource.scheduler.lock:
        worker, = resource.scheduler.workers
    blank = png(Image.new("RGB", (768, 512), "white"))
    assert not post(client, "/ocr", blank, "image/png")[-1]["lines"]
    with resource.scheduler.lock:
        current, = resource.scheduler.workers
        assert current is worker

    # A new worker must reuse the linked binary even after model eviction.
    check_eviction()
    binary, = cache.glob("*.cubin")
    before = binary.stat()
    assert before.st_size > 0
    assert post(client, "/ocr", preview, "image/png")[-1]["lines"] == lines
    after = binary.stat()
    assert (before.st_ino, before.st_mtime_ns) == (after.st_ino, after.st_mtime_ns)

    # Simulate an interrupted cache write in the test's private directory.
    check_eviction()
    binary.write_bytes(b"truncated")
    assert post(client, "/ocr", preview, "image/png")[-1]["lines"] == lines
    rebuilt = binary.read_bytes()
    digest_size = sha256().digest_size
    assert rebuilt[:digest_size] == sha256(rebuilt[digest_size:]).digest()


def check_sam2(client: TestClient) -> None:
    header = msgspec.msgpack.encode(dict(
        version=1, model="facebook/sam2.1-hiera-tiny", frame_count=3, seed_frame=1, points=[],
        box={"minimum": [0.29, 0.29], "maximum": [0.71, 0.71]},
    ))
    body = bytearray(ARCHIVE_MAGIC)
    body.extend(len(header).to_bytes(8, "little") + header)
    targets = []
    for x in (464, 512, 560):
        image = Image.new("RGB", (1024, 1024), "black")
        ImageDraw.Draw(image).ellipse((x - 192, 320, x + 192, 704), fill="orange")
        targets.append(np.asarray(image.resize((256, 256)))[:, :, 0] > 127)
        frame = png(image)
        body.extend(len(frame).to_bytes(8, "little") + frame)
    request = (client, "/sam2/analyses", bytes(body), "application/x-shrimply-sam2-analysis")
    # A truncated last frame must fail before the model is admitted.
    bad = client.post(request[1], content=request[2][:-1], headers={"Shrimply-Job-ID": str(uuid4()), "Content-Type": request[3]})
    assert bad.status_code == 400 and not resource.scheduler.summary()["workers"]
    events = post(*request)
    masks = [event for event in events if event["kind"] == "mask"]
    assert events[-1]["completed_frames"] == len(masks) == len(targets)
    assert sorted(mask["frame_index"] for mask in masks) == [0, 1, 2]
    for event in masks:
        target = targets[event["frame_index"]]
        prediction = np.frombuffer(event["mask"], np.int8).reshape(target.shape) > 0
        iou = (target & prediction).sum() / (target | prediction).sum()
        assert iou > 0.85, (event["frame_index"], iou)

    # Inject the native exception between real frames without exhausting the GPU.
    # A retry is safe only before the client receives its first mask.
    from importlib import import_module
    from api.sam2 import worker

    oom = import_module("_shrimply_inference").CudaOutOfMemory
    load = worker.load_frame
    for fail_at in (1, 2):
        calls = 0

        def load_frame(data, failure=fail_at):
            nonlocal calls
            calls += 1
            if calls == failure:
                raise oom("test allocation failure")
            return load(data)

        with patch.object(worker, "load_frame", load_frame):
            events = post(*request, error=gpu.OOM_CODE if fail_at == 2 else None)
        assert sum(event["kind"] == "mask" for event in events) == (1 if fail_at == 2 else 3)


def speech_body(client: TestClient, model_id: str, voice: bytes | None, **options: object) -> bytes:
    models = msgspec.msgpack.decode(client.get("/tts/models").content)["models"]
    model = next(m for m in models if m["id"] == model_id)
    overrides = {
        "text": "The quick brown fox jumps over the lazy dog.",
        "do_sample": False, "num_beams": {"numerator": 1, "denominator": 1}, **options,
    }
    inputs: dict[str, dict] = {}
    for field in model["inputs"]:
        when = field.get("visible_when")
        if when and inputs.get(when["input"], {}).get("value") not in when["values"]:
            continue
        key, kind = field["key"], field["kind"]
        if kind == "table":
            inputs[key] = dict(kind=kind, rows=[])
            continue
        value = overrides.get(key, field.get("default"))
        if kind == "audio":
            assert voice is not None
            value = dict(kind="encoded", data=voice)
        inputs[key] = dict(kind=kind, value=value)
    return msgspec.msgpack.encode(dict(model=model_id, inputs=inputs))


def check_speech(client: TestClient, model_id: str, voice: bytes | None = None, **options: object) -> bytes:
    body = speech_body(client, model_id, voice, **options)
    wav = post(client, "/speech", body)[-1]["result"]["wav"]
    samples, rate = soundfile.read(BytesIO(wav))
    expected_rate = 24000 if model_id.startswith("Qwen/") else 22050
    assert rate == expected_rate and rate < len(samples) < 15 * rate, (rate, len(samples))
    assert np.isfinite(samples).all() and np.max(np.abs(samples)) > 0.01
    return wav


def check_index_memory(client: TestClient, voice: bytes) -> None:
    # A 6 GiB card can serve the FP32 speaker but has no safe margin for
    # the extra text classifier. A rejected job must leave that worker intact.
    # Keep this fixture below the long-reference workspace threshold.
    rate, samples = decode_audio(voice, sample_rate=24_000, maximum_seconds=5)
    voice = encode_wav(samples.reshape(-1), rate)
    model = "IndexTeam/IndexTTS-2.5"
    # A well-formed message with invalid model settings must fail before admission.
    invalid = speech_body(client, model, voice, num_beams={"numerator": 0, "denominator": 1})
    headers = {"Shrimply-Job-ID": str(uuid4()), "Content-Type": MESSAGE_PACK}
    response = client.post("/speech", content=invalid, headers=headers)
    assert response.status_code == 400 and not resource.scheduler.summary()["workers"]
    error = msgspec.msgpack.decode(response.content)["error"]
    assert error["code"] == "invalid_request" and "num_beams" in error["message"], error
    for precision in ("float32", "float16"):
        check_speech(client, model, voice, precision=precision)
        with resource.scheduler.lock:
            worker, = resource.scheduler.workers
        initial = resource.scheduler.summary()["reserved_vram_bytes"]
        assert isinstance(initial, int) and initial > 0
        check_speech(client, model, voice, precision=precision, emotion_mode="factors",
                     emotion_happy={"numerator": 1, "denominator": 2})
        assert resource.scheduler.summary()["reserved_vram_bytes"] == initial
        # FP32 requires 3328 MiB for the speaker, 2304 for classification
        # and at least 1024 for the active request.
        denied = precision == "float32" and gpu.total_vram() < 6656 * 1024**2
        text = dict(precision=precision, emotion_mode="text", emotion_text="I am happy!")
        if denied:
            body = speech_body(client, model, voice, **text)
            failure = post(client, "/speech", body, error="worker_failed")[-1]
            assert "exceeds server capacity" in failure["message"] and "VRAM" in failure["message"], failure
        else:
            check_speech(client, model, voice, **text)
        retained = resource.scheduler.summary()["reserved_vram_bytes"]
        assert isinstance(retained, int)
        assert retained == initial if denied else retained > initial
        check_speech(client, model, voice, precision=precision, num_beams={"numerator": 3, "denominator": 1})
        assert resource.scheduler.summary()["reserved_vram_bytes"] == retained
        with resource.scheduler.lock:
            current, = resource.scheduler.workers
            assert current is worker
        print(f"{precision} speaker {initial // 2**20} MiB, after text emotion {retained // 2**20} MiB", flush=True)
        check_eviction()


def check_transcription(client: TestClient, model: str, wav: bytes) -> None:
    body = msgspec.msgpack.encode(dict(model=model, audio=dict(kind="encoded", data=wav)))
    requests = [("/transcriptions", body, MESSAGE_PACK)]
    if model.startswith("openai/whisper"):
        _, samples = decode_audio(wav, sample_rate=16_000)
        requests.append((f"/transcriptions?model={model}", samples.astype("<f4", copy=False).tobytes(), "application/octet-stream"))
    for route, data, content_type in requests:
        if content_type == "application/octet-stream":
            with resource.scheduler.lock:
                worker, = resource.scheduler.workers
            headers = {"Shrimply-Job-ID": str(uuid4()), "Content-Type": content_type}
            bad = client.post(route, headers=headers, content=np.float32(np.nan).tobytes())
            assert bad.status_code == 400
            with resource.scheduler.lock:
                assert worker in resource.scheduler.workers
        segments = post(client, route, data, content_type)[-1]["result"]["segments"]
        text = " ".join(segment["text"] for segment in segments).lower()
        assert "quick brown fox" in text and "lazy dog" in text, (model, text)


def check_mediapipe(client: TestClient, face: Path) -> None:
    body = msgspec.msgpack.encode(dict(frames=[face.read_bytes(), png(Image.new("RGB", (512, 512)))]))
    detected, blank = post(client, "/face/capture", body)[-1]["frames"]
    assert detected is not None and blank is None


def check_eviction() -> None:
    deadline = monotonic() + 30
    while monotonic() < deadline:
        with resource.scheduler.lock:
            idle = not (resource.scheduler.jobs or resource.scheduler._workers_stopping or any(resource.scheduler.summary().values()))
        if idle:
            print(f"Idle, {gpu.available_vram() // 2**20} MiB free", flush=True)
            return
        sleep(0.1)
    raise AssertionError(resource.scheduler.summary())


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--models", nargs="+", choices=["ocr", "sam2", "mediapipe", "index", "index-memory", "index2", "qwen-tts", "asr"], default=["ocr", "sam2"])
    parser.add_argument("--max-retained-mib", type=int, help="fail if global free VRAM drops by more than this on a dedicated GPU")
    parser.add_argument("--voice", type=Path, help="reference audio for IndexTTS and ASR")
    parser.add_argument("--face", type=Path, help="PNG with one visible face, required for mediapipe")
    args = parser.parse_args()
    if {"index", "index-memory", "index2", "asr"}.intersection(args.models) and not args.voice:
        parser.error("provide --voice for speech synthesis")
    if "mediapipe" in args.models and not args.face:
        parser.error("provide --face for MediaPipe Face Landmarker")
    if not __debug__ or not torch.cuda.is_available():
        raise RuntimeError("GPU tests require Python assertions and a visible CUDA GPU")
    voice = args.voice.read_bytes() if args.voice else None
    torch.set_num_threads(2)
    initial_free = gpu.available_vram()
    print(torch.cuda.get_device_name(), initial_free // 2**20, "MiB free", flush=True)
    with TemporaryDirectory() as kernels, TestClient(create_app("127.0.0.1")) as client:
        gpu.KERNEL_CACHE = Path(kernels)
        if "ocr" in args.models:
            check_ocr(client, Path(kernels))
            check_eviction()
        if "sam2" in args.models:
            check_sam2(client)
            check_eviction()
        if "mediapipe" in args.models:
            check_mediapipe(client, args.face)
            check_eviction()
        if "qwen-tts" in args.models:
            check_speech(client, "Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice")
            check_eviction()
        if "index-memory" in args.models:
            assert voice is not None
            check_index_memory(client, voice)
        if "index2" in args.models:
            check_speech(client, "IndexTeam/IndexTTS-2", voice)
            check_eviction()
        if "index" in args.models or "asr" in args.models:
            wav = check_speech(client, "IndexTeam/IndexTTS-2.5", voice)
            check_eviction()
            if "asr" in args.models:
                for model in ("openai/whisper-large-v3-turbo", "nvidia/parakeet-tdt-0.6b-v3", "Qwen/Qwen3-ASR-0.6B-hf"):
                    check_transcription(client, model, wav)
                    check_eviction()
    if args.max_retained_mib is not None:
        retained = initial_free - gpu.available_vram()
        assert retained <= args.max_retained_mib * 2**20, f"VRAM dropped by {retained / 2**20:.1f} MiB"


if __name__ == "__main__":
    main()
