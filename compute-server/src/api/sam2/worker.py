import gc
from io import BytesIO
import logging
import os

import numpy as np
import torch
from transformers import Sam2VideoModel, Sam2VideoProcessor

from api import gpu
from api.media import load_image, read_archive_header, read_exact
from api.sam2.protocol import (
    ANALYSIS_REQUEST_VALIDATOR, ARCHIVE_MAGIC, MAXIMUM_FRAME_BYTES,
    ErrorEvent, MaskEvent, ProgressEvent, ResultEvent, encode_event,
)

logger = logging.getLogger("shrimply.sam2.worker")
MASK_SIZE = 256
MODEL_SIZE = 1024
QUANTIZATION_SCALE = 16


def read_archive(path: str):
    with open(path, "rb") as file:
        req = read_archive_header(file, magic=ARCHIVE_MAGIC, max_header=1024 * 1024, validator=ANALYSIS_REQUEST_VALIDATOR, label="SAM2 proxy")
        offsets: list[tuple[int, int]] = []
        for _ in range(req.frame_count):
            length = int.from_bytes(read_exact(file, 8, "SAM2 proxy"), "little")
            if not 0 < length <= MAXIMUM_FRAME_BYTES:
                raise ValueError("Invalid SAM2 proxy frame length")
            offsets.append((file.tell(), length))
            file.seek(length, 1)
        if file.read(1):
            raise ValueError("Unexpected trailing SAM2 proxy archive data")
    return req, offsets


def load_frame(file, offset: tuple[int, int]) -> torch.Tensor:
    file.seek(offset[0])
    decoded = load_image(BytesIO(read_exact(file, offset[1], "SAM2 proxy")))
    if decoded.size != (MODEL_SIZE, MODEL_SIZE):
        raise ValueError(f"SAM2 proxy frame has invalid size {decoded.size}")
    return torch.from_numpy(np.array(decoded)).permute(2, 0, 1).contiguous()


def quantize_mask(mask: torch.Tensor) -> bytes:
    mask = mask.squeeze()
    if tuple(mask.shape) != (MASK_SIZE, MASK_SIZE):
        raise ValueError(f"SAM2 returned invalid mask shape {tuple(mask.shape)}")
    return (mask.float() * QUANTIZATION_SCALE).round().clamp(-128, 127).to(torch.int8).cpu().numpy().tobytes()


def make_session(processor, device: torch.device, dtype: torch.dtype, request):
    session = processor.init_video_session(
        inference_device=device, inference_state_device=device, video_storage_device="cpu", dtype=dtype
    )
    points = [[[[p.x * MODEL_SIZE, p.y * MODEL_SIZE] for p in request.points]]]
    labels = [[[p.label for p in request.points]]]
    box = [[[*(c * MODEL_SIZE for c in (*request.box.minimum, *request.box.maximum))]]] if request.box is not None else None
    processor.add_inputs_to_inference_session(
        inference_session=session, frame_idx=request.seed_frame, obj_ids=1,
        input_points=points if request.points else None, input_labels=labels if request.points else None,
        input_boxes=box, original_size=(MODEL_SIZE, MODEL_SIZE),
    )
    return session


def analyze_archive(connection, model, processor, device, dtype, path: str) -> int:
    request, offsets = read_archive(path)
    completed = 0
    with open(path, "rb") as file, torch.inference_mode():
        for indices, reverse in ((range(request.seed_frame, request.frame_count), False), (range(request.seed_frame, -1, -1), True)):
            session = make_session(processor, device, dtype, request)
            for idx in indices:
                frame = processor(images=load_frame(file, offsets[idx]), device="cpu", return_tensors="pt").pixel_values[0].to(device=device, dtype=dtype)
                output = model(inference_session=session, frame_idx=idx, frame=frame, reverse=reverse)
                if not (reverse and idx == request.seed_frame):
                    connection.send_bytes(encode_event(MaskEvent(frame_index=idx, mask=quantize_mask(output.pred_masks))))
                    completed += 1
                    connection.send_bytes(encode_event(ProgressEvent(message="Tracking objects...", completed_frames=completed, total_frames=request.frame_count)))
                session.processed_frames.pop(idx, None)
    return completed


def run(connection, model_id: str, device_name: str) -> None:
    device = torch.device(device_name)
    dtype = gpu.inference_dtype(device)
    try:
        connection.send_bytes(encode_event(ProgressEvent(message="Loading SAM2 model...", completed_frames=0, total_frames=1)))
        processor = Sam2VideoProcessor.from_pretrained(model_id)
        model = Sam2VideoModel.from_pretrained(model_id, dtype=dtype)
        type(model).to(model, device)
        model.eval()
        logger.info("SAM2 model ready model=%s device=%s dtype=%s", model_id, device, dtype)
    except Exception as exc:
        logger.exception("SAM2 worker initialization failed")
        connection.send_bytes(encode_event(ErrorEvent(code="worker_initialization_failed", message=str(exc))))
        connection.close()
        return
    while True:
        try:
            path = connection.recv_bytes().decode()
        except EOFError:
            break
        completed = None
        try:
            completed = analyze_archive(connection, model, processor, device, dtype, path)
        except Exception as exc:
            logger.exception("SAM2 analysis failed path=%s", path)
            connection.send_bytes(encode_event(ErrorEvent(code="analysis_failed", message=str(exc))))
        finally:
            gc.collect()
            if device.type == "cuda":
                torch.cuda.empty_cache()
        if completed is not None:
            connection.send_bytes(encode_event(ResultEvent(completed_frames=completed)))
    logger.info("SAM2 worker pid=%d shutting down", os.getpid())
    connection.close()
