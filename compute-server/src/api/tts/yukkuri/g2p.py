import ctypes
from dataclasses import dataclass
from functools import lru_cache
import re
import threading
from typing import Any, Literal

import espeakng_loader
from phonemizer.backend import EspeakBackend
from phonemizer.backend.espeak.wrapper import EspeakWrapper

from api.tts.yukkuri.phonetics import PHONEMES

type LanguageId = Literal["auto", "ja", "en", "zh", "es", "fr", "de", "it", "ko", "ru", "ipa"]

_ESPEAK_LANG: dict[str, str] = {
    "en": "en-us",
    "es": "es",
    "fr": "fr-fr",
    "de": "de",
    "it": "it",
    "ko": "ko",
    "ru": "ru",
}

_IPA_KEYS = sorted(PHONEMES.keys(), key=len, reverse=True)
_VOWEL_SYMS = frozenset(k for k, v in PHONEMES.items() if v.kind in ("vowel", "diphthong"))
_VOICELESS_CONS = frozenset(k for k, v in PHONEMES.items() if not v.voiced and v.kind in ("stop", "fricative", "affricate"))
_TONE_RE = re.compile(r"(55|35|214|51|11)")
_CHAO_CONTOURS: dict[str, tuple[float, float, float, float]] = {
    "55": (3.6, 3.6, 3.5, 1.05),    # Tone 1: high level
    "35": (-1.0, 0.8, 3.6, 1.05),   # Tone 2: rising
    "214": (-1.4, -4.0, 0.6, 1.18), # Tone 3: dipping
    "51": (4.0, 0.6, -3.6, 0.96),   # Tone 4: falling
    "11": (-1.2, -1.6, -2.0, 0.72), # Neutral
}

_IPA_PRE_REPLACEMENTS: tuple[tuple[str, str], ...] = (
    ("ɜː", "ɝ"), ("ɜ", "ɝ"), ("ɚ", "ɝ"), ("ər", "ɝ"), ("ɹɹ", "ɹ"),
    ("ɑː", "ɑ"), ("ɔː", "ɔ"),
    ("ɡ", "g"), ("ɽ", "ɾ"), ("ʁ", "x"), ("χ", "x"), ("ɐ", "a"), ("ä", "a"), ("q", "k"), ("ɭ", "l"),
)
_DIPHTHONG_REPLACEMENTS: tuple[tuple[str, str], ...] = (
    ("ɑu", "aʊ"), ("au", "aʊ"), ("ai", "aɪ"), ("ei", "eɪ"), ("ou", "oʊ"), ("ɔi", "ɔɪ"),
)
_GLIDE_DIPH_RE = re.compile(r"([aeɔ])j(?![ˈˌ]?[aeiouɑɛɪɔʊʌəɯɨɝ])")
_GLIDE_DIPH_MAP = {"a": "aɪ", "e": "eɪ", "ɔ": "ɔɪ"}
_CMN_RETROFLEX_REPLACEMENTS: tuple[tuple[str, str], ...] = (("ts.", "ʈʂ"), ("s.", "ʂ"), ("i.", "ɨ"))
_DIACRITIC_STRIP = str.maketrans("", "", "\u031e\u032a\u0329\u032f\u02b7\u031f\u0320\u0308\u031d\u031c\u1d5d")

_ESPEAK_LOCK = threading.Lock()
_espeak_lib: ctypes.CDLL | None = None


def _ensure_espeak() -> ctypes.CDLL:
    global _espeak_lib
    if _espeak_lib is None:
        lib_path = espeakng_loader.get_library_path()
        data_path = espeakng_loader.get_data_path()
        EspeakWrapper.set_library(lib_path)
        EspeakWrapper.set_data_path(data_path)
        lib = ctypes.CDLL(lib_path)
        if lib.espeak_Initialize(0x0002, 0, data_path.encode("utf-8"), 0) == -1:
            raise RuntimeError("Failed to initialize espeak-ng")
        lib.espeak_TextToPhonemes.restype = ctypes.c_char_p
        lib.espeak_TextToPhonemes.argtypes = [ctypes.POINTER(ctypes.c_char_p), ctypes.c_int, ctypes.c_int]
        _espeak_lib = lib
    return _espeak_lib


@lru_cache(maxsize=16)
def _backend(lang_code: str, with_stress: bool) -> EspeakBackend:
    _ensure_espeak()
    return EspeakBackend(lang_code, preserve_punctuation=True, with_stress=with_stress, language_switch="remove-flags")


def _espeak_phonemize(text: str, lang_code: str, *, with_stress: bool = True) -> str:
    if not text.strip():
        return ""
    with _ESPEAK_LOCK:
        return _backend(lang_code, with_stress).phonemize([text], strip=True)[0]


def _espeak_cmn_tones(text: str) -> list[str]:
    """Query espeak-ng native phoneme stream (mode 0) for exact Mandarin Chao tones (55/35/214/51/11)."""
    with _ESPEAK_LOCK:
        lib = _ensure_espeak()
        lib.espeak_SetVoiceByName(b"cmn")
        raw = text.encode("utf-8")
        buf = ctypes.c_char_p(raw)
        ptr = ctypes.pointer(buf)
        chunks: list[str] = []
        while ptr.contents.value:
            out = lib.espeak_TextToPhonemes(ptr, 1, 0x00)
            if not out:
                break
            chunks.append(out.decode("utf-8", errors="ignore"))
    return _TONE_RE.findall(" ".join(chunks))


@dataclass(slots=True)
class PhonemeEvent:
    symbol: str
    duration_ms: float
    pitch_st: float = 0.0
    pitch_mid_st: float | None = None
    pitch_end_st: float | None = None
    phrase_pos: float = 0.0
    question_rise: bool = False
    devoiced: bool = False
    aspiration_scale: float = 1.0
    geminate: bool = False
    phrase_final: bool = False


def _evt(sym: str, *, dur_scale: float = 1.0) -> PhonemeEvent:
    return PhonemeEvent(sym, PHONEMES[sym].duration_ms * dur_scale)


def _mark_phrase_final(events: list[PhonemeEvent]) -> None:
    marked = 0
    for ev in reversed(events):
        if PHONEMES[ev.symbol].kind == "pause":
            continue
        ev.phrase_final = True
        marked += 1
        if marked >= 2:
            break


def _mark_question_rise(events: list[PhonemeEvent]) -> None:
    for ev in reversed(events):
        if ev.symbol in _VOWEL_SYMS:
            ev.question_rise = True
            if ev.devoiced:
                ev.devoiced = False
                ev.duration_ms /= 0.68
            break


def _normalize_ipa(raw: str, *, merge_diphthongs: bool = True) -> str:
    s = raw.translate(_DIACRITIC_STRIP)
    for old, new in _IPA_PRE_REPLACEMENTS:
        s = s.replace(old, new)
    if merge_diphthongs:
        for old, new in _DIPHTHONG_REPLACEMENTS:
            s = s.replace(old, new)
        s = _GLIDE_DIPH_RE.sub(lambda m: _GLIDE_DIPH_MAP[m.group(1)], s)
    s = s.replace("ʲ", "j")
    return re.sub(r"(tɕ|ʈʂ|tʃ|ts|[ptk])h", r"\1ʰ", s)


def _parse_ipa_tokens(
    ipa: str, *, merge_diphthongs: bool = True, space_as_pause: bool = True
) -> list[tuple[str, float, float, float, bool]]:
    """Parse normalized IPA into (symbol, stress, dur_scale, asp_scale, geminate) tuples.

    Question terminators are preserved as symbol "?" so multi-sentence questions get rising intonation.
    """
    s = _normalize_ipa(ipa, merge_diphthongs=merge_diphthongs)
    tokens: list[tuple[str, float, float, float, bool]] = []
    i, n, next_stress = 0, len(s), 0.0
    while i < n:
        ch = s[i]
        if ch == "ˈ":
            next_stress = 1.0
            i += 1
            continue
        if ch == "ˌ":
            next_stress = 0.5
            i += 1
            continue
        if ch == "ː":
            if tokens:
                sym, st, ds, asp, gem = tokens[-1]
                tokens[-1] = (sym, st, ds * 1.45, asp, gem)
            i += 1
            continue
        if ch == "ʰ":
            if tokens:
                sym, st, ds, asp, gem = tokens[-1]
                tokens[-1] = (sym, st, ds, 1.85, gem)
            i += 1
            continue
        if ch in "?？":
            tokens.append(("?", 0.0, 1.0, 1.0, False))
            i += 1
            continue
        if ch in ".,!;:、。！\n":
            tokens.append(("." if ch in ".!。！\n" else ",", 0.0, 1.0, 1.0, False))
            i += 1
            continue
        if ch in "|/" or ch.isspace() or ch == "-":
            if (ch in "|/" or space_as_pause) and tokens and tokens[-1][0] not in ("_", ",", ".", "?"):
                tokens.append(("_", 0.0, 0.38, 1.0, False))
            i += 1
            continue
        for key in _IPA_KEYS:
            if s.startswith(key, i):
                is_v = key in _VOWEL_SYMS
                if not is_v and key != "_" and tokens and tokens[-1][0] == key:
                    sym, st, ds, asp, _ = tokens[-1]
                    tokens[-1] = (sym, st, ds + 0.95, asp, True)
                else:
                    tokens.append((key, next_stress if is_v else 0.0, 1.0, 1.0, False))
                    if is_v:
                        next_stress = 0.0
                i += len(key)
                break
        else:
            i += 1
    return tokens


def _tokens_to_events(tokens: list[tuple[str, float, float, float, bool]], *, trailing_question: bool = False) -> list[PhonemeEvent]:
    events: list[PhonemeEvent] = []
    clause: list[tuple[str, float, float, float, bool]] = []

    def flush(term: str | None) -> None:
        is_q = term == "?" or (term is None and trailing_question)
        pause_sym = "." if term == "?" else term
        if not clause:
            if pause_sym is not None:
                events.append(_evt(pause_sym))
            return
        n_c = max(1, len(clause) - 1)
        ce: list[PhonemeEvent] = []
        for idx, (sym, st, ds, asp, gem) in enumerate(clause):
            if sym == "_":
                ce.append(_evt("_", dur_scale=ds))
                continue
            dur_mult = ds * (1.18 if st >= 0.9 else 1.0)
            pitch = 2.6 if st >= 0.9 else (0.8 if st >= 0.4 else -1.0)
            if asp == 1.0 and sym in ("p", "t", "k") and (idx == 0 or clause[idx - 1][0] == "_"):
                asp = 1.35
            ce.append(PhonemeEvent(
                sym, PHONEMES[sym].duration_ms * dur_mult, pitch_st=pitch,
                phrase_pos=idx / n_c, aspiration_scale=asp, geminate=gem,
            ))
        _mark_phrase_final(ce)
        if is_q:
            _mark_question_rise(ce)
        events.extend(ce)
        if pause_sym is not None:
            events.append(_evt(pause_sym))
        clause.clear()

    for tok in tokens:
        if tok[0] in (",", ".", "?"):
            flush(tok[0])
        else:
            clause.append(tok)
    flush(None)
    return events


# --- Japanese: fugashi (Kanji -> Katakana + UniDic pitch accent) + espeak-ng (Katakana -> IPA) ---

def _parse_atype(raw: str | None) -> int | None:
    if not raw or raw == "*":
        return None
    first = raw.split(",")[0].strip()
    return int(first) if first.isdigit() else None


def _count_morae(kata: str) -> int:
    small = frozenset("ャュョァィゥェォ")
    return sum(1 for ch in kata if ch not in small and ch != "'")


def _ja_phrase_to_events(kata: str, accent: int, downstep: float) -> list[PhonemeEvent]:
    manual_acc: int | None = None
    if "'" in kata:
        left, _, right = kata.partition("'")
        manual_acc = _count_morae(left)
        kata = left + right.replace("'", "")
    if not kata.strip():
        return []
    ipa = _espeak_phonemize(kata, "ja", with_stress=False)
    # espeak-ng ja encodes moraic ン as ũ before vowels/fricatives/glides/b/p and geminate ッ+パ as hp.
    ipa = re.sub(r"ũ(?=[pbm])", "m", ipa)
    ipa = re.sub(r"ũ(?=[tdnszɕʑ])", "n", ipa)
    ipa = ipa.replace("ũ", "ɴ").replace("hp", "pp").replace("ttɕ", "tɕtɕ").replace("tts", "tsts")
    tokens = _parse_ipa_tokens(ipa, merge_diphthongs=False)
    if not tokens:
        return []

    mora_slots: list[int] = []
    mora_nasals: set[int] = set()
    for idx, (sym, _, ds, _, gem) in enumerate(tokens):
        if gem:
            mora_slots.append(idx)
        if sym in _VOWEL_SYMS:
            mora_slots.append(idx)
            if ds > 1.25:
                mora_slots.append(idx)
        elif sym == "ɴ" or (
            sym in ("n", "m", "ŋ")
            and not (idx + 1 < len(tokens) and (tokens[idx + 1][0] in _VOWEL_SYMS or tokens[idx + 1][0] == "j"))
        ):
            mora_nasals.add(idx)
            mora_slots.append(idx)

    n_mora = max(1, len(mora_slots))
    acc = manual_acc if manual_acc is not None else accent
    high_st, low_st = 4.2 * downstep, -1.6 * (0.7 + 0.3 * downstep)

    def mora_pitch(m_idx: int) -> float:
        m_num = m_idx + 1
        if acc == 0:
            p = low_st if m_num == 1 else high_st
        elif acc == 1:
            p = high_st if m_num == 1 else low_st
        else:
            p = high_st if 2 <= m_num <= acc else low_st
        return p + (1.4 * downstep if acc > 0 and m_num == acc else 0.0)

    tok_mora = [0] * len(tokens)
    cur_m = 0
    for idx in range(len(tokens)):
        while cur_m + 1 < len(mora_slots) and mora_slots[cur_m] < idx:
            cur_m += 1
        tok_mora[idx] = cur_m

    events: list[PhonemeEvent] = []
    nuc_indices: set[int] = set()
    for idx, (sym, _, ds, asp, gem) in enumerate(tokens):
        if sym in ("_", ",", ".", "?"):
            continue
        m_i = tok_mora[idx]
        st = mora_pitch(m_i)
        if acc > 0 and (m_i + 1) == acc:
            nuc_indices.add(len(events))
        is_v = sym in _VOWEL_SYMS
        is_mora_nasal = idx in mora_nasals
        base_dur = PHONEMES[sym].duration_ms
        if is_v:
            dur = (100.0 * ds) if ds > 1.25 else 74.0
        elif gem:
            dur = base_dur * 0.80 + 115.0
        elif is_mora_nasal:
            dur = 86.0
        else:
            dur = base_dur * 0.82
        end_st = mora_pitch(m_i + 1) if (is_v and ds > 1.25 and m_i + 1 < n_mora) else None
        events.append(PhonemeEvent(
            sym, dur, pitch_st=st, pitch_end_st=end_st,
            phrase_pos=m_i / max(1, n_mora - 1), aspiration_scale=asp, geminate=gem,
        ))

    for i, ev in enumerate(events):
        if not PHONEMES[ev.symbol].devoiceable or i in nuc_indices:
            continue
        prev_vl = i > 0 and events[i - 1].symbol in _VOICELESS_CONS
        next_vl = (i + 1 < len(events) and events[i + 1].symbol in _VOICELESS_CONS) or i == len(events) - 1
        if prev_vl and next_vl and not (i > 1 and events[i - 2].devoiced):
            ev.devoiced = True
            ev.duration_ms *= 0.68
    return events


def _is_pure_hanzi(s: str) -> bool:
    return bool(s) and all("\u3400" <= c <= "\u9fff" for c in s)


def _g2p_japanese(text: str, tagger: Any) -> list[PhonemeEvent]:
    events: list[PhonemeEvent] = []
    chunks = re.split(r"([/、,，;；:：。．.!！?？\n]+)", text)
    downstep = 1.0
    for c_idx, chunk in enumerate(chunks):
        if not chunk:
            continue
        if c_idx % 2 == 1:
            if any(c in chunk for c in "。．.!！?？\n"):
                events.append(_evt("."))
                downstep = 1.0
            elif any(c in chunk for c in "、,，;；:："):
                events.append(_evt(","))
                downstep = max(0.85, downstep)
            else:
                downstep = max(0.62, downstep * 0.78)
            continue
        next_p = chunks[c_idx + 1] if c_idx + 1 < len(chunks) else ""
        is_q = "?" in next_p or "？" in next_p

        # Tag whole chunk once so okurigana stems (帰る/描く/載せる/揃う) resolve with full Japanese readings,
        # then route contiguous pure-Hanzi node groups containing UniDic-OOV chars (Simplified Chinese) to Mandarin.
        nodes = list(tagger(chunk))
        zh_node_idx: set[int] = set()
        i = 0
        while i < len(nodes):
            if _is_pure_hanzi(nodes[i].surface):
                j = i
                has_oov = False
                while j < len(nodes) and _is_pure_hanzi(nodes[j].surface):
                    if not (getattr(nodes[j].feature, "pron", None) or getattr(nodes[j].feature, "kana", None)):
                        has_oov = True
                    j += 1
                if has_oov:
                    zh_node_idx.update(range(i, j))
                i = j
            else:
                i += 1

        chunk_events: list[PhonemeEvent] = []
        phrase_emitted = 0
        i = 0
        while i < len(nodes):
            if i in zh_node_idx:
                zh_buf: list[str] = []
                while i < len(nodes) and i in zh_node_idx:
                    zh_buf.append(nodes[i].surface)
                    i += 1
                chunk_events.extend(_g2p_chinese("".join(zh_buf), mark_final=False))
                continue
            phrases: list[tuple[str, int]] = []
            cur_kata, cur_acc, has_acc = "", 0, False
            while i < len(nodes) and i not in zh_node_idx:
                node = nodes[i]
                i += 1
                surf = node.surface
                if surf == "'":
                    cur_kata += "'"
                    continue
                pos1 = getattr(node.feature, "pos1", "") or ""
                if pos1 == "補助記号":
                    continue
                pron = getattr(node.feature, "pron", None) or getattr(node.feature, "kana", None) or surf
                if not pron.strip():
                    continue
                is_attached = pos1 in ("助詞", "助動詞", "接尾辞")
                if cur_kata and not is_attached and _count_morae(cur_kata) >= 2:
                    phrases.append((cur_kata, cur_acc))
                    cur_kata, cur_acc, has_acc = "", 0, False
                base_m = _count_morae(cur_kata)
                w_acc = _parse_atype(getattr(node.feature, "aType", None))
                if not has_acc and w_acc is not None and not is_attached:
                    cur_acc = base_m + w_acc if w_acc > 0 else 0
                    has_acc = True
                elif is_attached and not has_acc and cur_acc == 0 and surf in ("です", "ます"):
                    cur_acc = base_m + 1
                cur_kata += pron
            if cur_kata:
                phrases.append((cur_kata, cur_acc))
            for pkata, pacc in phrases:
                if phrase_emitted > 0:
                    downstep = max(0.62, downstep * 0.78)
                chunk_events.extend(_ja_phrase_to_events(pkata, pacc, downstep=downstep))
                phrase_emitted += 1

        if is_q:
            _mark_question_rise(chunk_events)
        _mark_phrase_final(chunk_events)
        events.extend(chunk_events)
    return events


# --- Mandarin Chinese: espeak-ng IPA + exact Chao 5-level tones ---

def _g2p_chinese(text: str, *, mark_final: bool = True) -> list[PhonemeEvent]:
    events: list[PhonemeEvent] = []
    clauses = re.split(r"([,，;；:：.。!！?？\n]+)", text)
    for c_idx, clause in enumerate(clauses):
        if not clause:
            continue
        if c_idx % 2 == 1:
            events.append(_evt("." if any(c in clause for c in ".。!！?？\n") else ","))
            continue
        next_p = clauses[c_idx + 1] if c_idx + 1 < len(clauses) else ""
        is_q = "?" in next_p or "？" in next_p
        ipa = _espeak_phonemize(clause, "cmn", with_stress=True)
        tones = _espeak_cmn_tones(clause)
        # Split multi-character espeak cmn words into per-syllable chunks using tone markers (1-5 / ɜ).
        syl_ipas = [m.strip() for m in re.findall(r"[^\s1-5ɜ]*[1-5ɜ][^\s1-5ɜ]*?(?=(?:[^\s1-5ɜ]*[1-5ɜ])|\s|$)", ipa) if m.strip()]
        if not syl_ipas:
            syl_ipas = [s for s in ipa.split() if s]
        clause_ev: list[PhonemeEvent] = []
        for s_idx, s_ipa in enumerate(syl_ipas):
            tone = tones[s_idx] if s_idx < len(tones) else "55"
            st0, stm, st1, dur_mult = _CHAO_CONTOURS.get(tone, (0.0, 0.0, 0.0, 1.0))
            is_last = s_idx == len(syl_ipas) - 1
            if tone == "214" and not is_last:
                stm, st1 = -3.8, -3.0
            clean_syl = re.sub(r"[1-5ɜ]", "", s_ipa)
            for old, new in _CMN_RETROFLEX_REPLACEMENTS:
                clean_syl = clean_syl.replace(old, new)
            toks = _parse_ipa_tokens(clean_syl)
            for sym, _, ds, asp, _gem in toks:
                if sym in ("_", ",", ".", "?"):
                    continue
                is_v = sym in _VOWEL_SYMS
                clause_ev.append(PhonemeEvent(
                    sym, PHONEMES[sym].duration_ms * (1.22 * dur_mult * ds if is_v else 0.85),
                    pitch_st=st0 if is_v else st1,
                    pitch_mid_st=stm if is_v else None,
                    pitch_end_st=st1 if is_v else None,
                    aspiration_scale=asp,
                ))
        n_ce = max(1, len(clause_ev) - 1)
        for i, ev in enumerate(clause_ev):
            ev.phrase_pos = i / n_ce
        if is_q:
            _mark_question_rise(clause_ev)
        if mark_final:
            _mark_phrase_final(clause_ev)
        events.extend(clause_ev)
    return events


# Keep trailing punctuation attached to CJK/Hangul/Cyrillic runs so ASCII "?" triggers question intonation.
_SCRIPT_RE = re.compile(
    r"((?<!\S)/[^\n/\d]+/(?!\S)|"
    r"[\u3040-\u30ff\u3400-\u9fff\uff00-\uffef\u3000-\u303f]+[.,!?;:\n]*|"
    r"[\uac00-\ud7a3\u1100-\u11ff][\uac00-\ud7a3\u1100-\u11ff .,!?;:\n]*|"
    r"[\u0400-\u04ff][\u0400-\u04ff .,!?;:\n]*|"
    r"[A-Za-z0-9À-ÖØ-öø-ÿŒœ¿¡'.,!?;:\-/ \n]+)"
)


def _detect_latin_lang(segment: str) -> LanguageId:
    low = segment.lower()
    if any(c in low for c in "ñ¿¡"):
        return "es"
    if any(c in low for c in "äöüß"):
        return "de"
    if any(c in low for c in "çœàâéèêëîïôûù"):
        return "fr"
    return "en"


def text_to_phonemes(text: str, language: LanguageId, tagger: Any) -> list[PhonemeEvent]:
    text = text.strip()
    if not text:
        return []
    if language == "ipa":
        return _tokens_to_events(_parse_ipa_tokens(text, merge_diphthongs=False, space_as_pause=False))
    if language == "ja":
        return _g2p_japanese(text, tagger)
    if language == "zh":
        return _g2p_chinese(text)
    if language in _ESPEAK_LANG:
        ipa = _espeak_phonemize(text, _ESPEAK_LANG[language], with_stress=True)
        return _tokens_to_events(_parse_ipa_tokens(ipa), trailing_question=text.rstrip().endswith(("?", "？")))

    events: list[PhonemeEvent] = []
    has_kana = bool(re.search(r"[\u3040-\u30ff]", text))
    for seg in _SCRIPT_RE.findall(text):
        s = seg.strip()
        if not s:
            continue
        if s.startswith("/") and s.endswith("/") and len(s) > 2:
            events.extend(_tokens_to_events(_parse_ipa_tokens(s[1:-1], merge_diphthongs=False, space_as_pause=False)))
        elif re.search(r"[\u3040-\u30ff]", s):
            events.extend(_g2p_japanese(s, tagger))
        elif re.search(r"[\u3400-\u9fff]", s):
            events.extend(_g2p_japanese(s, tagger) if has_kana else _g2p_chinese(s))
        elif re.search(r"[\uac00-\ud7a3\u1100-\u11ff]", s):
            events.extend(text_to_phonemes(s, "ko", tagger))
        elif re.search(r"[\u0400-\u04ff]", s):
            events.extend(text_to_phonemes(s, "ru", tagger))
        else:
            events.extend(text_to_phonemes(s, _detect_latin_lang(s), tagger))
    return events
