//! Run against the disposable project-server container in hosted CI.
use std::{env, path::PathBuf, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use bytes::Bytes;
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Value, json};
use shrimply_project_document::project::{AudioItem, AudioTrack, Project, Time};
use shrimply_project_protocol::{
    LiveRecordingClip, LiveRecordingSessionState, LiveSessionSummary, LiveStreamKind,
    MeshHostDevices, ProjectVersion, ServerVersion, SyncResponse, UPLOAD_CHUNK_BYTES,
    grpc::{MAX_RPC_BYTES, REVISION_METADATA, TRANSFER_CHUNK_BYTES},
};
use shrimply_resource_pipeline::fingerprint;
use shrimply_rpc::{decode, encode, project as rpc};
use tonic::{
    Code, Request,
    transport::{Channel, Endpoint},
};
use uuid::Uuid;

type Client = rpc::project_service_client::ProjectServiceClient<Channel>;

// Match the typed client on the wire even when Ebi enables arbitrary-precision JSON.
fn encode_json(value: &Value) -> Vec<u8> {
    struct Json<'a>(&'a Value);

    impl Serialize for Json<'_> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            match self.0 {
                Value::Number(number) => {
                    if let Some(value) = number.as_i64() {
                        serializer.serialize_i64(value)
                    } else if let Some(value) = number.as_u64() {
                        serializer.serialize_u64(value)
                    } else {
                        serializer.serialize_f64(number.as_f64().expect("fixture number"))
                    }
                }
                Value::Array(items) => serializer.collect_seq(items.iter().map(Self)),
                Value::Object(fields) => {
                    serializer.collect_map(fields.iter().map(|(key, value)| (key, Self(value))))
                }
                scalar => scalar.serialize(serializer),
            }
        }
    }

    encode(&Json(value)).unwrap()
}

fn authorized<T>(token: &str, message: T) -> Request<T> {
    let mut request = Request::new(message);
    request
        .metadata_mut()
        .insert("authorization", token.parse().unwrap());
    request
}

async fn channel(endpoint: &str) -> Channel {
    Endpoint::from_shared(endpoint.to_owned())
        .unwrap()
        .connect_timeout(Duration::from_secs(5))
        .http2_adaptive_window(true)
        .connect()
        .await
        .unwrap()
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

fn upload_header(
    blob: rpc::BlobId,
    offset: usize,
    length: usize,
    filename: &str,
) -> rpc::BlobUpload {
    rpc::BlobUpload {
        packet: Some(rpc::blob_upload::Packet::Start(rpc::BlobRange {
            blob: Some(blob),
            offset: offset as u64,
            length: (length - offset) as u64,
            total: length as u64,
            original_filename: Some(filename.into()),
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
                document: encode_json(&source),
            },
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(initial.revision, 0);

    let presence = [
        ("Alice", Time::from_fraction(1, 2)),
        ("Bob", Time::from_fraction(3, 4)),
    ]
    .map(|(name, position)| {
        json!({
            "id": Uuid::new_v4(), "name": name, "position": position, "playing": true,
            "scope": {"sequence_path": []}, "clips": [], "tracks": [],
        })
    });
    let sync = |revision, presence: &Value| rpc::ProjectValue {
        project: project.clone(),
        msgpack: encode_json(&json!({"revision": revision, "participants": [presence]})),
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
    #[derive(Deserialize)]
    struct Participant {
        name: String,
        position: Time,
    }
    let typed: SyncResponse<Value, Participant> = decode(&seen.msgpack).unwrap();
    assert!(typed.participants.iter().any(|participant| {
        participant.name == "Alice" && participant.position == Time::from_fraction(1, 2)
    }));
    let seen: SyncResponse<Value, Value> = decode(&seen.msgpack).unwrap();
    assert!(seen.participants.contains(&presence[0]));
    assert!(seen.version.is_none());
    let version: ServerVersion = seen.server_version.unwrap();
    assert_eq!(version.protocol, shrimply_project_protocol::SERVER_PROTOCOL);

    let clip = Uuid::new_v4();
    let other_clip = Uuid::new_v4();
    let playing = |peer: &Value, is_playing, clips: &[Uuid]| {
        let mut peer = peer.clone();
        peer["playing"] = json!(is_playing);
        peer["playing_live"] = json!(
            clips
                .iter()
                .map(|clip| json!({
                    "item_id": clip, "sequence_path": [], "frame": 10,
                }))
                .collect::<Vec<_>>()
        );
        peer
    };
    let alice_playing = playing(&presence[0], true, &[clip]);
    let bob_playing = playing(&presence[1], true, &[clip, other_clip]);
    alice
        .sync(authorized(&a, sync(0, &alice_playing)))
        .await
        .unwrap();
    let seen = bob
        .sync(authorized(&b, sync(0, &bob_playing)))
        .await
        .unwrap()
        .into_inner();
    let seen: SyncResponse<Value, Value> = decode(&seen.msgpack).unwrap();
    let alice_id = serde_json::from_value::<Uuid>(presence[0]["id"].clone()).unwrap();
    let bob_id = serde_json::from_value::<Uuid>(presence[1]["id"].clone()).unwrap();
    assert!(
        seen.live_playback
            .iter()
            .any(|owner| owner.clip.item_id == clip && owner.participant == alice_id)
    );
    assert!(
        seen.live_playback
            .iter()
            .any(|owner| owner.clip.item_id == other_clip && owner.participant == bob_id)
    );
    let paused = playing(&presence[0], false, &[clip]);
    let mut scrubbing = paused.clone();
    scrubbing["scrubbing"] = json!(true);
    let seen = alice
        .sync(authorized(&a, sync(0, &scrubbing)))
        .await
        .unwrap()
        .into_inner();
    let seen: SyncResponse<Value, Value> = decode(&seen.msgpack).unwrap();
    assert!(
        seen.live_playback
            .iter()
            .any(|owner| owner.clip.item_id == clip && owner.participant == alice_id)
    );
    let seen = alice
        .sync(authorized(&a, sync(0, &paused)))
        .await
        .unwrap()
        .into_inner();
    let seen: SyncResponse<Value, Value> = decode(&seen.msgpack).unwrap();
    assert!(
        seen.live_playback
            .iter()
            .any(|owner| owner.clip.item_id == clip && owner.participant == bob_id)
    );
    let left = playing(&presence[1], true, &[]);
    let seen = bob
        .sync(authorized(&b, sync(0, &left)))
        .await
        .unwrap()
        .into_inner();
    let seen: SyncResponse<Value, Value> = decode(&seen.msgpack).unwrap();
    assert!(seen.live_playback.is_empty());

    let source = MeshHostDevices {
        host_id: "bob".into(),
        host_name: "Bob".into(),
        supports_recording_finalization: true,
        supports_manual_recording: true,
        devices: Vec::new(),
    };
    bob.register_node(authorized(
        &b,
        rpc::ProjectValue {
            project: project.clone(),
            msgpack: encode(&source).unwrap(),
        },
    ))
    .await
    .unwrap();
    let recording = LiveRecordingSessionState {
        recording_id: Uuid::new_v4(),
        start_frame: 9,
        end_frame: 31,
        manual: false,
        stopping: false,
        clip: LiveRecordingClip {
            item_id: Uuid::new_v4(),
            sequence_path: vec![Uuid::new_v4()],
            source_host_id: source.host_id,
            source_device_id: Some("camera".into()),
        },
    };
    let mut other = recording.clone();
    other.recording_id = Uuid::new_v4();
    other.manual = true;
    other.clip.item_id = Uuid::new_v4();
    other.clip.source_device_id = Some("microphone".into());
    for state in [&recording, &other] {
        let request = authorized(
            &a,
            rpc::ProjectValue {
                project: project.clone(),
                msgpack: encode(state).unwrap(),
            },
        );
        if state.manual {
            alice.start_manual_clip_recording(request).await.unwrap();
        } else {
            alice.start_clip_recording(request).await.unwrap();
        }
    }
    let seen = bob
        .sync(authorized(&b, sync(0, &presence[1])))
        .await
        .unwrap()
        .into_inner();
    let seen: SyncResponse<Value, Value> = decode(&seen.msgpack).unwrap();
    assert_eq!(seen.live_recordings.len(), 2);
    assert!(seen.live_recordings.contains(&recording));
    assert!(seen.live_recordings.contains(&other));
    for (id, finalized, remaining, stopping) in [
        (Uuid::new_v4(), false, 2, false),
        (recording.recording_id, false, 2, true),
        (recording.recording_id, true, 1, false),
    ] {
        bob.stop_clip_recording(authorized(
            &b,
            rpc::RecordingId {
                project: project.clone(),
                recording_id: id.to_string(),
                finalized,
            },
        ))
        .await
        .unwrap();
        let seen = bob
            .sync(authorized(&b, sync(0, &presence[1])))
            .await
            .unwrap()
            .into_inner();
        let seen: SyncResponse<Value, Value> = decode(&seen.msgpack).unwrap();
        assert_eq!(seen.live_recordings.len(), remaining);
        assert!(seen.live_recordings.contains(&other));
        assert_eq!(
            seen.live_recordings
                .iter()
                .any(|state| state.recording_id == recording.recording_id && state.stopping),
            stopping
        );
        if stopping {
            let mut restart = recording.clone();
            restart.recording_id = Uuid::new_v4();
            let error = alice
                .start_clip_recording(authorized(
                    &a,
                    rpc::ProjectValue {
                        project: project.clone(),
                        msgpack: encode(&restart).unwrap(),
                    },
                ))
                .await
                .unwrap_err();
            assert_eq!(error.code(), tonic::Code::FailedPrecondition);
        }
    }

    let data: Vec<u8> = (0..UPLOAD_CHUNK_BYTES + TRANSFER_CHUNK_BYTES + 27)
        .map(|index| (index % 251) as u8)
        .collect();
    let blob = rpc::BlobId {
        project: project.clone(),
        digest: fingerprint::digest(&data),
    };
    let upload = |offset| {
        stream::iter([upload_header(
            blob.clone(),
            offset,
            data.len(),
            "smoke_media.mp4",
        )])
        .chain(stream::iter(chunks(&data[offset..])))
    };
    let operation = Uuid::new_v4().to_string();
    let first = json!({"name": "Smoke", "caption": "Hello"});
    let publish = |operation, revision, document, media| {
        let document = encode_json(&document);
        rpc::PublishRequest {
            changes: Vec::new(),
            project: project.clone(),
            operation,
            operation_digest: fingerprint::digest(&document),
            base_revision: revision,
            document,
            media,
            label: "Smoke edit".into(),
            protocol: shrimply_project_protocol::SERVER_PROTOCOL,
        }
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

    let partial = stream::iter([upload_header(
        blob.clone(),
        0,
        data.len(),
        "smoke_media.mp4",
    )])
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
    assert_eq!(blob_stat.display_name, "smoke_media");
    assert_eq!(blob_stat.length, data.len() as u64);
    let mut range = bob
        .read_blob(authorized(
            &b,
            rpc::BlobRange {
                blob: Some(blob.clone()),
                offset: offset as u64,
                length: length as u64,
                total: blob_stat.length,
                original_filename: None,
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

    let first_page = bob
        .list_revisions(authorized(
            &b,
            rpc::RevisionListRequest {
                project: project.clone(),
                before: None,
                limit: 2,
                ..Default::default()
            },
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        first_page
            .revisions
            .iter()
            .map(|version| version.revision)
            .collect::<Vec<_>>(),
        [2, 1]
    );
    assert_eq!(first_page.next_before, Some(1));
    let history = rpc::RevisionId {
        project: project.clone(),
        revision: 1,
    };
    let named = alice
        .name_revision(authorized(
            &a,
            rpc::RevisionName {
                version: Some(history.clone()),
                name: "First shared edit".into(),
                ..Default::default()
            },
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(named.name.as_deref(), Some("First shared edit"));
    let old = bob
        .get_revision(authorized(&b, history.clone()))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(decode::<Value>(&old.document).unwrap(), first);

    live(&mut alice, &a, &mut bob, &b, &project).await;
    let wav = wav_fixture();
    let audio = rpc::BlobId {
        project: project.clone(),
        digest: fingerprint::digest(&wav),
    };
    let upload = stream::iter([upload_header(
        audio.clone(),
        0,
        wav.len(),
        "Source audio.wav",
    )])
    .chain(stream::iter(chunks(&wav)));
    assert!(
        alice
            .upload_blob(authorized(&a, upload))
            .await
            .unwrap()
            .into_inner()
            .complete
    );
    let metadata = alice
        .blob_metadata(authorized(&a, audio.clone()))
        .await
        .unwrap()
        .into_inner();
    let info: shrimply_media_info::FileInfo = decode(&metadata.msgpack).unwrap();
    assert_eq!(info.file.display_name.as_deref(), Some("Source audio"));
    assert_eq!(info.playback_duration(), Some(Time::from_seconds(1)));

    let other_project = Uuid::new_v4().to_string();
    bob.create(authorized(
        &b,
        rpc::CreateRequest {
            project: other_project.clone(),
            document: encode_json(&json!({"name": "Second project"})),
        },
    ))
    .await
    .unwrap();
    let shared_audio = rpc::BlobId {
        project: other_project.clone(),
        digest: audio.digest.clone(),
    };
    assert_eq!(
        bob.stat_blob(authorized(&b, shared_audio.clone()))
            .await
            .unwrap_err()
            .code(),
        Code::NotFound
    );
    let other_upload = stream::iter([upload_header(
        shared_audio.clone(),
        0,
        wav.len(),
        "Other name.wav",
    )])
    .chain(stream::iter(chunks(&wav)));
    assert!(
        bob.upload_blob(authorized(&b, other_upload))
            .await
            .unwrap()
            .into_inner()
            .complete
    );
    let shared = bob
        .stat_blob(authorized(&b, shared_audio.clone()))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(shared.display_name, "Source audio");

    let url = rpc::HttpAssetRequest {
        project: other_project.clone(),
        url: "https://example.invalid/audio.wav".into(),
        lease: String::new(),
    };
    let lease = bob
        .resolve_http_asset(authorized(&b, url.clone()))
        .await
        .unwrap()
        .into_inner()
        .lease
        .unwrap();
    let busy = alice
        .resolve_http_asset(authorized(&a, url.clone()))
        .await
        .unwrap()
        .into_inner();
    assert!(busy.blob.is_none() && busy.lease.is_none());
    bob.finish_http_asset(authorized(
        &b,
        rpc::HttpAssetCapture {
            project: other_project.clone(),
            url: url.url.clone(),
            lease,
            digest: Some(audio.digest.clone()),
        },
    ))
    .await
    .unwrap();
    let captured = alice
        .resolve_http_asset(authorized(&a, url))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(captured.blob.unwrap().digest, audio.digest);

    let item = AudioItem::builder(Time::ZERO, Time::from_seconds(1))
        .source_duration(Time::from_seconds(1))
        .file(PathBuf::from(format!("blobs/{}.wav", audio.digest)))
        .build();
    let mut document = Project {
        audio_tracks: vec![AudioTrack {
            items: vec![item].into(),
            ..Default::default()
        }],
        ..Project::default()
    };
    document
        .text_files
        .write("scenes/title.ebi".into(), "wait(1s)".into(), None)
        .unwrap();
    let publication = publish(
        Uuid::new_v4().to_string(),
        2,
        serde_json::to_value(&document).unwrap(),
        vec![audio.digest],
    );
    alice.publish(authorized(&a, publication)).await.unwrap();
    let waveform = rpc::WaveformKey {
        project: project.clone(),
        key: fingerprint::digest(b"recorded clip waveform"),
    };
    let peaks = vec![0, 4, 12, 255, 24, 3, 0];
    verify_waveform_upload(&mut alice, &a, &mut bob, &b, &waveform, &peaks).await;

    let restore = rpc::RevisionRestore {
        version: Some(history),
        expected_head: 3,
        operation: Uuid::new_v4().to_string(),
    };
    for _ in 0..2 {
        let reply = alice
            .restore_revision(authorized(&a, restore.clone()))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(reply.revision, 4);
    }
    let restored = bob
        .get(authorized(&b, project_id.clone()))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(restored.revision, 4);
    assert_eq!(decode::<Value>(&restored.document).unwrap(), first);
    let recorded_version = rpc::RevisionId {
        project: project.clone(),
        revision: 3,
    };
    let historical_recording = bob
        .get_revision(authorized(&b, recorded_version.clone()))
        .await
        .unwrap()
        .into_inner();
    let stored = decode::<Project>(&historical_recording.document).unwrap();
    assert_eq!(stored.text_files.get("scenes/title.ebi"), Some("wait(1s)"));
    let restore_recording = rpc::RevisionRestore {
        version: Some(recorded_version),
        expected_head: 4,
        operation: Uuid::new_v4().to_string(),
    };
    assert_eq!(
        alice
            .restore_revision(authorized(&a, restore_recording))
            .await
            .unwrap()
            .into_inner()
            .revision,
        5
    );
    assert_eq!(
        bob.get_waveform(authorized(&b, waveform.clone()))
            .await
            .unwrap()
            .into_inner()
            .bins,
        peaks,
    );
    assert_eq!(
        bob.get_waveform(authorized(
            &b,
            rpc::WaveformKey {
                project: other_project.clone(),
                ..waveform.clone()
            }
        ))
        .await
        .unwrap_err()
        .code(),
        Code::NotFound,
    );

    let branch = Uuid::new_v4().to_string();
    let checkout = format!("{project}@{branch}~2");
    let open = || {
        authorized(
            &b,
            rpc::ProjectId {
                project: checkout.clone(),
            },
        )
    };
    assert_eq!(bob.get(open()).await.unwrap().into_inner().revision, 2);
    assert_eq!(
        alice
            .list_branches(authorized(&a, project_id.clone()))
            .await
            .unwrap()
            .into_inner()
            .branches
            .len(),
        1
    );
    let fork = rpc::PublishRequest {
        project: checkout.clone(),
        ..publish(
            Uuid::new_v4().to_string(),
            2,
            json!({"name":"Alternative"}),
            vec![],
        )
    };
    for _ in 0..2 {
        assert_eq!(
            bob.publish(authorized(&b, fork.clone()))
                .await
                .unwrap()
                .into_inner()
                .revision,
            6
        );
    }
    assert_eq!(
        alice
            .get(authorized(&a, project_id.clone()))
            .await
            .unwrap()
            .into_inner()
            .revision,
        5
    );
    let groups = || {
        authorized(
            &a,
            rpc::RevisionListRequest {
                project: checkout.clone(),
                grouped: true,
                limit: 10,
                ..Default::default()
            },
        )
    };
    for (remove, expected) in [
        (false, vec![(6, 1), (2, 1), (1, 2)]),
        (true, vec![(6, 2), (1, 2)]),
    ] {
        alice
            .name_revision(authorized(
                &a,
                rpc::RevisionName {
                    version: Some(rpc::RevisionId {
                        project: project.clone(),
                        revision: 2,
                    }),
                    name: "Retrospective".into(),
                    description: Some("Earlier work".into()),
                    remove,
                },
            ))
            .await
            .unwrap();
        let page = bob.list_revisions(groups()).await.unwrap().into_inner();
        assert_eq!(page.revisions[0].parent, Some(2));
        assert_eq!(
            page.revisions
                .iter()
                .map(|e| (e.revision, e.group_size))
                .collect::<Vec<_>>(),
            expected
        );
    }
    bob.update_branch(authorized(
        &b,
        rpc::BranchUpdate {
            project: project.clone(),
            branch: branch.clone(),
            name: Some("Edit B".into()),
            make_default: true,
        },
    ))
    .await
    .unwrap();
    let list = alice
        .list_branches(authorized(&a, project_id.clone()))
        .await
        .unwrap()
        .into_inner();
    assert!(
        list.branches
            .iter()
            .any(|e| e.id == branch && e.is_default && e.name == "Edit B")
    );
    let sync_branch = |revision| {
        authorized(
            &b,
            rpc::ProjectValue {
                project: checkout.clone(),
                msgpack: encode_json(&json!({"revision":revision,"incremental":true})),
            },
        )
    };
    let result = bob.sync(sync_branch(6)).await.unwrap().into_inner();
    let seen: SyncResponse<Value, Value> = decode(&result.msgpack).unwrap();
    assert!(seen.participants.is_empty() && seen.version.is_none());
    let before: Project = decode(&bob.get(open()).await.unwrap().into_inner().document).unwrap();
    let mut after = before.clone();
    after.name = "Draft B".into();
    let changes = serde_json::to_vec(
        &shrimply_project_document::project::ProjectChanges::between(&before, &after).unwrap(),
    )
    .unwrap();
    let edit = rpc::PublishRequest {
        document: vec![],
        changes: changes.clone(),
        base_revision: 6,
        operation: Uuid::new_v4().to_string(),
        operation_digest: fingerprint::digest(&changes),
        ..fork
    };
    assert_eq!(
        bob.publish(authorized(&b, edit))
            .await
            .unwrap()
            .into_inner()
            .revision,
        7
    );
    let result = bob.sync(sync_branch(6)).await.unwrap().into_inner();
    let seen: SyncResponse<Value, Value> = decode(&result.msgpack).unwrap();
    assert_eq!(seen.patches, vec![(7, std::sync::Arc::new(changes))]);
    assert!(seen.version.is_none());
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
    let mut remaining = bob
        .read_blob(authorized(
            &b,
            rpc::BlobRange {
                blob: Some(shared_audio),
                offset: 0,
                length: 4,
                total: wav.len() as u64,
                original_filename: None,
            },
        ))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        remaining.message().await.unwrap().unwrap().data.as_ref(),
        b"RIFF"
    );
    bob.delete(authorized(
        &b,
        rpc::ProjectId {
            project: other_project,
        },
    ))
    .await
    .unwrap();
}

fn wav_fixture() -> Vec<u8> {
    const RATE: u32 = 8_000;
    let data_len = 2 * RATE;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + data_len).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend(1_u16.to_le_bytes()); // PCM
    wav.extend(1_u16.to_le_bytes()); // Mono
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(2_u16.to_le_bytes());
    wav.extend(16_u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(data_len.to_le_bytes());
    wav.extend((0..RATE).flat_map(|frame| {
        let sample: i16 = if frame % 16 < 8 { 12_000 } else { -12_000 };
        sample.to_le_bytes()
    }));
    wav
}

async fn verify_waveform_upload(
    writer: &mut Client,
    writer_token: &str,
    reader: &mut Client,
    reader_token: &str,
    key: &rpc::WaveformKey,
    peaks: &[u8],
) {
    let upload = rpc::WaveformUpload {
        key: Some(key.clone()),
        bins: peaks.to_vec(),
    };
    assert_eq!(
        writer
            .put_waveform(upload.clone())
            .await
            .unwrap_err()
            .code(),
        Code::Unauthenticated
    );
    assert_eq!(
        reader.get_waveform(key.clone()).await.unwrap_err().code(),
        Code::Unauthenticated
    );
    assert_eq!(
        reader
            .get_waveform(authorized(reader_token, key.clone()))
            .await
            .unwrap_err()
            .code(),
        Code::NotFound,
    );
    for _ in 0..2 {
        writer
            .put_waveform(authorized(writer_token, upload.clone()))
            .await
            .unwrap();
    }
    assert_eq!(
        reader
            .get_waveform(authorized(reader_token, key.clone()))
            .await
            .unwrap()
            .into_inner()
            .bins,
        peaks,
    );
}

async fn live(alice: &mut Client, a: &str, bob: &mut Client, b: &str, project: &str) {
    use rpc::live_upload::Packet;

    let item_id = Uuid::new_v4();
    let summary = LiveSessionSummary {
        item_id,
        host_id: "Alice".into(),
        host_name: "Alice".into(),
        kind: LiveStreamKind::Video,
        codec: None,
        width: 0,
        height: 0,
        capture_width: 0,
        capture_height: 0,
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
    let mut viewer = bob
        .subscribe_live(authorized(b, id.clone()))
        .await
        .unwrap()
        .into_inner();
    let demand = control.message().await.unwrap().unwrap();
    assert!(demand.streaming_needed);
    let frame = |sequence, keyframe| rpc::LiveUpload {
        packet: Some(Packet::Frame(rpc::LiveFrame {
            codec: u32::from(shrimply_project_types::LiveVideoCodec::H264.wire_id()),
            sequence,
            keyframe,
            width: 960,
            height: 540,
            capture_width: 1920,
            capture_height: 1080,
            data: Bytes::from_static(b"encoded"),
            alpha_zlib: Bytes::from_static(b"compressed alpha"),
            ..Default::default()
        })),
    };
    for sequence in [2, 1] {
        let packets = stream::iter([
            rpc::LiveUpload {
                packet: Some(Packet::Start(id.clone())),
            },
            frame(0, false),
            frame(sequence, true),
        ]);
        alice.publish_live(authorized(a, packets)).await.unwrap();
        let got = viewer.message().await.unwrap().unwrap();
        assert!(got.keyframe);
        assert_eq!(got.sequence, sequence);
        assert_eq!((got.width, got.height), (960, 540));
        assert_eq!((got.capture_width, got.capture_height), (1920, 1080));
        assert_eq!(got.data, Bytes::from_static(b"encoded"));
        assert_eq!(got.alpha_zlib, Bytes::from_static(b"compressed alpha"));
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
    assert!(viewer.message().await.unwrap().is_none());
    alice.close_live(authorized(a, id)).await.unwrap();
    assert!(
        bob.watch_live_control(authorized(b, replacement.clone()))
            .await
            .is_ok()
    );
    bob.close_live(authorized(b, replacement)).await.unwrap();
}

/// Run sequentially against the same disposable server as the protocol smoke test.
#[tokio::test]
#[ignore = "requires the project-server smoke container"]
async fn publish_bursts() {
    use std::time::Instant;
    let channel = channel(&env::var("SHRIMPLY_SMOKE_ENDPOINT").unwrap()).await;
    let token = sign_in(
        channel.clone(),
        &env::var("SHRIMPLY_PROJECT_SERVER_PASSWORD").unwrap(),
    )
    .await
    .unwrap();
    let mut client = Client::new(channel);
    for files in [8, 128] {
        for editors in [1, 4, 8] {
            let project = Uuid::new_v4().to_string();
            let mut source = Project::default();
            for i in 0..files {
                source
                    .text_files
                    .write(
                        format!("{i}.txt"),
                        format!("{i}{}", "a".repeat(2048)).into(),
                        None,
                    )
                    .unwrap();
            }
            let document = encode(&source).unwrap();
            let full_bytes = document.len();
            client
                .create(authorized(
                    &token,
                    rpc::CreateRequest {
                        project: project.clone(),
                        document,
                    },
                ))
                .await
                .unwrap();
            let storage = client
                .storage_info(authorized(&token, rpc::Empty {}))
                .await
                .unwrap()
                .into_inner()
                .database_bytes;
            let started = Instant::now();
            let mut results = futures_util::future::join_all((0..editors).map(|editor| {
                let mut c = client.clone();
                let project = project.clone();
                let token = &token;
                let mut current = source.clone();
                async move {
                    let mut revision = 0;
                    let mut samples = Vec::new();
                    for step in 0..40 {
                        let start = Instant::now();
                        let mut wire = 0;
                        let mut sync_us = 0;
                        loop {
                            let mut next = current.clone();
                            next.name = format!("edit-{editor}-{step}");
                            let changes = serde_json::to_vec(
                                &shrimply_project_document::project::ProjectChanges::between(
                                    &current, &next,
                                )
                                .unwrap(),
                            )
                            .unwrap();
                            wire += changes.len();
                            let request = rpc::PublishRequest {
                                document: Vec::new(),
                                project: project.clone(),
                                operation: Uuid::new_v4().to_string(),
                                operation_digest: fingerprint::digest(&changes),
                                base_revision: revision,
                                changes,
                                media: Vec::new(),
                                label: "Rename".into(),
                                protocol: shrimply_project_protocol::SERVER_PROTOCOL,
                            };
                            match c.publish(authorized(token, request)).await {
                                Ok(reply) => {
                                    revision = reply.into_inner().revision;
                                    current = next;
                                    break;
                                }
                                Err(status) if status.code() == Code::Aborted => {
                                    let sync = Instant::now();
                                    let reply = c.sync(authorized(token, rpc::ProjectValue {
                                        project: project.clone(),
                                        msgpack:encode_json(&json!({"revision":revision,"incremental":true})),
                                    })).await.unwrap().into_inner();
                                    wire+=reply.msgpack.len();
                                    let sync_reply:SyncResponse<Project,Value>=decode(&reply.msgpack).unwrap();
                                    if let Some(version)=sync_reply.version {
                                        revision=version.revision;
                                        current=std::sync::Arc::unwrap_or_clone(version.project);
                                    } else {
                                        assert!(!sync_reply.patches.is_empty());
                                        for (rev,patch) in sync_reply.patches {
                                            let changes: shrimply_project_document::project::ProjectChanges = serde_json::from_slice(&patch).unwrap();
                                            current=changes.apply(&current).unwrap();
                                            revision=rev;
                                        }
                                    }
                                    sync_us += sync.elapsed().as_micros();
                                }
                                Err(error) => panic!("{error}"),
                            }
                        }
                        samples.push((start.elapsed().as_micros(), wire, sync_us));
                    }
                    samples
                }
            }))
            .await
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
            let elapsed = started.elapsed();
            results.sort_unstable();
            let n = results.len();
            let mut read = Vec::new();
            for revision in [0, n as u64, 0, n as u64] {
                let t = Instant::now();
                client
                    .get_revision(authorized(
                        &token,
                        rpc::RevisionId {
                            project: project.clone(),
                            revision,
                        },
                    ))
                    .await
                    .unwrap();
                read.push(t.elapsed().as_micros());
            }
            let size = client
                .storage_info(authorized(&token, rpc::Empty {}))
                .await
                .unwrap()
                .into_inner()
                .database_bytes;
            println!(
                "publish-burst editors={editors} document={full_bytes} n={n} edits/s={} p50/95/99_us={}/{}/{} mean_payload={} mean_resync_us={} db_wal_growth={} first_repeat_checkout_us={read:?}",
                n as u128 * 1_000_000 / elapsed.as_micros().max(1),
                results[n / 2].0,
                results[n * 95 / 100].0,
                results[n * 99 / 100].0,
                results.iter().map(|s| s.1).sum::<usize>() / n,
                results.iter().map(|s| s.2).sum::<u128>() / n as u128,
                size as i128 - storage as i128
            );
            client
                .delete(authorized(&token, rpc::ProjectId { project }))
                .await
                .unwrap();
        }
    }
}
