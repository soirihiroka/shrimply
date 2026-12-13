import logging
import os
from multiprocessing.connection import Connection

import msgspec
import numpy as np
import torch

import env
from api import log_failure, public_error_message
from api.media import decode_audio, encode_wav
from api.pneuma.catalog import MODEL_DIRECTORY
from api.pneuma.protocol import (
    CONVERSION_REQUEST_VALIDATOR,
    ConvertedAudio,
    ErrorEvent,
    ProgressEvent,
    ResultEvent,
)
from api.resource import send_worker_event

logging.basicConfig(
    level=logging.INFO, format="%(asctime)s %(levelname)s %(name)s: %(message)s"
)
logger = logging.getLogger("shrimply.pneuma_worker")


def run(connection: Connection, device_name: str) -> None:
    env.set_pneuma_device(device_name)

    from api.pneuma.inference.conversion import convert_voice_iter

    logger.info("Worker pid=%d initializing device=%s", os.getpid(), device_name)
    send_worker_event(
        connection, ProgressEvent(message="Worker ready", model="", state="ready")
    )
    while True:
        try:
            payload = connection.recv_bytes()
        except EOFError:
            return
        try:
            request = CONVERSION_REQUEST_VALIDATOR.validate_python(
                msgspec.msgpack.decode(payload)
            )
            send_worker_event(
                connection,
                ProgressEvent(
                    message="Reading audio...", model=request.model, state="converting"
                ),
            )
            rate, samples = decode_audio(request.audio)
            completed = False
            conversion = convert_voice_iter(
                request.model,
                (rate, samples.reshape(-1)),
                request.pitch_offset,
                request.f0_method,
                weight_root=MODEL_DIRECTORY,
                speed=request.speed,
                maintain_pitch=request.maintain_pitch,
            )
            for status, message, output in conversion:
                if status == "error":
                    send_worker_event(
                        connection, ErrorEvent(code="conversion_failed", message=message)
                    )
                    completed = True
                    break
                if output is None:
                    send_worker_event(
                        connection,
                        ProgressEvent(
                            message=message,
                            model=request.model,
                            state="loading" if message.startswith("Loading ") else "converting",
                        ),
                    )
                    continue
                sample_rate, out_samples = output
                audio = np.asarray(out_samples, dtype=np.float32).reshape(-1)
                result = ResultEvent(result=ConvertedAudio(wav=encode_wav(audio, sample_rate)))
                conversion.close()
                del payload, request, output, audio
                if torch.cuda.is_available():
                    torch.cuda.empty_cache()
                send_worker_event(connection, result)
                del result
                completed = True
                break
            if not completed:
                raise RuntimeError("Pneuma conversion finished without output audio")
        except Exception as exception:
            log_failure(logger, "Pneuma conversion failed", exception)
            send_worker_event(
                connection,
                ErrorEvent(
                    code="conversion_failed", message=public_error_message(exception)
                ),
            )
