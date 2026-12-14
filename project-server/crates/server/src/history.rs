use std::{collections::BTreeMap, future::Future, pin::Pin};

use serde::{Deserialize, Serialize};
use serde_value::Value;
use shrimply_resource_pipeline::fingerprint::digest_bytes;
use shrimply_rpc::project::{RevisionInfo, RevisionList};
use turso::{Connection, Row};

use crate::store::{
    Document, Failure, decode_document, has_project_column, query_optional, write_tx,
};

const PAGE_ENTRIES: usize = 64;
const INLINE_BYTES: usize = 128;
pub(super) type Digest = [u8; 32];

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
pub(super) struct Objects(BTreeMap<Digest, Vec<u8>>);

#[derive(Clone, Copy)]
pub(super) struct Reader<'a> {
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
    pub(super) async fn pack(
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

    pub(super) async fn write(self, db: &Connection, project: &str) -> Result<(), Failure> {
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
    fn node(
        self,
        digest: Digest,
    ) -> Pin<Box<dyn Future<Output = Result<Node, Failure>> + Send + 'a>> {
        Box::pin(async move {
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
            match shrimply_rpc::decode(&bytes).map_err(Failure::storage)? {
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

pub(super) async fn migrate(db: &mut Connection) -> Result<(), Failure> {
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
        Ok(())
    })
    .await
}

pub(super) async fn record(
    db: &Connection,
    project: &str,
    revision: i64,
    root: Digest,
    label: &str,
) -> Result<(), Failure> {
    db.execute(
        "INSERT INTO project_revisions (project, revision, root, created_at, label) VALUES (?1, ?2, ?3, unixepoch(), ?4)",
        (project, revision, &root[..], label),
    )
    .await?;
    Ok(())
}

pub(super) async fn load(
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

pub(super) async fn list(
    db: &Connection,
    project: &str,
    before: Option<u64>,
    limit: u32,
) -> Result<RevisionList, Failure> {
    let limit = limit.clamp(1, 100);
    let max_rev = before
        .map(sql_revision)
        .transpose()?
        .map_or(i64::MAX, |b| b - 1);
    let mut rows = db
        .query(
            "SELECT revision, created_at, label, name FROM project_revisions WHERE project = ?1 AND revision <= ?2 ORDER BY revision DESC LIMIT ?3",
            (project, max_rev, limit + 1),
        )
        .await?;
    let mut revisions = Vec::new();
    while let Some(row) = rows.next().await? {
        revisions.push(info(&row)?);
    }
    let next_before = (revisions.len() > limit as usize)
        .then(|| {
            revisions.pop();
            revisions.last().map(|e| e.revision)
        })
        .flatten();
    Ok(RevisionList {
        revisions,
        next_before,
    })
}

pub(super) async fn name(
    db: &Connection,
    project: &str,
    revision: u64,
    name: &str,
) -> Result<RevisionInfo, Failure> {
    let name = shrimply_project_protocol::version_name(name).map_err(Failure::bad_request)?;
    let row = query_optional(
        db,
        "UPDATE project_revisions SET name = ?3 WHERE project = ?1 AND revision = ?2 RETURNING revision, created_at, label, name",
        (project, sql_revision(revision)?, name),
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
    })
}

pub(super) fn sql_revision(revision: u64) -> Result<i64, Failure> {
    i64::try_from(revision).map_err(|_| Failure::BadRequest("invalid project revision".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::query_one;

    async fn object_bytes(db: &Connection) -> i64 {
        query_one(db, "SELECT sum(length(object)) FROM project_objects", ())
            .await
            .unwrap()
            .get(0)
            .unwrap()
    }

    #[tokio::test]
    async fn migration_keeps_the_real_revision_and_reuses_unchanged_content() {
        let database = turso::Builder::new_local(":memory:").build().await.unwrap();
        let mut db = database.connect().unwrap();
        db.pragma_update("foreign_keys", "ON").await.unwrap();
        db.execute(
            "CREATE TABLE projects (id TEXT PRIMARY KEY, revision INTEGER NOT NULL, document BLOB NOT NULL)",
            (),
        )
        .await
        .unwrap();
        let mut document = Document::from([
            (
                "visual_tracks".into(),
                Value::Seq(
                    (0..PAGE_ENTRIES * 2 + 1)
                        .map(|item| {
                            Value::Map(BTreeMap::from([
                                (Value::String("id".into()), Value::String(item.to_string())),
                                (
                                    Value::String("data".into()),
                                    Value::String(format!(
                                        "{item}{}",
                                        "clip data ".repeat(INLINE_BYTES)
                                    )),
                                ),
                            ]))
                        })
                        .collect(),
                ),
            ),
            ("source".into(), Value::String("wait(1s)".into())),
            ("zero".into(), Value::F64(0.0)),
        ]);
        db.execute(
            "INSERT INTO projects VALUES ('test', 19, ?1)",
            [shrimply_rpc::encode(&document).unwrap()],
        )
        .await
        .unwrap();
        migrate(&mut db).await.unwrap();
        migrate(&mut db).await.unwrap();
        assert_eq!(
            list(&db, "test", None, 1).await.unwrap().revisions[0].revision,
            19
        );
        let (migrated, prior_root) = load(&db, "test", 19).await.unwrap();
        assert_eq!(migrated, document);
        let before = object_bytes(&db).await;
        document.insert("source".into(), Value::String("wait(2s)".into()));
        document.insert("zero".into(), Value::F64(-0.0));
        let previous = (
            Reader {
                db: &db,
                project: "test",
            },
            &migrated,
            prior_root,
        );
        let (root, next) = Objects::pack(&document, Some(previous)).await.unwrap();
        assert_eq!(Objects::pack(&document, None).await.unwrap().0, root);
        next.write(&db, "test").await.unwrap();
        record(&db, "test", 20, root, "Edit source").await.unwrap();
        assert_eq!(load(&db, "test", 19).await.unwrap().0, migrated);
        assert_eq!(load(&db, "test", 20).await.unwrap().0, document);
        let Value::F64(zero) = load(&db, "test", 20).await.unwrap().0["zero"] else {
            panic!("float value")
        };
        assert_eq!(zero.to_bits(), (-0.0_f64).to_bits());
        assert!(object_bytes(&db).await - before < before / 100);

        let prior = document.clone();
        let Some(Value::Seq(items)) = document.get_mut("visual_tracks") else {
            panic!("clip sequence")
        };
        items.rotate_left(1);
        let Value::Map(clip) = &mut items[0] else {
            panic!("clip fields")
        };
        clip.insert(
            Value::String("label".into()),
            Value::String("edited clip".into()),
        );
        let previous = (
            Reader {
                db: &db,
                project: "test",
            },
            &prior,
            root,
        );
        let (root, objects) = Objects::pack(&document, Some(previous)).await.unwrap();
        assert_eq!(Objects::pack(&document, None).await.unwrap().0, root);
        let before = object_bytes(&db).await;
        objects.write(&db, "test").await.unwrap();
        record(&db, "test", 21, root, "Edit timeline")
            .await
            .unwrap();
        assert_eq!(load(&db, "test", 21).await.unwrap().0, document);
        assert!(object_bytes(&db).await - before < before / 10);
        db.execute("DELETE FROM projects WHERE id = 'test'", ())
            .await
            .unwrap();
        let count: i64 = query_one(&db, "SELECT count(*) FROM project_objects", ())
            .await
            .unwrap()
            .get(0)
            .unwrap();
        assert_eq!(count, 0);
    }
}
