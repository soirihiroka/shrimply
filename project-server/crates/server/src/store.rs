use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt::Display,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::lineage::{self, Publication};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_value::Value;
use shrimply_project_document::project::{
    Project, ProjectChanges, decode_shared_document, decode_shrimp,
};
use shrimply_project_protocol::ProjectTarget;
use shrimply_project_protocol::{
    LEGACY_CHECKPOINT_FIELD, LivePlaybackClaim, LivePlaybackOwner, ProjectSummary, ProjectVersion,
    PublishRequest, SyncResponse, blob_digest, valid_digest,
};
use shrimply_rpc::{db, decode, project as rpc};
use turso::{Connection, Database, IntoParams, Row};
use uuid::Uuid;

use crate::{
    history::{self, Digest, Objects, Reader},
    media::{BlobStore, validate_digest},
};

const LEGACY_HEADER: &[u8] = b"SHRIMP\0\x01\x07\0\0\0";
const PRESENCE_TTL: Duration = Duration::from_secs(5);
const HTTP_CAPTURE_LEASE_SECONDS: i64 = 90;
pub(super) const DB_BUSY_TIMEOUT: Duration = db::DEFAULT_BUSY_TIMEOUT;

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

#[derive(Debug)]
pub(super) enum Failure {
    BadRequest(String),
    Conflict(u64),
    Storage(String),
    Missing,
}

impl Failure {
    pub(super) fn storage(error: impl Display) -> Self {
        Self::Storage(error.to_string())
    }

    pub(super) fn bad_request(error: impl Display) -> Self {
        Self::BadRequest(error.to_string())
    }
}

impl From<turso::Error> for Failure {
    fn from(error: turso::Error) -> Self {
        Self::storage(error)
    }
}

pub(super) async fn write_tx<T>(
    conn: &mut Connection,
    f: impl AsyncFnOnce(&Connection) -> Result<T, Failure>,
) -> Result<T, Failure> {
    db::write_tx(conn, Failure::from, f).await
}

pub(super) async fn query_optional(
    conn: &Connection,
    sql: &str,
    params: impl IntoParams,
) -> Result<Option<Row>, Failure> {
    Ok(db::query_optional(conn, sql, params).await?)
}

pub(super) async fn query_one(
    db: &Connection,
    sql: &str,
    params: impl IntoParams,
) -> Result<Row, Failure> {
    query_optional(db, sql, params)
        .await?
        .ok_or_else(|| Failure::storage(turso::Error::QueryReturnedNoRows))
}

pub(super) async fn has_project_column(db: &Connection, column: &str) -> Result<bool, Failure> {
    Ok(query_one(
        db,
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('projects') WHERE name = ?1)",
        [column],
    )
    .await?
    .get(0)?)
}

const PATCH_CACHE_BYTES: usize = 1024 * 1024;
const PATCH_CACHE_ENTRIES: usize = 64;
struct Session {
    branch_name: Option<String>,
    accessed: Instant,
    target: ProjectTarget,
    patches: VecDeque<(u64, u64, Arc<Vec<u8>>)>,
    verified_media: BTreeSet<String>,
    revision: u64,
    document: Arc<Document>,
    root: Digest,
    participants: BTreeMap<Uuid, (Instant, Presence)>,
}

impl Session {
    fn new(
        target: ProjectTarget,
        branch_name: Option<String>,
        revision: u64,
        project: Document,
        root: Digest,
    ) -> Self {
        Self {
            target,
            branch_name,
            accessed: Instant::now(),
            patches: VecDeque::new(),
            verified_media: BTreeSet::new(),
            revision,
            document: Arc::new(project),
            root,
            participants: BTreeMap::new(),
        }
    }

    fn append_patch(&mut self, revision: u64, patch: Option<Vec<u8>>) {
        if let Some(bytes) = patch.filter(|p| p.len() <= PATCH_CACHE_BYTES) {
            self.patches
                .push_back((self.revision, revision, Arc::new(bytes)));
            let mut size = self.patches.iter().map(|p| p.2.len()).sum::<usize>();
            while self.patches.len() > PATCH_CACHE_ENTRIES || size > PATCH_CACHE_BYTES {
                size -= self.patches.pop_front().unwrap().2.len();
            }
        } else {
            self.patches.clear();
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
            if !["playing", "scrubbing"]
                .into_iter()
                .any(|k| presence.state.get(k) == Some(&Value::Bool(true)))
            {
                presence.playing_live.clear();
            }
            let previous = self.participants.get(&presence.id).map(|(_, p)| p);
            for claim in &mut presence.playing_live {
                claim.started = previous
                    .and_then(|prev| {
                        prev.playing_live.iter().find(|p| {
                            p.clip.item_id == claim.clip.item_id
                                && p.clip.sequence_path == claim.clip.sequence_path
                        })
                    })
                    .map_or(now, |p| p.started);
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
        for (&participant, (_, presence)) in &self.participants {
            for claim in &presence.playing_live {
                let candidate = (claim.started, participant, &claim.clip);
                let owner = owners.entry(claim.clip.item_id).or_insert(candidate);
                if claim.started < owner.0 {
                    *owner = candidate;
                }
            }
        }
        owners
            .into_values()
            .map(|(_, participant, clip)| LivePlaybackOwner {
                participant,
                clip: clip.clone(),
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
    patch: Option<Vec<u8>>,
}

impl PreparedDocument {
    pub(super) async fn parse(
        payload: &[u8],
        previous: Option<(Reader<'_>, &Document, Digest)>,
    ) -> Result<Self, Failure> {
        let document: Document = decode(payload).map_err(Failure::bad_request)?;
        if document.contains_key(LEGACY_CHECKPOINT_FIELD) {
            return Err(Failure::BadRequest(
                "project document contains a reserved checkpoint field".into(),
            ));
        }
        let typed: Project = decode(payload).map_err(Failure::bad_request)?;
        typed.validate_text_files().map_err(Failure::BadRequest)?;
        typed.validate_asset_files().map_err(Failure::BadRequest)?;
        typed.validate_shared().map_err(Failure::BadRequest)?;
        let media = document_media(&typed)?;
        let (root, objects) = Objects::pack(&document, previous).await?;
        Ok(Self {
            document,
            root,
            objects: Some(objects),
            reused_root: previous.map(|(_, _, root)| root),
            media,
            patch: None,
        })
    }

    pub(super) async fn changes(
        patch: &[u8],
        previous: (Reader<'_>, &Document, Digest),
    ) -> Result<Self, Failure> {
        let changes: ProjectChanges =
            serde_json::from_slice(patch).map_err(Failure::bad_request)?;
        if changes.is_empty() {
            return Err(Failure::bad_request("empty project change set"));
        }
        let mut candidate = changes
            .apply(&typed_document(previous.1)?)
            .map_err(Failure::bad_request)?;
        candidate.clear_view_state();
        candidate.validate_shared().map_err(Failure::BadRequest)?;
        let media = document_media(&candidate)?;
        let bytes = shrimply_rpc::encode(&candidate).map_err(Failure::bad_request)?;
        if bytes.len() > shrimply_project_protocol::grpc::MAX_DOCUMENT_BYTES {
            return Err(Failure::bad_request("project exceeds document size limit"));
        }
        let document = decode(&bytes).map_err(Failure::bad_request)?;
        let (root, objects) = Objects::pack(&document, Some(previous)).await?;
        Ok(Self {
            document,
            root,
            objects: Some(objects),
            reused_root: Some(previous.2),
            media,
            patch: Some(patch.to_vec()),
        })
    }

    pub(super) async fn history(db: &Connection, id: Uuid, revision: u64) -> Result<Self, Failure> {
        let (document, root) =
            history::load(db, &id.to_string(), history::sql_revision(revision)?).await?;
        let media = document_media(&typed_document(&document)?)?;
        Ok(Self {
            document,
            root,
            objects: None,
            reused_root: None,
            media,
            patch: None,
        })
    }
}

pub(super) struct Store {
    connection: Connection,
    sessions: BTreeMap<Uuid, Session>,
    blobs: Arc<BlobStore>,
}

impl Store {
    pub(super) async fn open(
        path: &Path,
        blobs: Arc<BlobStore>,
    ) -> Result<(Database, Self), Failure> {
        let database = db::open_database(path).await.map_err(Failure::Storage)?;
        let mut connection = database.connect()?;
        connection.busy_timeout(DB_BUSY_TIMEOUT)?;
        connection.pragma_update("journal_mode", "WAL").await?;
        connection.pragma_update("foreign_keys", "ON").await?;
        if let Some(table) = db::without_rowid_table(&connection).await? {
            return Err(Failure::Storage(format!(
                "legacy WITHOUT ROWID table '{table}' must be migrated to a rowid table before opening with Turso"
            )));
        }
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS server_auth (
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
                 );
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
                 );
                 CREATE TABLE IF NOT EXISTS project_media (
                     project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                     digest TEXT NOT NULL REFERENCES blobs(digest),
                     PRIMARY KEY (project, digest)
                 );
                 CREATE INDEX IF NOT EXISTS media_by_digest ON project_media(digest);
                 CREATE TABLE IF NOT EXISTS project_http_assets (
                     project TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                     url TEXT NOT NULL,
                     digest TEXT,
                     lease TEXT,
                     expires_at INTEGER,
                     PRIMARY KEY (project, url)
                 );",
            )
            .await?;
        if !has_project_column(&connection, "opened_at").await? {
            connection
                .execute("ALTER TABLE projects ADD COLUMN opened_at INTEGER", ())
                .await?;
        }
        if !has_project_column(&connection, "name").await? {
            write_tx(&mut connection, async |tx| {
                tx.execute(
                    "ALTER TABLE projects ADD COLUMN name TEXT NOT NULL DEFAULT ''",
                    (),
                )
                .await?;
                let names = {
                    #[derive(Deserialize)]
                    struct Name {
                        name: String,
                    }
                    let mut rows = tx.query("SELECT id, document FROM projects", ()).await?;
                    let mut names = Vec::new();
                    while let Some(row) = rows.next().await? {
                        let doc: Vec<u8> = row.get(1)?;
                        let name = if let Some(payload) = doc.strip_prefix(LEGACY_HEADER) {
                            rmp_serde::from_slice::<Name>(payload).ok()
                        } else if doc.starts_with(b"{") {
                            serde_json::from_slice::<Name>(&doc).ok()
                        } else {
                            decode::<Name>(&doc).ok()
                        };
                        names.push((
                            row.get::<String>(0)?,
                            name.map_or(String::new(), |n| n.name),
                        ));
                    }
                    names
                };
                for (id, name) in names {
                    tx.execute(
                        "UPDATE projects SET name = ?1 WHERE id = ?2",
                        (name.as_str(), id.as_str()),
                    )
                    .await?;
                }
                Ok(())
            })
            .await?;
        }
        if !query_one(&connection,"SELECT EXISTS(SELECT 1 FROM pragma_table_info('operation_receipts') WHERE name='branch')",()).await?.get::<bool>(0)? {
            connection.execute("ALTER TABLE operation_receipts ADD COLUMN branch TEXT",()).await?;
        }
        history::migrate(&mut connection).await?;
        Ok((
            database,
            Self {
                connection,
                sessions: BTreeMap::new(),
                blobs,
            },
        ))
    }

    pub(super) async fn signing_key(&self) -> Result<ring::hmac::Key, Failure> {
        use ring::rand::{SecureRandom, SystemRandom};
        let mut key = [0; 32];
        SystemRandom::new()
            .fill(&mut key)
            .map_err(|_| Failure::Storage("could not generate a signing key".into()))?;
        self.connection
            .execute(
                "INSERT INTO server_auth (id, key) VALUES (1, ?1) ON CONFLICT DO NOTHING",
                [&key[..]],
            )
            .await?;
        let key: Vec<u8> = query_one(&self.connection, "SELECT key FROM server_auth", ())
            .await?
            .get(0)?;
        Ok(ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &key))
    }

    pub(super) async fn list(&self) -> Result<Vec<ProjectSummary>, Failure> {
        let mut rows = self
            .connection
            .query(
                "SELECT p.id, coalesce(b.project_name,p.name), p.opened_at,b.id,b.fork FROM projects p JOIN project_branches b ON p.default_branch=b.id ORDER BY p.opened_at DESC, 2 COLLATE NOCASE, p.id",
                (),
            )
            .await?;
        let mut projects = Vec::new();
        while let Some(row) = rows.next().await? {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let opened_at: Option<i64> = row.get(2)?;
            projects.push(ProjectSummary {
                branch_id: Uuid::parse_str(&row.get::<String>(3)?).map_err(Failure::storage)?,
                fork: row.get(4)?,
                id: Uuid::parse_str(&id).map_err(Failure::storage)?,
                name: if name.trim().is_empty() { id } else { name },
                opened_at,
            });
        }
        Ok(projects)
    }

    pub(super) async fn create(
        &mut self,
        id: Uuid,
        prepared: PreparedDocument,
    ) -> Result<ProjectVersion<Document>, Failure> {
        if !prepared.media.is_empty() {
            return Err(Failure::BadRequest(
                "upload media after creating the project".into(),
            ));
        }
        let PreparedDocument {
            document,
            root,
            objects: Some(objects),
            ..
        } = prepared
        else {
            return Err(Failure::BadRequest("new projects need a document".into()));
        };
        let key = id.to_string();
        let name = project_name(&document);
        let created = write_tx(&mut self.connection, async |tx| {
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
            history::record(tx, &key, &key, history::Record {
                revision: 0, parent: None, depth: 1, root, label: "Create project",
            }).await?;
            Ok(true)
        })
        .await?;
        if !created {
            return Err(Failure::Conflict(self.session(id.into()).await?.revision));
        }
        let session = Session::new(id.into(), Some("Main".into()), 0, document, root);
        let version = session.version();
        self.sessions.insert(id, session);
        Ok(version)
    }

    pub(super) async fn exists(&self, id: Uuid) -> Result<(), Failure> {
        if self
            .sessions
            .get(&id)
            .is_some_and(|s| s.target.project_id == id)
        {
            return Ok(());
        }
        query_optional(
            &self.connection,
            "SELECT 1 FROM projects WHERE id=?1",
            [id.to_string()],
        )
        .await?
        .ok_or(Failure::Missing)?;
        Ok(())
    }

    pub(super) async fn live_exists(&self, id: Uuid) -> Result<(), Failure> {
        if self.sessions.contains_key(&id) {
            return Ok(());
        }
        query_optional(
            &self.connection,
            "SELECT 1 FROM project_branches WHERE id=?1",
            [id.to_string()],
        )
        .await?
        .ok_or(Failure::Missing)?;
        Ok(())
    }

    pub(super) async fn get(
        &mut self,
        target: ProjectTarget,
    ) -> Result<ProjectVersion<Document>, Failure> {
        let version = self.session(target).await?.version();
        self.record_access(target.project_id).await?;
        Ok(version)
    }

    pub(super) async fn publication_base(
        &mut self,
        target: ProjectTarget,
        base: u64,
    ) -> Result<(Arc<Document>, Digest), Failure> {
        let session = self.session(target).await?;
        if session.revision != base {
            return Err(Failure::Conflict(session.revision));
        }
        Ok((session.document.clone(), session.root))
    }

    async fn record_access(&self, id: Uuid) -> Result<(), Failure> {
        self.connection
            .execute(
                "UPDATE projects SET opened_at = unixepoch() WHERE id = ?1",
                [id.to_string()],
            )
            .await?;
        Ok(())
    }

    pub(super) async fn delete(&mut self, id: Uuid) -> Result<(Vec<String>, Vec<Uuid>), Failure> {
        let mut branches = history::branches(&self.connection, &id.to_string())
            .await?
            .branches
            .into_iter()
            .map(|b| Uuid::parse_str(&b.id).map_err(Failure::storage))
            .collect::<Result<Vec<_>, _>>()?;
        branches.extend(
            self.sessions
                .values()
                .filter(|s| s.target.project_id == id && s.branch_name.is_none())
                .map(|s| s.target.branch_id),
        );
        let key = id.to_string();
        let unreferenced = write_tx(&mut self.connection, async |tx| {
            let unreferenced = {
                let mut rows = tx
                    .query(
                        "SELECT digest FROM project_media AS current WHERE project = ?1 AND NOT EXISTS (
                            SELECT 1 FROM project_media WHERE digest = current.digest AND project <> ?1
                        )",
                        [key.as_str()],
                    )
                    .await?;
                let mut digests = Vec::new();
                while let Some(row) = rows.next().await? {
                    digests.push(row.get::<String>(0)?);
                }
                digests
            };
            tx.execute(
                "DELETE FROM operation_receipts WHERE project = ?1",
                [key.as_str()],
            )
            .await?;
            tx.execute("DELETE FROM projects WHERE id = ?1", [key.as_str()])
                .await?;
            for digest in &unreferenced {
                tx.execute("DELETE FROM blobs WHERE digest = ?1", [digest.as_str()])
                    .await?;
            }
            Ok(unreferenced)
        })
        .await?;
        self.sessions
            .retain(|_, session| session.target.project_id != id);
        Ok((unreferenced, branches))
    }

    pub(super) async fn waveform(&self, project: Uuid, key: &str) -> Result<Vec<u8>, Failure> {
        Ok(query_optional(
            &self.connection,
            "SELECT bins FROM waveforms WHERE project = ?1 AND key = ?2",
            (project.to_string(), key),
        )
        .await?
        .ok_or(Failure::Missing)?
        .get(0)?)
    }

    pub(super) async fn put_waveform(
        &mut self,
        project: Uuid,
        key: &str,
        bins: &[u8],
    ) -> Result<(), Failure> {
        self.exists(project).await?;
        self.connection
            .execute(
                "INSERT INTO waveforms (project, key, bins) VALUES (?1, ?2, ?3)
                 ON CONFLICT(project, key) DO UPDATE SET bins = excluded.bins
                 WHERE length(waveforms.bins) != length(excluded.bins)",
                (project.to_string(), key, bins),
            )
            .await?;
        Ok(())
    }

    pub(super) async fn media(&self, project: Uuid, digest: &str) -> Result<rpc::Blob, Failure> {
        validate_digest(digest)?;
        let row = query_optional(
            &self.connection,
            "SELECT blob.digest, blob.length, blob.original_filename, blob.display_name
             FROM project_media JOIN blobs AS blob USING (digest) WHERE project = ?1 AND digest = ?2",
            (project.to_string(), digest),
        )
        .await?
        .ok_or(Failure::Missing)?;
        blob_fields(&row, 0)
    }

    pub(super) async fn completed_upload(
        &self,
        project: Uuid,
        digest: &str,
    ) -> Result<Option<rpc::UploadReceipt>, Failure> {
        match self.media(project, digest).await {
            Ok(blob) => Ok(Some(rpc::UploadReceipt {
                offset: blob.length,
                complete: true,
            })),
            Err(Failure::Missing) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) async fn record_blob(
        &mut self,
        project: Uuid,
        digest: &str,
        length: u64,
        filename: Option<&str>,
    ) -> Result<(), Failure> {
        let display_name = filename
            .and_then(|n| Path::new(n).file_stem()?.to_str())
            .unwrap_or(digest);
        let length = i64::try_from(length)
            .map_err(|_| Failure::BadRequest("invalid media length".into()))?;
        let project = project.to_string();
        write_tx(&mut self.connection, async |tx| {
            tx.execute(
                "INSERT INTO blobs (digest, length, original_filename, display_name) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(digest) DO NOTHING",
                (digest, length, filename, display_name),
            )
            .await?;
            tx.execute(
                "INSERT INTO project_media VALUES (?1, ?2) ON CONFLICT(project, digest) DO NOTHING",
                (project.as_str(), digest),
            )
            .await?;
            Ok(())
        })
        .await
    }

    pub(super) async fn blob_metadata(&self, digest: &str) -> Result<Option<Vec<u8>>, Failure> {
        Ok(query_one(
            &self.connection,
            "SELECT metadata FROM blobs WHERE digest = ?1",
            [digest],
        )
        .await?
        .get(0)?)
    }

    pub(super) async fn record_blob_metadata(
        &self,
        digest: &str,
        metadata: &[u8],
    ) -> Result<(), Failure> {
        self.connection
            .execute(
                "UPDATE blobs SET metadata = ?2 WHERE digest = ?1 AND metadata IS NULL",
                (digest, metadata),
            )
            .await?;
        Ok(())
    }

    pub(super) async fn resolve_http_asset(
        &mut self,
        project: Uuid,
        url: String,
        lease: &str,
    ) -> Result<rpc::HttpAsset, Failure> {
        self.exists(project).await?;
        if let Some(blob) = self.http_blob(project, &url).await? {
            return Ok(rpc::HttpAsset {
                url,
                blob: Some(blob),
                lease: None,
            });
        }
        let lease = if lease.is_empty() {
            let lease = Uuid::new_v4().to_string();
            let acquired = self
                .connection
                .execute(
                    "INSERT INTO project_http_assets (project, url, lease, expires_at)
                     VALUES (?1, ?2, ?3, unixepoch() + ?4)
                     ON CONFLICT(project, url) DO UPDATE SET lease = ?3, expires_at = unixepoch() + ?4
                     WHERE digest IS NULL AND expires_at <= unixepoch()",
                    (
                        project.to_string(),
                        url.as_str(),
                        lease.as_str(),
                        HTTP_CAPTURE_LEASE_SECONDS,
                    ),
                )
                .await?;
            (acquired != 0).then_some(lease)
        } else {
            let renewed = self
                .connection
                .execute(
                    "UPDATE project_http_assets SET expires_at = unixepoch() + ?4
                     WHERE project = ?1 AND url = ?2 AND lease = ?3 AND expires_at > unixepoch()",
                    (
                        project.to_string(),
                        url.as_str(),
                        lease,
                        HTTP_CAPTURE_LEASE_SECONDS,
                    ),
                )
                .await?;
            (renewed != 0).then(|| lease.to_owned())
        };
        Ok(rpc::HttpAsset {
            url,
            blob: None,
            lease,
        })
    }

    pub(super) async fn finish_http_asset(
        &self,
        project: Uuid,
        url: String,
        lease: &str,
        digest: Option<&str>,
    ) -> Result<rpc::HttpAsset, Failure> {
        let blob = if let Some(blob) = self.http_blob(project, &url).await? {
            Some(blob)
        } else if let Some(digest) = digest {
            let blob = self.media(project, digest).await?;
            let updated = self
                .connection
                .execute(
                    "UPDATE project_http_assets SET digest = ?4, lease = NULL, expires_at = NULL
                     WHERE project = ?1 AND url = ?2 AND lease = ?3 AND expires_at > unixepoch()",
                    (project.to_string(), url.as_str(), lease, digest),
                )
                .await?;
            if updated == 0 {
                return Err(Failure::BadRequest("HTTP capture lease expired".into()));
            }
            Some(blob)
        } else {
            self.connection
                .execute(
                    "DELETE FROM project_http_assets WHERE project = ?1 AND url = ?2 AND lease = ?3",
                    (project.to_string(), url.as_str(), lease),
                )
                .await?;
            None
        };
        Ok(rpc::HttpAsset {
            url,
            blob,
            lease: None,
        })
    }

    pub(super) async fn http_assets(
        &mut self,
        project: Uuid,
    ) -> Result<Vec<rpc::HttpAsset>, Failure> {
        self.exists(project).await?;
        let mut rows = self
            .connection
            .query(
                "SELECT asset.url, blob.digest, blob.length, blob.original_filename, blob.display_name
                 FROM project_http_assets AS asset JOIN blobs AS blob USING (digest) WHERE asset.project = ?1",
                [project.to_string()],
            )
            .await?;
        let mut assets = Vec::new();
        while let Some(row) = rows.next().await? {
            assets.push(rpc::HttpAsset {
                url: row.get(0)?,
                blob: Some(blob_fields(&row, 1)?),
                lease: None,
            });
        }
        Ok(assets)
    }

    async fn http_blob(&self, project: Uuid, url: &str) -> Result<Option<rpc::Blob>, Failure> {
        let digest = query_optional(
            &self.connection,
            "SELECT digest FROM project_http_assets WHERE project = ?1 AND url = ?2 AND digest IS NOT NULL",
            (project.to_string(), url),
        )
        .await?
        .map(|row| row.get::<String>(0))
        .transpose()?;
        match digest {
            Some(digest) => Ok(Some(self.media(project, &digest).await?)),
            None => Ok(None),
        }
    }

    pub(super) async fn sync(
        &mut self,
        target: ProjectTarget,
        revision: u64,
        incremental: bool,
        presence: impl IntoIterator<Item = Presence>,
    ) -> Result<SyncResponse<Document, Presence>, Failure> {
        let session = self.session(target).await?;
        let joined = session.update_presence(presence)?;
        let patches: Vec<_> = if incremental {
            session
                .patches
                .iter()
                .skip_while(|p| p.0 != revision)
                .map(|(_, rev, bytes)| (*rev, bytes.clone()))
                .collect()
        } else {
            Vec::new()
        };
        let response = SyncResponse {
            branch_name: session.branch_name.clone(),
            version: (revision != session.revision && patches.is_empty())
                .then(|| session.version()),
            patches,
            participants: session
                .participants
                .values()
                .map(|(_, p)| p.clone())
                .collect(),
            server_version: None,
            mesh_devices: Vec::new(),
            active_live_sessions: Vec::new(),
            live_recordings: Vec::new(),
            live_playback: session.live_playback(),
        };
        if joined {
            self.record_access(target.project_id).await?;
        }
        Ok(response)
    }

    pub(super) async fn receipt(
        &self,
        target: ProjectTarget,
        operation: Uuid,
        digest: Option<&str>,
    ) -> Result<Option<u64>, Failure> {
        let Some(row) = query_optional(
            &self.connection,
            "SELECT revision, request, coalesce(branch, project)
             FROM operation_receipts WHERE project=?1 AND operation=?2",
            (target.project_id.to_string(), operation.to_string()),
        )
        .await?
        else {
            return Ok(None);
        };
        let saved: Vec<u8> = row.get(1)?;
        if row.get::<String>(2)? != target.branch_id.to_string()
            || digest.is_some_and(|d| !saved.starts_with(b"{") && saved != d.as_bytes())
        {
            return Err(Failure::bad_request(
                "operation ID was used for a different edit or branch",
            ));
        }
        Ok(Some(row.get(0)?))
    }

    pub(super) async fn publish(
        &mut self,
        target: ProjectTarget,
        request: PublishRequest<PreparedDocument>,
    ) -> Result<u64, Failure> {
        if !valid_digest(&request.operation_digest) {
            return Err(Failure::bad_request("invalid operation digest"));
        }
        let id = target.project_id;
        let key = id.to_string();
        let branch = target.branch_id.to_string();
        let receipt = self
            .receipt(
                target,
                request.operation_id,
                Some(&request.operation_digest),
            )
            .await?;
        let session = self.session(target).await?;
        let current = session.revision;
        let changed = request.project.root != session.root;
        if receipt.is_none()
            && request
                .project
                .reused_root
                .is_some_and(|r| r != session.root)
        {
            return Err(Failure::Conflict(current));
        }
        let missing: Vec<_> = request
            .project
            .media
            .difference(&session.verified_media)
            .cloned()
            .collect();
        if receipt.is_none() {
            for digest in request.media.iter().chain(&missing) {
                match self.media(id, digest).await {
                    Ok(blob) if self.blobs.has_blob(digest, blob.length).await? => {}
                    Ok(_) | Err(Failure::Missing) => {
                        return Err(Failure::bad_request(format!(
                            "shared project media {digest} has not finished uploading"
                        )));
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        let PreparedDocument {
            document,
            root,
            objects,
            patch,
            media,
            ..
        } = request.project;
        let name = project_name(&document);
        let next = write_tx(&mut self.connection, async |tx| {
            let (head, mut branch_name) = history::head(tx, target).await?;
            let row = query_one(
                tx,
                "SELECT p.revision, r.depth FROM projects p
                 JOIN project_revisions r ON p.id=r.project WHERE p.id=?1 AND r.revision=?2",
                (key.as_str(), history::sql_revision(head)?),
            )
            .await?;
            let revision = match lineage::publication(
                receipt,
                head,
                request.base_revision,
                row.get(0)?,
                row.get(1)?,
                changed,
            ) {
                Publication::Conflict => return Err(Failure::Conflict(head)),
                Publication::Exhausted => {
                    return Err(Failure::storage("project revision exhausted"));
                }
                Publication::Existing(r) if receipt.is_some() => return Ok((r, branch_name)),
                Publication::Existing(r) => r,
                Publication::Append {
                    parent,
                    revision,
                    depth,
                } => {
                    let next = history::sql_revision(revision)?;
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
                                history::sql_revision(parent)?,
                            ),
                        )
                        .await?;
                        branch_name = Some(name);
                    }
                    if let Some(objects) = objects {
                        objects.write(tx, &key).await?;
                    }
                    history::record(
                        tx,
                        &key,
                        &branch,
                        history::Record {
                            revision: next,
                            parent: Some(history::sql_revision(parent)?),
                            depth: history::sql_revision(depth)?,
                            root,
                            label: &request.label,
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
                                history::sql_revision(parent)?,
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
            tx.execute(
                "INSERT INTO operation_receipts(project, operation, request, revision, branch)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                (
                    key.as_str(),
                    request.operation_id.to_string(),
                    request.operation_digest.as_bytes(),
                    history::sql_revision(revision)?,
                    branch.as_str(),
                ),
            )
            .await?;
            Ok((revision, branch_name))
        })
        .await;
        let (next, branch_name) = match next {
            Err(e @ Failure::Conflict(_)) => {
                self.sessions.remove(&target.branch_id);
                return Err(e);
            }
            result => result?,
        };
        if receipt.is_none() && next != current {
            let session = self
                .sessions
                .get_mut(&target.branch_id)
                .expect("session was opened");
            session.branch_name = branch_name;
            session.append_patch(next, patch);
            session.revision = next;
            session.root = root;
            session.document = Arc::new(document);
            session.verified_media = media;
        }
        Ok(next)
    }

    pub(super) async fn update_branch(
        &mut self,
        project: Uuid,
        branch: Uuid,
        req: rpc::BranchUpdate,
    ) -> Result<(), Failure> {
        let id = branch;
        let (project, branch) = (project.to_string(), branch.to_string());
        write_tx(&mut self.connection, async |tx| {
            query_optional(
                tx,
                "SELECT 1 FROM project_branches WHERE project=?1 AND id=?2",
                (project.as_str(), branch.as_str()),
            )
            .await?
            .ok_or(Failure::Missing)?;
            if let Some(name) = req.name.as_ref() {
                let name =
                    shrimply_project_protocol::version_name(name).map_err(Failure::bad_request)?;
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
        .await?;
        if let Some(name) = req.name
            && let Some(session) = self.sessions.get_mut(&id)
        {
            session.branch_name = Some(name.trim().to_owned());
        }
        Ok(())
    }

    pub(super) async fn name_revision(
        &self,
        id: Uuid,
        revision: u64,
        name: &str,
        description: Option<&str>,
        remove: bool,
    ) -> Result<rpc::RevisionInfo, Failure> {
        history::name(
            &self.connection,
            &id.to_string(),
            revision,
            name,
            description,
            remove,
        )
        .await
    }

    async fn session(&mut self, target: ProjectTarget) -> Result<&mut Session, Failure> {
        let id = target.branch_id;
        if !self.sessions.contains_key(&id) {
            let (revision, branch_name) = history::head(&self.connection, target).await?;
            let (project, root) = history::load(
                &self.connection,
                &target.project_id.to_string(),
                history::sql_revision(revision)?,
            )
            .await?;
            // Checkouts are cheap to open and may never receive an edit. Keep
            // recently active branches warm, including their presence leases.
            self.sessions
                .retain(|_, s| s.accessed.elapsed() < PRESENCE_TTL);
            self.sessions.insert(
                id,
                Session::new(target, branch_name, revision, project, root),
            );
        }
        let session = self.sessions.get_mut(&id).expect("session was loaded");
        if session.target != target {
            return Err(Failure::bad_request("invalid branch origin"));
        }
        session.accessed = Instant::now();
        Ok(session)
    }
}

fn blob_fields(row: &Row, first: usize) -> Result<rpc::Blob, Failure> {
    Ok(rpc::Blob {
        digest: row.get(first)?,
        length: row.get(first + 1)?,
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
        let bytes = STANDARD.decode(legacy).map_err(Failure::bad_request)?;
        return decode_shrimp(&bytes).map_err(Failure::BadRequest);
    }
    decode_shared_document(document.clone()).map_err(Failure::BadRequest)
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
            serde_json::from_slice(bytes).map_err(Failure::storage)?;
        return legacy
            .into_iter()
            .map(|(k, v)| Ok((k, legacy_value(v)?)))
            .collect();
    }
    decode(bytes).map_err(Failure::storage)
}

fn legacy_value(value: serde_json::Value) -> Result<Value, Failure> {
    use serde_json::Value as Legacy;
    Ok(match value {
        Legacy::Number(n) => {
            if let Some(v) = n.as_i64() {
                Value::I64(v)
            } else if let Some(v) = n.as_u64() {
                Value::U64(v)
            } else if let Some(v) = n
                .as_f64()
                .filter(|v| serde_json::Number::from_f64(*v).as_ref() == Some(&n))
            {
                Value::F64(v)
            } else {
                serde_value::to_value(n).map_err(Failure::storage)?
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
                .map(|(k, v)| legacy_value(v).map(|v| (Value::String(k), v)))
                .collect::<Result<_, _>>()?,
        ),
        Legacy::String(t) => Value::String(t),
        Legacy::Bool(v) => Value::Bool(v),
        Legacy::Null => Value::Unit,
    })
}

fn project_name(project: &Document) -> &str {
    match project.get("name") {
        Some(Value::String(name)) => name,
        _ => "",
    }
}
