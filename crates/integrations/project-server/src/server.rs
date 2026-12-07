use std::{
    convert::Infallible,
    net::SocketAddr,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex},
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
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use shrimply_audio_engine::waveform;
use shrimply_project_protocol::{
    DNS_SD_SERVICE, LiveRecordingSessionState, LiveSessionSummary, MeshHostDevices, PublishRequest,
    SERVER_PROTOCOL, ServerVersion, SyncRequest, UPLOAD_CHUNK_BYTES, blob_digest,
    grpc::{
        CONNECTION_WINDOW_BYTES, MAX_DOCUMENT_BYTES, MAX_RPC_BYTES, REVISION_METADATA,
        STREAM_WINDOW_BYTES, TRANSFER_CHUNK_BYTES, validate_live_frame,
    },
};
use shrimply_rpc::{decode, encode, project as rpc, project_maintenance as maintenance_rpc};
use tokio::{
    net::TcpListener,
    sync::{RwLock, Semaphore},
};
use tonic::{
    Request, Response, Status, Streaming,
    body::Body,
    service::Routes,
    transport::{Server, server::TcpIncoming},
};
use uuid::Uuid;

use crate::{
    history,
    live::LiveHub,
    maintenance,
    media::BlobStore,
    store::{Document, Failure, PreparedDocument, Presence, Store, typed_document},
};

type Outgoing<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;
type Reply<T> = Result<Response<T>, Status>;
const UPLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

struct Upload {
    project: Uuid,
    digest: String,
    length: u64,
    filename: Option<String>,
}

struct Authority {
    version: ServerVersion,
    store: Mutex<Store>,
    database: PathBuf,
    blobs: Arc<BlobStore>,
    live: Arc<LiveHub>,
    media_lifecycle: Arc<RwLock<()>>,
    waveform_cache: PathBuf,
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
    let store = Store::open(database, blobs.clone()).map_err(|error| format!("{error:?}"))?;
    let signing_key = store.signing_key().map_err(|error| format!("{error:?}"))?;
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
    let mut waveform_cache = database.as_os_str().to_os_string();
    waveform_cache.push(".cache");
    let authority = Arc::new(Authority {
        version: shrimply_project_protocol::ServerVersion {
            protocol: shrimply_project_protocol::SERVER_PROTOCOL,
            version: Some(env!("CARGO_PKG_VERSION").into()),
            git_hash: std::env::var("SHRIMPLY_BUILD_GIT_HASH")
                .ok()
                .filter(|hash| !hash.is_empty()),
            name: std::env::var("SHRIMPLY_PROJECT_SERVER_NAME")
                .ok()
                .filter(|name| !name.trim().is_empty())
                .or_else(|| {
                    let hostname = std::process::Command::new("hostname").output().ok()?;
                    hostname
                        .status
                        .success()
                        .then(|| String::from_utf8_lossy(&hostname.stdout).into_owned())
                })
                .map(|name| {
                    name.trim()
                        .chars()
                        .filter(|ch| !ch.is_control())
                        .take(80)
                        .collect::<String>()
                })
                .filter(|name| !name.is_empty()),
        },
        store: Mutex::new(store),
        database: database.to_path_buf(),
        blobs,
        live: Arc::new(LiveHub::default()),
        media_lifecycle: Arc::new(RwLock::new(())),
        waveform_cache: waveform_cache.into(),
        signing_key,
        password: password_tag,
        session,
        sign_in: rpc::Session { token },
        login_attempts: Semaphore::new(4),
        maintenance_socket: std::env::var_os("SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET")
            .filter(|socket| !socket.is_empty())
            .map(PathBuf::from),
    });
    let listener = TcpListener::bind(address)
        .await
        .map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    eprintln!("Project server listening on {address}");
    let discovery = if !address.ip().is_loopback()
        && std::env::var("SHRIMPLY_PROJECT_SERVER_DISCOVERY").as_deref() != Ok("0")
    {
        match advertise(address, authority.version.name.as_deref()) {
            Ok(discovery) => Some(discovery),
            Err(error) => {
                eprintln!("Could not advertise the project server: {error}");
                None
            }
        }
    } else {
        None
    };

    let metadata = serde_json::to_vec(&authority.version).map_err(|error| error.to_string())?;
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
        );
    let result = Server::builder()
        .accept_http1(true)
        .initial_stream_window_size(STREAM_WINDOW_BYTES)
        .initial_connection_window_size(CONNECTION_WINDOW_BYTES)
        .add_routes(routes.into())
        .serve_with_incoming(TcpIncoming::from(listener).with_nodelay(Some(true)))
        .await
        .map_err(|error| error.to_string());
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

    async fn store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, Failure> + Send + 'static,
    ) -> Result<T, Status> {
        let authority = self.0.clone();
        blocking(move || {
            let mut store = authority
                .store
                .lock()
                .expect("project server store poisoned");
            work(&mut store)
        })
        .await
    }

    async fn project_exists(&self, project: Uuid) -> Result<(), Status> {
        self.store(move |store| store.exists(project)).await
    }

    async fn start_recording(&self, request: rpc::ProjectValue, manual: bool) -> Reply<rpc::Value> {
        let project = uuid(&request.project)?;
        let mut recording: LiveRecordingSessionState = decode_value(&request.msgpack)?;
        recording.manual = manual;
        self.project_exists(project).await?;
        value_reply(&self.0.live.start_recording(project, recording)?)
    }

    async fn live_id(&self, id: rpc::LiveId) -> Result<(Uuid, Uuid), Status> {
        let project = uuid(&id.project)?;
        let item = uuid(&id.item)?;
        self.project_exists(project).await?;
        Ok((project, item))
    }

    async fn publisher(&self, id: rpc::LiveId) -> Result<Arc<crate::live::LiveChannel>, Status> {
        let publisher = uuid(&id.publisher)?;
        let (project, item) = self.live_id(id).await?;
        let channel = self.0.live.channel(project, item).map_err(status)?;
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
        let guard = self.0.media_lifecycle.clone().read_owned().await;
        let Upload {
            project,
            digest,
            length,
            filename,
        } = upload;
        let (project, digest, length, filename) =
            (*project, digest.clone(), *length, filename.clone());
        self.project_exists(project).await?;
        let authority = self.0.clone();
        blocking(move || {
            let _guard = guard;
            {
                let store = authority
                    .store
                    .lock()
                    .expect("project server store poisoned");
                if let Some(receipt) = store.completed_upload(project, &digest)? {
                    return Ok(receipt);
                }
            }
            let receipt = authority
                .blobs
                .append(project, &digest, offset, length, &bytes)?;
            let store = authority
                .store
                .lock()
                .expect("project server store poisoned");
            if receipt.complete {
                store.record_blob(project, &digest, receipt.offset, filename.as_deref())?;
                if let Err(error) = authority.blobs.discard_completed(project, &digest) {
                    eprintln!("Could not remove completed upload {digest}: {error:?}");
                }
                Ok(receipt)
            } else {
                Ok(store.completed_upload(project, &digest)?.unwrap_or(receipt))
            }
        })
        .await
    }

    async fn upload_status(
        &self,
        project: Uuid,
        digest: String,
    ) -> Result<rpc::UploadReceipt, Status> {
        let _guard = self.0.media_lifecycle.read().await;
        let blobs = self.0.blobs.clone();
        let key = digest.clone();
        let partial = blocking(move || blobs.progress(project, &key)).await?;
        self.store(move |store| {
            store.exists(project)?;
            Ok(store.completed_upload(project, &digest)?.unwrap_or(partial))
        })
        .await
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
        maintenance::validate(&plan)?;
        if self.0.version.git_hash.as_deref().unwrap_or_default() != plan.running_revision {
            return Err(Status::failed_precondition(
                "The running project server build changed",
            ));
        }
        if self.0.version.git_hash.as_deref() == Some(plan.revision.as_str()) {
            return Err(Status::failed_precondition(
                "The staged build is already running",
            ));
        }
        let action = maintenance::action_name(&plan)?;
        let command = format!(
            "apply\t{action}\t{}\t{}\t{}\n",
            plan.protocol, plan.version, plan.revision,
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
    async fn catalog(&self, _request: Request<rpc::Empty>) -> Reply<rpc::CatalogReply> {
        let projects = self
            .store(|store| store.list())
            .await?
            .into_iter()
            .map(|project| rpc::ProjectSummary {
                project: project.id.to_string(),
                name: project.name,
                opened_at: project.opened_at,
            })
            .collect();
        Ok(Response::new(rpc::CatalogReply {
            projects,
            server_name: self.0.version.name.clone(),
        }))
    }

    async fn create(&self, request: Request<rpc::CreateRequest>) -> Reply<rpc::Document> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        validate_payload_size(&request.document)?;
        let prepared = blocking(move || PreparedDocument::parse(&request.document, None)).await?;
        let version = self
            .store(move |store| store.create(project, prepared))
            .await?;
        document_reply(version)
    }

    async fn get(&self, request: Request<rpc::ProjectId>) -> Reply<rpc::Document> {
        let project = uuid(&request.into_inner().project)?;
        document_reply(self.store(move |store| store.get(project)).await?)
    }

    type WaveformsStream = Outgoing<waveform::Update>;

    async fn waveforms(
        &self,
        request: Request<rpc::WaveformRequest>,
    ) -> Reply<Self::WaveformsStream> {
        let request = request.into_inner();
        let id = uuid(&request.project)?;
        let blobs = self.0.blobs.clone();
        let inputs = self
            .store(move |store| {
                let version = store.document(id)?;
                let mut inputs = waveform::Inputs::new(
                    &typed_document(&version.project)?.upgrade_recorded_controls(),
                );
                if request
                    .inputs
                    .is_some_and(|expected| expected != inputs.signature())
                {
                    return Err(Failure::Conflict(version.revision));
                }
                if !inputs.supports_shared_generation() {
                    return Ok(None);
                }
                for item in inputs
                    .items
                    .iter_mut()
                    .filter(|item| item.uses_file_asset())
                {
                    let digest = blob_digest(item.file.path()).ok_or_else(|| {
                        Failure::BadRequest("invalid shared waveform media reference".into())
                    })?;
                    let path = blobs.blob(digest)?;
                    let length = store.media(id, digest)?.length;
                    item.file
                        .bind_reader(length, move || Ok(Box::new(std::fs::File::open(&path)?)));
                }
                Ok(Some(inputs))
            })
            .await?
            .ok_or_else(|| Status::failed_precondition("unsupported shared waveform inputs"))?;
        Ok(Response::new(Box::pin(waveform::stream(
            inputs,
            self.0.waveform_cache.clone(),
        ))))
    }

    async fn delete(&self, request: Request<rpc::ProjectId>) -> Reply<rpc::Empty> {
        let project = uuid(&request.into_inner().project)?;
        let guard = self.0.media_lifecycle.clone().write_owned().await;
        let live = self.0.live.clone();
        self.store(move |store| {
            let _guard = guard;
            store.delete(project)?;
            live.remove_project(project);
            Ok(())
        })
        .await?;
        Ok(Response::new(rpc::Empty {}))
    }

    async fn publish(&self, request: Request<rpc::PublishRequest>) -> Reply<rpc::Revision> {
        let request = request.into_inner();
        if request.protocol != SERVER_PROTOCOL {
            return Err(Status::failed_precondition(
                "Update Shrimply before editing this shared project",
            ));
        }
        let project = uuid(&request.project)?;
        let operation_id = uuid(&request.operation)?;
        validate_payload_size(&request.document)?;
        let label = request.label.trim().to_owned();
        if label.len() > 256 || label.chars().any(char::is_control) {
            return Err(Status::invalid_argument("invalid project edit label"));
        }
        let document = request.document;
        let (previous, root) = self
            .store(move |store| store.publication_base(project))
            .await?;
        let path = self.0.database.clone();
        let next = blocking(move || {
            let mut db = history_connection(&path)?;
            let read = db.transaction()?;
            let id = project.to_string();
            let reader = history::Reader {
                db: &read,
                project: &id,
            };
            PreparedDocument::parse(&document, Some((reader, &previous, root)))
        })
        .await?;
        let publication = PublishRequest {
            operation_id,
            operation_digest: request.operation_digest,
            base_revision: request.base_revision,
            project: next,
            media: request.media,
            label: if label.is_empty() {
                "Edit project".into()
            } else {
                label
            },
        };
        let revision = self
            .store(move |store| store.publish(project, publication))
            .await?;
        Ok(Response::new(rpc::Revision { revision }))
    }

    async fn list_revisions(
        &self,
        request: Request<rpc::RevisionListRequest>,
    ) -> Reply<rpc::RevisionList> {
        let request = request.into_inner();
        let id = uuid(&request.project)?;
        let path = self.0.database.clone();
        let page = blocking(move || {
            let db = history_connection(&path)?;
            let key = id.to_string();
            let exists = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)",
                [&key],
                |row| row.get::<_, bool>(0),
            )?;
            if !exists {
                return Err(Failure::Missing);
            }
            history::list(&db, &key, request.before, request.limit)
        })
        .await?;
        Ok(Response::new(page))
    }

    async fn get_revision(&self, request: Request<rpc::RevisionId>) -> Reply<rpc::Document> {
        let request = request.into_inner();
        let id = uuid(&request.project)?;
        let path = self.0.database.clone();
        blocking(move || {
            let mut db = history_connection(&path)?;
            let read = db.transaction()?;
            let prepared = PreparedDocument::history(&read, id, request.revision)?;
            Ok(document_reply(shrimply_project_protocol::ProjectVersion {
                revision: request.revision,
                project: Arc::new(prepared.document),
            }))
        })
        .await?
    }

    async fn name_revision(&self, request: Request<rpc::RevisionName>) -> Reply<rpc::RevisionInfo> {
        let request = request.into_inner();
        let version = request
            .version
            .ok_or_else(|| Status::invalid_argument("missing revision"))?;
        let project = uuid(&version.project)?;
        let result = self
            .store(move |store| store.name_revision(project, version.revision, &request.name))
            .await?;
        Ok(Response::new(result))
    }

    async fn restore_revision(
        &self,
        request: Request<rpc::RevisionRestore>,
    ) -> Reply<rpc::Revision> {
        let request = request.into_inner();
        let version = request
            .version
            .ok_or_else(|| Status::invalid_argument("missing revision"))?;
        let id = uuid(&version.project)?;
        let operation_id = uuid(&request.operation)?;
        let path = self.0.database.clone();
        let from = version.revision;
        let base = request.expected_head;
        let project = blocking(move || {
            let mut db = history_connection(&path)?;
            let read = db.transaction()?;
            PreparedDocument::history(&read, id, from)
        })
        .await?;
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
        let revision = self
            .store(move |store| store.publish(id, publication))
            .await?;
        Ok(Response::new(rpc::Revision { revision }))
    }

    async fn operation_receipt(&self, request: Request<rpc::Operation>) -> Reply<rpc::Revision> {
        let request = request.into_inner();
        let (project, operation) = (uuid(&request.project)?, uuid(&request.operation)?);
        let revision = self
            .store(move |store| store.receipt(project, operation))
            .await?
            .ok_or_else(|| status(Failure::Missing))?;
        Ok(Response::new(rpc::Revision { revision }))
    }

    async fn sync(&self, request: Request<rpc::ProjectValue>) -> Reply<rpc::Value> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        let request: SyncRequest<Presence> = decode_value(&request.msgpack)?;
        let mut sync = self
            .store(move |store| {
                store.sync(
                    project,
                    request.revision,
                    request.presence.into_iter().chain(request.participants),
                )
            })
            .await?;
        let (mesh, sessions, recordings) = self.0.live.snapshot(project);
        sync.mesh_devices = mesh;
        sync.active_live_sessions = sessions;
        sync.live_recordings = recordings;
        sync.server_version = Some(self.0.version.clone());
        value_reply(&sync)
    }

    async fn register_node(&self, request: Request<rpc::ProjectValue>) -> Reply<rpc::Empty> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        let node: MeshHostDevices = decode_value(&request.msgpack)?;
        self.project_exists(project).await?;
        self.0.live.upsert_node(project, node);
        Ok(Response::new(rpc::Empty {}))
    }

    async fn unregister_node(&self, request: Request<rpc::Node>) -> Reply<rpc::Empty> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        self.project_exists(project).await?;
        self.0.live.remove_node(project, &request.host);
        Ok(Response::new(rpc::Empty {}))
    }

    async fn announce_live(&self, request: Request<rpc::LiveAnnouncement>) -> Reply<rpc::Control> {
        let request = request.into_inner();
        let id = request
            .live
            .ok_or_else(|| Status::invalid_argument("missing live session ID"))?;
        let publisher = uuid(&id.publisher)?;
        let (project, item) = self.live_id(id).await?;
        let mut summary: LiveSessionSummary = decode_value(&request.msgpack)?;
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
        Ok(Response::new(rpc::Empty {}))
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
        Ok(Response::new(rpc::Empty {}))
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
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        self.project_exists(project).await?;
        self.0
            .live
            .stop_recording(project, uuid(&request.recording_id)?, request.finalized);
        Ok(Response::new(rpc::Empty {}))
    }

    async fn publish_live(
        &self,
        request: Request<Streaming<rpc::LiveUpload>>,
    ) -> Reply<rpc::Empty> {
        use rpc::live_upload::Packet;

        let mut stream = request.into_inner();
        let Some(Packet::Start(id)) = next_upload(&mut stream)
            .await?
            .and_then(|message| message.packet)
        else {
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
        Ok(Response::new(rpc::Empty {}))
    }

    type SubscribeLiveStream = Outgoing<rpc::LiveFrame>;

    async fn subscribe_live(
        &self,
        request: Request<rpc::LiveId>,
    ) -> Reply<Self::SubscribeLiveStream> {
        let (project, item) = self.live_id(request.into_inner()).await?;
        let channel = self.0.live.channel(project, item).map_err(status)?;
        Ok(Response::new(Box::pin(channel.subscribe().map(Ok))))
    }

    async fn stat_blob(&self, request: Request<rpc::BlobId>) -> Reply<rpc::Blob> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        let digest = request.digest;
        let result = self
            .store(move |store| store.media(project, &digest))
            .await?;
        Ok(Response::new(result))
    }

    async fn blob_metadata(&self, request: Request<rpc::BlobId>) -> Reply<rpc::Value> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        let digest = request.digest;
        let _guard = self.0.media_lifecycle.read().await;
        let key = digest.clone();
        let (blob, metadata) = self
            .store(move |store| Ok((store.media(project, &key)?, store.blob_metadata(&key)?)))
            .await?;
        let msgpack = if let Some(metadata) = metadata {
            metadata
        } else {
            let blobs = self.0.blobs.clone();
            let probe = blob.clone();
            let metadata = blocking(move || blobs.probe(&probe.digest, probe.length)).await?;
            self.store(move |store| {
                store.record_blob_metadata(&digest, &metadata)?;
                Ok(metadata)
            })
            .await?
        };
        let mut info: shrimply_media_info::FileInfo =
            decode(&msgpack).map_err(|error| status(Failure::Storage(error.to_string())))?;
        info.file.file_name = blob.original_filename;
        info.file.display_name = Some(blob.display_name);
        info.file.extension = info
            .file
            .file_name
            .as_deref()
            .and_then(|name| Path::new(name).extension())
            .and_then(|ext| ext.to_str())
            .map(str::to_owned);
        value_reply(&info)
    }

    async fn resolve_http_asset(
        &self,
        request: Request<rpc::HttpAssetRequest>,
    ) -> Reply<rpc::HttpAsset> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        let url = http_asset_url(&request.url)?;
        let asset = self
            .store(move |store| store.resolve_http_asset(project, url, &request.lease))
            .await?;
        Ok(Response::new(asset))
    }

    async fn finish_http_asset(
        &self,
        request: Request<rpc::HttpAssetCapture>,
    ) -> Reply<rpc::HttpAsset> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        let url = http_asset_url(&request.url)?;
        let asset = self
            .store(move |store| {
                store.finish_http_asset(project, url, &request.lease, request.digest.as_deref())
            })
            .await?;
        Ok(Response::new(asset))
    }

    async fn list_http_assets(&self, request: Request<rpc::ProjectId>) -> Reply<rpc::HttpAssets> {
        let project = uuid(&request.into_inner().project)?;
        let assets = self.store(move |store| store.http_assets(project)).await?;
        Ok(Response::new(rpc::HttpAssets { assets }))
    }

    async fn upload_progress(&self, request: Request<rpc::BlobId>) -> Reply<rpc::UploadReceipt> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        let progress = self.upload_status(project, request.digest).await?;
        Ok(Response::new(progress))
    }

    async fn upload_blob(
        &self,
        request: Request<Streaming<rpc::BlobUpload>>,
    ) -> Reply<rpc::UploadReceipt> {
        use rpc::blob_upload::Packet;

        let mut stream = request.into_inner();
        let Some(Packet::Start(range)) = next_upload(&mut stream)
            .await?
            .and_then(|message| message.packet)
        else {
            return Err(Status::invalid_argument(
                "upload must start with a blob and offset",
            ));
        };
        if range.offset.checked_add(range.length) != Some(range.total) {
            return Err(Status::invalid_argument("invalid upload range"));
        }
        let blob = range
            .blob
            .ok_or_else(|| Status::invalid_argument("missing blob ID"))?;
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
                .filter(|&next| next <= range.total)
                .ok_or_else(|| Status::invalid_argument("invalid media chunk size"))?;
            if !final_chunk.is_empty()
                || chunk.data.is_empty()
                || chunk.data.len() > UPLOAD_CHUNK_BYTES
            {
                return Err(Status::invalid_argument("invalid media chunk size"));
            }
            if next == range.total {
                // Commit only after a clean end of stream. Earlier chunks are already durable.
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
        let progress = self.append(&upload, offset, final_chunk).await?;
        Ok(Response::new(progress))
    }

    type ReadBlobStream = Outgoing<rpc::Chunk>;

    async fn read_blob(&self, request: Request<rpc::BlobRange>) -> Reply<Self::ReadBlobStream> {
        let range = request.into_inner();
        let blob = range
            .blob
            .ok_or_else(|| Status::invalid_argument("missing blob ID"))?;
        let project = uuid(&blob.project)?;
        let _guard = self.0.media_lifecycle.read().await;
        let digest = blob.digest.clone();
        let metadata = self
            .store(move |store| store.media(project, &digest))
            .await?;
        if range.total != metadata.length {
            return Err(Status::invalid_argument("invalid media length"));
        }
        let file = self
            .0
            .blobs
            .read(&blob.digest, range.offset, range.length, range.total)
            .await
            .map_err(status)?;
        let stream = tokio_util::io::ReaderStream::with_capacity(file, TRANSFER_CHUNK_BYTES);
        Ok(Response::new(Box::pin(stream.map(|chunk| {
            chunk
                .map(|data| rpc::Chunk { data })
                .map_err(|error| status(Failure::Storage(error.to_string())))
        }))))
    }
}

fn verify<T>(key: &hmac::Key, request: &Request<T>, tag: &hmac::Tag) -> bool {
    let authorization = request
        .metadata()
        .get("authorization")
        .map_or(&[][..], |value| value.as_encoded_bytes());
    hmac::verify(key, authorization, tag.as_ref()).is_ok()
}

async fn next_upload<T>(stream: &mut Streaming<T>) -> Result<Option<T>, Status> {
    tokio::time::timeout(UPLOAD_IDLE_TIMEOUT, stream.message())
        .await
        .map_err(|_| Status::deadline_exceeded("upload stopped sending data"))?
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
    decode(bytes).map_err(|error| Status::invalid_argument(error.to_string()))
}

fn validate_payload_size(bytes: &[u8]) -> Result<(), Status> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(Status::resource_exhausted(
            "project payload exceeds the maximum size",
        ));
    }
    Ok(())
}

fn history_connection(path: &Path) -> Result<rusqlite::Connection, Failure> {
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_secs(5))?;
    Ok(db)
}

fn encode_value(value: &impl Serialize) -> Result<Vec<u8>, Status> {
    encode(value).map_err(|error| status(Failure::Storage(error.to_string())))
}

fn value_reply(value: &impl Serialize) -> Reply<rpc::Value> {
    Ok(Response::new(rpc::Value {
        msgpack: encode_value(value)?,
    }))
}

fn document_reply(
    value: shrimply_project_protocol::ProjectVersion<Document>,
) -> Reply<rpc::Document> {
    Ok(Response::new(rpc::Document {
        revision: value.revision,
        document: encode_value(value.project.as_ref())?,
    }))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Status> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| status(Failure::Storage(error.to_string())))?
        .map_err(status)
}

fn status(error: Failure) -> Status {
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
