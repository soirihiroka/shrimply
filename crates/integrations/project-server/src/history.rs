use std::collections::{BTreeMap, HashSet};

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

impl Objects {
    pub(super) fn pack(document: &Document) -> Result<(Digest, Self), Failure> {
        let mut objects = Self::default();
        let mut fields = Vec::with_capacity(document.len());
        for (key, value) in document {
            let part = match value {
                Value::Map(files) if key == "text_files" => {
                    let files = files
                        .iter()
                        .map(|(path, text)| {
                            objects
                                .add(Node::Value(text.clone()))
                                .map(|digest| (path.clone(), Part::Object(digest)))
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    Part::Object(objects.pages(files, Node::Map)?)
                }
                _ => objects.part(value)?,
            };
            fields.push((Value::String(key.clone()), part));
        }
        let root = objects.pages(fields, Node::Map)?;
        Ok((root, objects))
    }

    fn add(&mut self, node: Node) -> Result<Digest, Failure> {
        let bytes = shrimply_rpc::encode(&node).map_err(storage)?;
        let digest = digest_bytes(&bytes);
        self.0.entry(digest).or_insert(bytes);
        Ok(digest)
    }

    fn map<'a>(
        &mut self,
        fields: impl Iterator<Item = (Value, &'a Value)>,
    ) -> Result<Digest, Failure> {
        let fields = fields.map(|(key, value)| self.part(value).map(|part| (key, part)));
        let fields = fields.collect::<Result<Vec<_>, _>>()?;
        self.pages(fields, Node::Map)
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

    fn part(&mut self, value: &Value) -> Result<Part, Failure> {
        let digest = match value {
            Value::Map(fields) => {
                self.map(fields.iter().map(|(key, value)| (key.clone(), value)))?
            }
            Value::Seq(values) => {
                let entries = values
                    .iter()
                    .map(|value| self.part(value))
                    .collect::<Result<Vec<_>, _>>()?;
                self.pages(entries, Node::Sequence)?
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

    pub(super) fn write(
        self,
        db: &Connection,
        project: &str,
        known: &HashSet<Digest>,
    ) -> Result<HashSet<Digest>, Failure> {
        let mut insert =
            db.prepare_cached("INSERT OR IGNORE INTO project_objects VALUES (?1, ?2, ?3)")?;
        let mut hashes = HashSet::with_capacity(self.0.len());
        for (digest, bytes) in self.0 {
            hashes.insert(digest);
            if !known.contains(&digest) {
                insert.execute(params![project, &digest[..], bytes])?;
            }
        }
        Ok(hashes)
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
                let (root, objects) = Objects::pack(&decode_document(&bytes)?)?;
                objects.write(&db, &id, &HashSet::new())?;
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
) -> Result<(Document, HashSet<Digest>, Digest), Failure> {
    let root: Digest = db
        .query_row(
            "SELECT root FROM project_revisions WHERE project = ?1 AND revision = ?2",
            params![project, revision],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(Failure::Missing)?;
    let mut hashes = HashSet::new();
    let value = unpack(db, project, root, &mut hashes)?;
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
    Ok((document, hashes, root))
}

fn unpack(
    db: &Connection,
    project: &str,
    digest: Digest,
    hashes: &mut HashSet<Digest>,
) -> Result<Value, Failure> {
    let bytes: Vec<u8> = db
        .prepare_cached("SELECT object FROM project_objects WHERE project = ?1 AND digest = ?2")?
        .query_row(params![project, &digest[..]], |row| row.get(0))?;
    if digest_bytes(&bytes) != digest {
        return Err(storage("project history object checksum mismatch"));
    }
    hashes.insert(digest);
    let part = |part, hashes: &mut HashSet<Digest>| match part {
        Part::Inline(value) => Ok(value),
        Part::Object(digest) => unpack(db, project, digest, hashes),
    };
    Ok(match shrimply_rpc::decode(&bytes).map_err(storage)? {
        Node::Value(value) => value,
        Node::Map(entries) => Value::Map(
            entries
                .into_iter()
                .map(|(key, value)| part(value, hashes).map(|value| (key, value)))
                .collect::<Result<_, _>>()?,
        ),
        Node::Sequence(entries) => Value::Seq(
            entries
                .into_iter()
                .map(|value| part(value, hashes))
                .collect::<Result<_, _>>()?,
        ),
        Node::Pages(pages) => {
            let mut pages = pages.into_iter();
            let first = pages
                .next()
                .ok_or_else(|| storage("empty project history pages"))?;
            let mut value = unpack(db, project, first, hashes)?;
            for page in pages {
                match (&mut value, unpack(db, project, page, hashes)?) {
                    (Value::Map(entries), Value::Map(page)) => entries.extend(page),
                    (Value::Seq(entries), Value::Seq(page)) => entries.extend(page),
                    _ => return Err(storage("inconsistent project history pages")),
                }
            }
            value
        }
    })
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
                            Value::String(format!("{item}{}", "clip data ".repeat(INLINE_BYTES)))
                        })
                        .collect(),
                ),
            ),
            ("source".into(), Value::String("wait(1s)".into())),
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
        let (migrated, hashes, _) = load(&db, "test", 19).unwrap();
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
        let (root, next) = Objects::pack(&document).unwrap();
        next.write(&db, "test", &hashes).unwrap();
        record(&db, "test", 20, root, "Edit source").unwrap();
        assert_eq!(load(&db, "test", 19).unwrap().0, migrated);
        assert_eq!(load(&db, "test", 20).unwrap().0, document);
        assert!(bytes(&db) - before < before / 100);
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
