use std::{
    convert::Infallible,
    net::SocketAddr,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use http_body_util::Full;
use ring::hmac;
use serde::{Serialize, de::DeserializeOwned};
use shrimply_project_protocol::{
    DNS_SD_SERVICE, LiveRecordingSessionState, LiveSessionSummary, MeshHostDevices, ProjectTarget,
    ProjectVersion, PublishRequest, SERVER_PROTOCOL, ServerVersion, SyncRequest,
    UPLOAD_CHUNK_BYTES,
    grpc::{
        CONNECTION_WINDOW_BYTES, MAX_DOCUMENT_BYTES, MAX_RPC_BYTES, REVISION_METADATA,
        STREAM_WINDOW_BYTES, TRANSFER_CHUNK_BYTES, validate_live_frame,
    },
    valid_digest,
};
use shrimply_rpc::{
    decode, encode, project as rpc, project_maintenance as maintenance_rpc, waveform,
};
use tokio::{
    net::TcpListener,
    sync::{Mutex, RwLock, Semaphore},
};
use tonic::{
    Request, Response, Status, Streaming,
    body::Body,
    service::Routes,
    transport::{Server, server::TcpIncoming},
};
use tower_http::cors::{AllowHeaders, Any, CorsLayer};
use uuid::Uuid;

use crate::{
    history,
    live::LiveHub,
    maintenance,
    media::BlobStore,
    store::{DB_BUSY_TIMEOUT, Document, Failure, PreparedDocument, Presence, Store},
};

type Outgoing<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;
type Reply<T> = Result<Response<T>, Status>;
const UPLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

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

struct Upload {
    project: Uuid,
    digest: String,
    length: u64,
    filename: Option<String>,
}

struct Authority {
    version: ServerVersion,
    store: Mutex<Store>,
    db: turso::Database,
    database: PathBuf,
    blobs: Arc<BlobStore>,
    live: Arc<LiveHub>,
    media_lifecycle: Arc<RwLock<()>>,
    signing_key: hmac::Key,
    password: hmac::Tag,
    session: hmac::Tag,
    sign_in: rpc::Session,
    login_attempts: Semaphore,
    maintenance_socket: Option<PathBuf>,
}

pub async fn serve(
    address: SocketAddr,
    database: &Path,
    username: String,
    password: String,
) -> Result<(), String> {
    if username.trim().is_empty() || username.contains(':') || password.is_empty() {
        return Err("set a username without a colon and a nonempty password".into());
    }
    let blobs = Arc::new(BlobStore::new(database));
    let (db, store) = Store::open(database, blobs.clone())
        .await
        .map_err(|e| format!("{e:?}"))?;
    let signing_key = store.signing_key().await.map_err(|e| format!("{e:?}"))?;
    let password_tag = hmac::sign(
        &signing_key,
        format!(
            "Basic {}",
            STANDARD.encode(format!("{username}:{password}"))
        )
        .as_bytes(),
    );
    drop(password);
    let token = URL_SAFE_NO_PAD.encode(password_tag.as_ref());
    let session = hmac::sign(&signing_key, format!("Bearer {token}").as_bytes());
    let server_name = std::env::var("SHRIMPLY_PROJECT_SERVER_NAME")
        .ok()
        .filter(|n| !n.trim().is_empty())
        .or_else(|| {
            let out = std::process::Command::new("hostname").output().ok()?;
            out.status
                .success()
                .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
        })
        .map(|n| {
            n.trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(80)
                .collect::<String>()
        })
        .filter(|n| !n.is_empty());
    let authority = Arc::new(Authority {
        version: ServerVersion {
            protocol: SERVER_PROTOCOL,
            version: Some(env!("CARGO_PKG_VERSION").into()),
            git_hash: std::env::var("SHRIMPLY_BUILD_GIT_HASH")
                .ok()
                .filter(|h| !h.is_empty()),
            name: server_name,
        },
        store: Mutex::new(store),
        db,
        database: database.to_path_buf(),
        blobs,
        live: Arc::new(LiveHub::default()),
        media_lifecycle: Arc::new(RwLock::new(())),
        signing_key,
        password: password_tag,
        session,
        sign_in: rpc::Session { token },
        login_attempts: Semaphore::new(4),
        maintenance_socket: std::env::var_os("SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from),
    });
    let listener = TcpListener::bind(address)
        .await
        .map_err(|e| e.to_string())?;
    let address = listener.local_addr().map_err(|e| e.to_string())?;
    eprintln!("Project server listening on {address}");
    let discovery = (!address.ip().is_loopback()
        && std::env::var("SHRIMPLY_PROJECT_SERVER_DISCOVERY").as_deref() != Ok("0"))
    .then(|| {
        advertise(address, authority.version.name.as_deref())
            .inspect_err(|e| eprintln!("Could not advertise the project server: {e}"))
            .ok()
    })
    .flatten();

    let metadata = serde_json::to_vec(&authority.version).map_err(|e| e.to_string())?;
    let login =
        rpc::project_sign_in_server::ProjectSignInServer::new(ProjectRpc(authority.clone()))
            .max_decoding_message_size(1024);
    let service =
        rpc::project_service_server::ProjectServiceServer::new(ProjectRpc(authority.clone()))
            .max_decoding_message_size(MAX_RPC_BYTES)
            .max_encoding_message_size(MAX_RPC_BYTES);
    let maintenance = maintenance_rpc::project_maintenance_server::ProjectMaintenanceServer::new(
        ProjectRpc(authority.clone()),
    )
    .max_decoding_message_size(1024);
    let authenticate = move |request: Request<()>| {
        if !verify(&authority.signing_key, &request, &authority.session) {
            return Err(Status::unauthenticated(
                "Sign in to this project server again",
            ));
        }
        Ok(request)
    };
    let routes = Routes::new(login)
        .add_service(tonic::service::interceptor::InterceptedService::new(
            service,
            authenticate.clone(),
        ))
        .add_service(tonic::service::interceptor::InterceptedService::new(
            maintenance,
            authenticate,
        ))
        .into_axum_router()
        .layer(tonic_web::GrpcWebLayer::new())
        .route_service(
            "/v1",
            tower::service_fn(move |request: http::Request<_>| {
                let metadata = metadata.clone();
                async move {
                    let response = if request.method() == http::Method::GET {
                        http::Response::builder()
                            .header(http::header::CONTENT_TYPE, "application/json")
                            .body(Body::new(Full::new(Bytes::from(metadata))))
                    } else {
                        http::Response::builder()
                            .status(http::StatusCode::METHOD_NOT_ALLOWED)
                            .body(Body::empty())
                    };
                    Ok::<_, Infallible>(response.expect("static discovery response headers"))
                }
            }),
        )
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods([http::Method::GET, http::Method::POST])
                .allow_headers(AllowHeaders::mirror_request())
                .expose_headers([
                    http::HeaderName::from_static("grpc-status"),
                    http::HeaderName::from_static("grpc-message"),
                    http::HeaderName::from_static("grpc-status-details-bin"),
                    http::HeaderName::from_static(REVISION_METADATA),
                ]),
        );
    let result = Server::builder()
        .accept_http1(true)
        .initial_stream_window_size(STREAM_WINDOW_BYTES)
        .initial_connection_window_size(CONNECTION_WINDOW_BYTES)
        .add_routes(routes.into())
        .serve_with_incoming(TcpIncoming::from(listener).with_nodelay(Some(true)))
        .await
        .map_err(|e| e.to_string());
    if let Some(discovery) = discovery {
        let _ = discovery.shutdown();
    }
    result
}

fn advertise(address: SocketAddr, name: Option<&str>) -> mdns_sd::Result<mdns_sd::ServiceDaemon> {
    use mdns_sd::{IfKind, ServiceDaemon, ServiceInfo};
    let id = format!("shrimply-{}", Uuid::new_v4().simple());
    let ip = Some(address.ip()).filter(|ip| !ip.is_unspecified());
    let name = name.unwrap_or("Shrimply Project Server");
    let mut service = ServiceInfo::new(
        DNS_SD_SERVICE,
        &id,
        &format!("{id}.local."),
        ip.as_slice(),
        address.port(),
        &[("name", &name[..name.floor_char_boundary(250)])][..],
    )?;
    if address.ip().is_unspecified() {
        if address.is_ipv4() {
            service.set_interfaces(vec![IfKind::IPv4]);
        }
        service = service.enable_addr_auto();
    } else {
        service.set_interfaces(vec![IfKind::Addr(address.ip())]);
    }
    let discovery = ServiceDaemon::new()?;
    if let Err(error) = discovery.register(service) {
        let _ = discovery.shutdown();
        return Err(error);
    }
    Ok(discovery)
}

struct ProjectRpc(Arc<Authority>);

impl ProjectRpc {
    fn maintenance_socket(&self) -> Result<&Path, Status> {
        self.0
            .maintenance_socket
            .as_deref()
            .ok_or_else(|| Status::unimplemented("Remote maintenance is disabled"))
    }

    async fn read<T>(
        &self,
        f: impl AsyncFnOnce(&turso::Connection) -> Result<T, Failure>,
    ) -> Result<T, Status> {
        let mut db = self.0.db.connect().map_err(Failure::from)?;
        db.busy_timeout(DB_BUSY_TIMEOUT).map_err(Failure::from)?;
        db.pragma_update("query_only", 1)
            .await
            .map_err(Failure::from)?;
        let tx = db.transaction().await.map_err(Failure::from)?;
        let result = f(&tx).await;
        let _ = tx.rollback().await;
        Ok(result?)
    }

    async fn load_history(&self, id: Uuid, revision: u64) -> Result<PreparedDocument, Status> {
        self.read(async |tx| PreparedDocument::history(tx, id, revision).await)
            .await
    }

    async fn commit_publish(
        &self,
        id: ProjectTarget,
        publication: PublishRequest<PreparedDocument>,
    ) -> Reply<rpc::Revision> {
        let revision = self.0.store.lock().await.publish(id, publication).await?;
        Ok(Response::new(rpc::Revision { revision }))
    }

    async fn live_exists(&self, project: Uuid) -> Result<(), Status> {
        Ok(self.0.store.lock().await.live_exists(project).await?)
    }

    async fn start_recording(&self, request: rpc::ProjectValue, manual: bool) -> Reply<rpc::Value> {
        let project = uuid(&request.project)?;
        let mut recording: LiveRecordingSessionState = decode_value(&request.msgpack)?;
        recording.manual = manual;
        self.live_exists(project).await?;
        value_reply(&self.0.live.start_recording(project, recording)?)
    }

    async fn live_id(&self, id: rpc::LiveId) -> Result<(Uuid, Uuid), Status> {
        let (project, item) = (uuid(&id.project)?, uuid(&id.item)?);
        self.live_exists(project).await?;
        Ok((project, item))
    }

    async fn publisher(&self, id: rpc::LiveId) -> Result<Arc<crate::live::LiveChannel>, Status> {
        let publisher = uuid(&id.publisher)?;
        let (project, item) = self.live_id(id).await?;
        let channel = self.0.live.channel(project, item)?;
        if channel.publisher != publisher {
            return Err(Status::already_exists("live publisher was replaced"));
        }
        Ok(channel)
    }

    async fn append(
        &self,
        upload: &Upload,
        offset: u64,
        bytes: Bytes,
    ) -> Result<rpc::UploadReceipt, Status> {
        let _guard = self.0.media_lifecycle.read().await;
        self.0.store.lock().await.exists(upload.project).await?;
        if let Some(receipt) = self
            .0
            .store
            .lock()
            .await
            .completed_upload(upload.project, &upload.digest)
            .await?
        {
            return Ok(receipt);
        }
        let (blobs, project, digest, length) = (
            self.0.blobs.clone(),
            upload.project,
            upload.digest.clone(),
            upload.length,
        );
        let receipt =
            blocking(move || blobs.append(project, &digest, offset, length, &bytes)).await?;
        if receipt.complete {
            self.0
                .store
                .lock()
                .await
                .record_blob(
                    upload.project,
                    &upload.digest,
                    receipt.offset,
                    upload.filename.as_deref(),
                )
                .await?;
            let (blobs, digest) = (self.0.blobs.clone(), upload.digest.clone());
            let _ = tokio::task::spawn_blocking(move || {
                if let Err(error) = blobs.discard_completed(project, &digest) {
                    eprintln!("Could not remove completed upload {digest}: {error:?}");
                }
            })
            .await;
            Ok(receipt)
        } else {
            Ok(self
                .0
                .store
                .lock()
                .await
                .completed_upload(upload.project, &upload.digest)
                .await?
                .unwrap_or(receipt))
        }
    }

    async fn upload_status(
        &self,
        project: Uuid,
        digest: String,
    ) -> Result<rpc::UploadReceipt, Status> {
        let _guard = self.0.media_lifecycle.read().await;
        let (blobs, key) = (self.0.blobs.clone(), digest.clone());
        let partial = blocking(move || blobs.progress(project, &key)).await?;
        let store = self.0.store.lock().await;
        store.exists(project).await?;
        Ok(store
            .completed_upload(project, &digest)
            .await?
            .unwrap_or(partial))
    }
}

#[tonic::async_trait]
impl maintenance_rpc::project_maintenance_server::ProjectMaintenance for ProjectRpc {
    async fn available(
        &self,
        _request: Request<maintenance_rpc::Empty>,
    ) -> Reply<maintenance_rpc::Plan> {
        let mut plan = maintenance::available(self.maintenance_socket()?).await?;
        if self.0.version.git_hash.as_deref() == Some(plan.revision.as_str()) {
            return Err(Status::not_found("The staged build is already running"));
        }
        plan.running_revision = self.0.version.git_hash.clone().unwrap_or_default();
        Ok(Response::new(plan))
    }

    async fn apply(
        &self,
        request: Request<maintenance_rpc::Plan>,
    ) -> Reply<maintenance_rpc::Empty> {
        let socket = self.maintenance_socket()?;
        let plan = request.into_inner();
        let action = maintenance::validate(&plan)?;
        let running = self.0.version.git_hash.as_deref();
        if running.unwrap_or_default() != plan.running_revision {
            return Err(Status::failed_precondition(
                "The running project server build changed",
            ));
        }
        if running == Some(plan.revision.as_str()) {
            return Err(Status::failed_precondition(
                "The staged build is already running",
            ));
        }
        let command = format!(
            "apply\t{action}\t{}\t{}\t{}\n",
            plan.protocol, plan.version, plan.revision
        );
        self.0.live.begin_maintenance()?;
        let result = maintenance::exchange(socket, &command)
            .await
            .and_then(|reply| {
                if reply == "accepted" {
                    Ok(Response::new(maintenance_rpc::Empty {}))
                } else {
                    Err(Status::failed_precondition(
                        "The staged build changed. Check the server version again.",
                    ))
                }
            });
        if result.is_err() {
            self.0.live.cancel_maintenance();
        }
        result
    }
}

#[tonic::async_trait]
impl rpc::project_sign_in_server::ProjectSignIn for ProjectRpc {
    async fn sign_in(&self, request: Request<rpc::Empty>) -> Reply<rpc::Session> {
        let _attempt = self.0.login_attempts.try_acquire().map_err(|_| {
            Status::resource_exhausted("Too many sign-in attempts. Try again in a moment")
        })?;
        if !verify(&self.0.signing_key, &request, &self.0.password) {
            tokio::time::sleep(Duration::from_secs(1)).await;
            return Err(Status::unauthenticated(
                "Incorrect project server username or password",
            ));
        }
        Ok(Response::new(self.0.sign_in.clone()))
    }
}

#[tonic::async_trait]
impl rpc::project_service_server::ProjectService for ProjectRpc {
    async fn storage_info(&self, _request: Request<rpc::Empty>) -> Reply<rpc::StorageInfoReply> {
        let authority = self.0.clone();
        Ok(Response::new(
            blocking(move || authority.blobs.storage_info(&authority.database)).await?,
        ))
    }

    async fn catalog(&self, _request: Request<rpc::Empty>) -> Reply<rpc::CatalogReply> {
        let projects = self
            .0
            .store
            .lock()
            .await
            .list()
            .await?
            .into_iter()
            .map(|p| rpc::ProjectSummary {
                project: p.id.to_string(),
                name: p.name,
                opened_at: p.opened_at,
                branch: p.branch_id.to_string(),
                fork: p.fork,
            })
            .collect();
        Ok(Response::new(rpc::CatalogReply {
            projects,
            server_name: self.0.version.name.clone(),
        }))
    }

    async fn create(&self, request: Request<rpc::CreateRequest>) -> Reply<rpc::Document> {
        let req = request.into_inner();
        let project = uuid(&req.project)?;
        validate_payload_size(&req.document)?;
        let prepared = PreparedDocument::parse(&req.document, None).await?;
        document_reply(self.0.store.lock().await.create(project, prepared).await?)
    }

    async fn get(&self, request: Request<rpc::ProjectId>) -> Reply<rpc::Document> {
        let project = target(&request.into_inner().project)?;
        document_reply(self.0.store.lock().await.get(project).await?)
    }

    async fn get_waveform(&self, request: Request<rpc::WaveformKey>) -> Reply<waveform::Peaks> {
        let key = request.into_inner();
        let project = uuid(&key.project)?;
        if !valid_digest(&key.key) {
            return Err(Status::invalid_argument("invalid waveform key"));
        }
        let bins = self
            .0
            .store
            .lock()
            .await
            .waveform(project, &key.key)
            .await?;
        Ok(Response::new(waveform::Peaks { bins }))
    }

    async fn put_waveform(&self, request: Request<rpc::WaveformUpload>) -> Reply<rpc::Empty> {
        let req = request.into_inner();
        let key = required(req.key, "missing waveform key")?;
        let project = uuid(&key.project)?;
        if !valid_digest(&key.key) || !(1..=waveform::MAX_BINS).contains(&req.bins.len()) {
            return Err(Status::invalid_argument("invalid waveform upload"));
        }
        self.0
            .store
            .lock()
            .await
            .put_waveform(project, &key.key, &req.bins)
            .await?;
        empty()
    }

    async fn delete(&self, request: Request<rpc::ProjectId>) -> Reply<rpc::Empty> {
        let project = uuid(&request.into_inner().project)?;
        let _guard = self.0.media_lifecycle.write().await;
        let (unreferenced, branches) = self.0.store.lock().await.delete(project).await?;
        for branch in branches {
            self.0.live.remove_project(branch);
        }
        let blobs = self.0.blobs.clone();
        let _ = tokio::task::spawn_blocking(move || {
            for digest in unreferenced {
                if let Err(error) = blobs.remove_blob(&digest) {
                    eprintln!("Could not remove unreferenced media {digest}: {error:?}");
                }
            }
            if let Err(error) = blobs.remove_uploads(project) {
                eprintln!("Could not remove uploads for deleted project {project}: {error:?}");
            }
        })
        .await;
        empty()
    }

    async fn publish(&self, request: Request<rpc::PublishRequest>) -> Reply<rpc::Revision> {
        let req = request.into_inner();
        if req.protocol != SERVER_PROTOCOL {
            return Err(Status::failed_precondition(
                "Update Shrimply before editing this shared project",
            ));
        }
        let (project, operation_id) = (target(&req.project)?, uuid(&req.operation)?);
        validate_payload_size(&req.document)?;
        validate_payload_size(&req.changes)?;
        if req.document.is_empty() == req.changes.is_empty() {
            return Err(Status::invalid_argument(
                "expected a document or a change set",
            ));
        }
        let label = req.label.trim().to_owned();
        if label.len() > 256 || label.chars().any(char::is_control) {
            return Err(Status::invalid_argument("invalid project edit label"));
        }
        let (previous, root) = {
            let mut store = self.0.store.lock().await;
            match store.publication_base(project, req.base_revision).await {
                Ok(base) => base,
                Err(conflict @ Failure::Conflict(_)) => {
                    let revision = store
                        .receipt(project, operation_id, Some(&req.operation_digest))
                        .await?
                        .ok_or(conflict)?;
                    return Ok(Response::new(rpc::Revision { revision }));
                }
                Err(error) => return Err(error.into()),
            }
        };
        let id = project.project_id.to_string();
        let next = self
            .read(async |tx| {
                let base = (
                    history::Reader {
                        db: tx,
                        project: &id,
                    },
                    previous.as_ref(),
                    root,
                );
                if req.changes.is_empty() {
                    PreparedDocument::parse(&req.document, Some(base)).await
                } else {
                    PreparedDocument::changes(&req.changes, base).await
                }
            })
            .await?;
        let publication = PublishRequest {
            operation_id,
            operation_digest: req.operation_digest,
            base_revision: req.base_revision,
            project: next,
            media: req.media,
            label: if label.is_empty() {
                "Edit project".into()
            } else {
                label
            },
        };
        self.commit_publish(project, publication).await
    }

    async fn list_branches(&self, request: Request<rpc::ProjectId>) -> Reply<rpc::BranchList> {
        let project = uuid(&request.into_inner().project)?.to_string();
        Ok(Response::new(
            self.read(async |tx| history::branches(tx, &project).await)
                .await?,
        ))
    }

    async fn update_branch(&self, request: Request<rpc::BranchUpdate>) -> Reply<rpc::Empty> {
        let req = request.into_inner();
        self.0
            .store
            .lock()
            .await
            .update_branch(uuid(&req.project)?, uuid(&req.branch)?, req)
            .await?;
        empty()
    }

    async fn list_revisions(
        &self,
        request: Request<rpc::RevisionListRequest>,
    ) -> Reply<rpc::RevisionList> {
        let req = request.into_inner();
        let id = target(&req.project)?;
        Ok(Response::new(
            self.read(async |tx| history::list(tx, id, &req).await)
                .await?,
        ))
    }

    async fn get_revision(&self, request: Request<rpc::RevisionId>) -> Reply<rpc::Document> {
        let req = request.into_inner();
        let id = uuid(&req.project)?;
        let prepared = self.load_history(id, req.revision).await?;
        document_reply(ProjectVersion {
            revision: req.revision,
            project: Arc::new(prepared.document),
        })
    }

    async fn name_revision(&self, request: Request<rpc::RevisionName>) -> Reply<rpc::RevisionInfo> {
        let req = request.into_inner();
        let version = required(req.version, "missing revision")?;
        let project = uuid(&version.project)?;
        Ok(Response::new(
            self.0
                .store
                .lock()
                .await
                .name_revision(
                    project,
                    version.revision,
                    &req.name,
                    req.description.as_deref(),
                    req.remove,
                )
                .await?,
        ))
    }

    async fn restore_revision(
        &self,
        request: Request<rpc::RevisionRestore>,
    ) -> Reply<rpc::Revision> {
        let req = request.into_inner();
        let version = required(req.version, "missing revision")?;
        let (id, operation_id) = (target(&version.project)?, uuid(&req.operation)?);
        let (from, base) = (version.revision, req.expected_head);
        let project = self.load_history(id.project_id, from).await?;
        let publication = PublishRequest {
            operation_id,
            operation_digest: shrimply_resource_pipeline::fingerprint::digest(
                format!("restore {from} at {base}").as_bytes(),
            ),
            base_revision: base,
            project,
            media: Vec::new(),
            label: format!("Restore revision {from}"),
        };
        self.commit_publish(id, publication).await
    }

    async fn operation_receipt(&self, request: Request<rpc::Operation>) -> Reply<rpc::Revision> {
        let req = request.into_inner();
        let (project, operation) = (target(&req.project)?, uuid(&req.operation)?);
        let revision = self
            .0
            .store
            .lock()
            .await
            .receipt(project, operation, None)
            .await?
            .ok_or(Failure::Missing)?;
        Ok(Response::new(rpc::Revision { revision }))
    }

    async fn sync(&self, request: Request<rpc::ProjectValue>) -> Reply<rpc::Value> {
        let req = request.into_inner();
        let project = target(&req.project)?;
        let req: SyncRequest<Presence> = decode_value(&req.msgpack)?;
        let mut sync = self
            .0
            .store
            .lock()
            .await
            .sync(
                project,
                req.revision,
                req.incremental,
                req.presence.into_iter().chain(req.participants),
            )
            .await?;
        (
            sync.mesh_devices,
            sync.active_live_sessions,
            sync.live_recordings,
        ) = self.0.live.snapshot(project.branch_id);
        sync.server_version = Some(self.0.version.clone());
        value_reply(&sync)
    }

    async fn register_node(&self, request: Request<rpc::ProjectValue>) -> Reply<rpc::Empty> {
        let req = request.into_inner();
        let project = uuid(&req.project)?;
        let node: MeshHostDevices = decode_value(&req.msgpack)?;
        self.live_exists(project).await?;
        self.0.live.upsert_node(project, node);
        empty()
    }

    async fn unregister_node(&self, request: Request<rpc::Node>) -> Reply<rpc::Empty> {
        let req = request.into_inner();
        let project = uuid(&req.project)?;
        self.live_exists(project).await?;
        self.0.live.remove_node(project, &req.host);
        empty()
    }

    async fn announce_live(&self, request: Request<rpc::LiveAnnouncement>) -> Reply<rpc::Control> {
        let req = request.into_inner();
        let id = required(req.live, "missing live session ID")?;
        let publisher = uuid(&id.publisher)?;
        let (project, item) = self.live_id(id).await?;
        let mut summary: LiveSessionSummary = decode_value(&req.msgpack)?;
        summary.item_id = item;
        Ok(Response::new(
            self.0.live.announce(project, publisher, summary),
        ))
    }

    async fn close_live(&self, request: Request<rpc::LiveId>) -> Reply<rpc::Empty> {
        let id = request.into_inner();
        let publisher = uuid(&id.publisher)?;
        let (project, item) = self.live_id(id).await?;
        self.0.live.close_channel(project, item, publisher);
        empty()
    }

    type WatchLiveControlStream = Outgoing<rpc::Control>;

    async fn watch_live_control(
        &self,
        request: Request<rpc::LiveId>,
    ) -> Reply<Self::WatchLiveControlStream> {
        let channel = self.publisher(request.into_inner()).await?;
        let controls = channel.clone().controls().map(Ok);
        let ending = futures_util::stream::once(async move {
            channel
                .superseded()
                .then(|| Err(Status::already_exists("live publisher was replaced")))
        })
        .filter_map(futures_util::future::ready);
        Ok(Response::new(Box::pin(controls.chain(ending))))
    }

    async fn pick_screen(&self, request: Request<rpc::LiveId>) -> Reply<rpc::Empty> {
        let (project, item) = self.live_id(request.into_inner()).await?;
        self.0.live.request_screen_pick(project, item);
        empty()
    }

    async fn start_clip_recording(&self, request: Request<rpc::ProjectValue>) -> Reply<rpc::Value> {
        self.start_recording(request.into_inner(), false).await
    }

    async fn start_manual_clip_recording(
        &self,
        request: Request<rpc::ProjectValue>,
    ) -> Reply<rpc::Value> {
        self.start_recording(request.into_inner(), true).await
    }

    async fn stop_clip_recording(&self, request: Request<rpc::RecordingId>) -> Reply<rpc::Empty> {
        let req = request.into_inner();
        let project = uuid(&req.project)?;
        self.live_exists(project).await?;
        self.0
            .live
            .stop_recording(project, uuid(&req.recording_id)?, req.finalized);
        empty()
    }

    async fn publish_live(
        &self,
        request: Request<Streaming<rpc::LiveUpload>>,
    ) -> Reply<rpc::Empty> {
        use rpc::live_upload::Packet;
        let mut stream = request.into_inner();
        let Some(Packet::Start(id)) = next_upload(&mut stream).await?.and_then(|m| m.packet) else {
            return Err(Status::invalid_argument(
                "live stream must start with a session ID",
            ));
        };
        let channel = self.publisher(id).await?;
        let generation = channel.begin_publish();
        loop {
            let message = tokio::select! {
                _ = channel.closed() => return Err(Status::cancelled("live session closed")),
                message = next_upload(&mut stream) => message?,
            };
            let Some(message) = message else { break };
            let Some(Packet::Frame(frame)) = message.packet else {
                return Err(Status::invalid_argument("expected a live frame"));
            };
            let codec = validate_live_frame(&frame).map_err(Status::invalid_argument)?;
            if !channel.push_frame(generation, frame, codec) {
                return Err(Status::cancelled("live publisher was replaced"));
            }
        }
        empty()
    }

    type SubscribeLiveStream = Outgoing<rpc::LiveFrame>;

    async fn subscribe_live(
        &self,
        request: Request<rpc::LiveId>,
    ) -> Reply<Self::SubscribeLiveStream> {
        let (project, item) = self.live_id(request.into_inner()).await?;
        Ok(Response::new(Box::pin(
            self.0.live.channel(project, item)?.subscribe().map(Ok),
        )))
    }

    async fn stat_blob(&self, request: Request<rpc::BlobId>) -> Reply<rpc::Blob> {
        let req = request.into_inner();
        let project = uuid(&req.project)?;
        Ok(Response::new(
            self.0
                .store
                .lock()
                .await
                .media(project, &req.digest)
                .await?,
        ))
    }

    async fn blob_metadata(&self, request: Request<rpc::BlobId>) -> Reply<rpc::Value> {
        let req = request.into_inner();
        let (project, digest) = (uuid(&req.project)?, req.digest);
        let _guard = self.0.media_lifecycle.read().await;
        let (blob, metadata) = {
            let store = self.0.store.lock().await;
            (
                store.media(project, &digest).await?,
                store.blob_metadata(&digest).await?,
            )
        };
        let msgpack = match metadata {
            Some(metadata) => metadata,
            None => {
                let (blobs, probe) = (self.0.blobs.clone(), blob.clone());
                let metadata = blocking(move || blobs.probe(&probe.digest, probe.length)).await?;
                self.0
                    .store
                    .lock()
                    .await
                    .record_blob_metadata(&digest, &metadata)
                    .await?;
                metadata
            }
        };
        let mut info: shrimply_media_info::FileInfo = decode(&msgpack).map_err(Failure::storage)?;
        info.file.file_name = blob.original_filename;
        info.file.display_name = Some(blob.display_name);
        info.file.extension = info
            .file
            .file_name
            .as_deref()
            .and_then(|n| Path::new(n).extension()?.to_str())
            .map(str::to_owned);
        value_reply(&info)
    }

    async fn resolve_http_asset(
        &self,
        request: Request<rpc::HttpAssetRequest>,
    ) -> Reply<rpc::HttpAsset> {
        let req = request.into_inner();
        let (project, url) = (uuid(&req.project)?, http_asset_url(&req.url)?);
        Ok(Response::new(
            self.0
                .store
                .lock()
                .await
                .resolve_http_asset(project, url, &req.lease)
                .await?,
        ))
    }

    async fn finish_http_asset(
        &self,
        request: Request<rpc::HttpAssetCapture>,
    ) -> Reply<rpc::HttpAsset> {
        let req = request.into_inner();
        let (project, url) = (uuid(&req.project)?, http_asset_url(&req.url)?);
        Ok(Response::new(
            self.0
                .store
                .lock()
                .await
                .finish_http_asset(project, url, &req.lease, req.digest.as_deref())
                .await?,
        ))
    }

    async fn list_http_assets(&self, request: Request<rpc::ProjectId>) -> Reply<rpc::HttpAssets> {
        let project = uuid(&request.into_inner().project)?;
        let assets = self.0.store.lock().await.http_assets(project).await?;
        Ok(Response::new(rpc::HttpAssets { assets }))
    }

    async fn upload_progress(&self, request: Request<rpc::BlobId>) -> Reply<rpc::UploadReceipt> {
        let req = request.into_inner();
        let project = uuid(&req.project)?;
        Ok(Response::new(
            self.upload_status(project, req.digest).await?,
        ))
    }

    async fn upload_blob(
        &self,
        request: Request<Streaming<rpc::BlobUpload>>,
    ) -> Reply<rpc::UploadReceipt> {
        use rpc::blob_upload::Packet;
        let mut stream = request.into_inner();
        let Some(Packet::Start(range)) = next_upload(&mut stream).await?.and_then(|m| m.packet)
        else {
            return Err(Status::invalid_argument(
                "upload must start with a blob and offset",
            ));
        };
        if range.offset.checked_add(range.length) != Some(range.total) {
            return Err(Status::invalid_argument("invalid upload range"));
        }
        let blob = required(range.blob, "missing blob ID")?;
        let upload = Upload {
            project: uuid(&blob.project)?,
            digest: blob.digest,
            length: range.total,
            filename: original_filename(range.original_filename)?,
        };
        let progress = self
            .upload_status(upload.project, upload.digest.clone())
            .await?;
        if progress.offset > range.total {
            return Err(Status::invalid_argument("upload size changed"));
        }
        if progress.complete || progress.offset != range.offset {
            return Ok(Response::new(progress));
        }

        let mut offset = range.offset;
        let mut final_chunk = Bytes::new();
        while let Some(message) = next_upload(&mut stream).await? {
            let Some(Packet::Chunk(chunk)) = message.packet else {
                return Err(Status::invalid_argument("expected a media chunk"));
            };
            let next = offset
                .checked_add(chunk.data.len() as u64)
                .filter(|&n| n <= range.total)
                .ok_or_else(|| Status::invalid_argument("invalid media chunk size"))?;
            if !final_chunk.is_empty()
                || chunk.data.is_empty()
                || chunk.data.len() > UPLOAD_CHUNK_BYTES
            {
                return Err(Status::invalid_argument("invalid media chunk size"));
            }
            if next == range.total {
                final_chunk = chunk.data;
                continue;
            }
            if chunk.data.len() != UPLOAD_CHUNK_BYTES {
                return Err(Status::invalid_argument("incomplete media chunk"));
            }
            let progress = self.append(&upload, offset, chunk.data).await?;
            if progress.complete || progress.offset != next {
                return Ok(Response::new(progress));
            }
            offset = next;
        }
        if offset + final_chunk.len() as u64 != range.total {
            return Err(Status::invalid_argument("incomplete media upload"));
        }
        Ok(Response::new(
            self.append(&upload, offset, final_chunk).await?,
        ))
    }

    type ReadBlobStream = Outgoing<rpc::Chunk>;

    async fn read_blob(&self, request: Request<rpc::BlobRange>) -> Reply<Self::ReadBlobStream> {
        let range = request.into_inner();
        let blob = required(range.blob, "missing blob ID")?;
        let project = uuid(&blob.project)?;
        let _guard = self.0.media_lifecycle.read().await;
        let metadata = self
            .0
            .store
            .lock()
            .await
            .media(project, &blob.digest)
            .await?;
        if range.total != metadata.length {
            return Err(Status::invalid_argument("invalid media length"));
        }
        let file = self
            .0
            .blobs
            .read(&blob.digest, range.offset, range.length, range.total)
            .await?;
        let stream = tokio_util::io::ReaderStream::with_capacity(file, TRANSFER_CHUNK_BYTES);
        Ok(Response::new(Box::pin(stream.map(|chunk| {
            chunk
                .map(|data| rpc::Chunk { data })
                .map_err(|e| Failure::storage(e).into())
        }))))
    }
}

fn verify<T>(key: &hmac::Key, request: &Request<T>, tag: &hmac::Tag) -> bool {
    let auth = request
        .metadata()
        .get("authorization")
        .map_or(&[][..], |v| v.as_encoded_bytes());
    hmac::verify(key, auth, tag.as_ref()).is_ok()
}

async fn next_upload<T>(stream: &mut Streaming<T>) -> Result<Option<T>, Status> {
    tokio::time::timeout(UPLOAD_IDLE_TIMEOUT, stream.message())
        .await
        .map_err(|_| Status::deadline_exceeded("upload stopped sending data"))?
}

fn empty() -> Reply<rpc::Empty> {
    Ok(Response::new(rpc::Empty {}))
}

fn required<T>(value: Option<T>, message: &'static str) -> Result<T, Status> {
    value.ok_or_else(|| Status::invalid_argument(message))
}

fn target(value: &str) -> Result<ProjectTarget, Status> {
    value.parse().map_err(Status::invalid_argument)
}

fn uuid(value: &str) -> Result<Uuid, Status> {
    Uuid::parse_str(value)
        .map_err(|_| Status::invalid_argument("invalid project, item, or operation ID"))
}

fn original_filename(filename: Option<String>) -> Result<Option<String>, Status> {
    if filename.as_ref().is_some_and(|name| {
        name.is_empty()
            || name.len() > 1024
            || name.contains(['/', '\\'])
            || name.chars().any(char::is_control)
    }) {
        return Err(Status::invalid_argument("invalid original media filename"));
    }
    Ok(filename)
}

fn http_asset_url(value: &str) -> Result<String, Status> {
    if value.len() > 8192 {
        return Err(Status::invalid_argument(
            "HTTP asset URL exceeds 8192 bytes",
        ));
    }
    let mut url =
        url::Url::parse(value).map_err(|_| Status::invalid_argument("invalid HTTP asset URL"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Status::invalid_argument(
            "HTTP asset URL must use HTTP or HTTPS",
        ));
    }
    url.set_fragment(None);
    Ok(url.into())
}

fn decode_value<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Status> {
    validate_payload_size(bytes)?;
    decode(bytes).map_err(|e| Status::invalid_argument(e.to_string()))
}

fn validate_payload_size(bytes: &[u8]) -> Result<(), Status> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(Status::resource_exhausted(
            "project payload exceeds the maximum size",
        ));
    }
    Ok(())
}

fn value_reply(value: &impl Serialize) -> Reply<rpc::Value> {
    Ok(Response::new(rpc::Value {
        msgpack: encode(value).map_err(Failure::storage)?,
    }))
}

fn document_reply(value: ProjectVersion<Document>) -> Reply<rpc::Document> {
    Ok(Response::new(rpc::Document {
        revision: value.revision,
        document: encode(value.project.as_ref()).map_err(Failure::storage)?,
    }))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Status> {
    Ok(tokio::task::spawn_blocking(work)
        .await
        .map_err(Failure::storage)??)
}
