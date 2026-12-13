import base64
from dataclasses import dataclass
from functools import cache, lru_cache
from importlib import import_module
from pathlib import Path
import re

from sentencepiece import SentencePieceProcessor
import tiktoken
from tn.chinese.normalizer import Normalizer as ChineseNormalizer
from tn.english.normalizer import Normalizer as EnglishNormalizer


@dataclass(frozen=True, slots=True)
class GlossaryTerm:
    term: str
    chinese: str | None
    english: str | None


_PINYIN_RE = re.compile(
    r"(?<![a-z])((?:[bpmfdtnlgkhjqxzcsryw]|[zcs]h)?"
    r"(?:[aeiouüv]|[ae]i|u[aio]|ao|ou|i[aue]|[uüv]e|[uvü]ang?|uai|"
    r"[aeiuv]n|[aeio]ng|ia[no]|i[ao]ng)|ng|er)([1-5])",
    re.IGNORECASE,
)
_NAME_RE = re.compile(r"[\u4e00-\u9fff]+(?:[-·—][\u4e00-\u9fff]+){1,2}")
_TECH_RE = re.compile(r"[A-Za-z][A-Za-z0-9]*(?:-[A-Za-z0-9]+)+")
_CONTRACTION_RE = re.compile(r"(what|where|who|which|how|t?here|it|s?he|that|this)'s", re.IGNORECASE)
_CHINESE_RE = re.compile(r"[\u4e00-\u9fff]")
_ALPHA_RE = re.compile(r"[A-Za-z]")
_EMAIL_RE = re.compile(r"^[A-Za-z0-9]+@[A-Za-z0-9]+\.[A-Za-z]+$")
_CJK_RE = re.compile(r"([\u1100-\u11ff\u2e80-\ua4cf\ua840-\uD7AF\uF900-\uFAFF\uFE30-\uFE4F\uFF65-\uFFDC\U00020000-\U0002FFFF])")
_CHAR_MAP = str.maketrans(
    {
        **{c: "," for c in "：；;，、:"},
        **{c: "'" for c in "“”\"‘’（）()《》【】[]「」"},
        **{c: "-" for c in "·—～~"},
        "。": ".", "！": "!", "？": "?", "\n": " ",
    }
)

LANGUAGES = (
    "en", "zh", "de", "es", "ru", "ko", "fr", "ja", "pt", "tr", "pl",
    "ca", "nl", "ar", "sv", "it", "id", "hi", "fi", "vi", "he", "uk",
    "el", "ms", "cs", "ro", "da", "hu", "ta", "no", "th", "ur", "hr",
    "bg", "lt", "la", "mi", "ml", "cy", "sk", "te", "fa", "lv", "bn",
    "sr", "az", "sl", "kn", "et", "mk", "br", "eu", "is", "hy", "ne",
    "mn", "bs", "kk", "sq", "sw", "gl", "mr", "pa", "si", "km", "sn",
    "yo", "so", "af", "oc", "ka", "be", "tg", "sd", "gu", "am", "yi",
    "lo", "uz", "fo", "ht", "ps", "tk", "nn", "mt", "sa", "lb", "my",
    "bo", "tl", "mg", "as", "tt", "haw", "ln", "ha", "ba", "jw", "su",
    "yue", "minnan", "wuyu", "dialect", "zh/en", "en/zh", "common",
)
_SUPPORTED_LANGS = frozenset(("zh", "en", "ja", "es", "ar"))
_AUDIO_EVENTS = ("ASR", "AED", "SER", "Speech", "/Speech", "BGM", "/BGM", "Laughter", "/Laughter", "Applause", "/Applause")
_TTS_TOKENS = ("TTS/B", "TTS/O", "TTS/Q", "TTS/A", "TTS/CO", "TTS/CL", "TTS/H", *(f"TTS/SP{i:02d}" for i in range(1, 14)))
_PRON_RE = re.compile(r"<([^|>\n]+)\|([^>\n]+)>")
_PROTECTED_RE = re.compile(r"<\|SPECIAL_TOKEN_\d+\|>.*?<\|SPECIAL_TOKEN_\d+\|>")
_SPLIT_RE = re.compile(r"(?<=[，。！？、；：,\.!?;:\n])")


class TextTokenizer:
    _sentence_endings = frozenset((".", "!", "?", "▁.", "▁?", "▁..."))

    def __init__(self, model_path: Path, normalization_cache: Path) -> None:
        if not model_path.is_file():
            raise FileNotFoundError(f"IndexTTS tokenizer model is missing: {model_path}")
        self._processor = SentencePieceProcessor(model_file=str(model_path))
        self._cache = normalization_cache

    def tokenize(self, text: str, glossary: list[GlossaryTerm]) -> list[str]:
        if not text:
            return []
        norm = text if len(text.strip()) == 1 else normalize_text(text, glossary, self._cache)
        pieces = _CJK_RE.split(norm.strip())
        return self._processor.EncodeAsPieces(" ".join(p.strip().upper() for p in pieces if p.strip()))

    def token_ids(self, tokens: list[str]) -> list[int]:
        return [self._processor.PieceToId(token) for token in tokens]

    def split_segments(self, tokens: list[str], maximum_tokens: int) -> list[list[str]]:
        if maximum_tokens < 1:
            raise ValueError("Maximum tokens per segment must be positive")
        segments: list[list[str]] = []
        current: list[str] = []
        for token in tokens:
            current.append(token)
            if (token in self._sentence_endings and len(current) > 2) or len(current) == maximum_tokens:
                segments.append(current)
                current = []
        if current:
            segments.append(current)
        merged: list[list[str]] = []
        for seg in segments:
            if merged and len(merged[-1]) + len(seg) <= maximum_tokens:
                merged[-1].extend(seg)
            else:
                merged.append(seg)
        return merged


class MultilingualTextTokenizer:
    def __init__(self, model_path: Path, normalization_cache: Path) -> None:
        ranks = {base64.b64decode(tok): int(rank) for tok, rank in (ln.split() for ln in model_path.read_bytes().splitlines() if ln)}
        specials = (
            "<|endoftext|>", "<|startoftranscript|>",
            *(f"<|{lang}|>" for lang in LANGUAGES[:99]),
            *(f"<|{ev}|>" for ev in _AUDIO_EVENTS),
            *(f"<|{em}|>" for em in ("HAPPY", "SAD", "ANGRY", "NEUTRAL")),
            "<|translate|>", "<|transcribe|>", "<|startoflm|>", "<|startofprev|>", "<|nospeech|>", "<|notimestamps|>",
            *(f"<|SPECIAL_TOKEN_{i}|>" for i in range(1, 31)),
            *(f"<|{tok}|>" for tok in _TTS_TOKENS),
            *(f"<|{i * 0.02:.2f}|>" for i in range(1_501)),
        )
        special_tokens = {tok: len(ranks) + i for i, tok in enumerate(specials)}
        self._encoding = tiktoken.Encoding(
            name=model_path.stem,
            explicit_n_vocab=len(ranks) + len(special_tokens),
            pat_str=r"'s|'t|'re|'ve|'m|'ll|'d| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+(?!\S)|\s+",
            mergeable_ranks=ranks,
            special_tokens=special_tokens,
        )
        self._cache = normalization_cache
        self._ja_tagger = import_module("fugashi").Tagger()

    def segments(self, text: str, glossary: list[GlossaryTerm], language: str, maximum_tokens: int) -> list[list[int]]:
        if language not in _SUPPORTED_LANGS:
            raise ValueError(f"IndexTTS 2.5 does not support language {language!r}")
        normalized = self._normalize(text, glossary, language)
        prefix = self._encode(f"<|{language}|> ")
        budget = min(maximum_tokens, 598) - len(prefix)
        if budget < 1:
            raise ValueError("Maximum text tokens are too small for the language prefix")
        return [[*prefix, *self._encode(seg), 1] for seg in self._split(normalized, budget)]

    def language_index(self, language: str) -> int:
        return LANGUAGES.index(language) if language in LANGUAGES else LANGUAGES.index("common")

    def _normalize(self, text: str, glossary: list[GlossaryTerm], language: str) -> str:
        annotations: dict[str, str] = {}

        def _stash(match: re.Match[str]) -> str:
            idx, suffix = len(annotations), ""
            while True:
                suffix = chr(ord("A") + idx % 26) + suffix
                idx = idx // 26 - 1
                if idx < 0:
                    break
            key = f"PRONUNCIATIONPLACEHOLDER{suffix}"
            annotations[key] = match.group()
            return key

        protected = _PRON_RE.sub(_stash, text)
        if language in ("zh", "en"):
            norm = normalize_text(protected, glossary, self._cache)
        else:
            norm = _apply_glossary(protected, glossary, False).translate(_CHAR_MAP)
            if language == "es":
                norm = _spanish_normalizer(self._cache).normalize(norm, verbose=False)
        for key, value in annotations.items():
            norm = norm.replace(key, value)
        norm = norm.lower() if language in ("ja", "zh", "en") else (norm.upper() if language == "es" else norm)
        norm = _PRON_RE.sub(_replace_pronunciation, norm)
        if language == "ja":
            return "".join(
                ws if ws else " ".join(w.surface for w in self._ja_tagger(seg))
                for seg, ws in re.findall(r"([^ ]+)|( +)", norm)
            )
        return norm

    def _split(self, text: str, budget: int) -> list[str]:
        if len(self._encode(text)) <= budget:
            return [text]
        chunks: list[str] = []
        pos = 0
        for match in _PROTECTED_RE.finditer(text):
            chunks.extend(self._split_piece(text[pos : match.start()], budget))
            chunks.append(match.group())
            pos = match.end()
        chunks.extend(self._split_piece(text[pos:], budget))
        return self._pack(chunks, budget)

    def _split_piece(self, text: str, budget: int) -> list[str]:
        chunks: list[str] = []
        for part in _SPLIT_RE.split(text):
            if not part:
                continue
            chunks.extend([part] if len(self._encode(part)) <= budget else self._pack(list(part), budget))
        return chunks

    def _pack(self, items: list[str], budget: int) -> list[str]:
        out: list[str] = []
        cur = ""
        for item in items:
            if cur and len(self._encode(cur + item)) > budget:
                out.append(cur)
                cur = item
            else:
                cur += item
        if cur:
            out.append(cur)
        return out

    def _encode(self, text: str) -> list[int]:
        return self._encoding.encode(text, allowed_special="all")


def normalize_text(text: str, glossary: list[GlossaryTerm], cache_dir: Path) -> str:
    zh_norm, en_norm = _normalization_engines(cache_dir)
    chinese = (
        _CHINESE_RE.search(text) is not None
        or _ALPHA_RE.search(text) is None
        or _EMAIL_RE.fullmatch(text) is not None
        or _PINYIN_RE.search(text) is not None
    )
    text = _apply_glossary(_CONTRACTION_RE.sub(r"\1 is", text), glossary, chinese)
    for term in sorted({m.group() for m in _TECH_RE.finditer(text)}, key=len, reverse=True):
        text = text.replace(term, term.replace("-", "<H>"))
    if chinese:
        text, names = _protect(text.rstrip(), _NAME_RE, "NAME")
        text, pinyin = _protect(text, _PINYIN_RE, "PINYIN")
        normalized = zh_norm.normalize(text)
        if not isinstance(normalized, str):
            raise RuntimeError("Chinese normalizer returned multiple candidates")
        for i, val in enumerate(names):
            normalized = normalized.replace(f"<NAME{i}>", val)
        for i, val in enumerate(pinyin):
            if val[0] in "jqxJQX":
                val = re.sub(r"([jqx])[uü](n|e|an)*(\d)", r"\g<1>v\g<2>\g<3>", val, flags=re.IGNORECASE).upper()
            normalized = normalized.replace(f"<PINYIN{i}>", val)
        text = normalized
    else:
        normalized = en_norm.normalize(text)
        if not isinstance(normalized, str):
            raise RuntimeError("English normalizer returned multiple candidates")
        text = normalized
    return re.sub(r"\s*<H>\s*", "-", text).translate(_CHAR_MAP).replace("...", "…").replace(",,,", "…")


def _apply_glossary(text: str, glossary: list[GlossaryTerm], chinese: bool) -> str:
    for entry in sorted(glossary, key=lambda v: len(v.term), reverse=True):
        replacement = entry.chinese if chinese else entry.english
        if replacement is not None:
            text = _glossary_re(entry.term).sub(replacement, text)
    return text


def _protect(text: str, pattern: re.Pattern[str], prefix: str) -> tuple[str, list[str]]:
    values = list(dict.fromkeys(m.group() for m in pattern.finditer(text)))
    for i, val in enumerate(values):
        text = text.replace(val, f"<{prefix}{i}>")
    return text, values


def _replace_pronunciation(match: re.Match[str]) -> str:
    word, pron = match.groups()
    if re.fullmatch(r"[\u3040-\u30ff]+", pron):
        return f" {pron} "
    tok = "SPECIAL_TOKEN_2" if re.search(r"[\u4e00-\u9fff]", word) else "SPECIAL_TOKEN_1"
    return f"<|{tok}|>{pron.upper()}<|{tok}|>"


@cache
def _normalization_engines(cache_dir: Path) -> tuple[ChineseNormalizer, EnglishNormalizer]:
    cache_dir.mkdir(parents=True, exist_ok=True)
    return (
        ChineseNormalizer(cache_dir=str(cache_dir), remove_interjections=False, remove_erhua=False, overwrite_cache=False),
        EnglishNormalizer(overwrite_cache=False),
    )


@cache
def _spanish_normalizer(cache_dir: Path):
    cache_dir.mkdir(parents=True, exist_ok=True)
    mod = import_module("nemo_text_processing.text_normalization.normalize")
    return mod.Normalizer(input_case="cased", lang="es", cache_dir=str(cache_dir), overwrite_cache=False)


@lru_cache(maxsize=256)
def _glossary_re(term: str) -> re.Pattern[str]:
    return re.compile(re.escape(term), re.IGNORECASE)
