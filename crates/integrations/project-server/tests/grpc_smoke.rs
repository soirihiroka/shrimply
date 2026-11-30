//! Run against the disposable project-server container in hosted CI.
use std::{env, io, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt, stream};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use shrimply_project_protocol::{
    LiveSessionSummary, LiveStreamKind, ProjectVersion, SERVER_PROTOCOL, ServerVersion,
    SyncResponse, UPLOAD_CHUNK_BYTES,
    grpc::{MAX_RPC_BYTES, REVISION_METADATA, TRANSFER_CHUNK_BYTES},
    rtc::{LiveIo, Rtc, SIGNAL_PATH},
};
use shrimply_resource_pipeline::fingerprint;
use shrimply_rpc::{decode, encode, project as rpc};
use tonic::{
    Code, Request,
    transport::{Channel, Endpoint},
};
use uuid::Uuid;

type Client = rpc::project_service_client::ProjectServiceClient<Channel>;

fn authorized<T>(token: &str, message: T) -> Request<T> {
    let mut request = Request::new(message);
    request
        .metadata_mut()
        .insert("authorization", token.parse().unwrap());
    request
}

async fn channel(endpoint: &str) -> Channel {
    let signal = format!("{}{}", endpoint.trim_end_matches('/'), SIGNAL_PATH);
    Endpoint::from_static("http://localhost")
        .connect_timeout(Duration::from_secs(15))
        .connect_with_connector(tower::service_fn(move |_: http::Uri| {
            let url = signal.clone();
            async move {
                Rtc::client()
                    .connect_rpc(async move |offer| {
                        reqwest::Client::new()
                            .post(url)
                            .body(offer)
                            .send()
                            .await
                            .and_then(reqwest::Response::error_for_status)
                            .map_err(io::Error::other)?
                            .text()
                            .await
                            .map_err(io::Error::other)
                    })
                    .await
                    .map(TokioIo::new)
            }
        }))
        .await
        .unwrap()
}

async fn live_peer(client: &mut Client, token: &str, live: rpc::LiveId) -> LiveIo {
    let peer = Rtc::client().peer().await.unwrap();
    let answer = client
        .connect_live(authorized(
            token,
            rpc::LiveOffer {
                live: Some(live),
                sdp: peer.offer().await.unwrap(),
            },
        ))
        .await
        .unwrap()
        .into_inner();
    peer.accept(answer.sdp).await.unwrap();
    peer.open().await.unwrap().into_live()
}

async fn sign_in(channel: Channel, password: &str) -> Result<String, tonic::Status> {
    let username = env::var("SHRIMPLY_PROJECT_SERVER_USERNAME").unwrap();
    let authorization = format!(
        "Basic {}",
        STANDARD.encode(format!("{username}:{password}"))
    );
    let reply = rpc::project_sign_in_client::ProjectSignInClient::new(channel)
        .sign_in(authorized(&authorization, rpc::Empty {}))
        .await?;
    Ok(format!("Bearer {}", reply.into_inner().token))
}

fn chunks(data: &[u8]) -> Vec<rpc::BlobUpload> {
    use rpc::blob_upload::Packet;

    data.chunks(UPLOAD_CHUNK_BYTES)
        .map(|data| rpc::BlobUpload {
            packet: Some(Packet::Chunk(rpc::Chunk {
                data: Bytes::copy_from_slice(data),
            })),
        })
        .collect()
}

fn upload_header(blob: rpc::BlobId, offset: usize, length: usize) -> rpc::BlobUpload {
    rpc::BlobUpload {
        packet: Some(rpc::blob_upload::Packet::Start(rpc::BlobRange {
            blob: Some(blob),
            offset: offset as u64,
            length: (length - offset) as u64,
            total: length as u64,
        })),
    }
}

#[tokio::test]
#[ignore = "requires the project-server smoke container"]
async fn two_clients() {
    tokio::time::timeout(Duration::from_secs(25), exercise())
        .await
        .unwrap();
}

async fn exercise() {
    let endpoint = env::var("SHRIMPLY_SMOKE_ENDPOINT").unwrap();
    let password = env::var("SHRIMPLY_PROJECT_SERVER_PASSWORD").unwrap();
    let (alice_channel, bob_channel) = tokio::join!(channel(&endpoint), channel(&endpoint));
    let mut alice = Client::new(alice_channel.clone()).max_decoding_message_size(MAX_RPC_BYTES);
    let mut bob = Client::new(bob_channel.clone()).max_decoding_message_size(MAX_RPC_BYTES);
    assert_eq!(
        alice.catalog(rpc::Empty {}).await.unwrap_err().code(),
        Code::Unauthenticated
    );
    assert_eq!(
        sign_in(alice_channel.clone(), "wrong")
            .await
            .unwrap_err()
            .code(),
        Code::Unauthenticated
    );
    let (a, b) = tokio::join!(
        sign_in(alice_channel, &password),
        sign_in(bob_channel, &password)
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    let catalog = alice
        .catalog(authorized(&a, rpc::Empty {}))
        .await
        .unwrap()
        .into_inner();
    assert!(catalog.projects.is_empty());
    assert_eq!(catalog.server_name.as_deref(), Some("project-server-smoke"));

    let project = Uuid::new_v4().to_string();
    let project_id = rpc::ProjectId {
        project: project.clone(),
    };
    let source = json!({"name": "Smoke"});
    let initial = alice
        .create(authorized(
            &a,
            rpc::CreateRequest {
                project: project.clone(),
                document: encode(&source).unwrap(),
            },
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(initial.revision, 0);

    let presence = [("Alice", "1/2"), ("Bob", "3/4")].map(|(name, position)| {
        json!({
            "id": Uuid::new_v4(), "name": name, "position": position, "playing": true,
            "scope": {"sequence_path": []}, "clips": [], "tracks": [],
        })
    });
    let sync = |revision, presence: &Value| rpc::ProjectValue {
        project: project.clone(),
        msgpack: encode(&json!({"revision": revision, "participants": [presence]})).unwrap(),
    };
    alice
        .sync(authorized(&a, sync(0, &presence[0])))
        .await
        .unwrap();
    let seen = bob
        .sync(authorized(&b, sync(0, &presence[1])))
        .await
        .unwrap()
        .into_inner();
    let seen: SyncResponse<Value, Value> = decode(&seen.msgpack).unwrap();
    assert!(seen.participants.contains(&presence[0]));
    assert!(seen.version.is_none());
    let version: ServerVersion = seen.server_version.unwrap();
    assert_eq!(version.protocol, SERVER_PROTOCOL);

    let data: Vec<u8> = (0..UPLOAD_CHUNK_BYTES + TRANSFER_CHUNK_BYTES + 27)
        .map(|index| (index % 251) as u8)
        .collect();
    let blob = rpc::BlobId {
        project: project.clone(),
        digest: fingerprint::digest(&data),
    };
    let upload = |offset| {
        stream::iter([upload_header(blob.clone(), offset, data.len())])
            .chain(stream::iter(chunks(&data[offset..])))
    };
    let operation = Uuid::new_v4().to_string();
    let first = json!({"name": "Smoke", "caption": "Hello"});
    let publish = |operation, revision, document, media| rpc::PublishRequest {
        project: project.clone(),
        operation,
        operation_digest: fingerprint::digest(&encode(&document).unwrap()),
        base_revision: revision,
        document: encode(&document).unwrap(),
        media,
    };
    let publication = publish(
        operation.clone(),
        0,
        first.clone(),
        vec![blob.digest.clone()],
    );
    assert_eq!(
        alice
            .publish(authorized(&a, publication.clone()))
            .await
            .unwrap_err()
            .code(),
        Code::InvalidArgument,
    );

    let partial = stream::iter([upload_header(blob.clone(), 0, data.len())])
        .chain(stream::iter(chunks(&data[..UPLOAD_CHUNK_BYTES])))
        .chain(stream::pending());
    let mut interrupted = alice.clone();
    let request = authorized(&a, partial);
    let interrupted = tokio::spawn(async move { interrupted.upload_blob(request).await });
    loop {
        let progress = bob
            .upload_progress(authorized(&b, blob.clone()))
            .await
            .unwrap()
            .into_inner();
        if progress.offset as usize == UPLOAD_CHUNK_BYTES {
            assert!(!progress.complete);
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    interrupted.abort();
    let _ = interrupted.await;
    let receipt = alice
        .upload_blob(authorized(&a, upload(UPLOAD_CHUNK_BYTES)))
        .await
        .unwrap()
        .into_inner();
    assert!(receipt.complete);
    assert_eq!(receipt.offset, data.len() as u64);

    let offset = TRANSFER_CHUNK_BYTES - 3;
    let length = TRANSFER_CHUNK_BYTES + 9;
    let blob_stat = bob
        .stat_blob(authorized(&b, blob.clone()))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(blob_stat.digest, blob.digest);
    assert_eq!(blob_stat.length, data.len() as u64);
    let mut range = bob
        .read_blob(authorized(
            &b,
            rpc::BlobRange {
                blob: Some(blob.clone()),
                offset: offset as u64,
                length: length as u64,
                total: blob_stat.length,
            },
        ))
        .await
        .unwrap()
        .into_inner();
    let mut actual = Vec::new();
    while let Some(chunk) = range.message().await.unwrap() {
        actual.extend_from_slice(&chunk.data);
    }
    assert_eq!(actual, &data[offset..offset + length]);

    for _ in 0..2 {
        assert_eq!(
            alice
                .publish(authorized(&a, publication.clone()))
                .await
                .unwrap()
                .into_inner()
                .revision,
            1
        );
    }
    assert_eq!(
        bob.operation_receipt(authorized(
            &b,
            rpc::Operation {
                project: project.clone(),
                operation
            }
        ))
        .await
        .unwrap()
        .into_inner()
        .revision,
        1,
    );
    let conflict = publish(
        Uuid::new_v4().to_string(),
        0,
        json!({"name": "Outdated"}),
        vec![],
    );
    let conflict = bob.publish(authorized(&b, conflict)).await.unwrap_err();
    assert_eq!(conflict.code(), Code::Aborted);
    assert_eq!(conflict.metadata().get(REVISION_METADATA).unwrap(), "1");
    let latest = bob
        .sync(authorized(&b, sync(0, &presence[1])))
        .await
        .unwrap()
        .into_inner();
    let latest: SyncResponse<Value, Value> = decode(&latest.msgpack).unwrap();
    let ProjectVersion {
        revision,
        project: document,
    } = latest.version.unwrap();
    assert_eq!(revision, 1);
    assert_eq!(*document, first);

    let merged = json!({"name": "Smoke", "caption": "Hello", "label": "Bob"});
    let publication = publish(
        Uuid::new_v4().to_string(),
        1,
        merged.clone(),
        vec![blob.digest],
    );
    assert_eq!(
        bob.publish(authorized(&b, publication))
            .await
            .unwrap()
            .into_inner()
            .revision,
        2,
    );
    let latest = alice
        .get(authorized(&a, project_id.clone()))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(latest.revision, 2);
    assert_eq!(decode::<Value>(&latest.document).unwrap(), merged);

    live(&mut alice, &a, &mut bob, &b, &project).await;
    alice
        .delete(authorized(&a, project_id.clone()))
        .await
        .unwrap();
    assert_eq!(
        bob.get(authorized(&b, project_id))
            .await
            .unwrap_err()
            .code(),
        Code::NotFound
    );
}

async fn live(alice: &mut Client, a: &str, bob: &mut Client, b: &str, project: &str) {
    let item_id = Uuid::new_v4();
    let summary = LiveSessionSummary {
        item_id,
        host_id: "Alice".into(),
        host_name: "Alice".into(),
        kind: LiveStreamKind::Video,
        codec: None,
        width: 0,
        height: 0,
        peak_db: None,
        subscriber_count: 0,
    };
    let id = rpc::LiveId {
        project: project.into(),
        item: item_id.to_string(),
        publisher: Uuid::new_v4().to_string(),
    };
    let announce = rpc::LiveAnnouncement {
        live: Some(id.clone()),
        msgpack: encode(&summary).unwrap(),
    };
    alice
        .announce_live(authorized(a, announce.clone()))
        .await
        .unwrap();
    let mut control = alice
        .watch_live_control(authorized(a, id.clone()))
        .await
        .unwrap()
        .into_inner();
    assert!(!control.message().await.unwrap().unwrap().streaming_needed);
    let mut viewer = live_peer(
        bob,
        b,
        rpc::LiveId {
            publisher: String::new(),
            ..id.clone()
        },
    )
    .await;
    let demand = control.message().await.unwrap().unwrap();
    assert!(demand.streaming_needed);
    let frame = |sequence, keyframe, data| rpc::LiveFrame {
        sequence,
        keyframe,
        data,
        ..Default::default()
    };
    for (sequence, size) in [
        (2, 64 * 1024),
        (1, shrimply_project_protocol::MAX_LIVE_FRAME_BYTES),
    ] {
        let mut publisher = live_peer(alice, a, id.clone()).await;
        let keyframe = frame(sequence, true, Bytes::from(vec![7; size]));
        publisher
            .send(frame(0, false, Bytes::from_static(b"encoded")))
            .await
            .unwrap();
        publisher.send(keyframe.clone()).await.unwrap();
        assert_eq!(
            viewer
                .next()
                .await
                .expect("viewer closed before relaying the frame")
                .unwrap(),
            keyframe
        );
        publisher.close().await.unwrap();
    }
    let replacement = rpc::LiveId {
        publisher: Uuid::new_v4().to_string(),
        ..id.clone()
    };
    bob.announce_live(authorized(
        b,
        rpc::LiveAnnouncement {
            live: Some(replacement.clone()),
            ..announce
        },
    ))
    .await
    .unwrap();
    loop {
        match control.message().await {
            Ok(Some(_)) => continue,
            Err(error) => {
                assert_eq!(error.code(), Code::AlreadyExists);
                break;
            }
            Ok(None) => panic!("replaced publisher received no terminal status"),
        }
    }
    assert!(viewer.next().await.is_none());
    alice.close_live(authorized(a, id)).await.unwrap();
    assert!(
        bob.watch_live_control(authorized(b, replacement.clone()))
            .await
            .is_ok()
    );
    bob.close_live(authorized(b, replacement)).await.unwrap();
}
