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
        req = CONVERSION_REQUEST_VALIDATOR.validate_python(msgspec.msgpack.decode(payload))
        send(ProgressEvent(message="Reading audio...", model=req.model, state="converting"))
        rate, samples = decode_audio(req.audio)
        conv = convert_voice_iter(req.model, (rate, samples.reshape(-1)), req.pitch_offset, req.f0_method, weight_root=MODEL_DIRECTORY, speed=req.speed, maintain_pitch=req.maintain_pitch)
        for status, message, output in conv:
            if status == "error":
                send(ErrorEvent(code="conversion_failed", message=message))
                return
            if output is None:
                send(ProgressEvent(message=message, model=req.model, state="loading" if message.startswith("Loading ") else "converting"))
                continue
            conv.close()
            send(ResultEvent(result=ConvertedAudio(wav=encode_wav(np.asarray(output[1], dtype=np.float32).reshape(-1), output[0]))))
            return
        raise RuntimeError("Pneuma conversion finished without output audio")

    run_worker_loop(connection, device_name, worker_logger=logger, label="Pneuma conversion", init=init, handle=handle, error_code="conversion_failed", sanitize_errors=True)
