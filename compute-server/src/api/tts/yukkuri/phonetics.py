from dataclasses import dataclass
from typing import Literal

type PhonemeKind = Literal["vowel", "diphthong", "glide", "liquid", "nasal", "fricative", "stop", "affricate", "pause"]
type VoiceId = Literal["f1", "f2", "f3", "m1", "m2", "r1"]
type SoundCharacter = Literal["classic", "modern", "retro"]

N_TUBES = 18
CONSTRICTION_ZONES: tuple[int, ...] = (0, 10, 12, 13, 15, 17)


@dataclass(frozen=True, slots=True)
class VoicePreset:
    id: VoiceId
    label: str
    speaker_id: int
    base_f0: float
    timbre_scale: float = 1.0
    loss_scale: float = 1.18
    accent_scale: float = 1.0
    fsc_ratio: float = 1.0


@dataclass(frozen=True, slots=True)
class PhonemeSpec:
    symbol: str
    kind: PhonemeKind
    duration_ms: float
    voiced: bool = True
    glide_pair: tuple[str, str] | None = None
    devoiceable: bool = False


CHARACTER_SAMPLE_RATES: dict[SoundCharacter, tuple[int, float | None]] = {
    "classic": (16_000, None),
    "modern": (24_000, None),
    "retro": (16_000, 3_650.0),
}

VOICE_PRESETS: dict[VoiceId, VoicePreset] = {
    "f1": VoicePreset("f1", "Female 1", speaker_id=0, base_f0=282.0),
    "f2": VoicePreset("f2", "Female 2", speaker_id=1, base_f0=218.0, accent_scale=1.45),
    "f3": VoicePreset("f3", "Female 3", speaker_id=0, base_f0=320.0, timbre_scale=1.08, accent_scale=1.05, fsc_ratio=1.06),
    "m1": VoicePreset("m1", "Male 1", speaker_id=2, base_f0=86.0, accent_scale=0.95),
    "m2": VoicePreset("m2", "Male 2", speaker_id=2, base_f0=114.0, timbre_scale=1.06),
    "r1": VoicePreset("r1", "Robot", speaker_id=2, base_f0=132.0, timbre_scale=1.10, loss_scale=0.55, accent_scale=0.0),
}

# Universal 16-dim physical human articulatory features for any IPA phoneme:
# [is_vowel, height, backness, rounding, rhotic, is_cons, place(0=glottal..1=labial),
#  is_stop, is_fric, is_affr, is_nasal, is_liquid, is_glide, voiced, sibilant, aspirated_or_flap]
ARTIC_FEATURES: dict[str, tuple[float, ...]] = {
    "a":  (1, 0.05, 0.50, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ɑ":  (1, 0.05, 0.90, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "æ":  (1, 0.18, 0.15, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ʌ":  (1, 0.30, 0.65, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ə":  (1, 0.50, 0.50, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ɛ":  (1, 0.35, 0.15, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "e":  (1, 0.62, 0.12, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ɪ":  (1, 0.78, 0.18, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "i":  (1, 0.98, 0.05, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ɔ":  (1, 0.32, 0.90, 0.8, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "o":  (1, 0.58, 0.92, 0.9, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ʊ":  (1, 0.78, 0.82, 0.7, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "u":  (1, 0.96, 0.95, 1.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ɯ":  (1, 0.92, 0.82, 0.15, 0.0, 0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ɤ":  (1, 0.62, 0.80, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ɝ":  (1, 0.52, 0.55, 0.2, 1.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "y":  (1, 0.96, 0.10, 1.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ø":  (1, 0.62, 0.15, 0.9, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "œ":  (1, 0.35, 0.20, 0.8, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ɨ":  (1, 0.92, 0.50, 0.0, 0.0,  0, 0.0, 0, 0, 0, 0, 0, 0,  1, 0, 0),
    "ɑ̃": (1, 0.12, 0.82, 0.2, 0.0,  0, 0.0, 0, 0, 0, 1, 0, 0,  1, 0, 0),
    "ɛ̃": (1, 0.35, 0.22, 0.0, 0.0,  0, 0.0, 0, 0, 0, 1, 0, 0,  1, 0, 0),
    "ɔ̃": (1, 0.45, 0.88, 0.8, 0.0,  0, 0.0, 0, 0, 0, 1, 0, 0,  1, 0, 0),
    "œ̃": (1, 0.38, 0.28, 0.7, 0.0,  0, 0.0, 0, 0, 0, 1, 0, 0,  1, 0, 0),
    "p":  (0, 0, 0, 0, 0,  1, 0.98, 1, 0, 0, 0, 0, 0,  0, 0, 0),
    "b":  (0, 0, 0, 0, 0,  1, 0.98, 1, 0, 0, 0, 0, 0,  1, 0, 0),
    "t":  (0, 0, 0, 0, 0,  1, 0.75, 1, 0, 0, 0, 0, 0,  0, 0, 0),
    "d":  (0, 0, 0, 0, 0,  1, 0.75, 1, 0, 0, 0, 0, 0,  1, 0, 0),
    "k":  (0, 0, 0, 0, 0,  1, 0.35, 1, 0, 0, 0, 0, 0,  0, 0, 0),
    "g":  (0, 0, 0, 0, 0,  1, 0.35, 1, 0, 0, 0, 0, 0,  1, 0, 0),
    "ʔ":  (0, 0, 0, 0, 0,  1, 0.05, 1, 0, 0, 0, 0, 0,  0, 0, 0),
    "ts": (0, 0, 0, 0, 0,  1, 0.75, 0, 0, 1, 0, 0, 0,  0, 1, 0),
    "dz": (0, 0, 0, 0, 0,  1, 0.75, 0, 0, 1, 0, 0, 0,  1, 1, 0),
    "tɕ": (0, 0, 0, 0, 0,  1, 0.55, 0, 0, 1, 0, 0, 0,  0, 1, 0),
    "dʑ": (0, 0, 0, 0, 0,  1, 0.55, 0, 0, 1, 0, 0, 0,  1, 1, 0),
    "tʃ": (0, 0, 0, 0, 0,  1, 0.62, 0, 0, 1, 0, 0, 0,  0, 1, 0),
    "dʒ": (0, 0, 0, 0, 0,  1, 0.62, 0, 0, 1, 0, 0, 0,  1, 1, 0),
    "ʈʂ": (0, 0, 0, 0, 0.7,1, 0.60, 0, 0, 1, 0, 0, 0,  0, 1, 0),
    "s":  (0, 0, 0, 0, 0,  1, 0.75, 0, 1, 0, 0, 0, 0,  0, 1, 0),
    "z":  (0, 0, 0, 0, 0,  1, 0.75, 0, 1, 0, 0, 0, 0,  1, 1, 0),
    "ɕ":  (0, 0, 0, 0, 0,  1, 0.55, 0, 1, 0, 0, 0, 0,  0, 1, 0),
    "ʑ":  (0, 0, 0, 0, 0,  1, 0.55, 0, 1, 0, 0, 0, 0,  1, 1, 0),
    "ʃ":  (0, 0, 0, 0, 0,  1, 0.62, 0, 1, 0, 0, 0, 0,  0, 1, 0),
    "ʒ":  (0, 0, 0, 0, 0,  1, 0.62, 0, 1, 0, 0, 0, 0,  1, 1, 0),
    "ʂ":  (0, 0, 0, 0, 0.7,1, 0.60, 0, 1, 0, 0, 0, 0,  0, 1, 0),
    "f":  (0, 0, 0, 0, 0,  1, 0.94, 0, 1, 0, 0, 0, 0,  0, 0, 0),
    "v":  (0, 0, 0, 0, 0,  1, 0.94, 0, 1, 0, 0, 0, 0,  1, 0, 0),
    "ɸ":  (0, 0, 0, 0, 0,  1, 0.98, 0, 1, 0, 0, 0, 0,  0, 0, 0),
    "θ":  (0, 0, 0, 0, 0,  1, 0.86, 0, 1, 0, 0, 0, 0,  0, 0, 0),
    "ð":  (0, 0, 0, 0, 0,  1, 0.86, 0, 1, 0, 0, 0, 0,  1, 0, 0),
    "h":  (0, 0, 0, 0, 0,  1, 0.05, 0, 1, 0, 0, 0, 0,  0, 0, 1),
    "ç":  (0, 0, 0, 0, 0,  1, 0.48, 0, 1, 0, 0, 0, 0,  0, 0, 1),
    "x":  (0, 0, 0, 0, 0,  1, 0.32, 0, 1, 0, 0, 0, 0,  0, 0, 0),
    "m":  (0, 0, 0, 0, 0,  1, 0.98, 0, 0, 0, 1, 0, 0,  1, 0, 0),
    "n":  (0, 0, 0, 0, 0,  1, 0.75, 0, 0, 0, 1, 0, 0,  1, 0, 0),
    "ɲ":  (0, 0, 0, 0, 0,  1, 0.52, 0, 0, 0, 1, 0, 0,  1, 0, 0),
    "ŋ":  (0, 0, 0, 0, 0,  1, 0.35, 0, 0, 0, 1, 0, 0,  1, 0, 0),
    "ɴ":  (0, 0, 0, 0, 0,  1, 0.25, 0, 0, 0, 1, 0, 0,  1, 0, 0),
    "ɾ":  (0, 0, 0, 0, 0,  1, 0.75, 0, 0, 0, 0, 1, 0,  1, 0, 1),
    "r":  (0, 0, 0, 0, 0.45, 1, 0.75, 0, 0, 0, 0, 1, 0, 1, 0, 0.5),
    "l":  (0, 0, 0, 0, 0,  1, 0.75, 0, 0, 0, 0, 1, 0,  1, 0, 0),
    "ɹ":  (0, 0, 0, 0, 1.0,1, 0.62, 0, 0, 0, 0, 1, 0,  1, 0, 0),
    "j":  (0, 0.95, 0.08, 0, 0, 1, 0.50, 0, 0, 0, 0, 0, 1, 1, 0, 0),
    "w":  (0, 0.90, 0.92, 1, 0, 1, 0.95, 0, 0, 0, 0, 0, 1, 1, 0, 0),
    "ɥ":  (0, 0.92, 0.15, 1, 0, 1, 0.55, 0, 0, 0, 0, 0, 1, 1, 0, 0),
    "_":  (0, 0, 0, 0, 0,  0, 0, 0, 0, 0, 0, 0, 0,  0, 0, 0),
}


def _v(sym: str, dur: float = 82.0, *, devoiceable: bool = False) -> PhonemeSpec:
    return PhonemeSpec(sym, "vowel", dur, voiced=True, devoiceable=devoiceable)


def _d(sym: str, start: str, end: str, dur: float = 115.0) -> PhonemeSpec:
    return PhonemeSpec(sym, "diphthong", dur, voiced=True, glide_pair=(start, end))


PHONEMES: dict[str, PhonemeSpec] = {p.symbol: p for p in (
    # Vowels
    _v("a", 82.0), _v("i", 80.0, devoiceable=True), _v("ɯ", 80.0, devoiceable=True), _v("e", 82.0), _v("o", 82.0),
    _v("ɪ", 66.0), _v("ɛ", 74.0), _v("æ", 92.0), _v("ɑ", 92.0), _v("ɔ", 88.0), _v("ʊ", 70.0), _v("u", 86.0),
    _v("ʌ", 74.0), _v("ə", 52.0), _v("ɤ", 80.0), _v("ɝ", 92.0), _v("y", 82.0), _v("ø", 82.0), _v("œ", 78.0), _v("ɨ", 76.0),
    _v("ɑ̃", 92.0), _v("ɛ̃", 88.0), _v("ɔ̃", 92.0), _v("œ̃", 88.0),
    # Diphthongs
    _d("eɪ", "e", "i"), _d("oʊ", "o", "u"), _d("aɪ", "ɑ", "i"), _d("aʊ", "ɑ", "u"), _d("ɔɪ", "ɔ", "i"),
    # Stops
    PhonemeSpec("p", "stop", 56.0, False), PhonemeSpec("b", "stop", 48.0, True),
    PhonemeSpec("t", "stop", 56.0, False), PhonemeSpec("d", "stop", 46.0, True),
    PhonemeSpec("k", "stop", 60.0, False), PhonemeSpec("g", "stop", 50.0, True),
    PhonemeSpec("ʔ", "stop", 36.0, False),
    # Affricates
    PhonemeSpec("tʃ", "affricate", 80.0, False), PhonemeSpec("dʒ", "affricate", 72.0, True),
    PhonemeSpec("ʈʂ", "affricate", 80.0, False), PhonemeSpec("ts", "affricate", 80.0, False),
    PhonemeSpec("dz", "affricate", 72.0, True), PhonemeSpec("tɕ", "affricate", 80.0, False),
    PhonemeSpec("dʑ", "affricate", 70.0, True),
    # Fricatives
    PhonemeSpec("s", "fricative", 78.0, False), PhonemeSpec("z", "fricative", 64.0, True),
    PhonemeSpec("ʃ", "fricative", 78.0, False), PhonemeSpec("ʒ", "fricative", 64.0, True),
    PhonemeSpec("ʂ", "fricative", 76.0, False), PhonemeSpec("ɕ", "fricative", 76.0, False),
    PhonemeSpec("ʑ", "fricative", 62.0, True), PhonemeSpec("f", "fricative", 70.0, False),
    PhonemeSpec("v", "fricative", 58.0, True), PhonemeSpec("ɸ", "fricative", 64.0, False),
    PhonemeSpec("θ", "fricative", 70.0, False), PhonemeSpec("ð", "fricative", 52.0, True),
    PhonemeSpec("h", "fricative", 58.0, False), PhonemeSpec("ç", "fricative", 64.0, False),
    PhonemeSpec("x", "fricative", 68.0, False),
    # Nasals
    PhonemeSpec("m", "nasal", 62.0, True), PhonemeSpec("n", "nasal", 62.0, True),
    PhonemeSpec("ɲ", "nasal", 64.0, True), PhonemeSpec("ŋ", "nasal", 66.0, True), PhonemeSpec("ɴ", "nasal", 74.0, True),
    # Liquids & glides
    PhonemeSpec("ɾ", "liquid", 28.0, True), PhonemeSpec("r", "liquid", 46.0, True),
    PhonemeSpec("l", "liquid", 54.0, True), PhonemeSpec("ɹ", "liquid", 56.0, True),
    PhonemeSpec("j", "glide", 44.0, True), PhonemeSpec("w", "glide", 48.0, True), PhonemeSpec("ɥ", "glide", 46.0, True),
    # Pauses
    PhonemeSpec("_", "pause", 32.0, False), PhonemeSpec(",", "pause", 135.0, False), PhonemeSpec(".", "pause", 240.0, False),
)}
