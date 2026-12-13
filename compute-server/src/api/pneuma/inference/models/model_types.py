from typing import TYPE_CHECKING

from torch import nn

if TYPE_CHECKING:
    from api.pneuma.inference.models.models import SpeakerConditionedSynthesizer
    from api.pneuma.inference.models.models_v3 import (
        SynthesizerTrnBigVGANV32,
        SynthesizerTrnBigVGANV33,
    )

    type PneumaModel = (
        SpeakerConditionedSynthesizer
        | SynthesizerTrnBigVGANV32
        | SynthesizerTrnBigVGANV33
    )
else:
    type PneumaModel = nn.Module
