from functools import lru_cache
from inspect import unwrap
from io import BytesIO
import logging

import numpy as np
import torch
from PIL import Image

import env
from api import gpu
from api.media import FrameArchive, load_image
from api.resource import ModelWorker, run_worker_loop
from api.sam2.protocol import AnalysisRequest, MaskEvent, ProgressEvent, ResultEvent

logger = logging.getLogger("shrimply.sam2.worker")
MASK_SIZE, MODEL_SIZE, QUANTIZATION_SCALE = 256, 1024, 16


def load_frame(data: bytes) -> Image.Image:
    if (decoded := load_image(BytesIO(data))).size != (MODEL_SIZE, MODEL_SIZE):
        raise ValueError(f"SAM2 proxy frame has invalid size {decoded.size}")
    return decoded


def quantize_mask(mask: torch.Tensor) -> bytes:
    if tuple((mask := mask.squeeze()).shape) != (MASK_SIZE, MASK_SIZE):
        raise ValueError(f"SAM2 returned invalid mask shape {tuple(mask.shape)}")
    return (mask.float() * QUANTIZATION_SCALE).round().clamp(-128, 127).to(torch.int8).cpu().numpy().tobytes()


def make_session(processor, device: torch.device, dtype: torch.dtype, request):
    session = processor.init_video_session(inference_device=device, inference_state_device=device, video_storage_device="cpu", dtype=dtype)
    box = [[[*(c * MODEL_SIZE for c in (*request.box.minimum, *request.box.maximum))]]] if request.box is not None else None
    processor.add_inputs_to_inference_session(
        inference_session=session, frame_idx=request.seed_frame, obj_ids=1,
        input_points=[[[[p.x * MODEL_SIZE, p.y * MODEL_SIZE] for p in request.points]]] if request.points else None,
        input_labels=[[[p.label for p in request.points]]] if request.points else None,
        input_boxes=box, original_size=(MODEL_SIZE, MODEL_SIZE),
    )
    return session


def run(worker: ModelWorker, model_id: str, device_name: str) -> None:
    device = torch.device(device_name)
    dtype = gpu.inference_dtype(device)

    def init(send):
        send(ProgressEvent(message="Loading SAM2 model...", completed_frames=0, total_frames=1))
        if env.INFERENCE_BACKEND == "native":
            from huggingface_hub import hf_hub_download

            load = gpu.native_factory("Sam2", device)
            model = load(config=hf_hub_download(model_id, "config.json"), weights=hf_hub_download(model_id, "model.safetensors"))
            return model, None

        from transformers import Sam2VideoModel, Sam2VideoProcessor

        processor, model = Sam2VideoProcessor.from_pretrained(model_id), Sam2VideoModel.from_pretrained(model_id, dtype=dtype)
        # Transformers stores these embeddings in two static LRUs. Give each
        # module its own cache so the last frame cannot outlive the model.
        for layer in model.modules():
            if callable(build := getattr(layer, "build_sine_position_embedding", None)):
                setattr(layer, "build_sine_position_embedding", lru_cache(1)(unwrap(build)))
        type(model).to(model, device)
        model.eval()
        logger.info("SAM2 model ready model=%s device=%s dtype=%s", model_id, device, dtype)
        return model, processor

    def handle(archive: FrameArchive[AnalysisRequest], state, send) -> ResultEvent:
        model, processor = state
        req = archive.request
        points: list[tuple[float, float, int]] = []
        if processor is None:
            if req.box:
                points.extend((x, y, label) for (x, y), label in ((req.box.minimum, 2), (req.box.maximum, 3)))
            points.extend((p.x, p.y, p.label) for p in req.points)
        completed = 0
        with open(archive.path, "rb") as file, torch.inference_mode():
            for reverse in (False, True):
                # Native keeps the seed memory across the direction change.
                session = make_session(processor, device, dtype, req) if processor is not None else None
                first = req.seed_frame - int(reverse and processor is None)
                for idx in range(first, -1, -1) if reverse else range(first, req.frame_count):
                    image = load_frame(archive.read_frame(file, idx))
                    if session is None:
                        # A seed at the forward endpoint still anchors the backward pass.
                        terminal = idx == 0 if reverse else idx + 1 == req.frame_count and (idx != req.seed_frame or idx == 0)
                        mask = model.frame(image.tobytes(), points if idx == req.seed_frame else [], reverse and idx == first, terminal)
                    else:
                        tensor = torch.from_numpy(np.array(image)).permute(2, 0, 1).contiguous()
                        frame = processor(images=tensor, device="cpu", return_tensors="pt").pixel_values[0].to(device=device, dtype=dtype)
                        output = model(inference_session=session, frame_idx=idx, frame=frame, reverse=reverse)
                        session.processed_frames.pop(idx, None)
                        if reverse and idx == req.seed_frame:
                            continue
                        mask = quantize_mask(output.pred_masks)
                    send(MaskEvent(frame_index=idx, mask=mask))
                    completed += 1
                    send(ProgressEvent(message="Tracking objects...", completed_frames=completed, total_frames=req.frame_count))
        if processor is None:
            model.reset()
        return ResultEvent(completed_frames=completed)

    run_worker_loop(worker, device_name, worker_logger=logger, label="SAM2", init=init, handle=handle, error_code="analysis_failed")
