import logging

import numpy as np

from api.media import decode_audio, encode_wav
from api.pneuma import MODEL_DIRECTORY
from api.pneuma.protocol import ConversionRequest, ConvertedAudio, ProgressEvent, ResultEvent
from api.resource import ModelWorker, run_worker_loop

logger = logging.getLogger("shrimply.pneuma_worker")


def run(worker: ModelWorker, device_name: str) -> None:
    def init(send):
        from api.pneuma.inference.conversion import convert_voice

        logger.info("Initializing device=%s", device_name)
        send(ProgressEvent(message="Worker ready", model="", state="ready"))
        return convert_voice

    def handle(req: ConversionRequest, convert_voice, send) -> ResultEvent:
        send(ProgressEvent(message="Reading audio...", model=req.model, state="converting"))
        rate, samples = decode_audio(req.audio)

        def progress(message: str) -> None:
            send(ProgressEvent(message=message, model=req.model, state="loading" if message.startswith("Loading ") else "converting"))

        out_rate, audio = convert_voice(
            req.model, (rate, samples.reshape(-1)), req.pitch_offset, req.f0_method, progress=progress,
            weight_root=MODEL_DIRECTORY, speed=req.speed, maintain_pitch=req.maintain_pitch,
        )
        return ResultEvent(result=ConvertedAudio(wav=encode_wav(np.asarray(audio, dtype=np.float32).reshape(-1), out_rate)))

    run_worker_loop(worker, device_name, worker_logger=logger, label="Pneuma conversion", init=init, handle=handle, error_code="conversion_failed", sanitize_errors=True)
