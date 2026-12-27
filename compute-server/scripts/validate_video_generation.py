import argparse
from fractions import Fraction
import math
from pathlib import Path
import threading
import urllib.request
from uuid import uuid4

import av
import numpy as np
from pydantic import TypeAdapter

from env import SERVER_PORT
from api.media import atomic_path
from api.protocol import decode_event, encode_event, ratio
from api.video_generation.protocol import (
    ErrorEvent, GenerationRequest, GenerationResult, InputValue, Media, MediaValue,
    NumberValue, OutputChunkEvent, OutputStartEvent, ProgressEvent, PublicEvent,
    ResultEvent, SelectValue, TextValue,
)

HEARTBEAT_SECONDS, REQUEST_TIMEOUT_SECONDS = 5, 5
PUBLIC_EVENT_VALIDATOR = TypeAdapter(PublicEvent)


def _common(workflow: str, resolution: str, prompt: str) -> dict[str, InputValue]:
    return {
        "workflow": SelectValue(kind="select", value=workflow),
        "prompt": TextValue(kind="text", value=prompt),
        "resolution": SelectValue(kind="select", value=resolution),
        "duration": NumberValue(kind="number", value=ratio(5)),
        "steps": NumberValue(kind="number", value=ratio(30)),
        "seed": NumberValue(kind="number", value=ratio(42)),
        "attention": SelectValue(kind="select", value="auto"),
        "quantization": SelectValue(kind="select", value="bf16"),
        "memory": SelectValue(kind="select", value="normal"),
    }


def request_case(case: str, image: Path, reference_video: Path) -> tuple[GenerationRequest, str]:
    if case == "base-t2va":
        inputs = _common("t2va", "768x768", "A red fox walks through a snowy pine forest at sunrise. Gentle wind, birds, and crisp footsteps form a natural synchronized soundscape.")
        return GenerationRequest(model="MiniMaxAI/MiniMax-H3", inputs=inputs), "base-t2va-768x768.mp4"
    if case == "sketch-fl2va":
        inputs = _common("fl2va", "576x768", "A charming hand-drawn looping anime animation. The character gently sways while hair and clothing move in a light breeze. Soft movement sounds and playful instrumental music, no speech.")
        inputs["first_frame"] = MediaValue(kind="media", items=[Media(kind="image", filename=image.name, data=image.read_bytes())])
        inputs["last_frame"] = MediaValue(kind="media", items=[])
        inputs["lora_scale"] = NumberValue(kind="number", value=ratio(1))
        return GenerationRequest(model="Inner-Reflections/MiniMax-H3-Looping-Sketch-Anime", inputs=inputs), "sketch-fl2va-576x768.mp4"
    inputs = _common("ref2va", "768x768", "Create a coherent scene following the subject image, the referenced motion, and the referenced ambient audio, with synchronized movement and sound.")
    inputs["references"] = MediaValue(kind="media", items=[
        Media(kind="image", filename=image.name, data=image.read_bytes()),
        Media(kind="video", filename=reference_video.name, data=reference_video.read_bytes()),
        Media(kind="audio", filename=reference_video.name, data=reference_video.read_bytes()),
    ])
    return GenerationRequest(model="MiniMaxAI/MiniMax-H3", inputs=inputs), "base-ref2va-multimodal.mp4"


def _control(server: str, job_id: str, suffix: str, method: str) -> None:
    try:
        urllib.request.urlopen(urllib.request.Request(f"{server.rstrip('/')}/compute/jobs/{job_id}{suffix}", method=method), timeout=REQUEST_TIMEOUT_SECONDS).close()
    except OSError:
        pass


def render(server: str, request: GenerationRequest, output: Path) -> GenerationResult:
    payload = encode_event(request)
    job_id, stopped = str(uuid4()), threading.Event()
    heartbeat = threading.Thread(
        target=lambda: [None for _ in iter(lambda: stopped.wait(HEARTBEAT_SECONDS), True) if _control(server, job_id, "/heartbeat", "PUT") or True],
        name=f"compute-heartbeat:{job_id}", daemon=True,
    )
    http_request = urllib.request.Request(
        f"{server.rstrip('/')}/video-generations", data=payload, method="POST",
        headers={"Accept": "application/x-msgpack-stream", "Content-Type": "application/msgpack", "Content-Length": str(len(payload)), "Shrimply-Job-ID": job_id},
    )
    result: GenerationResult | None = None
    completed = False
    expected_bytes, received_bytes, last_progress = None, 0, None
    heartbeat.start()
    try:
        with atomic_path(output, ".partial") as temporary:
            with urllib.request.urlopen(http_request) as response, temporary.open("wb") as target:
                while header := response.read(8):
                    if len(header) != 8:
                        raise RuntimeError("truncated event header")
                    size, chunks = int.from_bytes(header, "little"), bytearray()
                    while len(chunks) < size:
                        if not (chunk := response.read(size - len(chunks))):
                            raise RuntimeError("truncated event payload")
                        chunks.extend(chunk)
                    match event := decode_event(PUBLIC_EVENT_VALIDATOR, bytes(chunks)):
                        case ProgressEvent() if event.message != last_progress:
                            last_progress = event.message
                            print(last_progress, flush=True)
                        case OutputStartEvent():
                            expected_bytes = event.bytes
                        case OutputChunkEvent():
                            target.write(event.data)
                            received_bytes += len(event.data)
                        case ResultEvent():
                            result = event.result
                        case ErrorEvent():
                            raise RuntimeError(event.message)
            if result is None or expected_bytes != received_bytes:
                raise RuntimeError("generation stream did not contain a complete result")
        completed = True
        return result
    finally:
        stopped.set()
        heartbeat.join()
        if not completed:
            _control(server, job_id, "", "DELETE")


def verify(path: Path, metadata: GenerationResult, width: int, height: int) -> None:
    with av.open(path) as container:
        video, audio = container.streams.video, container.streams.audio
        if len(video) != 1 or len(audio) != 1:
            raise RuntimeError(f"expected one video and audio stream, got {len(video)} and {len(audio)}")
        if video[0].codec_context.name != "h264" or audio[0].codec_context.name != "aac":
            raise RuntimeError("expected H.264 video and AAC audio")
        if (video[0].width, video[0].height) != (width, height):
            raise RuntimeError("output dimensions do not match the request")
        if not (avg := video[0].average_rate):
            raise RuntimeError("output video has no frame rate")
        rate = Fraction(avg.numerator, avg.denominator)
        frames, samples, audio_sample_count, layouts, rates = 0, [], 0, set(), set()
        for frame in container.decode(video=0, audio=0):
            if isinstance(frame, av.VideoFrame):
                frames += 1
            elif isinstance(frame, av.AudioFrame):
                samples.append(frame.to_ndarray().astype(np.float64, copy=False))
                audio_sample_count += frame.samples
                layouts.add(frame.layout.name)
                rates.add(frame.sample_rate)
    if rate != 24 or frames != 124:
        raise RuntimeError(f"expected 24 fps and 124 frames, got {rate} and {frames}")
    if rates != {32_000} or layouts != {"stereo"} or not samples:
        raise RuntimeError(f"expected non-empty 32 kHz stereo audio, got {rates} and {layouts}")
    rms = math.sqrt(float(np.mean(np.concatenate(samples, axis=-1) ** 2)))
    if not math.isfinite(rms) or rms <= 1e-6:
        raise RuntimeError(f"output audio is silent: RMS {rms}")
    exact_duration, audio_duration = metadata.duration.fraction(), Fraction(audio_sample_count, 32_000)
    if exact_duration != Fraction(124, 24) or abs(audio_duration - exact_duration) > Fraction(1, 24):
        raise RuntimeError(f"audio/video durations are invalid or unsynchronized: {audio_duration} vs {exact_duration}")
    print(f"verified {path}: h264 {width}x{height}, 24 fps, 124 frames; aac 32 kHz stereo; RMS {rms:.6f}; video {float(exact_duration):.4f}s, audio {float(audio_duration):.4f}s", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("case", choices=["base-t2va", "sketch-fl2va", "base-ref2va"])
    parser.add_argument("--server", default=f"http://127.0.0.1:{SERVER_PORT}")
    parser.add_argument("--output-directory", type=Path, required=True)
    parser.add_argument("--image", type=Path, required=True)
    parser.add_argument("--reference-video", type=Path, required=True)
    args = parser.parse_args()
    request, filename = request_case(args.case, args.image, args.reference_video)
    args.output_directory.mkdir(parents=True, exist_ok=True)
    output = args.output_directory / filename
    verify(output, render(args.server, request, output), *((576, 768) if args.case == "sketch-fl2va" else (768, 768)))


if __name__ == "__main__":
    main()
