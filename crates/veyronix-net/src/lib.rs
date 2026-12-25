use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{oneshot, Mutex};
use tracing::{debug, info, warn};
use veyronix_proto::{
    DiscoveryBeacon, HandshakeHello, NodeIdentity, RecvCipher, SendCipher, SessionCipher,
    WireMessage, DISCOVERY_PORT,
};

/// Maximum single frame/message payload size (32 MiB).
const MAX_FRAME_BYTES: usize = 32 * 1024 * 1024;

/// Relay registration header exchanged before transparent E2E bridging.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RelayHello {
    /// Host registers itself under its 9-digit Veyronix ID and waits for a peer.
    RegisterHost { veyronix_id: String },
    /// Client requests to be bridged to the host with `target_id`.
    ConnectTo { target_id: String },
}

/// Encrypted bidirectional Veyronix session stream.
pub struct EncryptedStream {
    stream: TcpStream,
    cipher: SessionCipher,
    pub peer_hello: HandshakeHello,
}

impl EncryptedStream {
    /// Perform client-side handshake over an established TCP connection.
    pub async fn connect(
        addr: &str,
        identity: &NodeIdentity,
        device_name: String,
        platform: String,
    ) -> Result<Self> {
        let stream = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            TcpStream::connect(addr),
        )
        .await
        .map_err(|_| anyhow!("tempo esgotado ao conectar em {addr}"))??;
        stream.set_nodelay(true)?;
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            Self::handshake(stream, identity, device_name, platform, true),
        )
        .await
        .map_err(|_| anyhow!("tempo esgotado no handshake com {addr}"))?
    }

    /// Perform client-side handshake via a Veyronix Relay server targeting `target_id`.
    pub async fn connect_via_relay(
        relay_addr: &str,
        target_id: &str,
        identity: &NodeIdentity,
        device_name: String,
        platform: String,
    ) -> Result<Self> {
        let mut stream = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            TcpStream::connect(relay_addr),
        )
        .await
        .map_err(|_| anyhow!("tempo esgotado ao conectar ao relay {relay_addr}"))??;
        stream.set_nodelay(true)?;
        let hello = RelayHello::ConnectTo {
            target_id: target_id.chars().filter(|c| c.is_ascii_digit()).collect(),
        };
        let bytes = bincode::serialize(&hello)?;
        write_raw_frame(&mut stream, &bytes).await?;
        // Wait for 1-byte relay OK (1) or NOT_FOUND (0)
        let mut status = [0u8; 1];
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            stream.read_exact(&mut status),
        )
        .await
        .map_err(|_| anyhow!("tempo esgotado aguardando resposta do relay"))??;
        if status[0] != 1 {
            return Err(anyhow!("relay: ID {target_id} não está online no relay"));
        }
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            Self::handshake(stream, identity, device_name, platform, true),
        )
        .await
        .map_err(|_| anyhow!("tempo esgotado no handshake via relay"))?
    }

    /// Perform server-side handshake on an accepted TCP connection.
    pub async fn accept(
        stream: TcpStream,
        identity: &NodeIdentity,
        device_name: String,
        platform: String,
    ) -> Result<Self> {
        stream.set_nodelay(true)?;
        Self::handshake(stream, identity, device_name, platform, false).await
    }

    async fn handshake(
        mut stream: TcpStream,
        identity: &NodeIdentity,
        device_name: String,
        platform: String,
        is_initiator: bool,
    ) -> Result<Self> {
        let (local_hello, local_secret) = HandshakeHello::build(identity, device_name, platform);
        let hello_bytes = bincode::serialize(&local_hello)?;

        let peer_bytes = if is_initiator {
            write_raw_frame(&mut stream, &hello_bytes).await?;
            read_raw_frame(&mut stream).await?
        } else {
            let b = read_raw_frame(&mut stream).await?;
            write_raw_frame(&mut stream, &hello_bytes).await?;
            b
        };

        let peer_hello: HandshakeHello = bincode::deserialize(&peer_bytes)?;
        peer_hello.verify()?;

        let cipher =
            SessionCipher::from_x25519(local_secret, peer_hello.x25519_ephemeral, is_initiator);

        Ok(Self {
            stream,
            cipher,
            peer_hello,
        })
    }

    pub async fn send(&mut self, msg: &WireMessage) -> Result<()> {
        let pt = bincode::serialize(msg)?;
        let ct = self.cipher.encrypt(&pt)?;
        write_raw_frame(&mut self.stream, &ct).await
    }

    pub async fn recv(&mut self) -> Result<WireMessage> {
        let ct = read_raw_frame(&mut self.stream).await?;
        let pt = self.cipher.decrypt(&ct)?;
        let msg: WireMessage = bincode::deserialize(&pt)?;
        Ok(msg)
    }

    pub fn peer_addr(&self) -> Result<SocketAddr> {
        Ok(self.stream.peer_addr()?)
    }

    /// Splits into independent reader and writer halves so concurrent reads and writes
    /// are 100% cancel-safe under `tokio::select!` or separate tasks.
    pub fn into_split(self) -> (EncryptedReader, EncryptedWriter) {
        let (read_half, write_half) = self.stream.into_split();
        let (send_cipher, recv_cipher) = self.cipher.split();
        (
            EncryptedReader {
                stream: read_half,
                cipher: recv_cipher,
            },
            EncryptedWriter {
                stream: write_half,
                cipher: send_cipher,
            },
        )
    }
}

pub struct EncryptedReader {
    stream: OwnedReadHalf,
    cipher: RecvCipher,
}

impl EncryptedReader {
    pub async fn recv(&mut self) -> Result<WireMessage> {
        let mut len_buf = [0u8; 4];
        self.stream.read_exact(&mut len_buf).await?;
        let len = u32::from_be_bytes(len_buf) as usize;
        if len > MAX_FRAME_BYTES {
            return Err(anyhow!("incoming frame too large: {} bytes", len));
        }
        let mut ct = vec![0u8; len];
        self.stream.read_exact(&mut ct).await?;
        let pt = self.cipher.decrypt(&ct)?;
        let msg: WireMessage = bincode::deserialize(&pt)?;
        Ok(msg)
    }
}

pub struct EncryptedWriter {
    stream: OwnedWriteHalf,
    cipher: SendCipher,
}

impl EncryptedWriter {
    pub async fn send(&mut self, msg: &WireMessage) -> Result<()> {
        let pt = bincode::serialize(msg)?;
        let ct = self.cipher.encrypt(&pt)?;
        if ct.len() > MAX_FRAME_BYTES {
            return Err(anyhow!("outgoing frame too large: {} bytes", ct.len()));
        }
        let len = (ct.len() as u32).to_be_bytes();
        self.stream.write_all(&len).await?;
        self.stream.write_all(&ct).await?;
        Ok(())
    }
}

/// Registers this host on a Relay server and returns the bridged `TcpStream` once a client arrives.
pub async fn wait_for_relay_peer(relay_addr: &str, veyronix_id: &str) -> Result<TcpStream> {
    let mut stream = TcpStream::connect(relay_addr).await?;
    stream.set_nodelay(true)?;
    let hello = RelayHello::RegisterHost {
        veyronix_id: veyronix_id.chars().filter(|c| c.is_ascii_digit()).collect(),
    };
    let bytes = bincode::serialize(&hello)?;
    write_raw_frame(&mut stream, &bytes).await?;
    // Wait for 1-byte relay bridge-ready signal (1)
    let mut ready = [0u8; 1];
    stream.read_exact(&mut ready).await?;
    if ready[0] != 1 {
        return Err(anyhow!("relay closed before pairing"));
    }
    Ok(stream)
}

async fn write_raw_frame(stream: &mut TcpStream, data: &[u8]) -> Result<()> {
    if data.len() > MAX_FRAME_BYTES {
        return Err(anyhow!("outgoing frame too large: {} bytes", data.len()));
    }
    let len = (data.len() as u32).to_be_bytes();
    stream.write_all(&len).await?;
    stream.write_all(data).await?;
    Ok(())
}

async fn read_raw_frame(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(anyhow!("incoming frame too large: {} bytes", len));
    }
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).await?;
    Ok(buf)
}

/// Broadcasts a UDP LAN discovery beacon every 3 seconds.
pub async fn run_discovery_broadcaster(beacon: DiscoveryBeacon) {
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await else {
        warn!("failed to bind UDP discovery broadcaster");
        return;
    };
    let _ = sock.set_broadcast(true);
    let target: SocketAddr = format!("255.255.255.255:{DISCOVERY_PORT}")
        .parse()
        .unwrap();

    loop {
        if let Ok(payload) = bincode::serialize(&beacon) {
            if let Err(e) = sock.send_to(&payload, target).await {
                debug!("discovery broadcast error: {e}");
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

/// Listens for LAN discovery beacons and invokes `on_peer(beacon, src_ip)`.
pub async fn run_discovery_listener<F>(local_id: String, mut on_peer: F)
where
    F: FnMut(DiscoveryBeacon, SocketAddr) + Send,
{
    let bind_addr = format!("0.0.0.0:{DISCOVERY_PORT}");
    let Ok(sock) = UdpSocket::bind(&bind_addr).await else {
        warn!("failed to bind UDP discovery listener on {bind_addr}");
        return;
    };
    let mut buf = [0u8; 2048];
    loop {
        if let Ok((n, src)) = sock.recv_from(&mut buf).await {
            if let Ok(beacon) = bincode::deserialize::<DiscoveryBeacon>(&buf[..n]) {
                if beacon.veyronix_id != local_id {
                    on_peer(beacon, src);
                }
            }
        }
    }
}

/// ID-routed TCP relay server for connecting peers across NAT / Internet.
/// All traffic bridged after pairing remains end-to-end encrypted (`EncryptedStream`).
pub async fn run_relay_server(bind_addr: &str) -> Result<()> {
    let listener = TcpListener::bind(bind_addr).await?;
    info!("Veyronix ID-routed relay listening on {bind_addr}");
    run_relay_on_listener(listener).await
}

pub async fn run_relay_on_listener(listener: TcpListener) -> Result<()> {
    let waiting_hosts: Arc<Mutex<HashMap<String, oneshot::Sender<TcpStream>>>> =
        Arc::new(Mutex::new(HashMap::new()));

    loop {
        let (mut sock, addr) = listener.accept().await?;
        let map = waiting_hosts.clone();
        tokio::spawn(async move {
            let Ok(raw) = read_raw_frame(&mut sock).await else {
                return;
            };
            let Ok(hello) = bincode::deserialize::<RelayHello>(&raw) else {
                return;
            };
            match hello {
                RelayHello::RegisterHost { veyronix_id } => {
                    info!("relay: host {veyronix_id} registered from {addr}");
                    let (tx, rx) = oneshot::channel::<TcpStream>();
                    map.lock().await.insert(veyronix_id.clone(), tx);
                    if let Ok(mut client_sock) = rx.await {
                        if sock.write_all(&[1u8]).await.is_ok()
                            && client_sock.write_all(&[1u8]).await.is_ok()
                        {
                            info!("relay: bridging client <-> host {veyronix_id}");
                            let _ = tokio::io::copy_bidirectional(&mut sock, &mut client_sock).await;
                        }
                    } else {
                        map.lock().await.remove(&veyronix_id);
                    }
                }
                RelayHello::ConnectTo { target_id } => {
                    let host_tx = map.lock().await.remove(&target_id);
                    if let Some(tx) = host_tx {
                        let _ = tx.send(sock);
                    } else {
                        warn!("relay: target host {target_id} not registered (from {addr})");
                        let _ = sock.write_all(&[0u8]).await;
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn relay_pairs_host_and_client_by_id_e2e_encrypted() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let relay_addr = listener.local_addr().unwrap().to_string();
        tokio::spawn(async move {
            let _ = run_relay_on_listener(listener).await;
        });

        let host_id = NodeIdentity::generate();
        let client_id = NodeIdentity::generate();
        let target_id = host_id.veyronix_id.clone();

        let relay_for_host = relay_addr.clone();
        let host_id_clone = host_id.clone();
        let host_task = tokio::spawn(async move {
            let raw_sock = wait_for_relay_peer(&relay_for_host, &host_id_clone.veyronix_id)
                .await
                .unwrap();
            let mut enc = EncryptedStream::accept(
                raw_sock,
                &host_id_clone,
                "HOST-RELAY".into(),
                "linux-x11".into(),
            )
            .await
            .unwrap();
            match enc.recv().await.unwrap() {
                WireMessage::Ping(v) => enc.send(&WireMessage::Pong(v + 1)).await.unwrap(),
                other => panic!("expected Ping, got {other:?}"),
            }
        });

        tokio::time::sleep(std::time::Duration::from_millis(40)).await;

        let mut client = EncryptedStream::connect_via_relay(
            &relay_addr,
            &target_id,
            &client_id,
            "CLIENT-RELAY".into(),
            "windows".into(),
        )
        .await
        .unwrap();
        assert_eq!(client.peer_hello.veyronix_id, target_id);
        client.send(&WireMessage::Ping(41)).await.unwrap();
        match client.recv().await.unwrap() {
            WireMessage::Pong(v) => assert_eq!(v, 42),
            other => panic!("expected Pong(42), got {other:?}"),
        }
        host_task.await.unwrap();
    }
}
