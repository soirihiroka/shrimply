import torch
import triton
import triton.language as tl


def _launch(kernel, grid, *args, **kwargs):
    kernel[grid](*args, **kwargs)


@triton.jit
def _adaptive_rms_norm_kernel(
    values, scale, bias, norm_weight, output,
    scale_row_stride, bias_row_stride, sequence_length,
    dimension: tl.constexpr, epsilon: tl.constexpr, block_size: tl.constexpr,
):
    row = tl.program_id(0)
    cols = tl.arange(0, block_size)
    mask = cols < dimension
    offsets = row * dimension + cols
    x = tl.load(values + offsets, mask=mask, other=0.0)
    xf = x.to(tl.float32)
    inv_rms = tl.rsqrt(tl.sum(xf * xf, axis=0) / dimension + epsilon)
    param_row = row // sequence_length
    s = tl.load(scale + param_row * scale_row_stride + cols, mask=mask, other=0.0)
    b = tl.load(bias + param_row * bias_row_stride + cols, mask=mask, other=0.0)
    w = tl.load(norm_weight + cols, mask=mask, other=0.0)
    normed = (xf * inv_rms).to(x.dtype)
    tl.store(output + offsets, (s * (normed * w).to(x.dtype)).to(x.dtype) + b, mask=mask)


@triton.jit
def _snake_beta_kernel(
    values, alpha, beta, output, elements, channels, length,
    logarithmic: tl.constexpr, block_size: tl.constexpr,
):
    offsets = tl.program_id(0) * block_size + tl.arange(0, block_size)
    mask = offsets < elements
    ch = (offsets // length) % channels
    x = tl.load(values + offsets, mask=mask, other=0.0)
    a = tl.load(alpha + ch, mask=mask, other=0.0)
    b = tl.load(beta + ch, mask=mask, other=0.0)
    if logarithmic:
        a = tl.exp(a.to(tl.float32)).to(a.dtype)
        b = tl.exp(b.to(tl.float32)).to(b.dtype)
    sin_x = tl.sin((x * a).to(x.dtype).to(tl.float32)).to(x.dtype)
    tl.store(output + offsets, x + ((sin_x * sin_x).to(x.dtype) / (b + 1.0e-9).to(x.dtype)).to(x.dtype), mask=mask)


@triton.jit
def _weight_norm_kernel(weight_v, weight_g, output, columns: tl.constexpr, block_size: tl.constexpr):
    row = tl.program_id(0)
    cols = tl.arange(0, block_size)
    mask = cols < columns
    offsets = row * columns + cols
    x = tl.load(weight_v + offsets, mask=mask, other=0.0)
    xf = x.to(tl.float32)
    norm = tl.sqrt(tl.sum(xf * xf, axis=0)).to(x.dtype)
    tl.store(output + offsets, (x * tl.load(weight_g + row)).to(x.dtype) / norm, mask=mask)


def require_triton() -> None:
    if not torch.cuda.is_available():
        raise RuntimeError("IndexTTS Triton kernels require CUDA")


def adaptive_rms_norm(
    values: torch.Tensor, scale: torch.Tensor, bias: torch.Tensor, norm_weight: torch.Tensor, epsilon: float
) -> torch.Tensor:
    if values.device.type != "cuda":
        raise RuntimeError("IndexTTS adaptive RMSNorm requires CUDA")
    dim = values.shape[-1]
    if values.ndim != 3 or scale.ndim != 3 or bias.shape != scale.shape or scale.shape[-1] != dim or norm_weight.shape != (dim,):
        raise ValueError("IndexTTS adaptive RMSNorm received invalid tensor shapes")
    if scale.shape[0] != values.shape[0] or scale.shape[1] != 1:
        raise ValueError("IndexTTS adaptive RMSNorm requires one condition per batch")
    x = values.contiguous()
    out = torch.empty_like(x)
    _launch(
        _adaptive_rms_norm_kernel, (x.numel() // dim,),
        x, scale, bias, norm_weight, out, scale.stride(0), bias.stride(0),
        values.shape[1], dim, epsilon, triton.next_power_of_2(dim), num_warps=8,
    )
    return out


def snake_beta(values: torch.Tensor, alpha: torch.Tensor, beta: torch.Tensor, logarithmic: bool) -> torch.Tensor:
    if values.device.type != "cuda":
        raise RuntimeError("IndexTTS SnakeBeta requires CUDA")
    if values.ndim != 3 or alpha.ndim != 1 or beta.shape != alpha.shape or values.shape[1] != alpha.shape[0]:
        raise ValueError("IndexTTS SnakeBeta received invalid tensor shapes")
    x = values.contiguous()
    out = torch.empty_like(x)
    n, block = x.numel(), 256
    _launch(
        _snake_beta_kernel, (triton.cdiv(n, block),),
        x, alpha, beta, out, n, values.shape[1], values.shape[2], logarithmic, block, num_warps=4,
    )
    return out


def weight_norm(weight_v: torch.Tensor, weight_g: torch.Tensor, *, inplace: bool = False) -> torch.Tensor:
    if weight_v.device.type != "cuda":
        raise RuntimeError("IndexTTS weight normalization requires CUDA")
    if weight_v.ndim < 2 or weight_g.numel() != weight_v.shape[0]:
        raise ValueError("IndexTTS weight normalization dimensions do not match")
    if inplace and not weight_v.is_contiguous():
        raise ValueError("In-place IndexTTS weight normalization requires contiguous weights")
    x = weight_v if inplace else weight_v.contiguous()
    rows = x.shape[0]
    cols = x.numel() // rows
    block = triton.next_power_of_2(cols)
    if block > 65_536:
        raise ValueError("IndexTTS weight normalization row is too large for Triton")
    out = x if inplace else torch.empty_like(x)
    _launch(_weight_norm_kernel, (rows,), x, weight_g, out, cols, block, num_warps=4 if block <= 2_048 else 8)
    return out
