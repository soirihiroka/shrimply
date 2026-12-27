from collections.abc import Callable, Generator
from contextlib import contextmanager, nullcontext
from functools import lru_cache, partial, wraps
import gc
from pathlib import Path
import threading
from importlib import import_module
from importlib.machinery import ModuleSpec
import sys
import types
from typing import Literal

from huggingface_hub.constants import HF_HOME
import torch

type Precision = Literal["auto", "bfloat16", "float16", "float32"]

OOM_CODE = "cuda_out_of_memory"
KERNEL_CACHE = Path(HF_HOME) / "shrimply-kernels"
device = "cuda:0" if torch.cuda.is_available() else "cpu"


# Imports and Transformers model construction temporarily patch process-wide
# modules, torch defaults and initializers. Serialize setup, not inference.
import_lock = threading.RLock()
_owners_lock = threading.Lock()
_owners = 0
_worker = threading.local()


@contextmanager
def model_scope() -> Generator[None]:
    """Release shared CUDA workspaces only when no model can still use them."""
    global _owners
    selected = torch.device(device)
    with _owners_lock:
        _owners += 1
    try:
        with torch.cuda.device(selected) if selected.type == "cuda" else nullcontext():
            yield
    finally:
        _worker.__dict__.clear()
        with _owners_lock:
            _owners -= 1
            if not _owners and selected.type == "cuda":
                torch.cuda.synchronize(selected)
                # Pinned PyTorch caches a cuBLAS workspace per handle and stream.
                # These allocations survive both gc.collect and empty_cache.
                torch._C._cuda_clearCublasWorkspaces()
                clear_cuda_cache(selected)


def model_loader[**P, T](fn: Callable[P, T]) -> Callable[P, T]:
    @wraps(fn)
    def load(*args: P.args, **kwargs: P.kwargs) -> T:
        with import_lock:
            return fn(*args, **kwargs)
    return load


def worker_cache(maxsize: int = 1):
    """Keep model references only until the current worker leaves model_scope."""
    def decorate[**P, T](fn: Callable[P, T]) -> Callable[P, T]:
        @wraps(fn)
        def call(*args: P.args, **kwargs: P.kwargs) -> T:
            if not hasattr(_worker, "caches"):
                _worker.caches = {}
            caches = _worker.caches
            if fn not in caches:
                caches[fn] = lru_cache(maxsize)(fn)
            return caches[fn](*args, **kwargs)

        return call
    return decorate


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


def native_factory(name: str, selected: str | torch.device, dtype: torch.dtype | None = None) -> partial:
    """Check CUDA before preparing model assets. Keep Python-only installations independent."""
    dev = torch.device(selected)
    if dev.type != "cuda":
        raise ValueError(f"Native {name} requires CUDA")
    constructor = getattr(import_module("_shrimply_inference"), name)
    precision = {} if dtype is None else {"precision": str(dtype).removeprefix("torch.")}
    return partial(constructor, device=dev.index or 0, cache=KERNEL_CACHE, **precision)


def generate_token_ids(model: torch.nn.Module, *args: object, **kwargs: object) -> torch.Tensor:
    if not callable(generate := getattr(model, "generate", None)):
        raise TypeError(f"{type(model).__name__} does not support generation")
    if not isinstance(token_ids := generate(*args, **kwargs), torch.Tensor):
        raise TypeError(f"{type(model).__name__} returned invalid token IDs")
    return token_ids


def is_out_of_memory(error: BaseException) -> bool:
    # Keep the extension optional for Python-only installs.
    native = sys.modules.get("_shrimply_inference")
    if isinstance(error, getattr(native, "CudaOutOfMemory", ())):
        return True
    if isinstance(error, torch.OutOfMemoryError):
        return True
    lowered = str(error).lower()
    return "cuda out of memory" in lowered or "cuda error: out of memory" in lowered or "not enough gpu memory" in lowered


def clear_cuda_cache(selected: str | torch.device | None = None, *, collect: bool = False) -> None:
    if collect:
        gc.collect()
    dev = torch.device(device if selected is None else selected)
    if dev.type == "cuda" and torch.cuda.is_available():
        with torch.cuda.device(dev):
            torch.cuda.empty_cache()


@contextmanager
def temporary_modules() -> Generator[Callable[..., types.ModuleType]]:
    """Supply optional imports just while loading a third-party module."""
    inserted: dict[str, types.ModuleType] = {}

    def stub(name: str, *, package: bool = False, **attrs: object) -> types.ModuleType:
        if name in sys.modules:
            return sys.modules[name]
        mod = types.ModuleType(name)
        mod.__spec__ = ModuleSpec(name, loader=None, is_package=package)
        if package:
            mod.__path__ = []
        vars(mod).update(attrs)
        inserted[name] = sys.modules[name] = mod
        return mod

    with import_lock:
        try:
            yield stub
        finally:
            for name, mod in inserted.items():
                if sys.modules.get(name) is mod:
                    del sys.modules[name]


def select_device(selected: str) -> None:
    from api import resource

    available = ("cpu", *(f"cuda:{i}" for i in range(torch.cuda.device_count())))
    if selected not in available:
        raise ValueError(f"Compute device {selected!r} is unavailable")
    resource.scheduler.select_device(selected)
