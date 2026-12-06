use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_value::Value;
use shrimply_resource_pipeline::fingerprint::digest_bytes;
use shrimply_rpc::project::{RevisionInfo, RevisionList};

use crate::store::{Document, Failure, decode_document};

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

impl Objects {
    pub(super) fn pack(
        document: &Document,
        previous: Option<(Reader<'_>, &Document, Digest)>,
    ) -> Result<(Digest, Self), Failure> {
        let mut encoder = Encoder {
            objects: Self::default(),
            reader: previous.map(|(reader, _, _)| reader),
        };
        let mut old_fields = match previous {
            Some((reader, _, root)) => reader.map(root)?,
            None => BTreeMap::new(),
        };
        let mut fields = Vec::with_capacity(document.len());
        for (key, value) in document {
            let stored_key = Value::String(key.clone());
            let old_part = old_fields.remove(&stored_key);
            let old = previous
                .and_then(|(_, document, _)| document.get(key))
                .zip(old_part);
            let part = encoder.part(value, old, key == "text_files")?;
            fields.push((stored_key, part));
        }
        let root = encoder.pages(fields, Node::Map)?;
        Ok((root, encoder.objects))
    }

    pub(super) fn write(self, db: &Connection, project: &str) -> Result<(), Failure> {
        let mut insert =
            db.prepare_cached("INSERT OR IGNORE INTO project_objects VALUES (?1, ?2, ?3)")?;
        for (digest, bytes) in self.0 {
            insert.execute(params![project, &digest[..], bytes])?;
        }
        Ok(())
    }
}

impl Encoder<'_> {
    fn add(&mut self, node: Node) -> Result<Digest, Failure> {
        let bytes = shrimply_rpc::encode(&node).map_err(storage)?;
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
        let mut entries = entries.into_iter();
        let mut pages = Vec::new();
        while entries.len() != 0 {
            pages.push(self.add(node(entries.by_ref().take(PAGE_ENTRIES).collect()))?);
        }
        self.add(Node::Pages(pages))
    }

    fn part(
        &mut self,
        value: &Value,
        old: Option<(&Value, Part)>,
        text_files: bool,
    ) -> Result<Part, Failure> {
        let old = match old {
            Some((prior, part)) if same_value(prior, value) => return Ok(part),
            old => old,
        };
        let digest = match value {
            Value::Map(fields) => {
                let mut prior = match (self.reader, old) {
                    (Some(reader), Some((Value::Map(values), Part::Object(digest)))) => reader
                        .map(digest)?
                        .into_iter()
                        .filter_map(|(key, part)| {
                            values.get(&key).map(|value| (key, (value, part)))
                        })
                        .collect(),
                    _ => BTreeMap::new(),
                };
                let mut entries = Vec::with_capacity(fields.len());
                for (key, value) in fields {
                    let old = prior.remove(key);
                    let part = if text_files {
                        match old {
                            Some((previous, part)) if same_value(previous, value) => part,
                            _ => Part::Object(self.add(Node::Value(value.clone()))?),
                        }
                    } else {
                        self.part(value, old, false)?
                    };
                    entries.push((key.clone(), part));
                }
                self.pages(entries, Node::Map)?
            }
            Value::Seq(values) => {
                let prior = match (self.reader, old) {
                    (Some(reader), Some((Value::Seq(values), Part::Object(digest)))) => {
                        Some((values.as_slice(), reader.sequence(digest)?))
                    }
                    _ => None,
                };
                self.sequence(values, prior)?
            }
            Value::String(text) if text.len() > INLINE_BYTES => {
                self.add(Node::Value(value.clone()))?
            }
            Value::Bytes(bytes) if bytes.len() > INLINE_BYTES => {
                self.add(Node::Value(value.clone()))?
            }
            _ => return Ok(Part::Inline(value.clone())),
        };
        Ok(Part::Object(digest))
    }

    fn sequence(
        &mut self,
        values: &[Value],
        prior: Option<(&[Value], Vec<Part>)>,
    ) -> Result<Digest, Failure> {
        let mut entries = Vec::with_capacity(values.len());
        let id_key = Value::String("id".into());
        if let Some((old_values, old_parts)) = prior {
            if old_values
                .iter()
                .all(|value| item_id(value, &id_key).is_some())
                && values.iter().all(|value| item_id(value, &id_key).is_some())
            {
                let mut old_by_id: BTreeMap<_, _> = old_values
                    .iter()
                    .zip(old_parts)
                    .map(|(value, part)| (item_id(value, &id_key), (value, part)))
                    .collect();
                for value in values {
                    entries.push(self.part(
                        value,
                        old_by_id.remove(&item_id(value, &id_key)),
                        false,
                    )?);
                }
            } else {
                let mut prior = old_values.iter().zip(old_parts);
                for value in values {
                    entries.push(self.part(value, prior.next(), false)?);
                }
            }
        } else {
            for value in values {
                entries.push(self.part(value, None, false)?);
            }
        }
        self.pages(entries, Node::Sequence)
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
        (Value::F32(left), Value::F32(right)) => left.to_bits() == right.to_bits(),
        (Value::F64(left), Value::F64(right)) => left.to_bits() == right.to_bits(),
        (Value::Seq(left), Value::Seq(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| same_value(left, right))
        }
        (Value::Map(left), Value::Map(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|((a, b), (c, d))| same_value(a, c) && same_value(b, d))
        }
        (Value::Option(Some(left)), Value::Option(Some(right)))
        | (Value::Newtype(left), Value::Newtype(right)) => same_value(left, right),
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
            return Err(storage("project history object checksum mismatch"));
        }
        match shrimply_rpc::decode(&bytes).map_err(storage)? {
            Node::Pages(pages) => {
                let mut pages = pages.into_iter();
                let first = pages
                    .next()
                    .ok_or_else(|| storage("empty project history pages"))?;
                let mut node = self.node(first)?;
                for page in pages {
                    match (&mut node, self.node(page)?) {
                        (Node::Map(entries), Node::Map(page)) => entries.extend(page),
                        (Node::Sequence(entries), Node::Sequence(page)) => entries.extend(page),
                        _ => return Err(storage("inconsistent project history pages")),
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
            _ => Err(storage("expected a project history map")),
        }
    }

    fn sequence(self, digest: Digest) -> Result<Vec<Part>, Failure> {
        match self.node(digest)? {
            Node::Sequence(entries) => Ok(entries),
            _ => Err(storage("expected a project history sequence")),
        }
    }

    fn unpack(self, digest: Digest) -> Result<Value, Failure> {
        let part = |part| match part {
            Part::Inline(value) => Ok(value),
            Part::Object(digest) => self.unpack(digest),
        };
        Ok(match self.node(digest)? {
            Node::Value(value) => value,
            Node::Map(entries) => Value::Map(
                entries
                    .into_iter()
                    .map(|(key, value)| part(value).map(|value| (key, value)))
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
    let legacy: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('projects') WHERE name = 'document')",
        [],
        |row| row.get(0),
    )?;
    if legacy {
        {
            let mut statement = db.prepare("SELECT id, revision, document FROM projects")?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let id: String = row.get(0)?;
                let revision: i64 = row.get(1)?;
                let bytes: Vec<u8> = row.get(2)?;
                let (root, objects) = Objects::pack(&decode_document(&bytes)?, None)?;
                objects.write(&db, &id)?;
                db.execute(
                    "INSERT INTO project_revisions (project, revision, root, label) VALUES (?1, ?2, ?3, 'History started')",
                    params![id, revision, &root[..]],
                )?;
            }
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
        "INSERT INTO project_revisions (project, revision, root, created_at, label)
         VALUES (?1, ?2, ?3, unixepoch(), ?4)",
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
            |row| row.get(0),
        )
        .optional()?
        .ok_or(Failure::Missing)?;
    let value = Reader { db, project }.unpack(root)?;
    let Value::Map(fields) = value else {
        return Err(storage("invalid history root"));
    };
    let document = fields
        .into_iter()
        .map(|(key, value)| match key {
            Value::String(key) => Ok((key, value)),
            _ => Err(storage("invalid project history field")),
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
    let mut query = db.prepare_cached(
        "SELECT revision, created_at, label, name FROM project_revisions
         WHERE project = ?1 AND revision <= ?2
         ORDER BY revision DESC LIMIT ?3",
    )?;
    let mut revisions = query
        .query_map(
            params![
                project,
                before
                    .map(sql_revision)
                    .transpose()?
                    .map_or(i64::MAX, |before| before - 1),
                limit + 1
            ],
            info,
        )?
        .collect::<Result<Vec<_>, _>>()?;
    let next_before = if revisions.len() > limit as usize {
        revisions.pop();
        revisions.last().map(|entry| entry.revision)
    } else {
        None
    };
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
    let name = shrimply_project_protocol::version_name(name)
        .map_err(|error| Failure::BadRequest(error.into()))?;
    db.query_row(
        "UPDATE project_revisions SET name = ?3 WHERE project = ?1 AND revision = ?2
         RETURNING revision, created_at, label, name",
        params![project, sql_revision(revision)?, name],
        info,
    )
    .optional()?
    .ok_or(Failure::Missing)
}

fn info(row: &rusqlite::Row<'_>) -> rusqlite::Result<RevisionInfo> {
    let revision: i64 = row.get(0)?;
    Ok(RevisionInfo {
        revision: u64::try_from(revision)
            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, revision))?,
        created_at: row.get(1)?,
        label: row.get(2)?,
        name: row.get(3)?,
    })
}

pub(super) fn sql_revision(revision: u64) -> Result<i64, Failure> {
    i64::try_from(revision).map_err(|_| Failure::BadRequest("invalid project revision".into()))
}

fn storage(error: impl std::fmt::Display) -> Failure {
    Failure::Storage(error.to_string())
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
