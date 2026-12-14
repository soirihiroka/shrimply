use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_value::Value;
use shrimply_resource_pipeline::fingerprint::digest_bytes;
use shrimply_rpc::project::{RevisionInfo, RevisionList};

use crate::store::{Document, Failure, decode_document, has_project_column};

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
    pub(super) fn pack(
        document: &Document,
        previous: Option<(Reader<'_>, &Document, Digest)>,
    ) -> Result<(Digest, Self), Failure> {
        let mut encoder = Encoder {
            objects: Self::default(),
            reader: previous.map(|(r, _, _)| r),
        };
        let mut old_fields = match previous {
            Some((reader, _, root)) => reader.map(root)?,
            None => BTreeMap::new(),
        };
        let fields = document
            .iter()
            .map(|(key, value)| {
                let k = Value::String(key.clone());
                let old = previous
                    .and_then(|(_, d, _)| d.get(key))
                    .zip(old_fields.remove(&k));
                let pack = if key == "text_files" {
                    Packing::TextFiles
                } else {
                    Packing::Normal
                };
                Ok((k, encoder.part(value, old, pack)?))
            })
            .collect::<Result<Vec<_>, Failure>>()?;
        Ok((encoder.pages(fields, Node::Map)?, encoder.objects))
    }

    pub(super) fn write(self, db: &Connection, project: &str) -> Result<(), Failure> {
        let mut stmt =
            db.prepare_cached("INSERT OR IGNORE INTO project_objects VALUES (?1, ?2, ?3)")?;
        for (digest, bytes) in self.0 {
            stmt.execute(params![project, &digest[..], bytes])?;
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

    fn part(
        &mut self,
        value: &Value,
        old: Option<(&Value, Part)>,
        packing: Packing,
    ) -> Result<Part, Failure> {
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
                        .map(d)?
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
                let entries = fields
                    .iter()
                    .map(|(k, v)| Ok((k.clone(), self.part(v, prior.remove(k), child)?)))
                    .collect::<Result<Vec<_>, Failure>>()?;
                self.pages(entries, Node::Map)?
            }
            Value::Seq(values) => {
                let (old_vals, old_parts) = match (self.reader, old) {
                    (Some(reader), Some((Value::Seq(vals), Part::Object(d)))) => {
                        (vals.as_slice(), reader.sequence(d)?)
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
                let entries = values
                    .iter()
                    .map(|v| {
                        let old = by_id
                            .as_mut()
                            .map_or_else(|| prev.next(), |m| m.remove(&item_id(v, &id_key)));
                        self.part(v, old, Packing::Normal)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                self.pages(entries, Node::Sequence)?
            }
            _ => return Ok(Part::Inline(value.clone())),
        };
        Ok(Part::Object(digest))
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

impl Reader<'_> {
    fn node(self, digest: Digest) -> Result<Node, Failure> {
        let bytes: Vec<u8> = self
            .db
            .prepare_cached(
                "SELECT object FROM project_objects WHERE project = ?1 AND digest = ?2",
            )?
            .query_row(params![self.project, &digest[..]], |row| row.get(0))?;
        if digest_bytes(&bytes) != digest {
            return Err(Failure::storage("project history object checksum mismatch"));
        }
        match shrimply_rpc::decode(&bytes).map_err(Failure::storage)? {
            Node::Pages(pages) => {
                let mut pages = pages.into_iter();
                let mut node = self.node(
                    pages
                        .next()
                        .ok_or_else(|| Failure::storage("empty project history pages"))?,
                )?;
                for page in pages {
                    match (&mut node, self.node(page)?) {
                        (Node::Map(a), Node::Map(b)) => a.extend(b),
                        (Node::Sequence(a), Node::Sequence(b)) => a.extend(b),
                        _ => return Err(Failure::storage("inconsistent project history pages")),
                    }
                }
                Ok(node)
            }
            node => Ok(node),
        }
    }

    fn map(self, digest: Digest) -> Result<BTreeMap<Value, Part>, Failure> {
        match self.node(digest)? {
            Node::Map(entries) => Ok(entries.into_iter().collect()),
            _ => Err(Failure::storage("expected a project history map")),
        }
    }

    fn sequence(self, digest: Digest) -> Result<Vec<Part>, Failure> {
        match self.node(digest)? {
            Node::Sequence(entries) => Ok(entries),
            _ => Err(Failure::storage("expected a project history sequence")),
        }
    }

    fn unpack(self, digest: Digest) -> Result<Value, Failure> {
        let part = |p| match p {
            Part::Inline(v) => Ok(v),
            Part::Object(d) => self.unpack(d),
        };
        Ok(match self.node(digest)? {
            Node::Value(v) => v,
            Node::Map(entries) => Value::Map(
                entries
                    .into_iter()
                    .map(|(k, v)| part(v).map(|v| (k, v)))
                    .collect::<Result<_, _>>()?,
            ),
            Node::Sequence(entries) => {
                Value::Seq(entries.into_iter().map(part).collect::<Result<_, _>>()?)
            }
            Node::Pages(_) => unreachable!("reader expands page references"),
        })
    }
}

pub(super) fn migrate(db: &mut Connection) -> Result<(), Failure> {
    let db = db.transaction()?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS project_objects (
             project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
             digest BLOB NOT NULL,
             object BLOB NOT NULL,
             PRIMARY KEY (project, digest)
         ) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS project_revisions (
             project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
             revision INTEGER NOT NULL,
             root BLOB NOT NULL,
             created_at INTEGER,
             label TEXT NOT NULL,
             name TEXT,
             PRIMARY KEY (project, revision),
             FOREIGN KEY (project, root) REFERENCES project_objects(project, digest)
         ) WITHOUT ROWID;",
    )?;
    if has_project_column(&db, "document")? {
        let rows = db
            .prepare("SELECT id, revision, document FROM projects")?
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (id, revision, bytes) in rows {
            let (root, objects) = Objects::pack(&decode_document(&bytes)?, None)?;
            objects.write(&db, &id)?;
            db.execute(
                "INSERT INTO project_revisions (project, revision, root, label) VALUES (?1, ?2, ?3, 'History started')",
                params![id, revision, &root[..]],
            )?;
        }
        db.execute_batch("ALTER TABLE projects DROP COLUMN document")?;
    }
    db.commit()?;
    Ok(())
}

pub(super) fn record(
    db: &Connection,
    project: &str,
    revision: i64,
    root: Digest,
    label: &str,
) -> Result<(), Failure> {
    db.execute(
        "INSERT INTO project_revisions (project, revision, root, created_at, label) VALUES (?1, ?2, ?3, unixepoch(), ?4)",
        params![project, revision, &root[..], label],
    )?;
    Ok(())
}

pub(super) fn load(
    db: &Connection,
    project: &str,
    revision: i64,
) -> Result<(Document, Digest), Failure> {
    let root: Digest = db
        .query_row(
            "SELECT root FROM project_revisions WHERE project = ?1 AND revision = ?2",
            params![project, revision],
            |r| r.get(0),
        )
        .optional()?
        .ok_or(Failure::Missing)?;
    let Value::Map(fields) = (Reader { db, project }).unpack(root)? else {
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

pub(super) fn list(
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
    let mut revisions = db
        .prepare_cached("SELECT revision, created_at, label, name FROM project_revisions WHERE project = ?1 AND revision <= ?2 ORDER BY revision DESC LIMIT ?3")?
        .query_map(params![project, max_rev, limit + 1], info)?
        .collect::<Result<Vec<_>, _>>()?;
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

pub(super) fn name(
    db: &Connection,
    project: &str,
    revision: u64,
    name: &str,
) -> Result<RevisionInfo, Failure> {
    let name = shrimply_project_protocol::version_name(name).map_err(Failure::bad_request)?;
    db.query_row(
        "UPDATE project_revisions SET name = ?3 WHERE project = ?1 AND revision = ?2 RETURNING revision, created_at, label, name",
        params![project, sql_revision(revision)?, name],
        info,
    )
    .optional()?
    .ok_or(Failure::Missing)
}

fn info(row: &rusqlite::Row<'_>) -> rusqlite::Result<RevisionInfo> {
    let rev: i64 = row.get(0)?;
    Ok(RevisionInfo {
        revision: u64::try_from(rev)
            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, rev))?,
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

    #[test]
    fn migration_keeps_the_real_revision_and_reuses_unchanged_content() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE projects (id TEXT PRIMARY KEY, revision INTEGER NOT NULL, document BLOB NOT NULL)").unwrap();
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
        .unwrap();
        migrate(&mut db).unwrap();
        migrate(&mut db).unwrap();
        assert_eq!(
            list(&db, "test", None, 1).unwrap().revisions[0].revision,
            19
        );
        let (migrated, prior_root) = load(&db, "test", 19).unwrap();
        assert_eq!(migrated, document);
        let bytes = |db: &Connection| {
            db.query_row(
                "SELECT sum(length(object)) FROM project_objects",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap()
        };
        let before = bytes(&db);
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
        let (root, next) = Objects::pack(&document, Some(previous)).unwrap();
        assert_eq!(Objects::pack(&document, None).unwrap().0, root);
        next.write(&db, "test").unwrap();
        record(&db, "test", 20, root, "Edit source").unwrap();
        assert_eq!(load(&db, "test", 19).unwrap().0, migrated);
        assert_eq!(load(&db, "test", 20).unwrap().0, document);
        let Value::F64(zero) = load(&db, "test", 20).unwrap().0["zero"] else {
            panic!("float value")
        };
        assert_eq!(zero.to_bits(), (-0.0_f64).to_bits());
        assert!(bytes(&db) - before < before / 100);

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
        let (root, objects) = Objects::pack(&document, Some(previous)).unwrap();
        assert_eq!(Objects::pack(&document, None).unwrap().0, root);
        let before = bytes(&db);
        objects.write(&db, "test").unwrap();
        record(&db, "test", 21, root, "Edit timeline").unwrap();
        assert_eq!(load(&db, "test", 21).unwrap().0, document);
        assert!(bytes(&db) - before < before / 10);
        db.execute("DELETE FROM projects WHERE id = 'test'", [])
            .unwrap();
        let count: i64 = db
            .query_row("SELECT count(*) FROM project_objects", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap();
        assert_eq!(count, 0);
    }
}
