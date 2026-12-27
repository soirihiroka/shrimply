use anyhow::{Context, Result, ensure};
use fancy_regex::Regex;
use serde::Deserialize;
use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    fs,
    path::Path,
};

macro_rules! pattern {
    ($s:literal) => {{
        static RE: std::sync::LazyLock<Regex> =
            std::sync::LazyLock::new(|| Regex::new($s).unwrap());
        // Share the compiled expression but keep search scratch off the static regex.
        RE.clone()
    }};
}

unsafe extern "C" {
    fn fst_open(path: *const c_char) -> *mut c_void;
    fn fst_close(handle: *mut c_void);
    fn fst_apply(handle: *mut c_void, text: *const c_char) -> *mut c_char;
    fn fst_release(text: *mut c_char);
}
struct Grammar(*mut c_void);
impl Drop for Grammar {
    fn drop(&mut self) {
        unsafe { fst_close(self.0) }
    }
}
impl Grammar {
    fn open(path: &Path) -> Result<Self> {
        let name = CString::new(path.as_os_str().as_encoded_bytes())?;
        let p = unsafe { fst_open(name.as_ptr()) };
        ensure!(!p.is_null(), "cannot open {}", path.display());
        Ok(Self(p))
    }
    fn run(&self, text: &str) -> Result<String> {
        let text = CString::new(text)?;
        let p = unsafe { fst_apply(self.0, text.as_ptr()) };
        ensure!(!p.is_null(), "no normalization path");
        let out = unsafe { CStr::from_ptr(p).to_bytes().to_vec() };
        unsafe { fst_release(p) };
        Ok(String::from_utf8(out)?)
    }
}
struct Normalizer {
    tag: Grammar,
    verbalize: Grammar,
    order: HashMap<String, Vec<String>>,
}
impl Normalizer {
    fn load(root: &Path, lang: &str) -> Result<Self> {
        let file = |ext: &str| root.join(format!("{lang}.{ext}"));
        Ok(Self {
            tag: Grammar::open(&file("tag"))?,
            verbalize: Grammar::open(&file("verbalize"))?,
            order: if lang == "es" {
                HashMap::new()
            } else {
                serde_json::from_slice(&fs::read(file("json"))?)?
            },
        })
    }
    fn run(&self, input: &str) -> Result<String> {
        let tag = self.tag.run(input)?;
        if self.order.is_empty() {
            return self.verbalize.run(tag.trim());
        }
        let token = pattern!(r#"(\w+) \{ ((?:[^"}]|"(?:\\.|[^"\\])*")*)\}"#);
        let field = pattern!(r#"(\w+): "(?:\\.|[^"\\])*""#);
        let mut tags = Vec::new();
        for item in token.captures_iter(&tag) {
            let item = item?;
            let mut fields = field
                .captures_iter(&item[2])
                .collect::<Result<Vec<_>, _>>()?;
            if let Some(order) = self.order.get(&item[1])
                && !item[2].contains("preserve_order: \"true\"")
            {
                fields.sort_by_key(|f| order.iter().position(|k| k == &f[1]).unwrap_or(usize::MAX));
            }
            tags.push(format!(
                "{} {{ {} }}",
                &item[1],
                fields.iter().map(|v| &v[0]).collect::<Vec<_>>().join(" ")
            ));
        }
        ensure!(!tags.is_empty(), "invalid normalizer tags {tag}");
        self.verbalize.run(&tags.join(" "))
    }
}

fn japanese(text: &str, lib: &Path, dict: &Path) -> Result<String> {
    type New = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    type Parse = unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_char;
    type Delete = unsafe extern "C" fn(*mut c_void);
    let args = CString::new(format!("-r /dev/null -d {} -Owakati", dict.display()))?;
    unsafe {
        let lib = libloading::Library::new(lib)?;
        let new = lib.get::<New>(b"mecab_new2")?;
        let parse = lib.get::<Parse>(b"mecab_sparse_tostr")?;
        let delete = lib.get::<Delete>(b"mecab_destroy")?;
        let handle = new(args.as_ptr());
        ensure!(!handle.is_null(), "cannot load Japanese dictionary");
        let result = text
            .split(' ')
            .map(|s| -> Result<String> {
                if s.is_empty() {
                    return Ok(String::new());
                }
                let p = parse(handle, CString::new(s)?.as_ptr());
                ensure!(!p.is_null(), "MeCab parse failed");
                Ok(CStr::from_ptr(p).to_str()?.trim_end().into())
            })
            .collect::<Result<Vec<_>>>();
        delete(handle);
        Ok(result?.join(" "))
    }
}
#[derive(Deserialize)]
pub struct Term {
    term: String,
    english: Option<String>,
    chinese: Option<String>,
}
#[derive(Deserialize)]
struct Encoding {
    pattern: String,
    special: HashMap<String, usize>,
    ranks: Vec<Vec<u8>>,
}
pub struct Frontend {
    ranks: HashMap<Vec<u8>, usize>,
    special: HashMap<String, usize>,
    pattern: Regex,
    special_pattern: Regex,
    grammars: HashMap<&'static str, Normalizer>,
}
impl Frontend {
    pub fn new(path: &Path) -> Result<Self> {
        let data: Encoding = serde_json::from_slice(&fs::read(path.join("bpe.json"))?)?;
        Ok(Self {
            ranks: data
                .ranks
                .into_iter()
                .enumerate()
                .map(|(i, k)| (k, i))
                .collect(),
            pattern: Regex::new(&data.pattern)?,
            special: data.special,
            special_pattern: Regex::new(r"<\|[^|]*\|>")?,
            grammars: HashMap::new(),
        })
    }
    fn bpe(&self, part: &str, ids: &mut Vec<usize>) -> Result<()> {
        for m in self.pattern.find_iter(part) {
            let bytes = m?.as_str().as_bytes();
            if let Some(&id) = self.ranks.get(bytes) {
                ids.push(id);
                continue;
            }
            let mut spans = (0..bytes.len()).map(|i| i..i + 1).collect::<Vec<_>>();
            while let Some((i, _)) = spans
                .windows(2)
                .enumerate()
                .filter_map(|(i, p)| {
                    self.ranks
                        .get(&bytes[p[0].start..p[1].end])
                        .map(|&r| (i, r))
                })
                .min_by_key(|&(_, r)| r)
            {
                let end = spans.remove(i + 1).end;
                spans[i].end = end;
            }
            for p in spans {
                ids.push(*self.ranks.get(&bytes[p]).context("missing token")?);
            }
        }
        Ok(())
    }
    fn encode(&self, text: &str) -> Result<Vec<usize>> {
        let mut ids = Vec::new();
        let mut start = 0;
        for m in self.special_pattern.find_iter(text) {
            let m = m?;
            if let Some(&id) = self.special.get(m.as_str()) {
                self.bpe(&text[start..m.start()], &mut ids)?;
                ids.push(id);
                start = m.end();
            }
        }
        self.bpe(&text[start..], &mut ids)?;
        Ok(ids)
    }
    fn normalize(
        &mut self,
        dir: &Path,
        text: &str,
        language: &str,
        glossary: &[Term],
    ) -> Result<String> {
        let mut annotations = Vec::new();
        let pron = pattern!(r"<([^|>\n]+)\|([^>\n]+)>");
        let mut value = pron
            .replace_all(text, |cap: &fancy_regex::Captures<'_>| {
                let mut idx = annotations.len();
                let mut key = String::new();
                loop {
                    key.insert(0, (65 + (idx % 26) as u8) as char);
                    if idx < 26 {
                        break;
                    }
                    idx = idx / 26 - 1;
                }
                let id = format!("PRONUNCIATIONPLACEHOLDER{key}");
                annotations.push((id.clone(), cap[0].to_owned()));
                id
            })
            .into_owned();
        let han = pattern!(r"[\u{4e00}-\u{9fff}]");
        let pinyin = pattern!(
            r"(?i)(?<![a-z])((?:[bpmfdtnlgkhjqxzcsryw]|[zcs]h)?(?:[aeiouüv]|[ae]i|u[aio]|ao|ou|i[aue]|[uüv]e|[uvü]ang?|uai|[aeiuv]n|[aeio]ng|ia[no]|i[ao]ng)|ng|er)([1-5])"
        );
        let we = matches!(language, "zh" | "en");
        let chinese = we
            && (han.is_match(&value)?
                || !value.contains(|c: char| c.is_ascii_alphabetic())
                || pattern!(r"^[a-zA-Z0-9]+@[a-zA-Z0-9]+\.[a-zA-Z]+$").is_match(&value)?
                || pinyin.is_match(&value)?);
        if we {
            value = pattern!(r"(?i)(what|where|who|which|how|t?here|it|s?he|that|this)'s")
                .replace_all(&value, "$1 is")
                .into_owned();
        }
        let mut terms = glossary.iter().collect::<Vec<_>>();
        terms.sort_by_key(|t| std::cmp::Reverse(t.term.chars().count()));
        for t in terms {
            if let Some(rep) = if chinese { &t.chinese } else { &t.english } {
                let pattern = Regex::new(&format!("(?i){}", fancy_regex::escape(&t.term)))?;
                value = pattern
                    .replace_all(&value, fancy_regex::NoExpand(rep))
                    .into_owned();
            }
        }
        let translate = |s: &str| {
            s.chars()
                .map(|c| match c {
                    '：' | '；' | ';' | '，' | '、' | ':' => ',',
                    '“' | '”' | '"' | '‘' | '’' | '（' | '）' | '(' | ')' | '《' | '》' | '「'
                    | '」' | '【' | '】' | '[' | ']' => '\'',
                    '·' | '—' | '～' | '~' => '-',
                    '。' => '.',
                    '！' => '!',
                    '？' => '?',
                    '\n' => ' ',
                    _ => c,
                })
                .collect::<String>()
        };
        if !we {
            value = translate(&value);
        }
        if we || language == "es" {
            let lang = if chinese {
                "zh"
            } else if we {
                "en"
            } else {
                "es"
            };
            if let std::collections::hash_map::Entry::Vacant(e) = self.grammars.entry(lang) {
                e.insert(Normalizer::load(dir, lang)?);
            }
            let mut protected = Vec::new();
            if we {
                value = pattern!(r"[A-Za-z][A-Za-z0-9]*(?:-[A-Za-z0-9]+)+")
                    .replace_all(&value, |c: &fancy_regex::Captures<'_>| {
                        c[0].replace('-', "<H>")
                    })
                    .into_owned();
                if chinese {
                    value.truncate(value.trim_end().len());
                    for (name, regex) in [
                        (
                            "NAME",
                            pattern!(r"[\u{4e00}-\u{9fff}]+(?:[-·—][\u{4e00}-\u{9fff}]+){1,2}"),
                        ),
                        ("PINYIN", pinyin),
                    ] {
                        value = regex
                            .replace_all(&value, |c: &fancy_regex::Captures<'_>| {
                                let id = format!("<{name}{}>", protected.len());
                                let mut val = c[0].to_owned();
                                if name == "PINYIN"
                                    && val.starts_with(['j', 'q', 'x', 'J', 'Q', 'X'])
                                {
                                    val = pattern!(r"(?i)([jqx])[uü](n|e|an)*(\d)")
                                        .replace(&val, "${1}v${2}${3}")
                                        .to_uppercase();
                                }
                                protected.push((id.clone(), val));
                                id
                            })
                            .into_owned();
                    }
                }
            }
            value = self.grammars[lang].run(&value)?;
            for (id, raw) in protected {
                value = value.replace(&id, &raw);
            }
            if we {
                value = translate(&pattern!(r"\s*<H>\s*").replace_all(&value, "-"))
                    .replace("...", "…")
                    .replace(",,,", "…");
            }
        }
        for (id, raw) in annotations {
            value = value.replace(&id, &raw)
        }
        value = match language {
            "zh" | "ja" | "en" => value.to_lowercase(),
            "es" => value.to_uppercase(),
            _ => value,
        };
        value = pron
            .replace_all(&value, |c: &fancy_regex::Captures<'_>| {
                if c[2].chars().all(|x| ('\u{3040}'..='\u{30ff}').contains(&x)) {
                    return format!(" {} ", &c[2]);
                }
                let i = if han.is_match(&c[1]).unwrap_or(false) {
                    2
                } else {
                    1
                };
                format!(
                    "<|SPECIAL_TOKEN_{i}|>{}<|SPECIAL_TOKEN_{i}|>",
                    c[2].to_uppercase()
                )
            })
            .into_owned();
        if language == "ja" {
            value = japanese(&value, &dir.join("libmecab.so"), &dir.join("dicdir"))?
        }
        Ok(value)
    }
    fn pack(&self, parts: impl IntoIterator<Item = String>, budget: usize) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let mut cur = String::new();
        for item in parts {
            let before = cur.len();
            cur.push_str(&item);
            if before > 0 && self.encode(&cur)?.len() > budget {
                cur.truncate(before);
                out.push(cur);
                cur = item;
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        Ok(out)
    }
    fn split(&self, text: &str, budget: usize) -> Result<Vec<String>> {
        if self.encode(text)?.len() <= budget {
            return Ok(vec![text.to_owned()]);
        }
        let mut chunks = Vec::new();
        let mut pos = 0;
        // Pronunciation annotations must stay intact even when their spelling
        // includes punctuation or exceeds the usual per-segment token budget.
        let protected = pattern!(r"<\|SPECIAL_TOKEN_\d+\|>.*?<\|SPECIAL_TOKEN_\d+\|>");
        for matched in protected.find_iter(text).map(Some).chain([None]) {
            let m = matched.transpose()?;
            let end = m.as_ref().map_or(text.len(), |span| span.start());
            for part in text[pos..end].split_inclusive([
                '，', '。', '！', '？', '、', '；', '：', ',', '.', '!', '?', ':', ';', '\n',
            ]) {
                if self.encode(part)?.len() > budget {
                    chunks.extend(self.pack(part.chars().map(|c| c.to_string()), budget)?);
                } else {
                    chunks.push(part.to_owned())
                }
            }
            if let Some(m) = m {
                chunks.push(m.as_str().to_owned());
                pos = m.end();
            }
        }
        self.pack(chunks, budget)
    }
    pub fn segments(
        &mut self,
        dir: &Path,
        text: &str,
        language: &str,
        terms: &[Term],
        max: usize,
    ) -> Result<(usize, Vec<Vec<usize>>)> {
        let lang = match language {
            "en" => 0,
            "zh" => 1,
            "es" => 3,
            "ja" => 7,
            "ar" => 13,
            _ => anyhow::bail!("unsupported language"),
        };
        let text = self.normalize(dir, text, language, terms)?;
        let prefix = self.encode(&format!("<|{language}|> "))?;
        ensure!(
            max > prefix.len() && !text.is_empty(),
            "empty input or insufficient segment length"
        );
        let budget = max.min(598) - prefix.len();
        let chunks = self.split(&text, budget)?;
        let mut segments = Vec::new();
        for chunk in chunks {
            let mut ids = prefix.clone();
            ids.extend(self.encode(&chunk)?);
            ids.push(1);
            segments.push(ids);
        }
        Ok((lang, segments))
    }
}
