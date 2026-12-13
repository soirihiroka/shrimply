import logging
from collections.abc import Callable
from pathlib import Path
from typing import Literal, cast

import msgspec

from api import gpu, resource
from api.media import decode_audio
from api.stt import resources as stt_resources
from api.stt.protocol import (
    ModelId,
    ProgressEvent,
    SAMPLE_RATE,
    TRANSCRIPTION_REQUEST_VALIDATOR,
    WorkerEvent,
    WorkerState,
    decode_event,
)

logger = logging.getLogger("shrimply.stt")


def transcribe(
    model_id: ModelId,
    path: str,
    audio_bytes: int,
    job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
    *,
    message_pack: bool = False,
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
            uploaded = TRANSCRIPTION_REQUEST_VALIDATOR.validate_python(
                msgspec.msgpack.decode(buffer)
            )
            if uploaded.model != model_id:
                raise RuntimeError("Speech-to-text upload model changed before processing")
            send_event(
                ProgressEvent(
                    message="Decoding and resampling audio...",
                    model=model_id,
                    state="transcribing",
                )
            )
            _, samples = decode_audio(
                uploaded.audio, sample_rate=SAMPLE_RATE, check_cancelled=job.check_cancelled
            )
            del uploaded, buffer
            job.check_cancelled()
            payload = samples.astype("<f4", copy=False).tobytes()
        else:
            payload = buffer

    resource.run_ready_worker_job(
        job,
        resource.WorkerKey("stt", model_id),
        stt_resources.request(model_id, message_pack=message_pack),
        "api.stt.worker",
        (model_id, gpu.device),
        name=f"stt:{model_id}",
        label="Speech-to-text",
        model_id=model_id,
        payload_fn=lambda: payload,
        decode=decode_event,
        make_progress=lambda msg, state: ProgressEvent(
            message=msg, model=model_id, state=cast(WorkerState, state)
        ),
        send_event=send_event,
        job_logger=logger,
        prepare=prepare,
    )
