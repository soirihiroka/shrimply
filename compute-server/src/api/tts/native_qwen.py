"""Qwen3-TTS input preparation. The CUDA extension owns models and clone prompts."""
import json
from pathlib import Path

import numpy as np
import torch
from transformers import Qwen2Tokenizer

from api import gpu
from api.tts.audio_features import decode_audio, mel_spectrogram
from api.tts.requests import QwenCustomVoiceRequest, QwenVoiceCloneRequest, QwenVoiceDesignRequest

SAMPLE_RATE = 24_000


def load(path: Path, device: torch.device, dtype: torch.dtype):
    load_model = gpu.native_factory("QwenTts", device, dtype)
    tokenizer = Qwen2Tokenizer.from_pretrained(path)
    model = load_model(path=path)

    def generate(request: QwenCustomVoiceRequest | QwenVoiceCloneRequest | QwenVoiceDesignRequest):
        def encode(role: str, text: str, suffix: str = "") -> list[int]:
            return tokenizer.encode(f"<|im_start|>{role}\n{text}<|im_end|>\n{suffix}")

        audio = mel = None
        reference: list[int] = []
        instruction: list[int] = []
        if isinstance(request, QwenVoiceCloneRequest):
            waveform = decode_audio(request.reference_audio, sample_rate=SAMPLE_RATE)
            audio = waveform.samples.numpy().tobytes()
            features = mel_spectrogram(waveform, torch.device("cpu"), sample_rate=SAMPLE_RATE, n_mels=128)
            mel = features.transpose(1, 2).numpy().tobytes()
            if not request.audio_only and request.reference_text:
                reference = encode("assistant", request.reference_text)[3:-2]
        elif request.instruction:
            instruction = encode("user", request.instruction)
        prompt = json.dumps({
            "ids": encode("assistant", request.text, "<|im_start|>assistant\n"),
            "language": request.language,
            "instruction": instruction,
            "speaker": request.speaker if isinstance(request, QwenCustomVoiceRequest) else None,
            "reference": reference,
        })
        raw = model.synthesize(prompt, audio=audio, mel=mel)
        return np.frombuffer(raw, dtype="<f4"), SAMPLE_RATE

    return generate
