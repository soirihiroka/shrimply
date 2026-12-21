use std::{collections::BTreeMap, future::Future, pin::Pin};

use crate::ProjectTarget;
use crate::lineage;
use crate::{grpc::REVISION_METADATA, lineage::Publication};
use serde::{Deserialize, Serialize};
use serde_value::Value;
use shrimply_resource_pipeline::fingerprint::digest_bytes;
use shrimply_rpc::project::{Branch, BranchList, RevisionInfo, RevisionList, RevisionListRequest};
use shrimply_rpc::{
    db,
    db::{Connection, IntoParams, Row, turso},
    project as rpc,
};
use std::fmt::Display;
use tonic::Status;
use uuid::Uuid;

impl ProjectTarget {
    pub fn checkout(self, revision: u64) -> Self {
        Self {
            branch_id: Uuid::new_v4(),
            fork: Some(revision),
            ..self
        }
    }

    pub fn branch(self, branch: &Branch) -> Result<Self, String> {
        Ok(Self {
            branch_id: branch.id.parse().map_err(|e: uuid::Error| e.to_string())?,
            fork: branch.fork,
            ..self
        })
    }
}

pub type Document = BTreeMap<String, Value>;

#[derive(Debug)]
pub enum Failure {
    BadRequest(String),
    Conflict(u64),
    Storage(String),
    Missing,
}

impl Failure {
    pub fn storage(error: impl Display) -> Self {
        Self::Storage(error.to_string())
    }

    pub fn bad_request(error: impl Display) -> Self {
        Self::BadRequest(error.to_string())
    }
}

impl From<turso::Error> for Failure {
    fn from(error: turso::Error) -> Self {
        Self::storage(error)
    }
}

pub async fn write_tx<T>(
    conn: &mut Connection,
    f: impl AsyncFnOnce(&Connection) -> Result<T, Failure>,
) -> Result<T, Failure> {
    db::write_tx(conn, Failure::from, f).await
}

pub async fn query_optional(
    conn: &Connection,
    sql: &str,
    params: impl IntoParams,
) -> Result<Option<Row>, Failure> {
    Ok(db::query_optional(conn, sql, params).await?)
}

pub async fn query_one(
    db: &Connection,
    sql: &str,
    params: impl IntoParams,
) -> Result<Row, Failure> {
    query_optional(db, sql, params)
        .await?
        .ok_or_else(|| Failure::storage(turso::Error::QueryReturnedNoRows))
}

pub async fn has_project_column(db: &Connection, column: &str) -> Result<bool, Failure> {
    Ok(query_one(
        db,
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('projects') WHERE name = ?1)",
        [column],
    )
    .await?
    .get(0)?)
}

impl From<Failure> for Status {
    fn from(error: Failure) -> Self {
        match error {
            Failure::BadRequest(message) => Status::invalid_argument(message),
            Failure::Conflict(revision) => {
                let mut status = Status::aborted("project revision conflict");
                status
                    .metadata_mut()
                    .insert(REVISION_METADATA, revision.into());
                status
            }
            Failure::Missing => Status::not_found("project or resource not found"),
            Failure::Storage(error) => {
                eprintln!("Project server storage error: {error}");
                Status::internal("project storage error")
            }
        }
    }
}

impl Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadRequest(s) | Self::Storage(s) => f.write_str(s),
            Self::Missing => f.write_str("Project, branch or revision not found"),
            Self::Conflict(head) => write!(
                f,
                "Branch changed to revision {head}. Reopen it before editing."
            ),
        }
    }
}

pub const PAGE_ENTRIES: usize = 64;
pub const INLINE_BYTES: usize = 128;
pub type Digest = [u8; 32];

#[derive(Serialize, Deserialize)]
enum Part {
    Inline(Value),
    Object(Digest),
}

#[derive(Serialize, Deserialize)]
enum Node {
    Value(Value),
    Map(Vec<(Value, Part)>),
    Sequence(Vec<Part>),
    Pages(Vec<Digest>),
}

#[derive(Default)]
pub struct Objects(BTreeMap<Digest, Vec<u8>>);

#[derive(Clone, Copy)]
pub struct Reader<'a> {
    pub db: &'a Connection,
    pub project: &'a str,
}

struct Encoder<'a> {
    objects: Objects,
    reader: Option<Reader<'a>>,
}

#[derive(Clone, Copy)]
enum Packing {
    Normal,
    TextFiles,
    TextFile,
}

impl Objects {
    pub async fn pack(
        document: &Document,
        previous: Option<(Reader<'_>, &Document, Digest)>,
    ) -> Result<(Digest, Self), Failure> {
        let mut encoder = Encoder {
            objects: Self::default(),
            reader: previous.map(|(r, _, _)| r),
        };
        let mut old_fields = match previous {
            Some((reader, _, root)) => reader.map(root).await?,
            None => BTreeMap::new(),
        };
        let mut fields = Vec::with_capacity(document.len());
        for (key, value) in document {
            let k = Value::String(key.clone());
            let old = previous
                .and_then(|(_, d, _)| d.get(key))
                .zip(old_fields.remove(&k));
            let pack = if key == "text_files" {
                Packing::TextFiles
            } else {
                Packing::Normal
            };
            fields.push((k, encoder.part(value, old, pack).await?));
        }
        Ok((encoder.pages(fields, Node::Map)?, encoder.objects))
    }

    pub async fn write(self, db: &Connection, project: &str) -> Result<(), Failure> {
        let mut stmt = db
            .prepare("INSERT OR IGNORE INTO project_objects VALUES (?1, ?2, ?3)")
            .await?;
        for (digest, bytes) in self.0 {
            stmt.execute((project, &digest[..], bytes)).await?;
        }
        Ok(())
    }
}

impl Encoder<'_> {
    fn add(&mut self, node: Node) -> Result<Digest, Failure> {
        let bytes = shrimply_rpc::encode(&node).map_err(Failure::storage)?;
        let digest = digest_bytes(&bytes);
        self.objects.0.entry(digest).or_insert(bytes);
        Ok(digest)
    }

    fn pages<T>(
        &mut self,
        entries: Vec<T>,
        node: impl Fn(Vec<T>) -> Node,
    ) -> Result<Digest, Failure> {
        if entries.len() <= PAGE_ENTRIES {
            return self.add(node(entries));
        }
        let mut iter = entries.into_iter();
        let mut pages = Vec::new();
        while iter.len() != 0 {
            pages.push(self.add(node(iter.by_ref().take(PAGE_ENTRIES).collect()))?);
        }
        self.add(Node::Pages(pages))
    }

    fn part<'b>(
        &'b mut self,
        value: &'b Value,
        old: Option<(&'b Value, Part)>,
        packing: Packing,
    ) -> Pin<Box<dyn Future<Output = Result<Part, Failure>> + Send + 'b>> {
        Box::pin(async move {
            let old = match old {
                Some((prior, part)) if same_value(prior, value) => return Ok(part),
                old => old,
            };
            // An equal-length edit preserves page boundaries. Only descend
            // into the pages that actually differ, retaining the old layout.
            if !matches!(packing, Packing::TextFile)
                && let (Some(reader), Some((prior, Part::Object(root)))) =
                    (self.reader, old.as_ref())
                && let Some(changed) = changed_pages(prior, value)
            {
                let Node::Pages(mut pages) = reader.raw_node(*root).await? else {
                    return Err(Failure::storage("expected paged history object"));
                };
                for (index, before, after) in changed {
                    let page = pages
                        .get_mut(index)
                        .ok_or_else(|| Failure::storage("missing history page"))?;
                    let Part::Object(next) = self
                        .part(&after, Some((&before, Part::Object(*page))), packing)
                        .await?
                    else {
                        return Err(Failure::storage("expected a history page"));
                    };
                    *page = next;
                }
                return self.add(Node::Pages(pages)).map(Part::Object);
            }
            let separate = matches!(packing, Packing::TextFile)
                || matches!(value, Value::String(s) if s.len() > INLINE_BYTES)
                || matches!(value, Value::Bytes(b) if b.len() > INLINE_BYTES);
            if separate {
                return self.add(Node::Value(value.clone())).map(Part::Object);
            }
            let digest = match value {
                Value::Map(fields) => {
                    let mut prior = match (self.reader, old) {
                        (Some(reader), Some((Value::Map(vals), Part::Object(d)))) => reader
                            .map(d)
                            .await?
                            .into_iter()
                            .filter_map(|(k, p)| vals.get(&k).map(|v| (k, (v, p))))
                            .collect(),
                        _ => BTreeMap::new(),
                    };
                    let child = if matches!(packing, Packing::TextFiles) {
                        Packing::TextFile
                    } else {
                        Packing::Normal
                    };
                    let mut entries = Vec::with_capacity(fields.len());
                    for (k, v) in fields {
                        entries.push((k.clone(), self.part(v, prior.remove(k), child).await?));
                    }
                    self.pages(entries, Node::Map)?
                }
                Value::Seq(values) => {
                    let (old_vals, old_parts) = match (self.reader, old) {
                        (Some(reader), Some((Value::Seq(vals), Part::Object(d)))) => {
                            (vals.as_slice(), reader.sequence(d).await?)
                        }
                        _ => (&[][..], Vec::new()),
                    };
                    let mut prev = old_vals.iter().zip(old_parts);
                    let id_key = Value::String("id".into());
                    let mut by_id = (!old_vals.is_empty()
                        && old_vals
                            .iter()
                            .chain(values)
                            .all(|v| item_id(v, &id_key).is_some()))
                    .then(|| {
                        prev.by_ref()
                            .map(|(v, p)| (item_id(v, &id_key), (v, p)))
                            .collect::<BTreeMap<_, _>>()
                    });
                    let mut entries = Vec::with_capacity(values.len());
                    for v in values {
                        let old = by_id
                            .as_mut()
                            .map_or_else(|| prev.next(), |m| m.remove(&item_id(v, &id_key)));
                        entries.push(self.part(v, old, Packing::Normal).await?);
                    }
                    self.pages(entries, Node::Sequence)?
                }
                _ => return Ok(Part::Inline(value.clone())),
            };
            Ok(Part::Object(digest))
        })
    }
}

fn changed_pages(before: &Value, after: &Value) -> Option<Vec<(usize, Value, Value)>> {
    let mut changed = Vec::new();
    match (before, after) {
        (Value::Seq(a), Value::Seq(b)) if a.len() > PAGE_ENTRIES && a.len() == b.len() => {
            for (i, (old, new)) in a
                .chunks(PAGE_ENTRIES)
                .zip(b.chunks(PAGE_ENTRIES))
                .enumerate()
            {
                if !old.iter().zip(new).all(|(a, b)| same_value(a, b)) {
                    changed.push((i, Value::Seq(old.to_vec()), Value::Seq(new.to_vec())));
                }
            }
        }
        (Value::Map(a), Value::Map(b)) if a.len() > PAGE_ENTRIES && a.len() == b.len() => {
            let (mut old, mut new) = (a.iter(), b.iter());
            for i in 0..a.len().div_ceil(PAGE_ENTRIES) {
                let page = |iter: std::collections::btree_map::Iter<'_, Value, Value>| {
                    Value::Map(
                        iter.take(PAGE_ENTRIES)
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect(),
                    )
                };
                let (left, right) = (old.clone(), new.clone());
                let same = old.by_ref().zip(new.by_ref()).take(PAGE_ENTRIES).fold(
                    true,
                    |same, ((k, v), (key, value))| {
                        same && same_value(k, key) && same_value(v, value)
                    },
                );
                if !same {
                    changed.push((i, page(left), page(right)));
                }
            }
        }
        _ => return None,
    }
    Some(changed)
}

fn item_id<'a>(value: &'a Value, key: &Value) -> Option<&'a str> {
    let Value::Map(fields) = value else {
        return None;
    };
    match fields.get(key)? {
        Value::String(id) => Some(id),
        _ => None,
    }
}

// serde_value's float equality collapses signed zero and NaN bit patterns. A
// reused reference must preserve the bytes a fresh MessagePack encoding would.
fn same_value(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::F32(l), Value::F32(r)) => l.to_bits() == r.to_bits(),
        (Value::F64(l), Value::F64(r)) => l.to_bits() == r.to_bits(),
        (Value::Seq(l), Value::Seq(r)) => {
            l.len() == r.len() && l.iter().zip(r).all(|(a, b)| same_value(a, b))
        }
        (Value::Map(l), Value::Map(r)) => {
            l.len() == r.len()
                && l.iter()
                    .zip(r)
                    .all(|((a, b), (c, d))| same_value(a, c) && same_value(b, d))
        }
        (Value::Option(Some(l)), Value::Option(Some(r)))
        | (Value::Newtype(l), Value::Newtype(r)) => same_value(l, r),
        _ => left == right,
    }
}

impl<'a> Reader<'a> {
    async fn raw_node(self, digest: Digest) -> Result<Node, Failure> {
        let bytes: Vec<u8> = {
            let mut stmt = self
                .db
                .prepare_cached(
                    "SELECT object FROM project_objects WHERE project = ?1 AND digest = ?2",
                )
                .await?;
            stmt.query_row((self.project, &digest[..])).await?.get(0)?
        };
        if digest_bytes(&bytes) != digest {
            return Err(Failure::storage("project history object checksum mismatch"));
        }
        shrimply_rpc::decode(&bytes).map_err(Failure::storage)
    }

    fn node(
        self,
        digest: Digest,
    ) -> Pin<Box<dyn Future<Output = Result<Node, Failure>> + Send + 'a>> {
        Box::pin(async move {
            match self.raw_node(digest).await? {
                Node::Pages(pages) => {
                    let mut pages = pages.into_iter();
                    let first = pages
                        .next()
                        .ok_or_else(|| Failure::storage("empty project history pages"))?;
                    let mut node = self.node(first).await?;
                    for page in pages {
                        match (&mut node, self.node(page).await?) {
                            (Node::Map(a), Node::Map(b)) => a.extend(b),
                            (Node::Sequence(a), Node::Sequence(b)) => a.extend(b),
                            _ => {
                                return Err(Failure::storage("inconsistent project history pages"));
                            }
                        }
                    }
                    Ok(node)
                }
                node => Ok(node),
            }
        })
    }

    async fn map(self, digest: Digest) -> Result<BTreeMap<Value, Part>, Failure> {
        match self.node(digest).await? {
            Node::Map(entries) => Ok(entries.into_iter().collect()),
            _ => Err(Failure::storage("expected a project history map")),
        }
    }

    async fn sequence(self, digest: Digest) -> Result<Vec<Part>, Failure> {
        match self.node(digest).await? {
            Node::Sequence(entries) => Ok(entries),
            _ => Err(Failure::storage("expected a project history sequence")),
        }
    }

    fn unpack(
        self,
        digest: Digest,
    ) -> Pin<Box<dyn Future<Output = Result<Value, Failure>> + Send + 'a>> {
        Box::pin(async move {
            Ok(match self.node(digest).await? {
                Node::Value(v) => v,
                Node::Map(entries) => {
                    let mut map = BTreeMap::new();
                    for (k, v) in entries {
                        let v = match v {
                            Part::Inline(v) => v,
                            Part::Object(d) => self.unpack(d).await?,
                        };
                        map.insert(k, v);
                    }
                    Value::Map(map)
                }
                Node::Sequence(entries) => {
                    let mut seq = Vec::with_capacity(entries.len());
                    for p in entries {
                        seq.push(match p {
                            Part::Inline(v) => v,
                            Part::Object(d) => self.unpack(d).await?,
                        });
                    }
                    Value::Seq(seq)
                }
                Node::Pages(_) => unreachable!("reader expands page references"),
            })
        })
    }
}

pub async fn initialize(
    db: &mut Connection,
    decode_document: fn(&[u8]) -> Result<Document, Failure>,
) -> Result<(), Failure> {
    write_tx(db, async |db| {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS project_objects (
                     project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                     digest BLOB NOT NULL,
                     object BLOB NOT NULL,
                     PRIMARY KEY (project, digest)
                 );
                 CREATE TABLE IF NOT EXISTS project_revisions (
                     project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                     revision INTEGER NOT NULL,
                     root BLOB NOT NULL,
                     created_at INTEGER,
                     label TEXT NOT NULL,
                     name TEXT,
                     PRIMARY KEY (project, revision),
                     FOREIGN KEY (project, root) REFERENCES project_objects(project, digest)
                 );",
        )
        .await?;
        if has_project_column(db, "document").await? {
            let rows = {
                let mut query = db
                    .query("SELECT id, revision, document FROM projects", ())
                    .await?;
                let mut rows = Vec::new();
                while let Some(r) = query.next().await? {
                    rows.push((r.get::<String>(0)?, r.get::<i64>(1)?, r.get::<Vec<u8>>(2)?));
                }
                rows
            };
            for (id, revision, bytes) in rows {
                let (root, objects) = Objects::pack(&decode_document(&bytes)?, None).await?;
                objects.write(db, &id).await?;
                db.execute(
                        "INSERT INTO project_revisions (project, revision, root, label) VALUES (?1, ?2, ?3, 'History started')",
                        (id.as_str(), revision, &root[..]),
                    )
                    .await?;
            }
            db.execute("ALTER TABLE projects DROP COLUMN document", ())
                .await?;
        }
        if !has_project_column(db, "default_branch").await? {
            db.execute_batch(
                "ALTER TABLE projects ADD COLUMN default_branch TEXT;
                     ALTER TABLE project_revisions ADD COLUMN parent INTEGER;
                     ALTER TABLE project_revisions ADD COLUMN depth INTEGER;
                     ALTER TABLE project_revisions ADD COLUMN branch TEXT;
                     ALTER TABLE project_revisions ADD COLUMN description TEXT;
                     CREATE TABLE project_branches (
                         id TEXT PRIMARY KEY,
                         project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                         name TEXT NOT NULL,
                         head INTEGER NOT NULL,
                         fork INTEGER,
                         project_name TEXT,
                         UNIQUE(project, name)
                     );
                     INSERT INTO project_branches(id, project, name, head)
                         SELECT id, id, 'Main', revision FROM projects;
                     UPDATE projects SET default_branch = id;",
            )
            .await?;
            // Old imports may begin at a nonzero revision. Link only real snapshots.
            let mut rows = db
                .query(
                    "SELECT project, revision FROM project_revisions ORDER BY project, revision",
                    (),
                )
                .await?;
            let mut lineage = Vec::new();
            while let Some(row) = rows.next().await? {
                lineage.push((row.get::<String>(0)?, row.get::<i64>(1)?));
            }
            drop(rows);
            let mut update = db.prepare("UPDATE project_revisions SET parent=?3, depth=?4, branch=project WHERE project=?1 AND revision=?2").await?;
            let mut depth = 0_i64;
            let mut prior: Option<(&str, i64)> = None;
            for (project, rev) in &lineage {
                let parent = prior
                    .filter(|(id, _)| *id == project.as_str())
                    .map(|(_, n)| n);
                depth = if parent.is_some() { depth + 1 } else { 1 };
                update
                    .execute((project.as_str(), *rev, parent, depth))
                    .await?;
                prior = Some((project.as_str(), *rev));
            }
            drop(update);
            db.execute_batch(
                    "CREATE INDEX branch_history ON project_revisions(branch, revision);
                     CREATE INDEX branch_tags ON project_revisions(branch, revision) WHERE name IS NOT NULL;"
                ).await?;
        }
        db.execute("CREATE INDEX IF NOT EXISTS project_tags ON project_revisions(project, revision) WHERE name IS NOT NULL", ()).await?;
        Ok(())
    })
    .await
}

pub struct Record<'a> {
    pub revision: i64,
    pub parent: Option<i64>,
    pub depth: i64,
    pub root: Digest,
    pub label: &'a str,
}

pub async fn record(
    db: &Connection,
    project: &str,
    branch: &str,
    entry: Record<'_>,
) -> Result<(), Failure> {
    db.execute(
        "INSERT INTO project_revisions (project, branch, revision, parent, depth, root, created_at, label)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, unixepoch(), ?7)",
        (project, branch, entry.revision, entry.parent, entry.depth, &entry.root[..], entry.label),
    ).await?;
    Ok(())
}

pub async fn load(
    db: &Connection,
    project: &str,
    revision: i64,
) -> Result<(Document, Digest), Failure> {
    let root: Digest = query_optional(
        db,
        "SELECT root FROM project_revisions WHERE project = ?1 AND revision = ?2",
        (project, revision),
    )
    .await?
    .ok_or(Failure::Missing)?
    .get(0)?;
    let Value::Map(fields) = (Reader { db, project }).unpack(root).await? else {
        return Err(Failure::storage("invalid history root"));
    };
    let document = fields
        .into_iter()
        .map(|(k, v)| match k {
            Value::String(k) => Ok((k, v)),
            _ => Err(Failure::storage("invalid project history field")),
        })
        .collect::<Result<_, _>>()?;
    Ok((document, root))
}

pub async fn branches(db: &Connection, project: &str) -> Result<BranchList, Failure> {
    let mut rows = db
        .query(
            "SELECT b.id, b.name, b.head, b.fork, r.branch, b.id=p.default_branch
         FROM project_branches b JOIN projects p ON p.id=b.project
         LEFT JOIN project_revisions r ON r.project=b.project AND r.revision=b.fork
         WHERE b.project=?1 ORDER BY b.fork, b.name",
            [project],
        )
        .await?;
    let mut branches = Vec::new();
    while let Some(row) = rows.next().await? {
        branches.push(Branch {
            id: row.get(0)?,
            name: row.get(1)?,
            head: row.get(2)?,
            fork: row.get(3)?,
            parent_branch: row.get(4)?,
            is_default: row.get(5)?,
        });
    }
    if branches.is_empty() {
        return Err(Failure::Missing);
    }
    Ok(BranchList { branches })
}

pub async fn head(
    db: &Connection,
    target: ProjectTarget,
) -> Result<(u64, Option<String>), Failure> {
    let row = query_optional(
        db,
        "SELECT project, head, fork, name FROM project_branches WHERE id=?1",
        [target.branch_id.to_string()],
    )
    .await?;
    match row {
        Some(row)
            if row.get::<String>(0)? == target.project_id.to_string()
                && row.get::<Option<u64>>(2)? == target.fork =>
        {
            Ok((row.get(1)?, Some(row.get(3)?)))
        }
        Some(_) => Err(Failure::bad_request("branch belongs to another checkout")),
        None => Ok((target.fork.ok_or(Failure::Missing)?, None)),
    }
}

// Page only tags. Include every branch tip and fork on first load so that
// collapsed groups and pagination cannot hide the origin of a visible lane.
async fn graph(
    db: &Connection,
    project: &str,
    head: u64,
    before: Option<u64>,
    limit: usize,
) -> Result<RevisionList, Failure> {
    let mut page = RevisionList::default();
    let mut points = std::collections::BTreeSet::new();
    if before.is_none() {
        page.branches = branches(db, project).await?.branches;
        points.insert(head);
        for branch in &page.branches {
            points.insert(branch.head);
            points.extend(branch.fork);
        }
    }
    let mut tags = db
        .query(
            "SELECT revision FROM project_revisions WHERE project=?1 AND name IS NOT NULL
         AND revision<=?2 ORDER BY revision DESC LIMIT ?3",
            (
                project,
                before
                    .map(sql_revision)
                    .transpose()?
                    .map_or(i64::MAX, |n| n - 1),
                (limit + 1) as i64,
            ),
        )
        .await?;
    let mut ids = Vec::new();
    while let Some(row) = tags.next().await? {
        ids.push(row.get::<u64>(0)?);
    }
    if ids.len() > limit {
        ids.pop();
        page.next_before = ids.last().copied();
    }
    points.extend(ids);
    if points.is_empty() {
        return Ok(page);
    }
    // Only numeric revision IDs enter this list. Keep the project key bound.
    let revisions = points
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let mut rows = db.query(&format!(
        "SELECT r.revision, r.created_at, r.label, r.name, r.parent, r.depth, r.branch, r.description,
                b.head, COALESCE((SELECT t.depth FROM project_revisions t
                    WHERE t.branch=r.branch AND t.name IS NOT NULL AND t.revision<r.revision
                    ORDER BY t.revision DESC LIMIT 1), f.depth, 0)
         FROM project_revisions r JOIN project_branches b ON b.id=r.branch
         LEFT JOIN project_revisions f ON f.project=r.project AND f.revision=b.fork
         WHERE r.project=?1 AND r.revision IN ({revisions}) ORDER BY r.revision DESC"
    ), [project]).await?;
    while let Some(row) = rows.next().await? {
        let mut entry = info(&row)?;
        // A fork marker inside a group does not split that group.
        entry.group_size = if entry.name.is_some() || row.get::<u64>(8)? == entry.revision {
            lineage::group_size(row.get(9)?, entry.depth)
                .ok_or_else(|| Failure::storage("invalid graph history group"))?
        } else {
            0
        };
        page.revisions.push(entry);
    }
    if page.revisions.len() != points.len() {
        return Err(Failure::storage("missing history graph revision"));
    }
    Ok(page)
}

// Follow the branch's indexed runs backwards, jumping to the source branch
// at each fork. The grouped path only reads tagged rows plus the actual head.
pub async fn list(
    db: &Connection,
    target: ProjectTarget,
    req: &RevisionListRequest,
) -> Result<RevisionList, Failure> {
    let project = target.project_id.to_string();
    let (head, _) = head(db, target).await?;
    let limit = req.limit.clamp(1, 100) as usize;
    if req.graph {
        return graph(db, &project, head, req.before, limit).await;
    }
    let upper = lineage::upper_bound(head, req.before, req.grouped);
    let start = req.after_depth.unwrap_or(0);
    let mut end = sql_revision(head)?;
    let mut revisions = Vec::new();
    if req.grouped && req.before.is_none() {
        let row = query_optional(db, "SELECT revision, created_at, label, name, parent, depth, branch, description FROM project_revisions WHERE project=?1 AND revision=?2", (project.as_str(),end)).await?.ok_or(Failure::Missing)?;
        revisions.push(info(&row)?);
    }
    let before = upper.map(sql_revision).transpose()?.unwrap_or(-1);
    let filter = if req.grouped {
        "AND name IS NOT NULL"
    } else {
        ""
    };
    let sql = format!(
        "SELECT revision, created_at, label, name, parent, depth, branch, description FROM project_revisions
         WHERE branch=?1 AND revision<=?2 {filter}
         ORDER BY revision DESC LIMIT ?3"
    );
    while before >= 0 && revisions.len() <= limit {
        let row = query_optional(db,
            "SELECT r.branch, b.fork, r.depth FROM project_revisions r JOIN project_branches b ON b.id=r.branch WHERE r.project=?1 AND r.revision=?2",
            (project.as_str(),end)).await?.ok_or(Failure::Missing)?;
        if row.get::<u64>(2)? <= start {
            break;
        }
        {
            let mut rows = db
                .query(
                    &sql,
                    (
                        row.get::<String>(0)?,
                        end.min(before),
                        (limit + 1 - revisions.len()) as i64,
                    ),
                )
                .await?;
            while let Some(r) = rows.next().await? {
                // Limit the indexed scan before filtering by depth. Otherwise a
                // short group can scan an entire branch looking for more rows.
                if r.get::<u64>(5)? > start {
                    revisions.push(info(&r)?);
                }
            }
        }
        let Some(fork) = row.get::<Option<i64>>(1)? else {
            break;
        };
        if fork >= end {
            return Err(Failure::storage("invalid branch ancestry"));
        }
        end = fork;
    }
    if req.grouped {
        let mut lower = start;
        for entry in revisions.iter_mut().rev() {
            entry.group_size = lineage::group_size(lower, entry.depth)
                .ok_or_else(|| Failure::storage("invalid history group"))?;
            lower = entry.depth;
        }
    }
    let next_before = if revisions.len() > limit {
        revisions.pop();
        revisions.last().map(|r| r.revision)
    } else {
        None
    };
    Ok(RevisionList {
        revisions,
        next_before,
        ..Default::default()
    })
}

pub async fn name(
    db: &Connection,
    project: &str,
    revision: u64,
    name: &str,
    description: Option<&str>,
    remove: bool,
) -> Result<RevisionInfo, Failure> {
    let name = if remove {
        None
    } else {
        Some(crate::version_name(name).map_err(Failure::bad_request)?)
    };
    crate::validate_tag_description(description).map_err(Failure::bad_request)?;
    let row = query_optional(
        db,
        "UPDATE project_revisions SET name=?3,
            description=CASE WHEN ?3 IS NULL THEN NULL ELSE coalesce(?4,description) END
         WHERE project=?1 AND revision=?2
         RETURNING revision, created_at, label, name, parent, depth, branch, description",
        (project, sql_revision(revision)?, name, description),
    )
    .await?
    .ok_or(Failure::Missing)?;
    info(&row)
}

fn info(row: &Row) -> Result<RevisionInfo, Failure> {
    Ok(RevisionInfo {
        revision: row.get(0)?,
        created_at: row.get(1)?,
        label: row.get(2)?,
        name: row.get(3)?,
        parent: row.get(4)?,
        depth: row.get(5)?,
        branch: row.get(6)?,
        description: row.get(7)?,
        group_size: 1,
    })
}

pub fn sql_revision(revision: u64) -> Result<i64, Failure> {
    i64::try_from(revision).map_err(|_| Failure::BadRequest("invalid project revision".into()))
}

pub async fn create(
    db: &mut Connection,
    key: String,
    name: &str,
    root: Digest,
    objects: Objects,
) -> Result<bool, Failure> {
    write_tx(db, async |tx| {
            let created = tx
                .execute(
                    "INSERT INTO projects (id, revision, name, opened_at,default_branch) VALUES (?1, 0, ?2, unixepoch(),?1) ON CONFLICT(id) DO NOTHING",
                    (key.as_str(), name),
                )
                .await?;
            if created == 0 {
                return Ok(false);
            }
            objects.write(tx, &key).await?;
            tx.execute(
                "INSERT INTO project_branches(id, project, head, name) VALUES (?1, ?1, 0, 'Main')",
                [key.as_str()],
            ).await?;
            record(tx, &key, &key, Record {
                revision: 0, parent: None, depth: 1, root, label: "Create project",
            }).await?;
            Ok(true)
        })
        .await
}
pub struct Edit<'a> {
    pub receipt: Option<u64>,
    pub base_revision: u64,
    pub changed: bool,
    pub root: Digest,
    pub objects: Option<Objects>,
    pub label: &'a str,
    pub name: &'a str,
}
pub async fn append(
    tx: &Connection,
    target: ProjectTarget,
    edit: Edit<'_>,
) -> Result<(u64, Option<String>), Failure> {
    let Edit {
        receipt,
        base_revision,
        changed,
        root,
        objects,
        label,
        name,
    } = edit;
    let key = target.project_id.to_string();
    let branch = target.branch_id.to_string();
    let (head, mut branch_name) = head(tx, target).await?;
    let row = query_one(
        tx,
        "SELECT p.revision, r.depth FROM projects p
                 JOIN project_revisions r ON p.id=r.project WHERE p.id=?1 AND r.revision=?2",
        (key.as_str(), sql_revision(head)?),
    )
    .await?;
    let revision = match lineage::publication(
        receipt,
        head,
        base_revision,
        row.get(0)?,
        row.get(1)?,
        changed,
    ) {
        Publication::Conflict => return Err(Failure::Conflict(head)),
        Publication::Exhausted => {
            return Err(Failure::storage("project revision exhausted"));
        }
        Publication::Existing(r) => r,
        Publication::Append {
            parent,
            revision,
            depth,
        } => {
            let next = sql_revision(revision)?;
            if branch_name.is_none() {
                let mut name = format!("Fork of r{parent}");
                let mut suffix = 1;
                while query_optional(
                    tx,
                    "SELECT 1 FROM project_branches WHERE project=?1 AND name=?2",
                    (key.as_str(), name.as_str()),
                )
                .await?
                .is_some()
                {
                    suffix += 1;
                    name = format!("Fork of r{parent} ({suffix})");
                }
                tx.execute(
                    "INSERT INTO project_branches (id, project, name, head, fork)
                             VALUES (?1, ?2, ?3, ?4, ?4)",
                    (
                        branch.as_str(),
                        key.as_str(),
                        name.as_str(),
                        sql_revision(parent)?,
                    ),
                )
                .await?;
                branch_name = Some(name);
            }
            if let Some(objects) = objects {
                objects.write(tx, &key).await?;
            }
            record(
                tx,
                &key,
                &branch,
                Record {
                    revision: next,
                    parent: Some(sql_revision(parent)?),
                    depth: sql_revision(depth)?,
                    root,
                    label,
                },
            )
            .await?;
            if tx
                .execute(
                    "UPDATE project_branches SET head=?1, project_name=?2
                         WHERE project=?3 AND id=?4 AND head=?5",
                    (
                        next,
                        name,
                        key.as_str(),
                        branch.as_str(),
                        sql_revision(parent)?,
                    ),
                )
                .await?
                != 1
            {
                return Err(Failure::Conflict(head));
            }
            tx.execute(
                "UPDATE projects SET revision=?1 WHERE id=?2",
                (next, key.as_str()),
            )
            .await?;
            revision
        }
    };

    Ok((revision, branch_name))
}
pub async fn update_branch(
    db: &mut Connection,
    project: Uuid,
    branch: Uuid,
    req: &rpc::BranchUpdate,
) -> Result<(), Failure> {
    let (project, branch) = (project.to_string(), branch.to_string());
    write_tx(db, async |tx| {
        query_optional(
            tx,
            "SELECT 1 FROM project_branches WHERE project=?1 AND id=?2",
            (project.as_str(), branch.as_str()),
        )
        .await?
        .ok_or(Failure::Missing)?;
        if let Some(name) = req.name.as_ref() {
            let name = crate::version_name(name).map_err(Failure::bad_request)?;
            if query_optional(
                tx,
                "SELECT 1 FROM project_branches WHERE project=?1 AND name=?2 AND id<>?3",
                (project.as_str(), name, branch.as_str()),
            )
            .await?
            .is_some()
            {
                return Err(Failure::bad_request("branch name already in use"));
            }
            tx.execute(
                "UPDATE project_branches SET name=?1 WHERE id=?2",
                (name, branch.as_str()),
            )
            .await?;
        }
        if req.make_default {
            tx.execute(
                "UPDATE projects SET default_branch=?1 WHERE id=?2",
                (branch.as_str(), project.as_str()),
            )
            .await?;
        }
        Ok(())
    })
    .await
}
