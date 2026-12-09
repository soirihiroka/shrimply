use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_value::Value;
use shrimply_project_document::project::{Project, decode_shrimp};
use shrimply_project_protocol::{
    LEGACY_CHECKPOINT_FIELD, LivePlaybackClaim, LivePlaybackOwner, ProjectSummary, ProjectVersion,
    PublishRequest, SyncResponse, blob_digest, valid_digest,
};
use shrimply_rpc::decode;
use shrimply_rpc::project as rpc;
use uuid::Uuid;

use crate::{
    history::{self, Digest, Objects, Reader},
    media::{BlobStore, validate_digest},
};

const LEGACY_HEADER: &[u8] = b"SHRIMP\0\x01\x07\0\0\0";
pub(super) type Document = BTreeMap<String, Value>;

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Presence {
    id: Uuid,
    name: String,
    #[serde(default, skip_serializing)]
    playing_live: Vec<PlayingLiveClip>,
    #[serde(flatten)]
    state: Document,
}

#[derive(Clone, Deserialize)]
struct PlayingLiveClip {
    #[serde(flatten)]
    clip: LivePlaybackClaim,
    #[serde(skip, default = "Instant::now")]
    started: Instant,
}

const PRESENCE_TTL: Duration = Duration::from_secs(5);
const HTTP_CAPTURE_LEASE_SECONDS: i64 = 90;

#[derive(Debug)]
pub(super) enum Failure {
    BadRequest(String),
    Conflict(u64),
    Storage(String),
    Missing,
}

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        Self::Storage(error.to_string())
    }
}

struct Session {
    revision: u64,
    document: Arc<Document>,
    root: Digest,
    participants: BTreeMap<Uuid, (Instant, Presence)>,
}

impl Session {
    fn new(revision: u64, project: Document, root: Digest) -> Self {
        Self {
            revision,
            document: Arc::new(project),
            root,
            participants: BTreeMap::new(),
        }
    }

    fn version(&self) -> ProjectVersion<Document> {
        ProjectVersion {
            revision: self.revision,
            project: self.document.clone(),
        }
    }

    fn update_presence(
        &mut self,
        presence: impl IntoIterator<Item = Presence>,
    ) -> Result<bool, Failure> {
        let now = Instant::now();
        let mut joined = false;
        self.participants
            .retain(|_, (updated, _)| now.duration_since(*updated) < PRESENCE_TTL);
        for mut presence in presence {
            if presence.name.trim().is_empty() || presence.name.len() > 128 {
                return Err(Failure::BadRequest(
                    "presence name must be between 1 and 128 bytes".into(),
                ));
            }
            let id = presence.id;
            if !["playing", "scrubbing"]
                .into_iter()
                .any(|activity| presence.state.get(activity) == Some(&Value::Bool(true)))
            {
                presence.playing_live.clear();
            }
            let previous = self.participants.get(&id).map(|(_, presence)| presence);
            for claim in &mut presence.playing_live {
                claim.started = previous
                    .and_then(|previous| {
                        previous.playing_live.iter().find(|prior| {
                            prior.clip.item_id == claim.clip.item_id
                                && prior.clip.sequence_path == claim.clip.sequence_path
                        })
                    })
                    .map_or(now, |prior| prior.started);
            }
            joined |= self
                .participants
                .insert(presence.id, (now, presence))
                .is_none();
        }
        Ok(joined)
    }

    fn live_playback(&self) -> Vec<LivePlaybackOwner> {
        let mut owners = BTreeMap::new();
        for (participant, (_, presence)) in &self.participants {
            for claim in &presence.playing_live {
                let owner = owners.entry(claim.clip.item_id).or_insert((
                    claim.started,
                    *participant,
                    &claim.clip,
                ));
                if claim.started < owner.0 {
                    *owner = (claim.started, *participant, &claim.clip);
                }
            }
        }
        owners
            .into_values()
            .map(|(_, participant, claim)| LivePlaybackOwner {
                participant,
                clip: claim.clone(),
            })
            .collect()
    }
}

pub(super) struct PreparedDocument {
    pub(super) document: Document,
    root: Digest,
    objects: Option<Objects>,
    reused_root: Option<Digest>,
    media: BTreeSet<String>,
}

impl PreparedDocument {
    pub(super) fn parse(
        payload: &[u8],
        previous: Option<(Reader<'_>, &Document, Digest)>,
    ) -> Result<Self, Failure> {
        let document = read_document(payload)?;
        let typed: Project =
            decode(payload).map_err(|error| Failure::BadRequest(error.to_string()))?;
        typed.validate_text_files().map_err(Failure::BadRequest)?;
        typed.validate_asset_files().map_err(Failure::BadRequest)?;
        let media = document_media(&typed)?;
        let (root, objects) = Objects::pack(&document, previous)?;
        Ok(Self {
            document,
            root,
            objects: Some(objects),
            reused_root: previous.map(|(_, _, root)| root),
            media,
        })
    }

    pub(super) fn history(db: &Connection, id: Uuid, revision: u64) -> Result<Self, Failure> {
        let (document, root) =
            history::load(db, &id.to_string(), history::sql_revision(revision)?)?;
        let media = document_media(&typed_document(&document)?)?;
        Ok(Self {
            document,
            root,
            objects: None,
            reused_root: None,
            media,
        })
    }
}

pub(super) struct Store {
    connection: Connection,
    sessions: BTreeMap<Uuid, Session>,
    blobs: Arc<BlobStore>,
}

impl Store {
    pub(super) fn open(path: &Path, blobs: Arc<BlobStore>) -> Result<Self, Failure> {
        let mut connection = Connection::open(path)?;
        connection.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS server_auth (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 key BLOB NOT NULL
             );
             CREATE TABLE IF NOT EXISTS projects (
                 id TEXT PRIMARY KEY,
                 revision INTEGER NOT NULL,
                 name TEXT NOT NULL,
                 opened_at INTEGER
             );
             CREATE TABLE IF NOT EXISTS waveforms (
                 project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                 key TEXT NOT NULL,
                 bins BLOB NOT NULL,
                 PRIMARY KEY (project, key)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS operation_receipts (
                 project TEXT NOT NULL REFERENCES projects(id),
                 operation TEXT NOT NULL,
                 request BLOB NOT NULL,
                 revision INTEGER NOT NULL,
                 PRIMARY KEY (project, operation)
             );
             CREATE TABLE IF NOT EXISTS blobs (
                 digest TEXT PRIMARY KEY,
                 length INTEGER NOT NULL,
                 original_filename TEXT,
                 display_name TEXT NOT NULL,
                 metadata BLOB
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS project_media (
                 project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                 digest TEXT NOT NULL REFERENCES blobs(digest),
                 PRIMARY KEY (project, digest)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS media_by_digest ON project_media(digest);
             CREATE TABLE IF NOT EXISTS project_http_assets (
                 project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                 url TEXT NOT NULL,
                 digest TEXT,
                 lease TEXT,
                 expires_at INTEGER,
                 PRIMARY KEY (project, url)
             ) WITHOUT ROWID;",
        )?;
        if !connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('projects') WHERE name = 'opened_at')",
            [],
            |row| row.get::<_, bool>(0),
        )? {
            connection.execute("ALTER TABLE projects ADD COLUMN opened_at INTEGER", [])?;
        }
        if !connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('projects') WHERE name = 'name')",
            [],
            |row| row.get::<_, bool>(0),
        )? {
            let transaction = connection.transaction()?;
            transaction.execute(
                "ALTER TABLE projects ADD COLUMN name TEXT NOT NULL DEFAULT ''",
                [],
            )?;
            let names = {
                #[derive(Deserialize)]
                struct Name {
                    name: String,
                }

                let mut statement = transaction.prepare("SELECT id, document FROM projects")?;
                statement
                    .query_map([], |row| {
                        let document: Vec<u8> = row.get(1)?;
                        let name = if let Some(payload) = document.strip_prefix(LEGACY_HEADER) {
                            rmp_serde::from_slice::<Name>(payload).ok()
                        } else if document.starts_with(b"{") {
                            serde_json::from_slice::<Name>(&document).ok()
                        } else {
                            decode::<Name>(&document).ok()
                        };
                        Ok((
                            row.get::<_, String>(0)?,
                            name.map_or(String::new(), |name| name.name),
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?
            };
            for (id, name) in names {
                transaction.execute(
                    "UPDATE projects SET name = ?1 WHERE id = ?2",
                    params![name, id],
                )?;
            }
            transaction.commit()?;
        }
        history::migrate(&mut connection)?;
        Ok(Self {
            connection,
            sessions: BTreeMap::new(),
            blobs,
        })
    }

    pub(super) fn signing_key(&self) -> Result<ring::hmac::Key, Failure> {
        use ring::rand::{SecureRandom, SystemRandom};

        let mut key = [0; 32];
        SystemRandom::new()
            .fill(&mut key)
            .map_err(|_| Failure::Storage("could not generate a signing key".into()))?;
        self.connection.execute(
            "INSERT INTO server_auth (id, key) VALUES (1, ?1) ON CONFLICT DO NOTHING",
            [&key[..]],
        )?;
        Ok(self
            .connection
            .query_row("SELECT key FROM server_auth", [], |row| {
                let key: Vec<u8> = row.get(0)?;
                Ok(ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &key))
            })?)
    }

    pub(super) fn list(&self) -> Result<Vec<ProjectSummary>, Failure> {
        let mut statement = self
            .connection
            .prepare("SELECT id, name, opened_at FROM projects ORDER BY opened_at DESC, name COLLATE NOCASE, id")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get(2)?,
            ))
        })?;
        rows.map(|row| {
            let (id, name, opened_at) = row?;
            Ok(ProjectSummary {
                id: Uuid::parse_str(&id).map_err(|error| Failure::Storage(error.to_string()))?,
                name: if name.trim().is_empty() { id } else { name },
                opened_at,
            })
        })
        .collect()
    }

    pub(super) fn create(
        &mut self,
        id: Uuid,
        prepared: PreparedDocument,
    ) -> Result<ProjectVersion<Document>, Failure> {
        if !prepared.media.is_empty() {
            return Err(Failure::BadRequest(
                "upload media after creating the project".into(),
            ));
        }
        let key = id.to_string();
        let PreparedDocument {
            document,
            root,
            objects: Some(objects),
            ..
        } = prepared
        else {
            return Err(Failure::BadRequest("new projects need a document".into()));
        };
        let transaction = self.connection.transaction()?;
        let created = transaction.execute(
            "INSERT INTO projects (id, revision, name, opened_at) VALUES (?1, 0, ?2, unixepoch()) ON CONFLICT(id) DO NOTHING",
            params![key, project_name(&document)],
        )?;
        if created == 0 {
            transaction.rollback()?;
            return Err(Failure::Conflict(self.session(id)?.revision));
        }
        objects.write(&transaction, &key)?;
        history::record(&transaction, &key, 0, root, "Create project")?;
        transaction.commit()?;
        let session = Session::new(0, document, root);
        let version = session.version();
        self.sessions.insert(id, session);
        Ok(version)
    }

    pub(super) fn exists(&mut self, id: Uuid) -> Result<(), Failure> {
        self.session(id).map(|_| ())
    }

    pub(super) fn get(&mut self, id: Uuid) -> Result<ProjectVersion<Document>, Failure> {
        let version = self.document(id)?;
        self.record_access(id)?;
        Ok(version)
    }

    pub(super) fn document(&mut self, id: Uuid) -> Result<ProjectVersion<Document>, Failure> {
        Ok(self.session(id)?.version())
    }

    pub(super) fn publication_base(
        &mut self,
        id: Uuid,
    ) -> Result<(Arc<Document>, Digest), Failure> {
        let session = self.session(id)?;
        Ok((session.document.clone(), session.root))
    }

    fn record_access(&self, id: Uuid) -> Result<(), Failure> {
        self.connection.execute(
            "UPDATE projects SET opened_at = unixepoch() WHERE id = ?1",
            [id.to_string()],
        )?;
        Ok(())
    }

    pub(super) fn delete(&mut self, id: Uuid) -> Result<(), Failure> {
        let key = id.to_string();
        let transaction = self.connection.transaction()?;
        let unreferenced = {
            let mut query = transaction.prepare(
                "SELECT digest FROM project_media AS current WHERE project = ?1 AND NOT EXISTS (
                    SELECT 1 FROM project_media WHERE digest = current.digest AND project <> ?1
                )",
            )?;
            query
                .query_map([&key], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?
        };
        transaction.execute("DELETE FROM operation_receipts WHERE project = ?1", [&key])?;
        transaction.execute("DELETE FROM projects WHERE id = ?1", [&key])?;
        for digest in &unreferenced {
            transaction.execute("DELETE FROM blobs WHERE digest = ?1", [digest])?;
        }
        transaction.commit()?;
        self.sessions.remove(&id);
        for digest in unreferenced {
            if let Err(error) = self.blobs.remove_blob(&digest) {
                eprintln!("Could not remove unreferenced media {digest}: {error:?}");
            }
        }
        if let Err(error) = self.blobs.remove_uploads(id) {
            eprintln!("Could not remove uploads for deleted project {id}: {error:?}");
        }
        Ok(())
    }

    pub(super) fn waveform(&self, project: Uuid, key: &str) -> Result<Vec<u8>, Failure> {
        self.connection
            .query_row(
                "SELECT bins FROM waveforms WHERE project = ?1 AND key = ?2",
                params![project.to_string(), key],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(Failure::Missing)
    }

    pub(super) fn put_waveform(
        &mut self,
        project: Uuid,
        key: &str,
        bins: &[u8],
    ) -> Result<(), Failure> {
        self.exists(project)?;
        self.connection.execute(
            "INSERT INTO waveforms (project, key, bins) VALUES (?1, ?2, ?3)
             ON CONFLICT(project, key) DO UPDATE SET bins = excluded.bins
             WHERE length(waveforms.bins) != length(excluded.bins)",
            params![project.to_string(), key, bins],
        )?;
        Ok(())
    }

    pub(super) fn media(&self, project: Uuid, digest: &str) -> Result<rpc::Blob, Failure> {
        validate_digest(digest)?;
        self.connection.query_row(
            "SELECT blob.digest, blob.length, blob.original_filename, blob.display_name
             FROM project_media JOIN blobs AS blob USING (digest) WHERE project = ?1 AND digest = ?2",
            params![project.to_string(), digest],
            |row| blob_fields(row, 0),
        ).optional()?.ok_or(Failure::Missing)
    }

    pub(super) fn completed_upload(
        &self,
        project: Uuid,
        digest: &str,
    ) -> Result<Option<rpc::UploadReceipt>, Failure> {
        match self.media(project, digest) {
            Ok(blob) => Ok(Some(rpc::UploadReceipt {
                offset: blob.length,
                complete: true,
            })),
            Err(Failure::Missing) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) fn record_blob(
        &self,
        project: Uuid,
        digest: &str,
        length: u64,
        filename: Option<&str>,
    ) -> Result<(), Failure> {
        let display_name = filename
            .and_then(|name| Path::new(name).file_stem())
            .and_then(|name| name.to_str())
            .unwrap_or(digest);
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute(
            "INSERT INTO blobs (digest, length, original_filename, display_name) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(digest) DO NOTHING",
            params![digest, history::sql_revision(length)?, filename, display_name],
        )?;
        transaction.execute(
            "INSERT INTO project_media VALUES (?1, ?2) ON CONFLICT(project, digest) DO NOTHING",
            params![project.to_string(), digest],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub(super) fn blob_metadata(&self, digest: &str) -> Result<Option<Vec<u8>>, Failure> {
        Ok(self.connection.query_row(
            "SELECT metadata FROM blobs WHERE digest = ?1",
            [digest],
            |row| row.get(0),
        )?)
    }

    pub(super) fn record_blob_metadata(
        &self,
        digest: &str,
        metadata: &[u8],
    ) -> Result<(), Failure> {
        self.connection.execute(
            "UPDATE blobs SET metadata = ?2 WHERE digest = ?1 AND metadata IS NULL",
            params![digest, metadata],
        )?;
        Ok(())
    }

    pub(super) fn resolve_http_asset(
        &mut self,
        project: Uuid,
        url: String,
        lease: &str,
    ) -> Result<rpc::HttpAsset, Failure> {
        self.exists(project)?;
        if let Some(blob) = self.http_blob(project, &url)? {
            return Ok(rpc::HttpAsset {
                url,
                blob: Some(blob),
                lease: None,
            });
        }
        let lease = if lease.is_empty() {
            let lease = Uuid::new_v4().to_string();
            let acquired = self.connection.execute(
                "INSERT INTO project_http_assets (project, url, lease, expires_at)
                 VALUES (?1, ?2, ?3, unixepoch() + ?4)
                 ON CONFLICT(project, url) DO UPDATE SET lease = ?3, expires_at = unixepoch() + ?4
                 WHERE digest IS NULL AND expires_at <= unixepoch()",
                params![project.to_string(), url, lease, HTTP_CAPTURE_LEASE_SECONDS],
            )?;
            (acquired != 0).then_some(lease)
        } else {
            let renewed = self.connection.execute(
                "UPDATE project_http_assets SET expires_at = unixepoch() + ?4
                 WHERE project = ?1 AND url = ?2 AND lease = ?3 AND expires_at > unixepoch()",
                params![project.to_string(), url, lease, HTTP_CAPTURE_LEASE_SECONDS],
            )?;
            (renewed != 0).then(|| lease.to_owned())
        };
        Ok(rpc::HttpAsset {
            url,
            blob: None,
            lease,
        })
    }

    pub(super) fn finish_http_asset(
        &self,
        project: Uuid,
        url: String,
        lease: &str,
        digest: Option<&str>,
    ) -> Result<rpc::HttpAsset, Failure> {
        if let Some(blob) = self.http_blob(project, &url)? {
            return Ok(rpc::HttpAsset {
                url,
                blob: Some(blob),
                lease: None,
            });
        }
        let blob = if let Some(digest) = digest {
            let blob = self.media(project, digest)?;
            let updated = self.connection.execute(
                "UPDATE project_http_assets SET digest = ?4, lease = NULL, expires_at = NULL
                 WHERE project = ?1 AND url = ?2 AND lease = ?3 AND expires_at > unixepoch()",
                params![project.to_string(), url, lease, digest],
            )?;
            if updated == 0 {
                return Err(Failure::BadRequest("HTTP capture lease expired".into()));
            }
            Some(blob)
        } else {
            self.connection.execute(
                "DELETE FROM project_http_assets WHERE project = ?1 AND url = ?2 AND lease = ?3",
                params![project.to_string(), url, lease],
            )?;
            None
        };
        Ok(rpc::HttpAsset {
            url,
            blob,
            lease: None,
        })
    }

    pub(super) fn http_assets(&mut self, project: Uuid) -> Result<Vec<rpc::HttpAsset>, Failure> {
        self.exists(project)?;
        let mut query = self.connection.prepare(
            "SELECT asset.url, blob.digest, blob.length, blob.original_filename, blob.display_name
             FROM project_http_assets AS asset JOIN blobs AS blob USING (digest)
             WHERE asset.project = ?1",
        )?;
        let rows = query.query_map([project.to_string()], |row| {
            Ok(rpc::HttpAsset {
                url: row.get(0)?,
                blob: Some(blob_fields(row, 1)?),
                lease: None,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn http_blob(&self, project: Uuid, url: &str) -> Result<Option<rpc::Blob>, Failure> {
        let digest: Option<String> = self.connection.query_row(
            "SELECT digest FROM project_http_assets WHERE project = ?1 AND url = ?2 AND digest IS NOT NULL",
            params![project.to_string(), url],
            |row| row.get(0),
        ).optional()?;
        digest
            .map(|digest| self.media(project, &digest))
            .transpose()
    }

    pub(super) fn sync(
        &mut self,
        id: Uuid,
        revision: u64,
        presence: impl IntoIterator<Item = Presence>,
    ) -> Result<SyncResponse<Document, Presence>, Failure> {
        let session = self.session(id)?;
        let joined = session.update_presence(presence)?;
        let response = SyncResponse {
            version: (revision != session.revision).then(|| session.version()),
            participants: session
                .participants
                .values()
                .map(|(_, presence)| presence.clone())
                .collect(),
            server_version: None,
            mesh_devices: Vec::new(),
            active_live_sessions: Vec::new(),
            live_recordings: Vec::new(),
            live_playback: session.live_playback(),
        };
        if joined {
            self.record_access(id)?;
        }
        Ok(response)
    }

    fn operation(&self, id: Uuid, operation: Uuid) -> Result<Option<(u64, Vec<u8>)>, Failure> {
        let row = self.connection.query_row(
            "SELECT revision, request FROM operation_receipts WHERE project = ?1 AND operation = ?2",
            params![id.to_string(), operation.to_string()],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?)),
        ).optional()?;
        row.map(|(revision, digest)| Ok((from_disk_revision(revision)?, digest)))
            .transpose()
    }

    pub(super) fn receipt(&self, id: Uuid, operation: Uuid) -> Result<Option<u64>, Failure> {
        Ok(self.operation(id, operation)?.map(|(revision, _)| revision))
    }

    pub(super) fn publish(
        &mut self,
        id: Uuid,
        request: PublishRequest<PreparedDocument>,
    ) -> Result<u64, Failure> {
        if !valid_digest(&request.operation_digest) {
            return Err(Failure::BadRequest("invalid operation digest".into()));
        }
        if let Some((revision, recorded)) = self.operation(id, request.operation_id)? {
            // Older databases stored the legacy command JSON in this column.
            if !recorded.starts_with(b"{") && recorded != request.operation_digest.as_bytes() {
                return Err(Failure::BadRequest(
                    "operation ID was used for a different edit".into(),
                ));
            }
            return Ok(revision);
        }
        self.session(id)?;
        let session = self.sessions.get(&id).expect("session was opened");
        let current_revision = session.revision;
        if request.base_revision != current_revision
            || request
                .project
                .reused_root
                .is_some_and(|root| root != session.root)
        {
            return Err(Failure::Conflict(current_revision));
        }
        let media = request.media.iter().chain(request.project.media.iter());
        for digest in media {
            match self.media(id, digest) {
                Ok(blob) if self.blobs.has_blob(digest, blob.length)? => {}
                Ok(_) | Err(Failure::Missing) => {
                    return Err(Failure::BadRequest(format!(
                        "shared project media {digest} has not finished uploading"
                    )));
                }
                Err(error) => return Err(error),
            }
        }
        let PreparedDocument {
            document,
            root,
            objects,
            ..
        } = request.project;
        let key = id.to_string();
        let operation = request.operation_id.to_string();
        let previous_revision = i64::try_from(current_revision)
            .map_err(|_| Failure::Storage("project revision exhausted".into()))?;
        let transaction = self.connection.transaction()?;
        let revision = if root == session.root {
            previous_revision
        } else {
            previous_revision
                .checked_add(1)
                .ok_or_else(|| Failure::Storage("project revision exhausted".into()))?
        };
        let changed = transaction.execute(
            "UPDATE projects SET revision = ?1, name = ?2 WHERE id = ?3 AND revision = ?4",
            params![revision, project_name(&document), key, previous_revision],
        )?;
        if changed != 1 {
            transaction.rollback()?;
            self.sessions.remove(&id);
            return Err(Failure::Conflict(self.session(id)?.revision));
        }
        if revision != previous_revision {
            if let Some(objects) = objects {
                objects.write(&transaction, &key)?;
            }
            history::record(&transaction, &key, revision, root, &request.label)?;
        }
        transaction.execute(
            "INSERT INTO operation_receipts VALUES (?1, ?2, ?3, ?4)",
            params![
                key,
                operation,
                request.operation_digest.as_bytes(),
                revision
            ],
        )?;
        transaction.commit()?;
        let revision = from_disk_revision(revision)?;
        if revision != current_revision {
            let session = self.sessions.get_mut(&id).expect("session was opened");
            session.document = Arc::new(document);
            session.root = root;
            session.revision = revision;
        }
        Ok(revision)
    }

    pub(super) fn name_revision(
        &self,
        id: Uuid,
        revision: u64,
        name: &str,
    ) -> Result<shrimply_rpc::project::RevisionInfo, Failure> {
        history::name(&self.connection, &id.to_string(), revision, name)
    }

    fn session(&mut self, id: Uuid) -> Result<&mut Session, Failure> {
        use std::collections::btree_map::Entry;
        match self.sessions.entry(id) {
            Entry::Occupied(entry) => Ok(entry.into_mut()),
            Entry::Vacant(entry) => {
                let revision = self
                    .connection
                    .query_row(
                        "SELECT revision FROM projects WHERE id = ?1",
                        [id.to_string()],
                        |row| row.get::<_, i64>(0),
                    )
                    .optional()?
                    .ok_or(Failure::Missing)?;
                let (project, root) = history::load(&self.connection, &id.to_string(), revision)?;
                Ok(entry.insert(Session::new(from_disk_revision(revision)?, project, root)))
            }
        }
    }
}

fn blob_fields(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<rpc::Blob> {
    let length: i64 = row.get(first + 1)?;
    Ok(rpc::Blob {
        digest: row.get(first)?,
        length: u64::try_from(length)
            .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(first + 1, length))?,
        original_filename: row.get(first + 2)?,
        display_name: row.get(first + 3)?,
    })
}

fn document_media(project: &Project) -> Result<BTreeSet<String>, Failure> {
    if !project.captured_http_assets.is_empty() {
        return Err(Failure::BadRequest(
            "Shared projects resolve HTTP assets through the project server".into(),
        ));
    }
    project
        .assets()
        .into_iter()
        .map(|asset| {
            blob_digest(asset.path()).map(str::to_owned).ok_or_else(|| {
                Failure::BadRequest(format!(
                    "shared media {} needs an uploaded blob",
                    asset.path().display()
                ))
            })
        })
        .collect()
}

fn typed_document(document: &Document) -> Result<Project, Failure> {
    if let Some(legacy) = document.get(LEGACY_CHECKPOINT_FIELD) {
        let Value::String(legacy) = legacy else {
            return Err(Failure::BadRequest("invalid legacy checkpoint".into()));
        };
        let bytes = STANDARD
            .decode(legacy)
            .map_err(|error| Failure::BadRequest(error.to_string()))?;
        return decode_shrimp(&bytes).map_err(Failure::BadRequest);
    }
    let fields = serde::de::value::MapDeserializer::<_, serde_value::DeserializerError>::new(
        document.clone().into_iter(),
    );
    Project::deserialize(fields).map_err(|error| Failure::BadRequest(error.to_string()))
}

fn read_document(payload: &[u8]) -> Result<Document, Failure> {
    let project: Document =
        decode(payload).map_err(|error| Failure::BadRequest(error.to_string()))?;
    if project.contains_key(LEGACY_CHECKPOINT_FIELD) {
        return Err(Failure::BadRequest(
            "project document contains a reserved checkpoint field".into(),
        ));
    }
    Ok(project)
}

pub(super) fn decode_document(bytes: &[u8]) -> Result<Document, Failure> {
    if bytes.starts_with(LEGACY_HEADER) {
        return Ok(BTreeMap::from([(
            LEGACY_CHECKPOINT_FIELD.to_owned(),
            Value::String(STANDARD.encode(bytes)),
        )]));
    }
    if bytes.starts_with(b"{") {
        let legacy: BTreeMap<String, serde_json::Value> =
            serde_json::from_slice(bytes).map_err(|error| Failure::Storage(error.to_string()))?;
        return legacy
            .into_iter()
            .map(|(key, value)| legacy_value(value).map(|value| (key, value)))
            .collect();
    }
    decode(bytes).map_err(|error| Failure::Storage(error.to_string()))
}

fn legacy_value(value: serde_json::Value) -> Result<Value, Failure> {
    use serde_json::Value as Legacy;

    Ok(match value {
        Legacy::Number(number) => {
            if let Some(value) = number.as_i64() {
                Value::I64(value)
            } else if let Some(value) = number.as_u64() {
                Value::U64(value)
            } else if let Some(value) = number
                .as_f64()
                .filter(|value| serde_json::Number::from_f64(*value).as_ref() == Some(&number))
            {
                Value::F64(value)
            } else {
                serde_value::to_value(number)
                    .map_err(|error| Failure::Storage(error.to_string()))?
            }
        }
        Legacy::Array(items) => Value::Seq(
            items
                .into_iter()
                .map(legacy_value)
                .collect::<Result<_, _>>()?,
        ),
        Legacy::Object(fields) => Value::Map(
            fields
                .into_iter()
                .map(|(key, value)| legacy_value(value).map(|value| (Value::String(key), value)))
                .collect::<Result<_, _>>()?,
        ),
        Legacy::String(text) => Value::String(text),
        Legacy::Bool(value) => Value::Bool(value),
        Legacy::Null => Value::Unit,
    })
}

fn project_name(project: &Document) -> &str {
    match project.get("name") {
        Some(Value::String(name)) => name,
        _ => "",
    }
}

fn from_disk_revision(value: i64) -> Result<u64, Failure> {
    u64::try_from(value).map_err(|_| Failure::Storage("invalid stored project revision".into()))
}
