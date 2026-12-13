import torch
from torch import Tensor, nn
from torch.nn import functional as F


def _bn_relu(channels: int, *, relu: bool = True) -> nn.Sequential:
    seq = nn.Sequential()
    seq.add_module("batchnorm", nn.BatchNorm1d(channels, affine=relu))
    if relu:
        seq.add_module("relu", nn.ReLU(inplace=True))
    return seq


class BasicResBlock(nn.Module):
    def __init__(self, in_ch: int, ch: int, stride: int = 1) -> None:
        super().__init__()
        self.conv1 = nn.Conv2d(in_ch, ch, 3, stride=(stride, 1), padding=1, bias=False)
        self.bn1 = nn.BatchNorm2d(ch)
        self.conv2 = nn.Conv2d(ch, ch, 3, padding=1, bias=False)
        self.bn2 = nn.BatchNorm2d(ch)
        self.shortcut = (
            nn.Sequential(nn.Conv2d(in_ch, ch, 1, stride=(stride, 1), bias=False), nn.BatchNorm2d(ch))
            if stride != 1 or in_ch != ch
            else nn.Sequential()
        )

    def forward(self, x: Tensor) -> Tensor:
        return F.relu(self.bn2(self.conv2(F.relu(self.bn1(self.conv1(x))))) + self.shortcut(x))


class FCM(nn.Module):
    def __init__(self, feature_dim: int, ch: int = 32, blocks: tuple[int, int] = (2, 2)) -> None:
        super().__init__()
        self.conv1 = nn.Conv2d(1, ch, 3, padding=1, bias=False)
        self.bn1 = nn.BatchNorm2d(ch)
        self.layer1 = nn.Sequential(BasicResBlock(ch, ch, 2), *(BasicResBlock(ch, ch) for _ in range(blocks[0] - 1)))
        self.layer2 = nn.Sequential(BasicResBlock(ch, ch, 2), *(BasicResBlock(ch, ch) for _ in range(blocks[1] - 1)))
        self.conv2 = nn.Conv2d(ch, ch, 3, stride=(2, 1), padding=1, bias=False)
        self.bn2 = nn.BatchNorm2d(ch)
        self.out_channels = ch * (feature_dim // 8)

    def forward(self, x: Tensor) -> Tensor:
        x = F.relu(self.bn2(self.conv2(self.layer2(self.layer1(F.relu(self.bn1(self.conv1(x.unsqueeze(1)))))))))
        b, c, f, t = x.shape
        return x.reshape(b, c * f, t)


class TDNNLayer(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, k: int, stride: int = 1, dilation: int = 1) -> None:
        super().__init__()
        self.linear = nn.Conv1d(in_ch, out_ch, k, stride=stride, padding=(k - 1) // 2 * dilation, dilation=dilation, bias=False)
        self.nonlinear = _bn_relu(out_ch)

    def forward(self, x: Tensor) -> Tensor:
        return self.nonlinear(self.linear(x))


class CAMLayer(nn.Module):
    def __init__(self, bottleneck: int, out_ch: int, k: int, dilation: int, reduction: int = 2) -> None:
        super().__init__()
        self.linear_local = nn.Conv1d(bottleneck, out_ch, k, padding=(k - 1) // 2 * dilation, dilation=dilation, bias=False)
        self.linear1 = nn.Conv1d(bottleneck, bottleneck // reduction, 1)
        self.relu = nn.ReLU(inplace=True)
        self.linear2 = nn.Conv1d(bottleneck // reduction, out_ch, 1)
        self.sigmoid = nn.Sigmoid()

    def forward(self, x: Tensor) -> Tensor:
        pooled = F.avg_pool1d(x, 100, stride=100, ceil_mode=True)
        pooled = pooled.unsqueeze(-1).expand(*pooled.shape, 100).reshape(*pooled.shape[:-1], -1)
        ctx = x.mean(-1, keepdim=True) + pooled[..., : x.shape[-1]]
        return self.linear_local(x) * self.sigmoid(self.linear2(self.relu(self.linear1(ctx))))


class CAMDenseTDNNLayer(nn.Module):
    def __init__(self, in_ch: int, out_ch: int, bottleneck: int, k: int, dilation: int) -> None:
        super().__init__()
        self.nonlinear1 = _bn_relu(in_ch)
        self.linear1 = nn.Conv1d(in_ch, bottleneck, 1, bias=False)
        self.nonlinear2 = _bn_relu(bottleneck)
        self.cam_layer = CAMLayer(bottleneck, out_ch, k, dilation)

    def forward(self, x: Tensor) -> Tensor:
        return self.cam_layer(self.nonlinear2(self.linear1(self.nonlinear1(x))))


class CAMDenseTDNNBlock(nn.ModuleList):
    def __init__(self, layers: int, in_ch: int, out_ch: int, bottleneck: int, k: int, dilation: int) -> None:
        super().__init__()
        for i in range(layers):
            self.add_module(f"tdnnd{i + 1}", CAMDenseTDNNLayer(in_ch + i * out_ch, out_ch, bottleneck, k, dilation))

    def forward(self, x: Tensor) -> Tensor:
        for layer in self:
            x = torch.cat((x, layer(x)), dim=1)
        return x


class TransitLayer(nn.Module):
    def __init__(self, in_ch: int, out_ch: int) -> None:
        super().__init__()
        self.nonlinear = _bn_relu(in_ch)
        self.linear = nn.Conv1d(in_ch, out_ch, 1, bias=False)

    def forward(self, x: Tensor) -> Tensor:
        return self.linear(self.nonlinear(x))


class StatsPool(nn.Module):
    def forward(self, x: Tensor) -> Tensor:
        return torch.cat((x.mean(dim=-1), x.std(dim=-1, unbiased=True)), dim=-1)


class DenseLayer(nn.Module):
    def __init__(self, in_ch: int, out_ch: int) -> None:
        super().__init__()
        self.linear = nn.Conv1d(in_ch, out_ch, 1, bias=False)
        self.nonlinear = _bn_relu(out_ch, relu=False)

    def forward(self, x: Tensor) -> Tensor:
        return self.nonlinear(self.linear(x.unsqueeze(-1)).squeeze(-1))


class SpeakerEncoder(nn.Module):
    def __init__(self, feature_dim: int = 80, emb_dim: int = 192, growth: int = 32, init_ch: int = 128) -> None:
        super().__init__()
        self.head = FCM(feature_dim)
        self.xvector = nn.Sequential()
        self.xvector.add_module("tdnn", TDNNLayer(self.head.out_channels, init_ch, k=5, stride=2))
        ch = init_ch
        for i, (layers, dilation) in enumerate(((12, 1), (24, 2), (16, 2))):
            self.xvector.add_module(f"block{i + 1}", CAMDenseTDNNBlock(layers, ch, growth, 4 * growth, 3, dilation))
            ch += layers * growth
            self.xvector.add_module(f"transit{i + 1}", TransitLayer(ch, ch // 2))
            ch //= 2
        self.xvector.add_module("out_nonlinear", _bn_relu(ch))
        self.xvector.add_module("stats", StatsPool())
        self.xvector.add_module("dense", DenseLayer(2 * ch, emb_dim))

    def forward(self, features: Tensor) -> Tensor:
        return self.xvector(self.head(features.permute(0, 2, 1)))
