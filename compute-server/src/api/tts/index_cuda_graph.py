from collections import OrderedDict
from collections.abc import Callable

import torch
from torch import Tensor

type GraphKey = tuple[tuple[tuple[int, ...], torch.dtype, torch.device], ...]
type CapturedGraph = tuple[torch.cuda.CUDAGraph, tuple[Tensor, ...], Tensor]
type CudaGraphCache = OrderedDict[GraphKey, CapturedGraph]

CUDA_GRAPH_CACHE_ENTRIES = 2


def replay_cuda_graph(
    cache: CudaGraphCache,
    function: Callable[..., Tensor],
    inputs: tuple[Tensor, ...],
    pool=None,
) -> Tensor:
    if not inputs or any(v.device.type != "cuda" for v in inputs):
        raise RuntimeError("IndexTTS CUDA Graph inputs must be CUDA tensors")
    device = inputs[0].device
    if any(v.device != device for v in inputs):
        raise RuntimeError("IndexTTS CUDA Graph inputs must share one device")
    key = tuple((tuple(v.shape), v.dtype, v.device) for v in inputs)
    captured = cache.get(key)
    if captured is None:
        static_inputs = tuple(v.detach().clone() for v in inputs)
        stream = torch.cuda.Stream(device=device)
        stream.wait_stream(torch.cuda.current_stream(device))
        with torch.cuda.stream(stream):
            function(*static_inputs)
        stream.synchronize()
        graph = torch.cuda.CUDAGraph()
        with torch.cuda.graph(graph, pool=pool, stream=stream):
            static_output = function(*static_inputs)
        captured = (graph, static_inputs, static_output)
        cache[key] = captured
        if len(cache) > CUDA_GRAPH_CACHE_ENTRIES:
            cache.popitem(last=False)[1][0].reset()
    cache.move_to_end(key)
    graph, static_inputs, static_output = captured
    for static, value in zip(static_inputs, inputs, strict=True):
        static.copy_(value)
    graph.replay()
    return static_output
