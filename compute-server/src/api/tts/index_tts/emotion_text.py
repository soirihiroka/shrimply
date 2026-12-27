import json
from pathlib import Path
import re
from typing import Annotated

from pydantic import BaseModel, ConfigDict, Field
import torch
from torch import Tensor
from transformers import AutoModelForCausalLM, AutoTokenizer

from api import gpu
from api.gpu import generate_token_ids

_FALLBACK_RE = re.compile(r'([^\s":.,]+?)"?\s*:\s*([\d.]+)')
_MELANCHOLIC_WORDS = frozenset(("低落", "melancholy", "melancholic", "depression", "depressed", "gloomy"))
type _Score = Annotated[float, Field(ge=0.0, le=1.2)]


class EmotionScores(BaseModel):
    model_config = ConfigDict(extra="ignore", strict=True)

    happy: _Score = Field(default=0.0, alias="高兴")
    angry: _Score = Field(default=0.0, alias="愤怒")
    sad: _Score = Field(default=0.0, alias="悲伤")
    afraid: _Score = Field(default=0.0, alias="恐惧")
    disgusted: _Score = Field(default=0.0, alias="反感")
    melancholic: _Score = Field(default=0.0, alias="低落")
    surprised: _Score = Field(default=0.0, alias="惊讶")
    calm: _Score = Field(default=0.0, alias="自然")


class EmotionTextAnalyzer:
    def __init__(self, model_directory: Path, device: torch.device, dtype: torch.dtype) -> None:
        if (tokenizer := AutoTokenizer.from_pretrained(model_directory, local_files_only=True)) is None:
            raise RuntimeError("Could not load the emotion tokenizer")
        # tokenizers 0.23 keeps BPE merges on the pool thread after its tokenizer is dropped.
        tokenizer.backend_tokenizer.model._resize_cache(0)
        self._tokenizer = tokenizer
        self._model = AutoModelForCausalLM.from_pretrained(
            model_directory, local_files_only=True, dtype=dtype, disable_mmap=True,
        ).to(device).eval()

    @torch.inference_mode()
    def analyze(self, text: str) -> list[float]:
        prompt = self._tokenizer.apply_chat_template(
            [{"role": "system", "content": "文本情感分类"}, {"role": "user", "content": text}],
            tokenize=False, add_generation_prompt=True, enable_thinking=False,
        )
        if not isinstance(prompt, str):
            raise RuntimeError("Emotion tokenizer did not produce a text prompt")
        encoded = self._tokenizer([prompt], return_tensors="pt")
        input_ids, attention_mask = encoded["input_ids"], encoded["attention_mask"]
        if not isinstance(input_ids, Tensor) or not isinstance(attention_mask, Tensor):
            raise RuntimeError("Emotion tokenizer did not produce tensor inputs")
        if (eos_token := self._tokenizer.eos_token_id) is None:
            raise RuntimeError("Emotion tokenizer has no end token")
        generated = generate_token_ids(
            self._model, input_ids.to(self._model.device), attention_mask=attention_mask.to(self._model.device),
            max_new_tokens=32_768, pad_token_id=eos_token,
        )
        output = generated[0, input_ids.shape[1] :].tolist()
        start = len(output) - output[::-1].index(151_668) if 151_668 in output else 0
        if not isinstance(decoded := self._tokenizer.decode(output[start:], skip_special_tokens=True), str):
            raise RuntimeError("Emotion tokenizer returned multiple responses")
        try:
            raw = json.loads(decoded)
        except json.JSONDecodeError:
            raw = {m.group(1): float(m.group(2)) for m in _FALLBACK_RE.finditer(decoded)}
        if not isinstance(raw, dict):
            raise ValueError("Emotion model response must be a JSON mapping")
        scores = EmotionScores.model_validate(raw)
        if any(w in text.lower() for w in _MELANCHOLIC_WORDS):
            scores.sad, scores.melancholic = scores.melancholic, scores.sad
        values = list(scores.model_dump().values())
        if not any(v > 0 for v in values):
            values[-1] = 1.0
        return values


@gpu.worker_cache()
@gpu.model_loader
def load_emotion_text_analyzer(model_directory: Path, device: torch.device, dtype: torch.dtype) -> EmotionTextAnalyzer:
    return EmotionTextAnalyzer(model_directory, device, dtype)
