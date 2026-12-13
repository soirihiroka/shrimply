//! Overlay-aware analysis; bounded temporal sizing reads only analyzed source modules.
use crate::text::{self, Document};
use ebi_lang::{AnalyzedModule, Engine, FileSources, LintSeverity, Sources};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};

pub(crate) struct OpenDocument {
    pub path: PathBuf,
    pub document: Document,
    pub syntax: std::cell::RefCell<Option<Syntax>>,
}
pub(crate) struct Syntax {
    version: i64,
    pub markup: Vec<ebi_lang::parser::MarkupOpening>,
    pub highlights: Vec<ebi_lang::core::code::Highlight>,
    pub type_references: Vec<ebi_lang::parser::TypeReference>,
    pub declarations: Vec<ebi_lang::parser::Declaration>,
}
impl OpenDocument {
    pub fn syntax(&self) -> std::cell::Ref<'_, Syntax> {
        if self
            .syntax
            .borrow()
            .as_ref()
            .is_none_or(|s| s.version != self.document.version)
        {
            self.parse_syntax();
        }
        std::cell::Ref::map(self.syntax.borrow(), |s| {
            s.as_ref().expect("computed parser metadata")
        })
    }
    fn parse_syntax(&self) -> ebi_lang::parser::Recovery {
        let (recovery, highlights) = ebi_lang::editing::parse_source(&self.document.text);
        *self.syntax.borrow_mut() = Some(Syntax {
            version: self.document.version,
            markup: recovery.markup.clone(),
            type_references: recovery.type_references.clone(),
            declarations: recovery.declarations.clone(),
            highlights,
        });
        recovery
    }
}

pub(crate) struct Analysis {
    pub root: PathBuf,
    pub entry: String,
    pub modules: BTreeMap<String, AnalyzedModule>,
    pub dependencies: BTreeSet<PathBuf>,
    pub pending_calls: Vec<ebi_lang::parser::PendingCall>,
    diagnostics: BTreeMap<String, Vec<Value>>,
    failed: bool,
}

#[derive(Default)]
pub(crate) struct Workspace {
    pub roots: Vec<PathBuf>,
    pub snippet_support: bool,
    pub documents: BTreeMap<String, OpenDocument>,
    pub analyses: BTreeMap<String, Analysis>,
    engines: BTreeMap<PathBuf, Engine>,
    layouts: ebi_lang::core::cache::Cache<String, StaticLayout>,
    published: BTreeSet<String>,
}

const STATIC_LAYOUT_BYTES: usize = 8 * 1024 * 1024;
const STATIC_LAYOUT_ENTRIES: usize = 64;
const STATIC_LAYOUT_OPERATIONS: u64 = 10_000;

pub(crate) struct StaticLayout {
    pub duration: Option<ebi_lang::core::plan::Extent>,
    pub receipts: Arc<[ebi_lang::core::plan::Receipt]>,
    pub constraint: Option<&'static str>,
}

struct LayoutSources<'a> {
    source: &'a dyn Sources,
    modules: &'a BTreeMap<String, AnalyzedModule>,
}
impl Sources for LayoutSources<'_> {
    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        if !self.modules.contains_key(path) {
            return Err(format!("layout depends on external resource '{path}'"));
        }
        self.source.read(path)
    }
}

struct Overlay<'a> {
    files: FileSources,
    root: &'a Path,
    documents: &'a BTreeMap<String, OpenDocument>,
}
impl Sources for Overlay<'_> {
    fn read(&self, source: &str) -> Result<Vec<u8>, String> {
        let path = canonical(&self.root.join(source));
        self.documents
            .values()
            .find(|doc| doc.path == path)
            .map(|doc| Ok(doc.document.text.as_bytes().to_vec()))
            .unwrap_or_else(|| self.files.read(source))
    }
}

struct Prefix<'a> {
    sources: &'a dyn Sources,
    entry: &'a str,
    text: &'a str,
}
impl Sources for Prefix<'_> {
    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        if path == self.entry {
            Ok(self.text.as_bytes().to_vec())
        } else {
            self.sources.read(path)
        }
    }
}

fn dependency_paths<V>(root: &Path, dependencies: &BTreeMap<String, V>) -> BTreeSet<PathBuf> {
    dependencies
        .keys()
        .flat_map(|source| {
            let path = root.join(source);
            [canonical(&path), path]
        })
        .collect()
}

fn diagnostic_json(
    range: Value,
    severity: u8,
    code: &str,
    message: &str,
    unnecessary: bool,
) -> Value {
    let mut item =
        json!({"range":range,"severity":severity,"source":"ebi","code":code,"message":message});
    if unnecessary {
        item["tags"] = json!([1]);
    }
    item
}

impl Workspace {
    pub(crate) fn open_doc(&self, uri: &str) -> Result<&OpenDocument, String> {
        self.documents
            .get(uri)
            .ok_or_else(|| "document is not open".into())
    }

    pub(crate) fn doc_at(
        &self,
        uri: &str,
        position: &Value,
    ) -> Result<(&OpenDocument, usize), String> {
        let opened = self.open_doc(uri)?;
        Ok((opened, opened.document.offset(position)?))
    }

    pub fn root(&self, path: &Path) -> PathBuf {
        self.roots
            .iter()
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.components().count())
            .cloned()
            .unwrap_or_else(|| path.parent().unwrap_or(Path::new(".")).to_owned())
    }

    pub fn open(&mut self, uri: &str, text: String, version: i64) -> Result<(), String> {
        let path = text::path(uri)?;
        let path = path
            .canonicalize()
            .or_else(|_| {
                let parent = path
                    .parent()
                    .ok_or_else(|| std::io::Error::other("document requires a parent directory"))?
                    .canonicalize()?;
                let name = path
                    .file_name()
                    .ok_or_else(|| std::io::Error::other("document requires a filename"))?;
                Ok::<_, std::io::Error>(parent.join(name))
            })
            .map_err(|error| error.to_string())?;
        self.documents.insert(
            uri.into(),
            OpenDocument {
                path,
                document: Document::new(text, version),
                syntax: Default::default(),
            },
        );
        Ok(())
    }

    pub fn close(&mut self, uri: &str) {
        self.documents.remove(uri);
        self.analyses.remove(uri);
        self.layouts.remove(&uri.to_owned());
        let used = self
            .documents
            .values()
            .map(|d| self.root(&d.path))
            .collect::<BTreeSet<_>>();
        self.engines.retain(|root, _| used.contains(root));
    }

    /// Refresh the changed entry and known import dependents.
    pub fn refresh(&mut self, changed: Option<&str>) -> Vec<Value> {
        let changed_paths = changed
            .and_then(|uri| text::path(uri).ok())
            .map(|path| BTreeSet::from([canonical(&path), path]))
            .unwrap_or_default();
        let affected: Vec<_> = self
            .documents
            .keys()
            .filter(|uri| {
                changed.is_none()
                    || changed == Some(uri.as_str())
                    || self.analyses.get(*uri).is_none_or(|a| {
                        a.failed || changed_paths.iter().any(|p| a.dependencies.contains(p))
                    })
            })
            .cloned()
            .collect();
        for uri in affected {
            self.layouts.remove(&uri);
            if let Err(error) = self.analyze(&uri) {
                let doc = &self.documents[&uri];
                self.analyses.insert(
                    uri.clone(),
                    Analysis {
                        root: self.root(&doc.path),
                        entry: String::new(),
                        modules: BTreeMap::new(),
                        dependencies: BTreeSet::new(),
                        pending_calls: Vec::new(),
                        diagnostics: BTreeMap::from([(
                            uri,
                            vec![diagnostic_json(
                                doc.document.range(Default::default()),
                                1,
                                "LSP001",
                                &error,
                                false,
                            )],
                        )]),
                        failed: true,
                    },
                );
            }
        }
        let mut combined: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for analysis in self.analyses.values() {
            for (uri, diagnostics) in &analysis.diagnostics {
                let target = combined.entry(uri.clone()).or_default();
                for d in diagnostics {
                    if !target.contains(d) {
                        target.push(d.clone());
                    }
                }
            }
        }
        let targets: BTreeSet<_> = self
            .published
            .iter()
            .chain(combined.keys())
            .chain(self.documents.keys())
            .cloned()
            .collect();
        self.published = combined.keys().cloned().collect();
        targets
            .into_iter()
            .map(|uri| {
                let mut params =
                    json!({"uri":uri,"diagnostics":combined.remove(&uri).unwrap_or_default()});
                if let Some(doc) = self.documents.get(&uri) {
                    params["version"] = doc.document.version.into();
                }
                json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":params})
            })
            .collect()
    }

    fn analyze(&mut self, uri: &str) -> Result<(), String> {
        let document = self.open_doc(uri)?;
        let root = self.root(&document.path);
        let entry = document
            .path
            .strip_prefix(&root)
            .map_err(|e| e.to_string())?
            .to_str()
            .ok_or("document path must be UTF-8")?
            .replace('\\', "/");
        let sources = Overlay {
            files: FileSources::new(&root)?,
            root: &root,
            documents: &self.documents,
        };
        let result = self
            .engines
            .entry(root.clone())
            .or_default()
            .lint(&entry, &sources);
        let mut analysis = Analysis {
            root: root.clone(),
            entry: entry.clone(),
            modules: BTreeMap::new(),
            dependencies: BTreeSet::new(),
            pending_calls: Vec::new(),
            diagnostics: BTreeMap::new(),
            failed: false,
        };
        let mut closed = BTreeMap::new();
        match result {
            Ok(report) => {
                analysis.modules = report.modules;
                analysis.dependencies = dependency_paths(&root, &report.dependencies);
                for d in report.diagnostics {
                    let diag_uri = self.uri_for_path(&root.join(&d.source))?;
                    let range = self.diagnostic_range(&diag_uri, d.span, &mut closed);
                    let severity = match d.severity {
                        LintSeverity::Error => 1,
                        LintSeverity::Warning => 2,
                        LintSeverity::Unused => 4,
                    };
                    analysis
                        .diagnostics
                        .entry(diag_uri)
                        .or_default()
                        .push(diagnostic_json(
                            range,
                            severity,
                            &d.code,
                            &d.message,
                            d.is_unnecessary(),
                        ));
                }
            }
            Err(d) => {
                analysis.failed = true;
                let diag_uri = self.uri_for_path(&root.join(&d.source))?;
                let range = self.diagnostic_range(&diag_uri, d.span, &mut closed);
                analysis
                    .diagnostics
                    .entry(diag_uri)
                    .or_default()
                    .push(diagnostic_json(
                        range,
                        1,
                        &d.code,
                        &d.message,
                        d.code == "S112",
                    ));
                let recovery = document.parse_syntax();
                let prefix_end = ebi_lang::editing::recovery_prefix(&recovery, &d, &entry);
                let recovered = (prefix_end > 0)
                    .then(|| {
                        let prefix = Prefix {
                            sources: &sources,
                            entry: &entry,
                            text: &document.document.text[..prefix_end],
                        };
                        self.engines
                            .entry(root.clone())
                            .or_default()
                            .lint(&entry, &prefix)
                            .ok()
                    })
                    .flatten();
                analysis.pending_calls = recovery.pending_calls;
                if let Some(report) = recovered {
                    analysis.modules = report.modules;
                    if let Some(module) = analysis.modules.get_mut(&entry) {
                        module.ast = Arc::new(recovery.module);
                    }
                    analysis.dependencies = dependency_paths(&root, &report.dependencies);
                } else {
                    analysis.modules.insert(
                        entry.clone(),
                        AnalyzedModule {
                            ast: Arc::new(recovery.module),
                            checked: Arc::default(),
                        },
                    );
                }
            }
        }
        for opening in &document.syntax().markup {
            let explicit: BTreeSet<_> = opening
                .attributes
                .iter()
                .filter(|a| !a.utility)
                .map(|a| a.name.as_str())
                .collect();
            let mut properties =
                BTreeMap::<String, (&ebi_lang::parser::MarkupAttribute, String)>::new();
            for attribute in opening.attributes.iter().filter(|a| a.utility) {
                let Ok(utility) = ebi_lang::utilities::describe(&opening.name, &attribute.name)
                else {
                    continue;
                };
                let mut replaced = BTreeMap::<
                    (usize, usize),
                    (&ebi_lang::parser::MarkupAttribute, Vec<String>, bool),
                >::new();
                for (key, value) in utility.properties {
                    if explicit.contains(key.as_str()) {
                        continue;
                    }
                    if let Some((previous, old_value)) =
                        properties.insert(key.clone(), (attribute, value.clone()))
                    {
                        let entry = replaced
                            .entry((previous.span.start, previous.span.end))
                            .or_insert((previous, vec![], true));
                        entry.1.push(key);
                        entry.2 &= old_value == value;
                    }
                }
                for (previous, keys, redundant) in replaced.into_values() {
                    analysis.diagnostics.entry(uri.into()).or_default().push(json!({
                        "range":document.document.range(previous.span),"severity":2,"source":"ebi","code":"U001",
                        "message":format!("utility '{}' is {} by later '{}' for {}; remove the unnecessary setting",
                            previous.name, if redundant {"repeated"} else {"overridden"}, attribute.name, keys.join(", ")),
                        "relatedInformation":[{"location":{"uri":uri,"range":document.document.range(attribute.span)},"message":"Later utility takes precedence here"}],
                    }));
                }
            }
        }
        self.analyses.insert(uri.into(), analysis);
        Ok(())
    }

    pub fn document_text(&self, uri: &str) -> Option<String> {
        if let Some(doc) = self.documents.get(uri) {
            return Some(doc.document.text.clone());
        }
        let path = canonical(&text::path(uri).ok()?);
        if let Some(doc) = self.documents.values().find(|d| d.path == path) {
            return Some(doc.document.text.clone());
        }
        use std::io::Read;
        let max = ebi_lang::Limits::default().max_source_bytes;
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .ok()?
            .take(max as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() <= max)
            .then(|| String::from_utf8(bytes).ok())
            .flatten()
    }

    fn diagnostic_range(
        &self,
        uri: &str,
        span: ebi_lang::core::Span,
        closed: &mut BTreeMap<String, Document>,
    ) -> Value {
        if let Some(doc) = self.documents.get(uri) {
            return doc.document.range(span);
        }
        closed
            .entry(uri.into())
            .or_insert_with(|| Document::new(self.document_text(uri).unwrap_or_default(), 0))
            .range(span)
    }

    pub fn uri_for_path(&self, path: &Path) -> Result<String, String> {
        let path = canonical(path);
        self.documents
            .iter()
            .find(|(_, d)| d.path == path)
            .map(|(uri, _)| Ok(uri.clone()))
            .unwrap_or_else(|| text::uri(&path))
    }

    pub(crate) fn animation_layout(&mut self, uri: &str) -> Option<Arc<StaticLayout>> {
        self.layouts
            .configure(STATIC_LAYOUT_BYTES, STATIC_LAYOUT_ENTRIES);
        if let Some(layout) = self.layouts.get(&uri.to_owned()) {
            return Some(layout);
        }
        let analysis = self.analyses.get(uri)?;
        if analysis.failed {
            return None;
        }
        let overlay = Overlay {
            files: FileSources::new(&analysis.root).ok()?,
            root: &analysis.root,
            documents: &self.documents,
        };
        let sources = LayoutSources {
            source: &overlay,
            modules: &analysis.modules,
        };
        let engine = self.engines.get_mut(&analysis.root)?;
        let (limits, preparation, available) = (
            engine.limits.clone(),
            engine.preparation,
            engine.available_duration,
        );
        engine.preparation = ebi_lang::Preparation::Demand;
        engine.available_duration = None;
        let ops = STATIC_LAYOUT_OPERATIONS;
        let ops_usize = ops as usize;
        let lim = &mut engine.limits;
        lim.max_operations = lim.max_operations.min(ops);
        lim.max_iterations = lim.max_iterations.min(ops_usize);
        lim.max_elements = lim.max_elements.min(ops_usize);
        lim.max_time_map_bytes = lim.max_time_map_bytes.min(STATIC_LAYOUT_BYTES);
        lim.max_cache_bytes = lim.max_cache_bytes.min(STATIC_LAYOUT_BYTES);
        lim.data.max_bytes = lim.data.max_bytes.min(STATIC_LAYOUT_BYTES);
        lim.data.max_values = lim.data.max_values.min(ops_usize);
        lim.data.max_sql_steps = lim.data.max_sql_steps.min(ops);
        let result = engine.duration(&analysis.entry, &sources, &BTreeMap::new());
        (engine.limits, engine.preparation, engine.available_duration) =
            (limits, preparation, available);
        let layout = match result {
            Ok(report) => StaticLayout {
                duration: Some(if report.indefinite {
                    ebi_lang::core::plan::Extent::Infinite
                } else {
                    ebi_lang::core::plan::Extent::Finite(report.duration)
                }),
                receipts: report.temporal_layout,
                constraint: None,
            },
            Err(error) => StaticLayout {
                duration: None,
                receipts: Arc::from([]),
                constraint: Some(if matches!(error.code.as_str(), "S138" | "S139") {
                    "Duration: `match_parent`; the editor clip supplies the parent constraint."
                } else if error.message.contains("budget") || error.message.contains("limit") {
                    "Duration: unresolved within the static evaluation budget."
                } else {
                    "Duration: unresolved without runtime inputs."
                }),
            },
        };
        let bytes = std::mem::size_of::<StaticLayout>()
            + uri.len()
            + layout
                .receipts
                .iter()
                .map(|r| {
                    std::mem::size_of_val(r)
                        + r.origin.as_ref().map_or(0, |o| {
                            o.location.source.len() + o.binding.as_ref().map_or(0, String::len)
                        })
                })
                .sum::<usize>();
        let layout = Arc::new(layout);
        self.layouts.insert(uri.to_owned(), layout.clone(), bytes);
        Some(layout)
    }

    pub fn module(&self, uri: &str) -> Option<(&Analysis, &AnalyzedModule)> {
        let analysis = self.analyses.get(uri)?;
        Some((analysis, analysis.modules.get(&analysis.entry)?))
    }
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| {
        path.parent()
            .and_then(|p| p.canonicalize().ok())
            .and_then(|p| path.file_name().map(|n| p.join(n)))
            .unwrap_or_else(|| path.to_owned())
    })
}
