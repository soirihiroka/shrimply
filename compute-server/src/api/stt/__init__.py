from collections.abc import Callable
from functools import cache
from http import HTTPStatus
import logging
from mmap import ACCESS_READ, mmap
from pathlib import Path
from typing import cast

from fastapi import Request
from fastapi.responses import Response
import msgspec
import numpy as np
from pydantic import ValidationError

import env
from api import MESSAGE_PACK, gpu, handle_upload_job, resource, respond_error
from api.media import FLOAT_BYTES, MAXIMUM_AUDIO_BYTES, decode_audio
from api.stt.protocol import (
    MODEL_ID_VALIDATOR, ModelId, PARAKEET_MODEL_ID, ProgressEvent, QWEN_MODEL_ID, SAMPLE_RATE,
    TRANSCRIPTION_REQUEST_VALIDATOR, TranscriptionRequest, WorkerEvent, WorkerState, WORKER_EVENT_VALIDATOR,
)

logger = logging.getLogger("shrimply.stt")
server_logger = logging.getLogger("shrimply.server")
MIB = 1024**2
MODELS = {
    PARAKEET_MODEL_ID: (627_057_286, 512 * MIB),
    QWEN_MODEL_ID: (782_426_112 + 917_728_896, 768 * MIB),
    "openai/whisper-large-v3-turbo": (808_878_080, 256 * MIB),
    "openai/whisper-small": (241_734_912, 256 * MIB),
    "distil-whisper/distil-large-v3": (756_405_760, 256 * MIB),
}


def profile(model_id: ModelId, *, message_pack: bool = False) -> resource.ResourceProfile:
    parameters, workspace = MODELS[model_id]
    resident = parameters * gpu.inference_dtype(gpu.device).itemsize
    if env.INFERENCE_BACKEND == "native" and gpu.device.startswith("cuda"):
        # Account for FP32 layers, CUDA handles and retained scratch separately
        # from temporary transcription workspace.
        if model_id == PARAKEET_MODEL_ID:
            resident += 128 * MIB
        elif model_id == QWEN_MODEL_ID:
            resident += 320 * MIB
            # The recognizer and aligner run sequentially. Only one KV cache is live.
            workspace += 2048 * MIB
        else:
            resident = parameters * 2 + 192 * MIB
            workspace = 640 * MIB
    return resource.ResourceProfile(
        resident_vram=resident,
        active_ram=MAXIMUM_AUDIO_BYTES * (4 if message_pack else 2), active_vram=workspace,
    )


def _read_request(path: str) -> TranscriptionRequest:
    # The preflight validator must not retain large audio uploads while jobs queue.
    with open(path, "rb") as file, mmap(file.fileno(), 0, access=ACCESS_READ) as data:
        return TRANSCRIPTION_REQUEST_VALIDATOR.validate_python(msgspec.msgpack.decode(data))


def transcribe(
    model_id: ModelId, path: str, audio_bytes: int, job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None], *, message_pack: bool = False,
) -> None:
    # Prepare only after admission. A retry reuses the same samples.
    @cache
    def prepare() -> np.ndarray:
        job.check_cancelled()
        if Path(path).stat().st_size != audio_bytes:
            raise RuntimeError("Speech-to-text upload changed before processing")
        if not message_pack:
            # The temporary upload already contains mono float32 PCM.
            return np.memmap(path, dtype="<f4", mode="c")
        uploaded = _read_request(path)
        if uploaded.model != model_id:
            raise RuntimeError("Speech-to-text upload model changed before processing")
        send_event(ProgressEvent(message="Decoding and resampling audio...", model=model_id, state="transcribing"))
        _, samples = decode_audio(uploaded.audio, sample_rate=SAMPLE_RATE, check_cancelled=job.check_cancelled)
        return samples.reshape(-1)

    resource.run_worker_job(
        job, resource.WorkerKey("stt", model_id), profile(model_id, message_pack=message_pack),
        "api.stt.worker", (model_id, gpu.device),
        name=f"stt:{model_id}", label="Speech-to-text", model_id=model_id,
        payload_fn=prepare, validator=WORKER_EVENT_VALIDATOR,
        make_progress=lambda msg, state: ProgressEvent(message=msg, model=model_id, state=cast(WorkerState, state)),
        send_event=send_event, job_logger=logger,
    )


async def handle_request(request: Request) -> Response:
    query_model: ModelId | None = None

    def pre_stream(req: Request, ctype: str) -> Response | None:
        nonlocal query_model
        if ctype == MESSAGE_PACK:
            return None
        if len(vals := req.query_params.getlist("model")) != 1:
            return respond_error(HTTPStatus.BAD_REQUEST, "model_required", "Exactly one speech-to-text model is required")
        try:
            query_model = MODEL_ID_VALIDATOR.validate_python(vals[0])
        except ValidationError:
            return respond_error(HTTPStatus.BAD_REQUEST, "unsupported_model", f"Unsupported speech-to-text model: {vals[0]}")
        return None

    def read_header(path: str, job: resource.ManagedJob, ctype: str, size: int) -> tuple[ModelId, bool] | Response:
        if ctype == MESSAGE_PACK:
            return _read_request(path).model, True
        if size % FLOAT_BYTES:
            return respond_error(HTTPStatus.BAD_REQUEST, "invalid_audio", "Audio length is not a multiple of one little-endian f32 sample")
        # Reject malformed PCM before it can evict a warm worker.
        with open(path, "rb") as file:
            while block := file.read(MIB):
                job.check_cancelled()
                if not np.isfinite(np.frombuffer(block, dtype="<f4")).all():
                    return respond_error(HTTPStatus.BAD_REQUEST, "invalid_audio", "Audio contains non-finite samples")
        assert query_model is not None
        return query_model, False

    return await handle_upload_job(
        request, operation="speech-to-text", content_types=(MESSAGE_PACK, "application/octet-stream"),
        max_bytes=lambda ctype: MAXIMUM_AUDIO_BYTES + (MIB if ctype == MESSAGE_PACK else 0),
        label="Audio request", max_label="512 MiB", prefix="shrimply-stt-",
        missing_is_zero=False, pre_stream_check=pre_stream,
        read_header=read_header, thread_name="stt-request",
        run_job=lambda job, parsed, path, size, send: transcribe(parsed[0], path, size, job, send, message_pack=parsed[1]),
        on_accepted=lambda client, _job, parsed, size: server_logger.info("Accepted speech-to-text request from %s model=%s with %d audio bytes", client, parsed[0], size),
    )
