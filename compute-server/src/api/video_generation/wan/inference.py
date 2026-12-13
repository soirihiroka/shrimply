from __future__ import annotations

from collections.abc import Callable
from contextlib import ExitStack
from pathlib import Path
from typing import Any, Self

from pydantic import BaseModel, ConfigDict, model_validator

from api import gpu
from api.video_generation.protocol import ModelId, WorkerState

WAN21_MODEL_ID = "Wan-AI/Wan2.1-T2V-1.3B-Diffusers"
WAN22_MODEL_ID = "Wan-AI/Wan2.2-TI2V-5B-Diffusers"
WAN21_FRAMES, WAN21_FRAME_RATE = 81, 16
WAN22_FRAMES, WAN22_FRAME_RATE = 121, 24
WAN21_RESOLUTIONS = frozenset(((832, 480), (480, 832)))
WAN22_RESOLUTIONS = frozenset(((1280, 704), (704, 1280)))


class GenerationRequest(BaseModel):
    model_config = ConfigDict(extra="forbid", frozen=True, strict=True)

    model: ModelId
    workflow: str
    prompt: str
    negative_prompt: str
    output: Path
    width: int
    height: int
    frames: int
    frame_rate: int
    steps: int
    guidance_scale: float
    seed: int
    image: Path | None = None

    @model_validator(mode="after")
    def validate_request(self) -> Self:
        if self.model not in {WAN21_MODEL_ID, WAN22_MODEL_ID}:
            raise ValueError(f"unsupported Wan model: {self.model}")
        if self.workflow not in {"t2v", "i2v"}:
            raise ValueError(f"unsupported Wan workflow: {self.workflow}")
        if self.model == WAN21_MODEL_ID and self.workflow != "t2v":
            raise ValueError("Wan 2.1 T2V 1.3B only supports text-to-video")
        if self.workflow == "i2v" and self.image is None:
            raise ValueError("Wan image-to-video requires a first frame")
        if not self.prompt.strip():
            raise ValueError("prompt cannot be empty")
        if not 2 <= self.steps <= 100 or not 1 <= self.guidance_scale <= 10 or self.frames % 4 != 1:
            raise ValueError("Invalid Wan sampling or frame parameters")
        expected = (
            (WAN21_FRAMES, WAN21_FRAME_RATE, WAN21_RESOLUTIONS)
            if self.model == WAN21_MODEL_ID
            else (WAN22_FRAMES, WAN22_FRAME_RATE, WAN22_RESOLUTIONS)
        )
        if (self.frames, self.frame_rate) != expected[:2] or (self.width, self.height) not in expected[2]:
            raise ValueError("Wan frame count, rate, or resolution does not match the model")
        return self


def generate(
    request: GenerationRequest,
    progress: Callable[[str, WorkerState], None],
    device: str,
) -> None:
    import numpy as np
    import torch
    from diffusers import AutoencoderKLWan, WanImageToVideoPipeline, WanPipeline
    from diffusers.pipelines.wan.pipeline_output import WanPipelineOutput

    from api.media import encode_video, load_image

    if not gpu.bf16_supported(device):
        raise RuntimeError("Wan requires a BF16-capable CUDA device")
    vae = AutoencoderKLWan.from_pretrained(request.model, subfolder="vae", dtype=torch.float32)
    if vae is None:
        raise RuntimeError(f"Could not load Wan VAE {request.model}")

    def on_step_end(_pipe: Any, step: int, _t: Any, values: dict[str, torch.Tensor]) -> dict[str, torch.Tensor]:
        progress(f"Generating Wan video… step {step + 1}/{request.steps}", "generating")
        return values

    pipe_cls: Any = WanImageToVideoPipeline if request.workflow == "i2v" else WanPipeline
    pipe = pipe_cls.from_pretrained(request.model, vae=vae, dtype=torch.bfloat16)
    if pipe is None:
        raise RuntimeError(f"Could not load Wan pipeline {request.model}")
    pipe.vae.enable_tiling()
    pipe.enable_model_cpu_offload(device=device)
    pipe.set_progress_bar_config(disable=True)

    call_kwargs: dict[str, Any] = {
        "prompt": request.prompt,
        "negative_prompt": request.negative_prompt,
        "height": request.height,
        "width": request.width,
        "num_frames": request.frames,
        "num_inference_steps": request.steps,
        "guidance_scale": request.guidance_scale,
        "generator": torch.Generator(device="cpu").manual_seed(request.seed),
        "output_type": "np",
        "callback_on_step_end": on_step_end,
        "callback_on_step_end_tensor_inputs": [],
    }
    with ExitStack() as stack, torch.inference_mode():
        if request.workflow == "i2v":
            if request.image is None:
                raise RuntimeError("Wan image-to-video requires a first frame")
            call_kwargs["image"] = stack.enter_context(load_image(request.image))
        output = pipe(**call_kwargs)
    if not isinstance(output, WanPipelineOutput):
        raise TypeError("Wan pipeline returned an invalid result")
    frames = getattr(output, "frames", None)
    if not isinstance(frames, np.ndarray) or frames.ndim != 5 or frames.shape[0] != 1:
        raise TypeError("Wan pipeline returned invalid video frames")
    expected = (request.frames, request.height, request.width, 3)
    if frames[0].shape != expected:
        raise RuntimeError(f"Wan returned frames of shape {frames[0].shape}, expected {expected}")
    progress("Encoding Wan video…", "decoding")
    encode_video(request.output, frames[0], request.frame_rate, torch.cuda.current_device())
