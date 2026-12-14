from collections.abc import Callable
from http import HTTPStatus
import logging
from pathlib import Path
from typing import cast

from fastapi import Request
from fastapi.responses import Response
import msgspec
from pydantic import ValidationError

from api import MESSAGE_PACK, gpu, handle_upload_job, resource, respond_error
from api.media import decode_audio
from api.stt.protocol import (
    MODEL_ID_VALIDATOR, ModelId, ProgressEvent, SAMPLE_RATE,
    TRANSCRIPTION_REQUEST_VALIDATOR, WorkerEvent, WorkerState, WORKER_EVENT_VALIDATOR,
)

logger = logging.getLogger("shrimply.stt")
server_logger = logging.getLogger("shrimply.server")
MIB = 1024**2
MAXIMUM_AUDIO_BYTES = 512 * MIB
MODELS = {
    "nvidia/parakeet-tdt-0.6b-v3": (627_057_286, 512 * MIB),
    "Qwen/Qwen3-ASR-0.6B-hf": (782_426_112 + 917_728_896, 768 * MIB),
    "openai/whisper-large-v3-turbo": (808_878_080, 256 * MIB),
    "openai/whisper-small": (241_734_912, 256 * MIB),
    "distil-whisper/distil-large-v3": (756_405_760, 256 * MIB),
}


def profile(model_id: ModelId, *, message_pack: bool = False) -> resource.ResourceProfile:
    parameters, workspace = MODELS[model_id]
    return resource.ResourceProfile(
        resident_vram=parameters * gpu.inference_dtype(gpu.device).itemsize,
        active_ram=MAXIMUM_AUDIO_BYTES * (4 if message_pack else 2),
        active_vram=workspace,
    )


def transcribe(
    model_id: ModelId, path: str, audio_bytes: int, job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None], *, message_pack: bool = False,
) -> None:
    payload: bytes | bytearray = b""

    def prepare() -> None:
        nonlocal payload
        buffer = bytearray()
        with Path(path).open("rb") as audio:
            while chunk := audio.read(resource.TRANSFER_CHUNK_BYTES):
                job.check_cancelled()
                buffer.extend(chunk)
        if len(buffer) != audio_bytes:
            raise RuntimeError("Speech-to-text upload changed before processing")
        if message_pack:
            uploaded = TRANSCRIPTION_REQUEST_VALIDATOR.validate_python(msgspec.msgpack.decode(buffer))
            if uploaded.model != model_id:
                raise RuntimeError("Speech-to-text upload model changed before processing")
            send_event(ProgressEvent(message="Decoding and resampling audio...", model=model_id, state="transcribing"))
            _, samples = decode_audio(uploaded.audio, sample_rate=SAMPLE_RATE, check_cancelled=job.check_cancelled)
            del uploaded, buffer
            job.check_cancelled()
            payload = samples.astype("<f4", copy=False).tobytes()
        else:
            payload = buffer

    resource.run_worker_job(
        job, resource.WorkerKey("stt", model_id), profile(model_id, message_pack=message_pack),
        "api.stt.worker", (model_id, gpu.device),
        name=f"stt:{model_id}", label="Speech-to-text", model_id=model_id,
        payload_fn=lambda: payload, validator=WORKER_EVENT_VALIDATOR,
        make_progress=lambda msg, state: ProgressEvent(message=msg, model=model_id, state=cast(WorkerState, state)),
        send_event=send_event, job_logger=logger, prepare=prepare,
    )


async def handle_request(request: Request) -> Response:
    query_model: ModelId | None = None

    def pre_stream(req: Request, ctype: str) -> Response | None:
        nonlocal query_model
        if ctype == MESSAGE_PACK:
            return None
        vals = req.query_params.getlist("model")
        if len(vals) != 1:
            return respond_error(HTTPStatus.BAD_REQUEST, "model_required", "Exactly one speech-to-text model is required")
        try:
            query_model = MODEL_ID_VALIDATOR.validate_python(vals[0])
        except ValidationError:
            return respond_error(HTTPStatus.BAD_REQUEST, "unsupported_model", f"Unsupported speech-to-text model: {vals[0]}")
        return None

    def read_header(path: str, _job: resource.ManagedJob, ctype: str, size: int) -> tuple[ModelId, bool] | Response:
        if ctype == MESSAGE_PACK:
            return TRANSCRIPTION_REQUEST_VALIDATOR.validate_python(msgspec.msgpack.decode(Path(path).read_bytes())).model, True
        if size % 4:
            return respond_error(HTTPStatus.BAD_REQUEST, "invalid_audio", "Audio length is not a multiple of one little-endian f32 sample")
        assert query_model is not None
        return query_model, False

    return await handle_upload_job(
        request, operation="speech-to-text", content_types=(MESSAGE_PACK, "application/octet-stream"),
        max_bytes=lambda ctype: MAXIMUM_AUDIO_BYTES + (MIB if ctype == MESSAGE_PACK else 0),
        label="Audio request", max_label="512 MiB", prefix="shrimply-stt-",
        temp_multiplier=0, missing_is_zero=False, pre_stream_check=pre_stream,
        read_header=read_header, thread_name="stt-request",
        run_job=lambda job, parsed, path, size, send: transcribe(parsed[0], path, size, job, send, message_pack=parsed[1]),
        on_accepted=lambda client, _job, parsed, size: server_logger.info(
            "Accepted speech-to-text request from %s model=%s with %d audio bytes", client, parsed[0], size
        ),
    )
