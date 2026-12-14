import gc
from importlib.machinery import ModuleSpec
import sys
import types
from typing import Literal

import torch

type Precision = Literal["auto", "bfloat16", "float16", "float32"]

device = "cuda:0" if torch.cuda.is_available() else "cpu"


def available_vram() -> int:
    return torch.cuda.mem_get_info(device)[0]


def total_vram() -> int:
    return torch.cuda.get_device_properties(device).total_memory


def bf16_supported(selected: str | torch.device | None = None) -> bool:
    dev = torch.device(device if selected is None else selected)
    if dev.type != "cuda":
        return False
    with torch.cuda.device(dev):
        return torch.cuda.is_bf16_supported(including_emulation=False)


def inference_dtype(selected: str | torch.device, precision: Precision = "auto") -> torch.dtype:
    dev = torch.device(selected)
    if precision == "auto":
        return torch.float32 if dev.type != "cuda" else (torch.bfloat16 if bf16_supported(dev) else torch.float16)
    if precision == "bfloat16":
        if dev.type == "cuda" and not bf16_supported(dev):
            raise ValueError("The selected GPU does not support native BF16. Choose Automatic, FP16, or FP32.")
        return torch.bfloat16
    return torch.float16 if precision == "float16" else torch.float32


def generate_token_ids(model: torch.nn.Module, *args: object, **kwargs: object) -> torch.Tensor:
    if not callable(generate := getattr(model, "generate", None)):
        raise TypeError(f"{type(model).__name__} does not support generation")
    if not isinstance(token_ids := generate(*args, **kwargs), torch.Tensor):
        raise TypeError(f"{type(model).__name__} returned invalid token IDs")
    return token_ids


def is_out_of_memory(error_or_message: BaseException | str) -> bool:
    if isinstance(error_or_message, torch.OutOfMemoryError):
        return True
    lowered = str(error_or_message).lower()
    return "out of memory" in lowered or "not enough gpu memory" in lowered


def clear_cuda_cache(selected: str | torch.device | None = None, *, collect: bool = False) -> None:
    if collect:
        gc.collect()
    dev = torch.device(device if selected is None else selected)
    if dev.type == "cuda" and torch.cuda.is_available():
        with torch.cuda.device(dev):
            torch.cuda.empty_cache()


def stub_module(name: str, *, package: bool = False, replace: bool = False, **attrs: object) -> types.ModuleType:
    mod = types.ModuleType(name)
    mod.__spec__ = ModuleSpec(name, loader=None, is_package=package)
    if package:
        mod.__path__ = []
    for k, v in attrs.items():
        setattr(mod, k, v)
    if replace:
        sys.modules[name] = mod
        return mod
    return sys.modules.setdefault(name, mod)


def select_device(selected: str) -> None:
    from api import resource

    available = ("cpu", *(f"cuda:{i}" for i in range(torch.cuda.device_count())))
    if selected not in available:
        raise ValueError(f"Compute device {selected!r} is unavailable")
    resource.scheduler.select_device(selected)
