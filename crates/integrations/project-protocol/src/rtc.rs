use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use bytes::{Bytes, BytesMut};
use prost::Message;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, DuplexStream},
    net::UdpSocket,
    runtime::Handle,
    sync::{Notify, oneshot, watch},
    time::timeout,
};
use tokio_util::codec::{Decoder, Encoder, Framed, LengthDelimitedCodec};
use webrtc::{
    api::{API, APIBuilder, setting_engine::SettingEngine},
    data::data_channel::DataChannel,
    data_channel::data_channel_init::RTCDataChannelInit,
    ice::{
        mdns::MulticastDnsMode,
        udp_mux::{UDPMuxDefault, UDPMuxParams},
        udp_network::UDPNetwork,
    },
    ice_transport::ice_server::RTCIceServer,
    peer_connection::{
        RTCPeerConnection, configuration::RTCConfiguration,
        peer_connection_state::RTCPeerConnectionState,
        sdp::session_description::RTCSessionDescription,
    },
};

use crate::{LiveFrame, MAX_LIVE_FRAME_BYTES};

pub const SIGNAL_PATH: &str = "/v1/rtc";
pub const MAX_SDP_BYTES: usize = 64 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
// Protobuf adds metadata to the encoded video payload.
const MAX_LIVE_MESSAGE_BYTES: usize = MAX_LIVE_FRAME_BYTES + 128;
const RPC_CHUNK_BYTES: usize = 32 * 1024;
const BUFFERED_BYTES: usize = 256 * 1024;

#[derive(Clone)]
pub struct Rtc {
    api: Arc<API>,
    configuration: RTCConfiguration,
}

impl Rtc {
    pub fn client() -> Self {
        let configuration = RTCConfiguration {
            ice_servers: std::env::var("SHRIMPLY_WEBRTC_STUN")
                .ok()
                .filter(|url| !url.is_empty())
                .map(|url| RTCIceServer {
                    urls: vec![url],
                    ..Default::default()
                })
                .into_iter()
                .collect(),
            ..Default::default()
        };
        Self::new(SettingEngine::default(), configuration)
    }

    pub async fn server(address: SocketAddr) -> io::Result<Self> {
        let socket = UdpSocket::bind(address).await?;
        let mux = UDPMuxDefault::new(UDPMuxParams::new(socket));
        let mut settings = SettingEngine::default();
        settings.set_udp_network(UDPNetwork::Muxed(mux));
        settings.set_lite(true);
        settings.set_ip_filter(Box::new(move |ip| {
            if address.ip().is_unspecified() {
                address.is_ipv4() == ip.is_ipv4()
            } else {
                address.ip() == ip
            }
        }));
        Ok(Self::new(settings, RTCConfiguration::default()))
    }

    fn new(mut settings: SettingEngine, configuration: RTCConfiguration) -> Self {
        settings.set_ice_multicast_dns_mode(MulticastDnsMode::Disabled);
        settings.set_include_loopback_candidate(true);
        settings.detach_data_channels();
        let api = Arc::new(APIBuilder::new().with_setting_engine(settings).build());
        Self { api, configuration }
    }

    pub async fn peer(&self) -> io::Result<Peer> {
        let connection = Arc::new(
            self.api
                .new_peer_connection(self.configuration.clone())
                .await
                .map_err(io::Error::other)?,
        );
        let (open, ready) = oneshot::channel();
        let (closed, stopped) = watch::channel(false);
        connection.on_peer_connection_state_change(Box::new(move |state| {
            if matches!(
                state,
                RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed
            ) {
                closed.send_replace(true);
            }
            Box::pin(async {})
        }));
        let peer = Peer {
            connection,
            ready,
            stopped,
            runtime: Handle::current(),
        };
        let channel = peer
            .connection
            .create_data_channel(
                "shrimply",
                Some(RTCDataChannelInit {
                    negotiated: Some(0),
                    ..Default::default()
                }),
            )
            .await
            .map_err(io::Error::other)?;
        let detached = Arc::downgrade(&channel);
        channel.on_open(Box::new(move || {
            Box::pin(async move {
                if let Some(channel) = detached.upgrade() {
                    let _ = open.send(channel.detach().await.map_err(io::Error::other));
                }
            })
        }));
        Ok(peer)
    }

    pub async fn connect_rpc(
        &self,
        signal: impl AsyncFnOnce(String) -> io::Result<String>,
    ) -> io::Result<DuplexStream> {
        let peer = self.peer().await?;
        let answer = signal(peer.offer().await?).await?;
        peer.accept(answer).await?;
        Ok(peer.open().await?.into_io())
    }
}

pub struct Peer {
    connection: Arc<RTCPeerConnection>,
    ready: oneshot::Receiver<io::Result<Arc<DataChannel>>>,
    stopped: watch::Receiver<bool>,
    runtime: Handle,
}

impl Peer {
    pub async fn offer(&self) -> io::Result<String> {
        let offer = self
            .connection
            .create_offer(None)
            .await
            .map_err(io::Error::other)?;
        self.gather(offer).await
    }

    pub async fn answer(&self, offer: String) -> io::Result<String> {
        let offer = RTCSessionDescription::offer(offer).map_err(io::Error::other)?;
        self.connection
            .set_remote_description(offer)
            .await
            .map_err(io::Error::other)?;
        let answer = self
            .connection
            .create_answer(None)
            .await
            .map_err(io::Error::other)?;
        self.gather(answer).await
    }

    pub async fn accept(&self, answer: String) -> io::Result<()> {
        let answer = RTCSessionDescription::answer(answer).map_err(io::Error::other)?;
        self.connection
            .set_remote_description(answer)
            .await
            .map_err(io::Error::other)
    }

    async fn gather(&self, description: RTCSessionDescription) -> io::Result<String> {
        let mut gathered = self.connection.gathering_complete_promise().await;
        self.connection
            .set_local_description(description)
            .await
            .map_err(io::Error::other)?;
        timeout(CONNECT_TIMEOUT, gathered.recv())
            .await
            .map_err(|_| {
                io::Error::new(io::ErrorKind::TimedOut, "WebRTC ICE gathering timed out")
            })?;
        self.connection
            .local_description()
            .await
            .map(|description| description.sdp)
            .ok_or_else(|| io::Error::other("WebRTC did not produce a description"))
    }

    pub async fn open(mut self) -> io::Result<Data> {
        let channel = timeout(CONNECT_TIMEOUT, &mut self.ready)
            .await
            .map_err(|_| {
                io::Error::new(io::ErrorKind::TimedOut, "WebRTC data channel did not open")
            })?
            .map_err(io::Error::other)??;
        let writable = Arc::new(Notify::new());
        channel.set_buffered_amount_low_threshold(BUFFERED_BYTES);
        let wake = writable.clone();
        channel.on_buffered_amount_low(Box::new(move || {
            wake.notify_one();
            Box::pin(async {})
        }));
        Ok(Data {
            peer: self,
            channel,
            writable,
        })
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let connection = self.connection.clone();
        self.runtime.spawn(async move {
            let _ = connection.close().await;
        });
    }
}

pub struct Data {
    peer: Peer,
    channel: Arc<DataChannel>,
    writable: Arc<Notify>,
}

impl Data {
    async fn send_bytes(&self, data: Bytes) -> io::Result<()> {
        timeout(CONNECT_TIMEOUT, async {
            while self.channel.buffered_amount() > BUFFERED_BYTES {
                self.writable.notified().await;
            }
            self.channel
                .write(&data)
                .await
                .map(|_| ())
                .map_err(io::Error::other)
        })
        .await?
    }

    async fn read_bytes(&self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut stopped = self.peer.stopped.clone();
        let (size, text) = tokio::select! {
            _ = stopped.wait_for(|stopped| *stopped) => return Ok(0),
            result = self.channel.read_data_channel(buffer) => result.map_err(io::Error::other)?,
        };
        if text {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "WebRTC payload must be binary",
            ));
        }
        Ok(size)
    }

    async fn finish(&self) -> io::Result<()> {
        self.channel.set_buffered_amount_low_threshold(0);
        timeout(CONNECT_TIMEOUT, async {
            while self.channel.buffered_amount() > 0 {
                self.writable.notified().await;
            }
        })
        .await?;
        self.channel.close().await.map_err(io::Error::other)
    }

    pub fn into_live(self) -> LiveIo {
        Framed::new(
            self.into_io(),
            LiveCodec(
                LengthDelimitedCodec::builder()
                    .max_frame_length(MAX_LIVE_MESSAGE_BYTES)
                    .new_codec(),
            ),
        )
    }

    pub fn into_io(self) -> DuplexStream {
        let (stream, relay) = tokio::io::duplex(BUFFERED_BYTES);
        tokio::spawn(async move {
            let (mut read, mut write) = tokio::io::split(relay);
            let outbound = async {
                loop {
                    let mut buffer = BytesMut::with_capacity(RPC_CHUNK_BYTES);
                    if read.read_buf(&mut buffer).await? == 0 {
                        return self.finish().await;
                    }
                    self.send_bytes(buffer.freeze()).await?;
                }
            };
            let inbound = async {
                let mut buffer = vec![0; RPC_CHUNK_BYTES];
                loop {
                    let size = self.read_bytes(&mut buffer).await?;
                    if size == 0 {
                        return Ok::<_, io::Error>(());
                    }
                    write.write_all(&buffer[..size]).await?;
                }
            };
            tokio::select! {
                _ = outbound => (),
                _ = inbound => (),
            }
        });
        stream
    }
}

pub type LiveIo = Framed<DuplexStream, LiveCodec>;

pub struct LiveCodec(LengthDelimitedCodec);

impl Encoder<LiveFrame> for LiveCodec {
    type Error = io::Error;

    fn encode(&mut self, frame: LiveFrame, buffer: &mut BytesMut) -> io::Result<()> {
        self.0.encode(frame.encode_to_vec().as_slice(), buffer)
    }
}

impl Decoder for LiveCodec {
    type Item = LiveFrame;
    type Error = io::Error;

    fn decode(&mut self, buffer: &mut BytesMut) -> io::Result<Option<LiveFrame>> {
        self.0
            .decode(buffer)?
            .map(|frame| LiveFrame::decode(frame.freeze()).map_err(io::Error::other))
            .transpose()
    }
}
