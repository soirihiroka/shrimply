import logging
from collections.abc import Callable
from multiprocessing.connection import Connection
from pathlib import Path

import msgspec

from api import gpu, resource
from api.media import decode_audio
from api.stt import resources as stt_resources
from api.stt.protocol import (
    ErrorEvent,
    ModelId,
    ProgressEvent,
    ResultEvent,
    SAMPLE_RATE,
    TRANSCRIPTION_REQUEST_VALIDATOR,
    WorkerEvent,
    decode_event,
)

logger = logging.getLogger("shrimply.stt")


def run_worker(connection: Connection, model_id: ModelId, device: str) -> None:
    from api.stt.worker import run

    run(connection, model_id, device)


def start_worker(
    key: resource.WorkerKey,
    profile: resource.ResourceProfile,
    model_id: ModelId,
) -> resource.ManagedProcessWorker:
    worker = resource.ManagedProcessWorker.spawn(
        key,
        profile,
        run_worker,
        (model_id, gpu.device),
        name=f"stt:{model_id}",
        label="speech-to-text",
        stop_logger=logger,
    )
    logger.info("Started speech-to-text worker pid=%s model=%s", worker.pid, model_id)
    return worker


def transcribe(
    model_id: ModelId,
    path: str,
    audio_bytes: int,
    job: resource.ManagedJob,
    send_event: Callable[[WorkerEvent | resource.QueuedEvent], None],
    *,
    message_pack: bool = False,
) -> None:
    key = resource.WorkerKey("stt", model_id)
    profile = stt_resources.request(model_id, message_pack=message_pack)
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

    def attempt(
        lease: resource.WorkerLease,
        worker: resource.ManagedProcessWorker,
        can_retry_oom: bool,
    ) -> bool:
        starting = worker.state == "loading"
        send_event(
            ProgressEvent(
                message="Starting worker..." if starting else "Worker ready",
                model=model_id,
                state="loading" if starting else "ready",
            )
        )
        sent_request = False
        if not starting:
            job.check_cancelled()
            worker.send_bytes(payload)
            lease.set_state("running")
            sent_request = True
        while True:
            event = worker.receive(
                job,
                decode_event,
                exit_error=lambda: RuntimeError(
                    "Speech-to-text worker stopped unexpectedly"
                ),
            )
            match event:
                case ProgressEvent():
                    send_event(event)
                    logger.info(
                        "Speech-to-text worker pid=%s model=%s: %s",
                        worker.pid,
                        model_id,
                        event.message,
                    )
                    if event.state == "ready" and not sent_request:
                        job.check_cancelled()
                        worker.send_bytes(payload)
                        lease.set_state("running")
                        sent_request = True
                case ResultEvent():
                    lease.complete()
                    send_event(event)
                    logger.info(
                        "Speech-to-text worker pid=%s model=%s completed request",
                        worker.pid,
                        model_id,
                    )
                    return False
                case ErrorEvent():
                    if can_retry_oom and gpu.is_out_of_memory(event.message):
                        return True
                    send_event(event)
                    logger.error(
                        "Speech-to-text worker pid=%s model=%s failed: %s: %s",
                        worker.pid,
                        model_id,
                        event.code,
                        event.message,
                    )
                    return False

    resource.run_managed_job(
        job,
        key,
        profile,
        lambda: start_worker(key, profile, model_id),
        send_event,
        attempt,
        prepare=prepare,
        retry_progress=lambda: ProgressEvent(
            message="Retrying after freeing GPU memory...",
            model=model_id,
            state="loading",
        ),
    )
