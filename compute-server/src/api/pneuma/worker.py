import logging
from multiprocessing.connection import Connection
import os

import env
import msgspec
import numpy as np

from api.media import decode_audio, encode_wav
from api.pneuma import MODEL_DIRECTORY
from api.pneuma.protocol import CONVERSION_REQUEST_VALIDATOR, ConvertedAudio, ErrorEvent, ProgressEvent, ResultEvent
from api.resource import run_worker_loop

logger = logging.getLogger("shrimply.pneuma_worker")


def run(connection: Connection, device_name: str) -> None:
    def init(send):
        env.set_pneuma_device(device_name)
        from api.pneuma.inference.conversion import convert_voice_iter

        logger.info("Worker pid=%d initializing device=%s", os.getpid(), device_name)
        send(ProgressEvent(message="Worker ready", model="", state="ready"))
        return convert_voice_iter

    def handle(payload: bytes, convert_voice_iter, send) -> None:
        request = CONVERSION_REQUEST_VALIDATOR.validate_python(msgspec.msgpack.decode(payload))
        send(ProgressEvent(message="Reading audio...", model=request.model, state="converting"))
        rate, samples = decode_audio(request.audio)
        conversion = convert_voice_iter(
            request.model, (rate, samples.reshape(-1)), request.pitch_offset, request.f0_method,
            weight_root=MODEL_DIRECTORY, speed=request.speed, maintain_pitch=request.maintain_pitch,
        )
        for status, message, output in conversion:
            if status == "error":
                send(ErrorEvent(code="conversion_failed", message=message))
                return
            if output is None:
                send(ProgressEvent(message=message, model=request.model, state="loading" if message.startswith("Loading ") else "converting"))
                continue
            sample_rate, out_samples = output
            conversion.close()
            send(ResultEvent(result=ConvertedAudio(wav=encode_wav(np.asarray(out_samples, dtype=np.float32).reshape(-1), sample_rate))))
            return
        raise RuntimeError("Pneuma conversion finished without output audio")

    run_worker_loop(
        connection, device_name, worker_logger=logger, label="Pneuma conversion",
        init=init, handle=handle, error_code="conversion_failed", sanitize_errors=True,
    )
