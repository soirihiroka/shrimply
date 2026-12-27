from collections.abc import Callable
from http import HTTPStatus
from importlib import import_module
import logging
import os
from typing import Annotated, Literal

from fastapi import Request
from fastapi.responses import Response
from PIL import Image
from pydantic import BaseModel, Field, TypeAdapter

import env
from api import gpu, handle_upload_job, resource, respond_error
from api.protocol import ErrorEvent as Error

MODEL = "PP-OCRv6-small"
DETECTOR, DETECTOR_REVISION = "PaddlePaddle/PP-OCRv6_small_det_safetensors", "eae2ee920a39fb3087637d3dbb58df1896ec1f24"
RECOGNIZER, RECOGNIZER_REVISION = "PaddlePaddle/PP-OCRv6_small_rec_safetensors", "fe049fb103f57443fe8840c54ed06b702f3c1de5"
MIB = 1024**2
MAXIMUM_PNG_BYTES = 64 * MIB
CPU_THREADS = min(2, os.process_cpu_count() or 1)
MAX_IMAGE_PIXELS = 8192 * 4320
DETECTION_SIDE = 1536
logger = logging.getLogger("shrimply.ocr")


def detector_size(size: tuple[int, int]) -> tuple[int, int]:
    scale = min(1.0, DETECTION_SIDE / max(size))
    width, height = (max(32, round(int(n * scale) / 32) * 32) for n in size)
    return width, height


# Conservative envelopes from mixed-size runs, including a warm worker
# receiving a different shape. Recognition batches are bounded independently.
def native_vram(pixels: int, source_pixels: int) -> tuple[int, int]:
    # The resident allowance includes a 128 MiB scratch pool. With tiled
    # convolution, a 1536-square input peaked at 652 MiB above CUDA startup.
    scratch = import_module("_shrimply_inference").OCR_SCRATCH_BYTES
    return 128 * MIB + scratch, max(128 * MIB, 256 * pixels) + 3 * source_pixels


def pytorch_vram(pixels: int) -> tuple[int, int]:
    # The processor resizes on CPU. CUDA cache blocks are released after
    # every request. The 1536-square detector peaked at 426 MiB.
    return 96 * MIB, max(192 * MIB, 192 * pixels)


def profile(size: tuple[int, int]) -> resource.ResourceProfile:
    width, height = detector_size(size)
    if env.INFERENCE_BACKEND == "native":
        resident, active = native_vram(width * height, size[0] * size[1])
    else:
        resident, active = pytorch_vram(width * height)
    return resource.ResourceProfile(
        resident_ram=384 * MIB, resident_vram=resident,
        active_ram=512 * MIB, active_vram=active, cpu_slots=CPU_THREADS,
    )


class Token(BaseModel):
    text: str
    start: float
    end: float


class Line(BaseModel):
    row: int = 0
    quad: list[list[float]]
    tokens: list[Token]


class Result(BaseModel):
    kind: Literal["result"] = "result"
    lines: list[Line]


class Progress(BaseModel):
    kind: Literal["progress"] = "progress"
    message: str
    running: bool = False


WORKER_EVENT = TypeAdapter(Annotated[Result | Progress | Error, Field(discriminator="kind")])


def recognize(
    job: resource.ManagedJob, estimate: resource.ResourceProfile, path: str, _bytes: int,
    send: Callable[[Result | Progress | Error | resource.QueuedEvent], None],
) -> None:
    key = resource.WorkerKey("ocr", MODEL, (("backend", env.INFERENCE_BACKEND),))

    def attempt(lease: resource.WorkerLease, worker: resource.ModelWorker, can_retry_oom: bool) -> bool:
        send(Progress(message="Preparing OCR…"))
        job.check_cancelled()
        worker.requests.put(path)
        while True:
            event = worker.receive(job, WORKER_EVENT)
            if isinstance(event, Error) and event.code == gpu.OOM_CODE and can_retry_oom:
                return True
            if isinstance(event, Result) or isinstance(event, Error) and event.code == "invalid_image":
                lease.complete()
            elif isinstance(event, Progress) and event.running:
                lease.set_state("running")
            send(event)
            if not isinstance(event, Progress):
                return False

    resource.run_managed_job(
        job, key, estimate,
        lambda: resource.ModelWorker.start(key, estimate, "api.ocr.worker", (gpu.device,), name="ocr", label="OCR"),
        send, attempt,
    )


def _check_png(path: str, _job: resource.ManagedJob, _ctype: str, _size: int) -> resource.ResourceProfile | Response:
    try:
        with Image.open(path, formats=["PNG"]) as image:
            if image.width * image.height <= MAX_IMAGE_PIXELS:
                return profile(image.size)
    except (OSError, ValueError, Image.DecompressionBombError, Image.DecompressionBombWarning):
        pass
    return respond_error(HTTPStatus.BAD_REQUEST, "invalid_image", "Expected a valid preview PNG within the image size limit")


async def handle_request(request: Request) -> Response:
    return await handle_upload_job(
        request, operation="preview OCR", content_types="image/png", max_bytes=MAXIMUM_PNG_BYTES,
        label="OCR image", max_label="64 MiB", prefix="shrimply-ocr-",
        missing_is_zero=False, too_large_status=HTTPStatus.REQUEST_ENTITY_TOO_LARGE,
        read_header=_check_png, thread_name="ocr-request",
        run_job=recognize,
        sanitize_errors=True, error_logger=logger,
    )
