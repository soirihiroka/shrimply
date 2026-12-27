from fractions import Fraction
from importlib import import_module
from typing import Any

import numpy as np
from numpy.typing import NDArray

from api.tts.yukkuri.g2p import LanguageId, PhonemeEvent, text_to_phonemes
from api.tts.yukkuri.phonetics import CHARACTER_SAMPLE_RATES, SoundCharacter, VOICE_PRESETS, VoiceId
from api.tts.yukkuri.synth import ArticulatoryKLModel, SynthesisParams, synthesize_events

__all__ = [
    "CHARACTER_SAMPLE_RATES", "LanguageId", "OpenYukkuriSynthesizer", "PhonemeEvent",
    "SoundCharacter", "SynthesisParams", "VOICE_PRESETS", "VoiceId",
]


class OpenYukkuriSynthesizer:
    def __init__(self) -> None:
        self._tagger: Any = import_module("fugashi").Tagger()
        self._model = ArticulatoryKLModel.load_default()

    def phonemize(self, text: str, language: LanguageId) -> list[PhonemeEvent]:
        return text_to_phonemes(text, language, self._tagger)

    def synthesize_events(self, events: list[PhonemeEvent], params: SynthesisParams) -> tuple[NDArray[np.float32], int, Fraction]:
        return synthesize_events(self._model, events, params)

    def synthesize(self, text: str, language: LanguageId, params: SynthesisParams) -> tuple[NDArray[np.float32], int, Fraction]:
        return self.synthesize_events(self.phonemize(text, language), params)
