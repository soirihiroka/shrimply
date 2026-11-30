use std::{
    io,
    net::SocketAddr,
    path::Path,
    pin::Pin,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    routing::{get, post},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use bytes::Bytes;
use futures_util::{SinkExt, Stream, StreamExt};
use http::StatusCode;
use ring::hmac;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use shrimply_project_protocol::{
    LiveRecordingSessionState, LiveSessionSummary, MeshHostDevices, PublishRequest, ServerVersion,
    SyncRequest, UPLOAD_CHUNK_BYTES,
    grpc::{
        CONNECTION_WINDOW_BYTES, MAX_DOCUMENT_BYTES, MAX_RPC_BYTES, REVISION_METADATA,
        STREAM_WINDOW_BYTES, TRANSFER_CHUNK_BYTES, validate_live_frame,
    },
    rtc::{MAX_SDP_BYTES, Rtc, SIGNAL_PATH},
};
use shrimply_rpc::{decode, encode, project as rpc};
use tokio::{
    io::DuplexStream,
    net::TcpListener,
    sync::{RwLock, Semaphore, mpsc},
};
use tonic::{Request, Response, Status, Streaming, transport::Server};
use uuid::Uuid;

use crate::{
    live::LiveHub,
    media::BlobStore,
    store::{Failure, Presence, Store},
};

type Outgoing<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;
type Reply<T> = Result<Response<T>, Status>;
const UPLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

struct Authority {
    version: ServerVersion,
    store: Mutex<Store>,
    blobs: Arc<BlobStore>,
    live: Arc<LiveHub>,
    rtc: Rtc,
    media_lifecycle: Arc<RwLock<()>>,
    signing_key: hmac::Key,
    password: hmac::Tag,
    session: hmac::Tag,
    sign_in: rpc::Session,
    login_attempts: Semaphore,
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
    let listener = TcpListener::bind(address)
        .await
        .map_err(|error| error.to_string())?;
    let address = listener.local_addr().map_err(|error| error.to_string())?;
    let rtc = Rtc::server(address)
        .await
        .map_err(|error| format!("could not bind WebRTC UDP {address}: {error}"))?;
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
        blobs,
        live: Arc::new(LiveHub::default()),
        rtc,
        media_lifecycle: Arc::new(RwLock::new(())),
        signing_key,
        password: password_tag,
        session,
        sign_in: rpc::Session { token },
        login_attempts: Semaphore::new(4),
    });
    eprintln!("Project server listening on {address} (TCP signaling, UDP WebRTC)");

    let metadata = authority.version.clone();
    let (incoming, mut connections) = mpsc::channel(32);
    let routes = Router::new()
        .route("/v1", get(move || async move { Json(metadata) }))
        .route(SIGNAL_PATH, post(signal))
        .layer(DefaultBodyLimit::max(MAX_SDP_BYTES))
        .with_state(Signaling {
            rtc: authority.rtc.clone(),
            incoming,
        });
    let login =
        rpc::project_sign_in_server::ProjectSignInServer::new(ProjectRpc(authority.clone()))
            .max_decoding_message_size(1024);
    let service =
        rpc::project_service_server::ProjectServiceServer::new(ProjectRpc(authority.clone()))
            .max_decoding_message_size(MAX_RPC_BYTES)
            .max_encoding_message_size(MAX_RPC_BYTES);
    let service = tonic::service::interceptor::InterceptedService::new(
        service,
        move |request: Request<()>| {
            if !verify(&authority.signing_key, &request, &authority.session) {
                return Err(Status::unauthenticated(
                    "Sign in to this project server again",
                ));
            }
            Ok(request)
        },
    );
    let transport = Server::builder()
        .initial_stream_window_size(STREAM_WINDOW_BYTES)
        .initial_connection_window_size(CONNECTION_WINDOW_BYTES)
        .add_service(login)
        .add_service(service)
        .serve_with_incoming(futures_util::stream::poll_fn(|cx| {
            connections.poll_recv(cx)
        }));
    tokio::try_join!(
        async {
            axum::serve(listener, routes)
                .await
                .map_err(|error| error.to_string())
        },
        async { transport.await.map_err(|error| error.to_string()) },
    )?;
    Ok(())
}

#[derive(Clone)]
struct Signaling {
    rtc: Rtc,
    incoming: mpsc::Sender<io::Result<DuplexStream>>,
}

async fn signal(State(signaling): State<Signaling>, offer: String) -> Result<String, StatusCode> {
    let slot = signaling
        .incoming
        .try_reserve_owned()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let peer = signaling
        .rtc
        .peer()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let answer = peer
        .answer(offer)
        .await
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    tokio::spawn(async move {
        if let Ok(data) = peer.open().await {
            slot.send(Ok(data.into_io()));
        }
    });
    Ok(answer)
}

struct ProjectRpc(Arc<Authority>);

impl ProjectRpc {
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
        project: Uuid,
        digest: &str,
        offset: u64,
        total: u64,
        bytes: Bytes,
    ) -> Result<rpc::UploadReceipt, Status> {
        let guard = self.0.media_lifecycle.clone().read_owned().await;
        self.project_exists(project).await?;
        let blobs = self.0.blobs.clone();
        let digest = digest.to_owned();
        blocking(move || {
            let _guard = guard;
            blobs.append(project, &digest, offset, total, &bytes)
        })
        .await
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
        let document = decode_value(&request.document)?;
        let version = self
            .store(move |store| store.create(project, document))
            .await?;
        document_reply(version)
    }

    async fn get(&self, request: Request<rpc::ProjectId>) -> Reply<rpc::Document> {
        let project = uuid(&request.into_inner().project)?;
        document_reply(self.store(move |store| store.get(project)).await?)
    }

    async fn delete(&self, request: Request<rpc::ProjectId>) -> Reply<rpc::Empty> {
        let project = uuid(&request.into_inner().project)?;
        let guard = self.0.media_lifecycle.clone().write_owned().await;
        let blobs = self.0.blobs.clone();
        let live = self.0.live.clone();
        self.store(move |store| {
            let _guard = guard;
            store.delete(project)?;
            live.remove_project(project);
            blobs.remove_project(project)
        })
        .await?;
        Ok(Response::new(rpc::Empty {}))
    }

    async fn publish(&self, request: Request<rpc::PublishRequest>) -> Reply<rpc::Revision> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        let publication = PublishRequest {
            operation_id: uuid(&request.operation)?,
            operation_digest: request.operation_digest,
            base_revision: request.base_revision,
            project: decode_value(&request.document)?,
            media: request.media,
        };
        let revision = self
            .store(move |store| store.publish(project, publication))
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
        let (mesh, sessions, recording) = self.0.live.snapshot(project);
        sync.mesh_devices = mesh;
        sync.active_live_sessions = sessions;
        sync.live_recording = recording;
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

    async fn start_recording(&self, request: Request<rpc::ProjectValue>) -> Reply<rpc::Value> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        let recording: LiveRecordingSessionState = decode_value(&request.msgpack)?;
        self.project_exists(project).await?;
        value_reply(&self.0.live.start_recording(project, recording))
    }

    async fn stop_recording(&self, request: Request<rpc::Node>) -> Reply<rpc::Value> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        self.project_exists(project).await?;
        value_reply(&self.0.live.stop_recording(project, request.host))
    }

    async fn connect_live(&self, request: Request<rpc::LiveOffer>) -> Reply<rpc::LiveAnswer> {
        let request = request.into_inner();
        if request.sdp.len() > MAX_SDP_BYTES {
            return Err(Status::invalid_argument("WebRTC offer is too large"));
        }
        let id = request
            .live
            .ok_or_else(|| Status::invalid_argument("missing live session ID"))?;
        let publisher = !id.publisher.is_empty();
        let channel = if publisher {
            self.publisher(id).await?
        } else {
            let (project, item) = self.live_id(id).await?;
            self.0.live.channel(project, item).map_err(status)?
        };
        let peer = self
            .0
            .rtc
            .peer()
            .await
            .map_err(|error| Status::internal(error.to_string()))?;
        let sdp = peer
            .answer(request.sdp)
            .await
            .map_err(|error| Status::invalid_argument(error.to_string()))?;
        tokio::spawn(async move {
            let data = tokio::select! {
                _ = channel.closed() => return,
                data = peer.open() => data,
            };
            let Ok(data) = data else { return };
            let mut data = data.into_live();
            if publisher {
                let generation = channel.begin_publish();
                loop {
                    let next = tokio::select! {
                        _ = channel.closed() => return,
                        next = tokio::time::timeout(UPLOAD_IDLE_TIMEOUT, data.next()) => next,
                    };
                    let Ok(Some(Ok(frame))) = next else { return };
                    let Ok(codec) = validate_live_frame(&frame) else {
                        return;
                    };
                    if !channel.push_frame(generation, frame, codec) {
                        return;
                    }
                }
            } else {
                let mut frames = std::pin::pin!(channel.subscribe());
                loop {
                    let frame = tokio::select! {
                        _ = data.next() => return,
                        frame = frames.next() => frame,
                    };
                    let Some(frame) = frame else {
                        let _ = data.close().await;
                        return;
                    };
                    if data.send(frame).await.is_err() {
                        return;
                    }
                }
            }
        });
        Ok(Response::new(rpc::LiveAnswer { sdp }))
    }

    async fn stat_blob(&self, request: Request<rpc::BlobId>) -> Reply<rpc::Blob> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        self.project_exists(project).await?;
        let blobs = self.0.blobs.clone();
        let digest = request.digest;
        let result = blocking(move || {
            Ok(rpc::Blob {
                length: blobs.length(project, &digest)?,
                digest,
            })
        })
        .await?;
        Ok(Response::new(result))
    }

    async fn upload_progress(&self, request: Request<rpc::BlobId>) -> Reply<rpc::UploadReceipt> {
        let request = request.into_inner();
        let project = uuid(&request.project)?;
        self.project_exists(project).await?;
        let blobs = self.0.blobs.clone();
        let progress = blocking(move || blobs.progress(project, &request.digest)).await?;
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
        let project = uuid(&blob.project)?;
        self.project_exists(project).await?;
        let blobs = self.0.blobs.clone();
        let digest = blob.digest.clone();
        let progress = blocking(move || blobs.progress(project, &digest)).await?;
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
            let progress = self
                .append(project, &blob.digest, offset, range.total, chunk.data)
                .await?;
            if progress.complete || progress.offset != next {
                return Ok(Response::new(progress));
            }
            offset = next;
        }
        if offset + final_chunk.len() as u64 != range.total {
            return Err(Status::invalid_argument("incomplete media upload"));
        }
        let progress = self
            .append(project, &blob.digest, offset, range.total, final_chunk)
            .await?;
        Ok(Response::new(progress))
    }

    type ReadBlobStream = Outgoing<rpc::Chunk>;

    async fn read_blob(&self, request: Request<rpc::BlobRange>) -> Reply<Self::ReadBlobStream> {
        let range = request.into_inner();
        let blob = range
            .blob
            .ok_or_else(|| Status::invalid_argument("missing blob ID"))?;
        let project = uuid(&blob.project)?;
        self.project_exists(project).await?;
        let file = self
            .0
            .blobs
            .read(
                project,
                &blob.digest,
                range.offset,
                range.length,
                range.total,
            )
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

fn decode_value<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Status> {
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(Status::resource_exhausted(
            "project payload exceeds the maximum size",
        ));
    }
    decode(bytes).map_err(|error| Status::invalid_argument(error.to_string()))
}

fn encode_value(value: &impl Serialize) -> Result<Vec<u8>, Status> {
    encode(value).map_err(|error| status(Failure::Storage(error.to_string())))
}

fn value_reply(value: &impl Serialize) -> Reply<rpc::Value> {
    Ok(Response::new(rpc::Value {
        msgpack: encode_value(value)?,
    }))
}

fn document_reply(value: shrimply_project_protocol::ProjectVersion<Value>) -> Reply<rpc::Document> {
    Ok(Response::new(rpc::Document {
        revision: value.revision,
        document: encode_value(&value.project)?,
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
