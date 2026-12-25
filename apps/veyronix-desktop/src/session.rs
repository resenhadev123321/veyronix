use crate::storage::{Contact, PersistedData, RecentConnection};
use anyhow::Result;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tracing::{error, info, warn};
use veyronix_media::{FrameDecoder, FrameEncoder};
use veyronix_net::EncryptedStream;
use veyronix_platform::{
    create_default_session_io, current_platform_name, get_clipboard_text, set_clipboard_text,
};
use veyronix_proto::{
    hash_password, verify_password, AccessLevel, DiscoveryBeacon, NodeIdentity, RemoteInputEvent,
    SessionPermissions, WireMessage, DEFAULT_PORT,
};

#[derive(Debug, Clone)]
pub struct DiscoveredPeer {
    pub veyronix_id: String,
    pub device_name: String,
    pub platform: String,
    pub addr: SocketAddr,
}

#[derive(Clone)]
pub struct RemoteFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Decision made by the local user inside the compact incoming-request popup.
#[derive(Debug, Clone, Copy)]
pub enum IncomingDecision {
    Admin(SessionPermissions),
    Normal(SessionPermissions),
    Deny,
}

/// Pending incoming connection request displayed in the small AnyDesk-style popup.
pub struct IncomingRequest {
    pub request_id: u64,
    pub device_name: String,
    pub remote_ip: String,
    pub veyronix_id: String,
    pub platform: String,
    pub permissions: SessionPermissions,
    pub responder: Option<oneshot::Sender<IncomingDecision>>,
    pub created: std::time::Instant,
}

/// Non-blocking toast notice shown when a trusted device auto-connects.
#[derive(Debug, Clone)]
pub struct ConnectionNotice {
    pub id: u64,
    pub device_name: String,
    pub remote_ip: String,
    pub veyronix_id: String,
    pub expires_at: std::time::Instant,
}

/// Snapshot of an active incoming host session so the host user can monitor/revoke it.
#[derive(Debug, Clone)]
pub struct ActiveHostSession {
    pub device_name: String,
    pub remote_ip: String,
    pub veyronix_id: String,
    pub access_level: AccessLevel,
    pub permissions: SessionPermissions,
}

pub enum UiCommand {
    Connect {
        target: String,
        password: Option<String>,
    },
    Disconnect,
    SendInput(RemoteInputEvent),
    SyncClipboard,
    SendFile(std::path::PathBuf),
}

pub struct SharedAppState {
    pub identity: NodeIdentity,
    pub persisted: PersistedData,
    pub service_online: bool,
    pub discovered_peers: Vec<DiscoveredPeer>,
    pub pending_requests: Vec<IncomingRequest>,
    pub next_request_id: u64,
    pub connection_notices: Vec<ConnectionNotice>,
    pub active_host_session: Option<ActiveHostSession>,
    pub host_disconnect_tx: Option<oneshot::Sender<()>>,
    pub connecting_target: Option<String>,
    pub active_peer_label: Option<String>,
    pub active_peer_id: Option<String>,
    pub active_access_level: Option<AccessLevel>,
    pub status_message: String,
    pub file_transfer_status: Option<String>,
    pub remote_frame: Option<RemoteFrame>,
    pub fps: f32,
}

impl SharedAppState {
    pub fn new(identity: NodeIdentity, port_override: Option<u16>) -> Self {
        let mut persisted = PersistedData::load();
        if let Some(p) = port_override {
            persisted.settings.listen_port = p;
        }
        Self {
            identity,
            persisted,
            service_online: false,
            discovered_peers: Vec::new(),
            pending_requests: Vec::new(),
            next_request_id: 1,
            connection_notices: Vec::new(),
            active_host_session: None,
            host_disconnect_tx: None,
            connecting_target: None,
            active_peer_label: None,
            active_peer_id: None,
            active_access_level: None,
            status_message: "Pronto para conectar".into(),
            file_transfer_status: None,
            remote_frame: None,
            fps: 0.0,
        }
    }

    pub fn listen_port(&self) -> u16 {
        self.persisted.settings.listen_port
    }

    pub fn permissions(&self) -> SessionPermissions {
        self.persisted.settings.permissions
    }

    pub fn set_permissions(&mut self, perms: SessionPermissions) {
        self.persisted.settings.permissions = perms;
        self.persisted.save();
    }

    pub fn set_unattended_password(&mut self, pw: &str) -> Result<()> {
        if pw.is_empty() {
            self.persisted.settings.unattended_hash = None;
        } else {
            self.persisted.settings.unattended_hash = Some(hash_password(pw)?);
        }
        self.persisted.save();
        Ok(())
    }

    /// Resolve a pending incoming request with Admin, Normal, or Deny decision.
    pub fn respond_to_request(&mut self, request_id: u64, decision: IncomingDecision) {
        if let Some(pos) = self
            .pending_requests
            .iter()
            .position(|r| r.request_id == request_id)
        {
            let mut req = self.pending_requests.remove(pos);
            if let Some(tx) = req.responder.take() {
                let _ = tx.send(decision);
            }
            match decision {
                IncomingDecision::Admin(_) => {
                    self.status_message = format!("Acesso de Adm concedido para {}", req.device_name);
                }
                IncomingDecision::Normal(_) => {
                    self.status_message = format!("Acesso Normal concedido para {}", req.device_name);
                }
                IncomingDecision::Deny => {
                    self.status_message = format!("Acesso negado para {}", req.device_name);
                }
            }
        }
    }

    pub fn find_trusted_auto_accept(&self, peer_id: &str, remote_ip: &str) -> Option<String> {
        let clean_peer: String = peer_id.chars().filter(|c| c.is_ascii_digit()).collect();
        for c in &self.persisted.contacts {
            if !c.trusted_auto_accept {
                continue;
            }
            let id_match = !clean_peer.is_empty()
                && c.veyronix_id
                    .as_deref()
                    .map(|id| id.chars().filter(|ch| ch.is_ascii_digit()).collect::<String>())
                    == Some(clean_peer.clone());
            let target_id_match = !clean_peer.is_empty()
                && PersistedData::extract_pure_veyronix_id(&c.target).as_deref()
                    == Some(clean_peer.as_str());
            let ip_part = c.target.split(':').next().unwrap_or("").trim();
            let ip_match = !ip_part.is_empty() && ip_part == remote_ip;
            if id_match || target_id_match || ip_match {
                return Some(c.name.clone());
            }
        }
        None
    }

    pub fn push_connection_notice(
        &mut self,
        device_name: String,
        remote_ip: String,
        veyronix_id: String,
    ) {
        let id = self.next_request_id;
        self.next_request_id += 1;
        self.connection_notices.push(ConnectionNotice {
            id,
            device_name,
            remote_ip,
            veyronix_id,
            expires_at: std::time::Instant::now() + std::time::Duration::from_secs(7),
        });
    }

    pub fn dismiss_notice(&mut self, id: u64) {
        self.connection_notices.retain(|n| n.id != id);
    }

    pub fn disconnect_host_session(&mut self) {
        if let Some(tx) = self.host_disconnect_tx.take() {
            let _ = tx.send(());
        }
        self.active_host_session = None;
        self.status_message = "Sessão recebida encerrada".into();
    }

    pub fn is_peer_online(&self, target: &str, veyronix_id: Option<&str>) -> bool {
        self.discovered_peers.iter().any(|p| {
            p.addr.to_string() == target
                || veyronix_id.is_some_and(|id| id.replace(' ', "") == p.veyronix_id)
        })
    }

    /// Resolves a user-typed Veyronix ID (e.g. "960 527 471"), Contact name, or raw `host:port`.
    pub fn resolve_target(&self, input: &str) -> String {
        let trimmed = input.trim();
        let compact = trimmed.replace(' ', "");

        if let Some(peer) = self
            .discovered_peers
            .iter()
            .find(|p| p.veyronix_id == compact || p.device_name.eq_ignore_ascii_case(trimmed))
        {
            return peer.addr.to_string();
        }

        if let Some(contact) = self
            .persisted
            .contacts
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(trimmed) || c.target.replace(' ', "") == compact)
        {
            let ct = contact.target.trim();
            if ct.contains(':') {
                return ct.to_string();
            }
            return format!("{ct}:{DEFAULT_PORT}");
        }

        if let Some(rec) = self.persisted.recents.iter().find(|r| {
            r.label.eq_ignore_ascii_case(trimmed)
                || r.veyronix_id.as_deref() == Some(compact.as_str())
        }) {
            return rec.target.clone();
        }

        if trimmed.contains(':') {
            trimmed.to_string()
        } else {
            format!("{trimmed}:{DEFAULT_PORT}")
        }
    }

    pub fn recents(&self) -> &[RecentConnection] {
        &self.persisted.recents
    }

    pub fn contacts(&self) -> &[Contact] {
        &self.persisted.contacts
    }
}

pub fn format_veyronix_id(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.len() == 9 {
        format!("{} {} {}", &clean[0..3], &clean[3..6], &clean[6..9])
    } else {
        raw.to_string()
    }
}

pub fn sanitize_filename(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_matches(['.', ' ', '\0']);
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\' && *c != ':')
        .collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        "arquivo_recebido.bin".to_string()
    } else {
        clean
    }
}

pub fn downloads_dir() -> std::path::PathBuf {
    if let Ok(custom) = std::env::var("VEYRONIX_DOWNLOADS_DIR") {
        if !custom.trim().is_empty() {
            return std::path::PathBuf::from(custom);
        }
    }
    if let Some(ud) = directories::UserDirs::new() {
        if let Some(dl) = ud.download_dir() {
            return dl.join("Veyronix");
        }
    }
    std::env::temp_dir().join("veyronix_downloads")
}

pub async fn run_host_listener(state: Arc<Mutex<SharedAppState>>) {
    let (port, identity, dev_name, lan_disc, relay_server) = {
        let s = state.lock().unwrap();
        (
            s.listen_port(),
            s.identity.clone(),
            s.persisted.settings.device_name.clone(),
            s.persisted.settings.lan_discovery,
            s.persisted.settings.relay_server.trim().to_string(),
        )
    };
    let bind_addr = format!("0.0.0.0:{port}");
    let listener = match TcpListener::bind(&bind_addr).await {
        Ok(l) => {
            state.lock().unwrap().service_online = true;
            info!("Veyronix host listening on {bind_addr}");
            l
        }
        Err(e) => {
            warn!("failed to bind {bind_addr}: {e}");
            state.lock().unwrap().status_message = format!("Erro na porta {port}: {e}");
            return;
        }
    };

    // Always spawn relay standby watcher so configuring Relay in Settings takes effect immediately
    {
        let _ = relay_server;
        let st_relay = state.clone();
        let id_relay = identity.clone();
        tokio::spawn(async move {
            loop {
                let current_relay = st_relay
                    .lock()
                    .unwrap()
                    .persisted
                    .settings
                    .relay_server
                    .trim()
                    .to_string();
                if current_relay.is_empty() {
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    continue;
                }
                match veyronix_net::wait_for_relay_peer(&current_relay, &id_relay.veyronix_id).await
                {
                    Ok(stream) => {
                        let peer_addr = stream
                            .peer_addr()
                            .unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], 0)));
                        let st = st_relay.clone();
                        let id = id_relay.clone();
                        tokio::spawn(async move {
                            if let Err(e) = handle_incoming_peer(stream, peer_addr, id, st).await {
                                warn!("relay session ended: {e}");
                            }
                        });
                    }
                    Err(e) => {
                        warn!("relay standby reconnect in 5s ({current_relay}): {e}");
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    }
                }
            }
        });
    }

    if lan_disc {
        let beacon = DiscoveryBeacon {
            veyronix_id: identity.veyronix_id.clone(),
            device_name: dev_name,
            platform: current_platform_name().to_string(),
            port,
        };
        tokio::spawn(veyronix_net::run_discovery_broadcaster(beacon));

        let state_disc = state.clone();
        let local_id = identity.veyronix_id.clone();
        tokio::spawn(veyronix_net::run_discovery_listener(local_id, move |b, src| {
            let mut s = state_disc.lock().unwrap();
            let peer_addr = SocketAddr::new(src.ip(), b.port);
            if let Some(existing) = s
                .discovered_peers
                .iter_mut()
                .find(|p| p.veyronix_id == b.veyronix_id)
            {
                existing.addr = peer_addr;
                existing.device_name = b.device_name.clone();
                existing.platform = b.platform.clone();
            } else {
                s.discovered_peers.push(DiscoveredPeer {
                    veyronix_id: b.veyronix_id,
                    device_name: b.device_name,
                    platform: b.platform,
                    addr: peer_addr,
                });
            }
        }));
    }

    loop {
        match listener.accept().await {
            Ok((stream, addr)) => {
                let st = state.clone();
                let id = identity.clone();
                tokio::spawn(async move {
                    if let Err(e) = handle_incoming_peer(stream, addr, id, st).await {
                        warn!("incoming session {addr} ended: {e}");
                    }
                });
            }
            Err(e) => error!("accept error: {e}"),
        }
    }
}

pub async fn handle_incoming_peer(
    stream: tokio::net::TcpStream,
    addr: SocketAddr,
    identity: NodeIdentity,
    state: Arc<Mutex<SharedAppState>>,
) -> Result<()> {
    let dev_name = state.lock().unwrap().persisted.settings.device_name.clone();
    let mut enc = EncryptedStream::accept(
        stream,
        &identity,
        dev_name,
        current_platform_name().to_string(),
    )
    .await?;

    let (default_perms, pw_hash) = {
        let s = state.lock().unwrap();
        (s.permissions(), s.persisted.settings.unattended_hash.clone())
    };

    let (access_level, granted_perms) = match enc.recv().await? {
        WireMessage::AuthRequest { password, .. } => {
            // 1. Check if this device is marked as trusted for auto-connect (always Normal, never Admin).
            let trusted_name = {
                let s = state.lock().unwrap();
                s.find_trusted_auto_accept(&enc.peer_hello.veyronix_id, &addr.ip().to_string())
            };

            if let Some(contact_name) = trusted_name {
                let mut normal_perms = default_perms;
                normal_perms.admin_access = false;
                enc.send(&WireMessage::AuthResponse {
                    accepted: true,
                    access_level: AccessLevel::Normal,
                    reason: None,
                    granted_permissions: normal_perms,
                })
                .await?;
                {
                    let mut s = state.lock().unwrap();
                    let label = if contact_name.is_empty() {
                        enc.peer_hello.device_name.clone()
                    } else {
                        contact_name
                    };
                    s.push_connection_notice(
                        label.clone(),
                        addr.ip().to_string(),
                        format_veyronix_id(&enc.peer_hello.veyronix_id),
                    );
                    s.status_message = format!(
                        "Dispositivo confiável conectado: {} (sem direitos de Adm)",
                        label
                    );
                }
                (AccessLevel::Normal, normal_perms)
            } else if let (Some(h), Some(p)) = (&pw_hash, &password) {
                if verify_password(p, h) {
                    let mut p_admin = default_perms;
                    p_admin.admin_access = true;
                    enc.send(&WireMessage::AuthResponse {
                        accepted: true,
                        access_level: AccessLevel::Admin,
                        reason: None,
                        granted_permissions: p_admin,
                    })
                    .await?;
                    (AccessLevel::Admin, p_admin)
                } else {
                    enc.send(&WireMessage::AuthResponse {
                        accepted: false,
                        access_level: AccessLevel::Denied,
                        reason: Some("Senha incorreta".into()),
                        granted_permissions: SessionPermissions::default(),
                    })
                    .await?;
                    return Ok(());
                }
            } else {
                // Interactive AnyDesk-style popup waiting for local user approval!
                let (resp_tx, resp_rx) = oneshot::channel::<IncomingDecision>();
                let req_id = {
                    let mut s = state.lock().unwrap();
                    let id = s.next_request_id;
                    s.next_request_id += 1;
                    s.pending_requests.push(IncomingRequest {
                        request_id: id,
                        device_name: enc.peer_hello.device_name.clone(),
                        remote_ip: addr.ip().to_string(),
                        veyronix_id: format_veyronix_id(&enc.peer_hello.veyronix_id),
                        platform: enc.peer_hello.platform.clone(),
                        permissions: default_perms,
                        responder: Some(resp_tx),
                        created: std::time::Instant::now(),
                    });
                    s.status_message = format!(
                        "Solicitação recebida de {} ({})",
                        enc.peer_hello.device_name,
                        addr.ip()
                    );
                    id
                };

                let decision = tokio::time::timeout(std::time::Duration::from_secs(60), resp_rx)
                    .await
                    .ok()
                    .and_then(|r| r.ok())
                    .unwrap_or(IncomingDecision::Deny);

                // Clean up if timed out before UI removed it
                {
                    let mut s = state.lock().unwrap();
                    s.pending_requests.retain(|r| r.request_id != req_id);
                }

                match decision {
                    IncomingDecision::Admin(mut p) => {
                        p.admin_access = true;
                        enc.send(&WireMessage::AuthResponse {
                            accepted: true,
                            access_level: AccessLevel::Admin,
                            reason: None,
                            granted_permissions: p,
                        })
                        .await?;
                        (AccessLevel::Admin, p)
                    }
                    IncomingDecision::Normal(mut p) => {
                        p.admin_access = false;
                        enc.send(&WireMessage::AuthResponse {
                            accepted: true,
                            access_level: AccessLevel::Normal,
                            reason: None,
                            granted_permissions: p,
                        })
                        .await?;
                        (AccessLevel::Normal, p)
                    }
                    IncomingDecision::Deny => {
                        enc.send(&WireMessage::AuthResponse {
                            accepted: false,
                            access_level: AccessLevel::Denied,
                            reason: Some("Acesso negado pelo usuário".into()),
                            granted_permissions: SessionPermissions::default(),
                        })
                        .await?;
                        return Ok(());
                    }
                }
            }
        }
        _ => return Ok(()),
    };

    let (disc_tx, mut disc_rx) = oneshot::channel::<()>();
    {
        let mut s = state.lock().unwrap();
        s.active_host_session = Some(ActiveHostSession {
            device_name: enc.peer_hello.device_name.clone(),
            remote_ip: addr.ip().to_string(),
            veyronix_id: format_veyronix_id(&enc.peer_hello.veyronix_id),
            access_level,
            permissions: granted_perms,
        });
        s.host_disconnect_tx = Some(disc_tx);
    }

    info!(
        "authenticated remote peer {} ({addr}) as {:?}",
        enc.peer_hello.veyronix_id, access_level
    );

    let (mut capturer, mut injector) = create_default_session_io();
    if capturer.is_some() {
        info!(
            "screen capturer + input injector initialized ({})",
            current_platform_name()
        );
    } else {
        warn!("screen capturer unavailable ({})", current_platform_name());
    }

    // Split into independent cancel-safe reader & writer halves!
    let (mut reader, mut writer) = enc.into_split();
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<WireMessage>();

    let writer_task = tokio::spawn(async move {
        while let Some(msg) = out_rx.recv().await {
            if writer.send(&msg).await.is_err() {
                break;
            }
        }
    });

    let (in_tx, mut in_rx) = mpsc::unbounded_channel::<Result<WireMessage>>();
    let reader_task = tokio::spawn(async move {
        loop {
            match reader.recv().await {
                Ok(m) => {
                    if in_tx.send(Ok(m)).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = in_tx.send(Err(e));
                    break;
                }
            }
        }
    });

    let mut encoder = FrameEncoder::new(3);
    let mut last_w = 1920u32;
    let mut last_h = 1080u32;
    let mut active_files: std::collections::HashMap<u64, std::path::PathBuf> =
        std::collections::HashMap::new();

    let mut tick = tokio::time::interval(std::time::Duration::from_millis(66));
    let mut session_err: Option<anyhow::Error> = None;
    loop {
        tokio::select! {
            _ = &mut disc_rx => {
                let _ = out_tx.send(WireMessage::Disconnect("Encerrado pelo host".into()));
                break;
            }
            _ = tick.tick() => {
                if let Some(cap) = capturer.as_mut() {
                    if let Ok(frame) = cap.capture_rgba() {
                        last_w = frame.width;
                        last_h = frame.height;
                        if let Ok((is_kf, payload)) = encoder.encode(frame.width, frame.height, &frame.rgba) {
                            if out_tx.send(WireMessage::VideoFrame {
                                width: frame.width,
                                height: frame.height,
                                is_keyframe: is_kf,
                                payload,
                            }).is_err() {
                                break;
                            }
                        }
                    }
                }
            }
            Some(msg_res) = in_rx.recv() => {
                match msg_res {
                    Ok(WireMessage::InputEvent(ev)) if granted_perms.allow_control => {
                        if !granted_perms.allow_window_mgmt && is_window_mgmt_event(&ev) {
                            continue;
                        }
                        if let Some(inj) = injector.as_mut() {
                            let _ = inj.inject(&ev, last_w, last_h);
                        }
                    }
                    Ok(WireMessage::ClipboardText(txt)) if granted_perms.allow_clipboard => {
                        let _ = set_clipboard_text(&txt);
                    }
                    Ok(WireMessage::FileChunk {
                        transfer_id,
                        file_name,
                        total_size: _,
                        offset,
                        data,
                        eof,
                    }) if granted_perms.allow_file_transfer => {
                        use std::io::{Seek, SeekFrom, Write};
                        let safe_name = sanitize_filename(&file_name);
                        let target_path = active_files.entry(transfer_id).or_insert_with(|| {
                            let dir = downloads_dir();
                            let _ = std::fs::create_dir_all(&dir);
                            dir.join(&safe_name)
                        });
                        if let Ok(mut f) = std::fs::OpenOptions::new()
                            .create(true)
                            .write(true)
                            .truncate(offset == 0)
                            .open(&*target_path)
                        {
                            let _ = f.seek(SeekFrom::Start(offset));
                            let _ = f.write_all(&data);
                        }
                        if eof {
                            let saved = active_files.remove(&transfer_id);
                            let mut s = state.lock().unwrap();
                            let msg = format!(
                                "Arquivo recebido: {} ({})",
                                safe_name,
                                saved
                                    .as_ref()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_default()
                            );
                            s.file_transfer_status = Some(msg.clone());
                            s.status_message = msg;
                        }
                    }
                    Ok(WireMessage::AudioChunk { .. }) if granted_perms.allow_audio => {}
                    Ok(WireMessage::Ping(ts)) => {
                        let _ = out_tx.send(WireMessage::Pong(ts));
                    }
                    Ok(WireMessage::Disconnect(_)) => break,
                    Ok(_) => {}
                    Err(e) => {
                        session_err = Some(e);
                        break;
                    }
                }
            }
            else => break,
        }
    }

    drop(out_tx);
    reader_task.abort();
    let _ = writer_task.await;

    let mut s = state.lock().unwrap();
    s.active_host_session = None;
    s.host_disconnect_tx = None;
    if let Some(e) = session_err {
        return Err(e);
    }
    Ok(())
}

fn is_window_mgmt_event(ev: &RemoteInputEvent) -> bool {
    matches!(
        ev,
        RemoteInputEvent::Key { key_name, .. }
            if matches!(key_name.as_str(), "Super" | "Meta" | "Alt+F4" | "F4" | "Escape")
    )
}

pub async fn run_client_controller(
    state: Arc<Mutex<SharedAppState>>,
    mut rx: mpsc::UnboundedReceiver<UiCommand>,
) {
    let mut next_file_id = 1u64;
    while let Some(cmd) = rx.recv().await {
        if let UiCommand::Connect { target, password } = cmd {
            let (identity, perms, dev_name, resolved, relay_server, clean_digits) = {
                let mut s = state.lock().unwrap();
                let res = s.resolve_target(&target);
                let digits = PersistedData::extract_pure_veyronix_id(&target)
                    .or_else(|| {
                        s.persisted
                            .contacts
                            .iter()
                            .find(|c| c.name.eq_ignore_ascii_case(target.trim()))
                            .and_then(|c| c.veyronix_id.clone())
                    })
                    .unwrap_or_default();
                let relay = s.persisted.settings.relay_server.trim().to_string();
                s.connecting_target = Some(res.clone());
                s.status_message = format!("Conectando a {res}...");
                s.file_transfer_status = None;
                (
                    s.identity.clone(),
                    s.permissions(),
                    s.persisted.settings.device_name.clone(),
                    res,
                    relay,
                    digits,
                )
            };

            let connect_fut = async {
                let direct_res = EncryptedStream::connect(
                    &resolved,
                    &identity,
                    dev_name.clone(),
                    current_platform_name().to_string(),
                )
                .await;

                match direct_res {
                    Ok(enc) => Ok((enc, resolved.clone())),
                    Err(direct_err) => {
                        if !relay_server.is_empty() && clean_digits.len() == 9 {
                            state.lock().unwrap().status_message = format!(
                                "Conectando via Relay ({relay_server}) ao ID {}...",
                                format_veyronix_id(&clean_digits)
                            );
                            EncryptedStream::connect_via_relay(
                                &relay_server,
                                &clean_digits,
                                &identity,
                                dev_name,
                                current_platform_name().to_string(),
                            )
                            .await
                            .map(|enc| (enc, format!("relay:{clean_digits}")))
                            .map_err(|re| anyhow::anyhow!("Direto: {direct_err} | Relay: {re}"))
                        } else {
                            Err(direct_err)
                        }
                    }
                }
            };

            let conn_res = tokio::select! {
                res = connect_fut => Some(res),
                cmd_opt = rx.recv() => {
                    if let Some(UiCommand::Disconnect) = cmd_opt {
                        let mut s = state.lock().unwrap();
                        s.connecting_target = None;
                        s.status_message = "Conexão cancelada.".into();
                    }
                    None
                }
            };

            let Some(conn_res) = conn_res else {
                state.lock().unwrap().connecting_target = None;
                continue;
            };

            match conn_res {
                Ok((mut enc, connected_via)) => {
                    // Verify or pin Ed25519 public key for saved contacts to prevent MITM
                    let pin_check = {
                        let mut s = state.lock().unwrap();
                        s.persisted.verify_or_pin_contact_key_with_target(
                            &enc.peer_hello.veyronix_id,
                            Some(&connected_via),
                            enc.peer_hello.ed25519_pubkey,
                        )
                    };
                    if let Err(alert) = pin_check {
                        let _ = enc
                            .send(&WireMessage::Disconnect("Chave Ed25519 divergente".into()))
                            .await;
                        let mut s = state.lock().unwrap();
                        s.connecting_target = None;
                        s.status_message = alert;
                        continue;
                    }

                    state.lock().unwrap().status_message =
                        format!("Aguardando aprovação em {connected_via}...");
                    let _ = enc
                        .send(&WireMessage::AuthRequest {
                            password,
                            requested_permissions: perms,
                        })
                        .await;

                    let auth_res = tokio::select! {
                        r = tokio::time::timeout(std::time::Duration::from_secs(65), enc.recv()) => {
                            match r {
                                Ok(inner) => Some(inner),
                                Err(_) => Some(Err(anyhow::anyhow!("tempo esgotado aguardando aprovação"))),
                            }
                        }
                        cmd_opt = rx.recv() => {
                            if let Some(UiCommand::Disconnect) = cmd_opt {
                                let _ = enc.send(&WireMessage::Disconnect("Cancelado pelo cliente".into())).await;
                                let mut s = state.lock().unwrap();
                                s.connecting_target = None;
                                s.status_message = "Solicitação cancelada.".into();
                            }
                            None
                        }
                    };

                    let Some(auth_res) = auth_res else {
                        state.lock().unwrap().connecting_target = None;
                        continue;
                    };
                    state.lock().unwrap().connecting_target = None;

                    match auth_res {
                        Ok(WireMessage::AuthResponse {
                            accepted: true,
                            access_level,
                            ..
                        }) => {
                            {
                                let mut s = state.lock().unwrap();
                                let peer_name = enc.peer_hello.device_name.clone();
                                let peer_id = enc.peer_hello.veyronix_id.clone();
                                let peer_plat = enc.peer_hello.platform.clone();
                                s.persisted.record_recent(
                                    peer_name.clone(),
                                    connected_via.clone(),
                                    Some(peer_id.clone()),
                                    peer_plat,
                                );
                                s.active_peer_label = Some(peer_name);
                                s.active_peer_id = Some(peer_id);
                                s.active_access_level = Some(access_level);
                                s.status_message =
                                    format!("Conectado a {connected_via} ({access_level:?})");
                            }
                            let (mut reader, mut writer) = enc.into_split();
                            let (out_tx, mut out_rx) = mpsc::unbounded_channel::<WireMessage>();
                            let writer_task = tokio::spawn(async move {
                                while let Some(msg) = out_rx.recv().await {
                                    if writer.send(&msg).await.is_err() {
                                        break;
                                    }
                                }
                            });
                            let (in_tx, mut in_rx) =
                                mpsc::unbounded_channel::<Result<WireMessage>>();
                            let reader_task = tokio::spawn(async move {
                                loop {
                                    match reader.recv().await {
                                        Ok(m) => {
                                            if in_tx.send(Ok(m)).is_err() {
                                                break;
                                            }
                                        }
                                        Err(e) => {
                                            let _ = in_tx.send(Err(e));
                                            break;
                                        }
                                    }
                                }
                            });

                            let mut decoder = FrameDecoder::new();
                            let mut frames_count = 0u32;
                            let mut fps_timer = std::time::Instant::now();
                            loop {
                                tokio::select! {
                                    Some(inner_cmd) = rx.recv() => {
                                        match inner_cmd {
                                            UiCommand::Disconnect => {
                                                let _ = out_tx.send(WireMessage::Disconnect("Sessão encerrada pelo usuário".into()));
                                                break;
                                            }
                                            UiCommand::SendInput(ev) => {
                                                let _ = out_tx.send(WireMessage::InputEvent(ev));
                                            }
                                            UiCommand::SyncClipboard => {
                                                if let Some(txt) = get_clipboard_text() {
                                                    let _ = out_tx.send(WireMessage::ClipboardText(txt));
                                                }
                                            }
                                            UiCommand::SendFile(path) => {
                                                let file_id = next_file_id;
                                                next_file_id += 1;
                                                let fname = path
                                                    .file_name()
                                                    .and_then(|n| n.to_str())
                                                    .unwrap_or("arquivo.bin")
                                                    .to_string();
                                                match std::fs::read(&path) {
                                                    Ok(bytes) => {
                                                        const CHUNK_SIZE: usize = 64 * 1024;
                                                        let total = bytes.len();
                                                        if total == 0 {
                                                            let _ = out_tx.send(WireMessage::FileChunk {
                                                                transfer_id: file_id,
                                                                file_name: fname.clone(),
                                                                total_size: 0,
                                                                offset: 0,
                                                                data: Vec::new(),
                                                                eof: true,
                                                            });
                                                        } else {
                                                            let mut offset = 0usize;
                                                            while offset < total {
                                                                let end = (offset + CHUNK_SIZE).min(total);
                                                                let eof = end == total;
                                                                if out_tx
                                                                    .send(WireMessage::FileChunk {
                                                                        transfer_id: file_id,
                                                                        file_name: fname.clone(),
                                                                        total_size: total as u64,
                                                                        offset: offset as u64,
                                                                        data: bytes[offset..end].to_vec(),
                                                                        eof,
                                                                    })
                                                                    .is_err()
                                                                {
                                                                    break;
                                                                }
                                                                offset = end;
                                                            }
                                                        }
                                                        state.lock().unwrap().file_transfer_status =
                                                            Some(format!("Arquivo enviado: {fname} ({total} bytes)"));
                                                    }
                                                    Err(e) => {
                                                        state.lock().unwrap().file_transfer_status =
                                                            Some(format!("Erro ao ler arquivo: {e}"));
                                                    }
                                                }
                                            }
                                            UiCommand::Connect { .. } => break,
                                        }
                                    }
                                    Some(msg) = in_rx.recv() => {
                                        match msg {
                                            Ok(WireMessage::VideoFrame { width, height, is_keyframe, payload }) => {
                                                if let Ok(rgba) = decoder.decode(width, height, is_keyframe, &payload) {
                                                    frames_count += 1;
                                                    let mut s = state.lock().unwrap();
                                                    s.remote_frame = Some(RemoteFrame {
                                                        width,
                                                        height,
                                                        rgba: rgba.to_vec(),
                                                    });
                                                    let elapsed = fps_timer.elapsed().as_secs_f32();
                                                    if elapsed >= 1.0 {
                                                        s.fps = frames_count as f32 / elapsed;
                                                        frames_count = 0;
                                                        fps_timer = std::time::Instant::now();
                                                    }
                                                }
                                            }
                                            Ok(WireMessage::Disconnect(r)) => {
                                                state.lock().unwrap().status_message = format!("Desconectado: {r}");
                                                break;
                                            }
                                            Err(e) => {
                                                state.lock().unwrap().status_message = format!("Conexão encerrada: {e}");
                                                break;
                                            }
                                            _ => {}
                                        }
                                    }
                                    else => break,
                                }
                            }
                            drop(out_tx);
                            reader_task.abort();
                            let _ = writer_task.await;
                            let mut s = state.lock().unwrap();
                            s.active_peer_label = None;
                            s.active_peer_id = None;
                            s.active_access_level = None;
                            s.remote_frame = None;
                            s.fps = 0.0;
                        }
                        Ok(WireMessage::AuthResponse { reason, .. }) => {
                            state.lock().unwrap().status_message = format!(
                                "Acesso recusado: {}",
                                reason.unwrap_or_else(|| "Negado".into())
                            );
                        }
                        Err(e) => {
                            state.lock().unwrap().status_message =
                                format!("Falha na autenticação: {e}");
                        }
                        _ => {}
                    }
                }
                Err(e) => {
                    let mut s = state.lock().unwrap();
                    s.connecting_target = None;
                    s.status_message = format!("Falha ao conectar em {resolved}: {e}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn spawn_test_host() -> (SocketAddr, Arc<Mutex<SharedAppState>>) {
        let host_id = NodeIdentity::generate();
        let test_cfg = std::env::temp_dir().join(format!(
            "veyronix_test_{}_{}",
            std::process::id(),
            host_id.veyronix_id
        ));
        std::env::set_var("VEYRONIX_CONFIG_DIR", &test_cfg);
        let mut state = SharedAppState::new(host_id.clone(), Some(7070));
        state.persisted.settings.unattended_hash = None;
        let state = Arc::new(Mutex::new(state));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let st_clone = state.clone();
        tokio::spawn(async move {
            loop {
                if let Ok((stream, peer_addr)) = listener.accept().await {
                    let st = st_clone.clone();
                    let id = host_id.clone();
                    tokio::spawn(async move {
                        let _ = handle_incoming_peer(stream, peer_addr, id, st).await;
                    });
                }
            }
        });
        (addr, state)
    }

    #[tokio::test]
    async fn incoming_request_popup_deny_normal_and_admin_e2e() {
        let (addr, host_state) = spawn_test_host().await;
        let client_id = NodeIdentity::generate();

        // --- CASE 1: DENY ---
        let mut client1 = EncryptedStream::connect(
            &addr.to_string(),
            &client_id,
            "LAPTOP-CLIENTE".into(),
            "windows".into(),
        )
        .await
        .unwrap();
        client1
            .send(&WireMessage::AuthRequest {
                password: None,
                requested_permissions: SessionPermissions::default(),
            })
            .await
            .unwrap();

        // Wait for popup request to appear in SharedAppState
        let req_id = loop {
            {
                let s = host_state.lock().unwrap();
                if let Some(req) = s.pending_requests.first() {
                    assert_eq!(req.device_name, "LAPTOP-CLIENTE");
                    assert_eq!(req.remote_ip, "127.0.0.1");
                    assert_eq!(req.veyronix_id, client_id.formatted_id());
                    break req.request_id;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        };
        host_state
            .lock()
            .unwrap()
            .respond_to_request(req_id, IncomingDecision::Deny);

        match client1.recv().await.unwrap() {
            WireMessage::AuthResponse {
                accepted,
                access_level,
                ..
            } => {
                assert!(!accepted);
                assert_eq!(access_level, AccessLevel::Denied);
            }
            other => panic!("expected AuthResponse::Denied, got {other:?}"),
        }

        // --- CASE 2: NORMAL ACCESS WITH CUSTOM PERMISSIONS ---
        let mut client2 = EncryptedStream::connect(
            &addr.to_string(),
            &client_id,
            "PC-NORMAL".into(),
            "linux-x11".into(),
        )
        .await
        .unwrap();
        client2
            .send(&WireMessage::AuthRequest {
                password: None,
                requested_permissions: SessionPermissions::default(),
            })
            .await
            .unwrap();

        let req_id2 = loop {
            {
                let s = host_state.lock().unwrap();
                if let Some(req) = s.pending_requests.first() {
                    assert_eq!(req.device_name, "PC-NORMAL");
                    break req.request_id;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        };
        let custom_perms = SessionPermissions {
            allow_control: true,
            allow_clipboard: true,
            allow_file_transfer: false,
            allow_audio: true,
            allow_window_mgmt: false,
            admin_access: false,
        };
        host_state
            .lock()
            .unwrap()
            .respond_to_request(req_id2, IncomingDecision::Normal(custom_perms));

        match client2.recv().await.unwrap() {
            WireMessage::AuthResponse {
                accepted,
                access_level,
                granted_permissions,
                ..
            } => {
                assert!(accepted);
                assert_eq!(access_level, AccessLevel::Normal);
                assert!(granted_permissions.allow_audio);
                assert!(granted_permissions.allow_clipboard);
                assert!(!granted_permissions.allow_window_mgmt);
                assert!(!granted_permissions.admin_access);
            }
            other => panic!("expected AuthResponse::Normal, got {other:?}"),
        }
        client2
            .send(&WireMessage::Disconnect("done".into()))
            .await
            .unwrap();

        // --- CASE 3: ADMIN ACCESS + ENCRYPTED PING/PONG ---
        let mut client3 = EncryptedStream::connect(
            &addr.to_string(),
            &client_id,
            "PC-ADM".into(),
            "linux-x11".into(),
        )
        .await
        .unwrap();
        client3
            .send(&WireMessage::AuthRequest {
                password: None,
                requested_permissions: SessionPermissions::default(),
            })
            .await
            .unwrap();

        let req_id3 = loop {
            {
                let s = host_state.lock().unwrap();
                if let Some(req) = s.pending_requests.first() {
                    break req.request_id;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        };
        host_state.lock().unwrap().respond_to_request(
            req_id3,
            IncomingDecision::Admin(SessionPermissions::default()),
        );

        match client3.recv().await.unwrap() {
            WireMessage::AuthResponse {
                accepted,
                access_level,
                granted_permissions,
                ..
            } => {
                assert!(accepted);
                assert_eq!(access_level, AccessLevel::Admin);
                assert!(granted_permissions.admin_access);
            }
            other => panic!("expected AuthResponse::Admin, got {other:?}"),
        }

        // Send encrypted Ping and expect Pong (skipping any VideoFrame if X11 display exists)
        client3.send(&WireMessage::Ping(123456)).await.unwrap();
        let mut got_pong = false;
        for _ in 0..10 {
            match client3.recv().await.unwrap() {
                WireMessage::Pong(ts) => {
                    assert_eq!(ts, 123456);
                    got_pong = true;
                    break;
                }
                WireMessage::VideoFrame { .. } => continue,
                _ => {}
            }
        }
        assert!(got_pong, "expected encrypted Pong reply from host");
        client3
            .send(&WireMessage::Disconnect("test complete".into()))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn trusted_device_auto_connects_without_popup_and_without_admin() {
        let (addr, host_state) = spawn_test_host().await;
        let trusted_id = NodeIdentity::generate();

        // Register trusted_id as a contact with trusted_auto_accept = true
        host_state.lock().unwrap().persisted.add_contact(
            "MEU-CELULAR".into(),
            trusted_id.veyronix_id.clone(),
            "Confiável".into(),
            String::new(),
            true,
        );

        let mut client = EncryptedStream::connect(
            &addr.to_string(),
            &trusted_id,
            "PIXEL-ANDROID".into(),
            "android".into(),
        )
        .await
        .unwrap();
        let mut req_perms = SessionPermissions::default();
        req_perms.admin_access = true; // even if client asks for admin, host MUST deny admin!
        client
            .send(&WireMessage::AuthRequest {
                password: None,
                requested_permissions: req_perms,
            })
            .await
            .unwrap();

        match client.recv().await.unwrap() {
            WireMessage::AuthResponse {
                accepted,
                access_level,
                granted_permissions,
                ..
            } => {
                assert!(accepted);
                assert_eq!(access_level, AccessLevel::Normal);
                assert!(!granted_permissions.admin_access);
            }
            other => panic!("expected auto-accepted Normal AuthResponse, got {other:?}"),
        }

        let s = host_state.lock().unwrap();
        assert!(s.pending_requests.is_empty(), "must not open approval popup");
        assert_eq!(s.connection_notices.len(), 1);
        assert_eq!(s.connection_notices[0].device_name, "MEU-CELULAR");
        assert_eq!(s.connection_notices[0].remote_ip, "127.0.0.1");
        drop(s);

        client
            .send(&WireMessage::Disconnect("done".into()))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn file_transfer_e2e_and_path_sanitization() {
        let dl_dir = std::env::temp_dir().join(format!(
            "veyronix_dl_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dl_dir);
        std::env::set_var("VEYRONIX_DOWNLOADS_DIR", &dl_dir);

        let (addr, host_state) = spawn_test_host().await;
        let client_id = NodeIdentity::generate();
        host_state.lock().unwrap().persisted.add_contact(
            "SENDER".into(),
            client_id.veyronix_id.clone(),
            "Teste".into(),
            String::new(),
            true,
        );

        let mut client = EncryptedStream::connect(
            &addr.to_string(),
            &client_id,
            "SENDER".into(),
            "linux-x11".into(),
        )
        .await
        .unwrap();
        client
            .send(&WireMessage::AuthRequest {
                password: None,
                requested_permissions: SessionPermissions::default(),
            })
            .await
            .unwrap();
        let _ = client.recv().await.unwrap();

        // Send path-traversal filename in 2 chunks
        client
            .send(&WireMessage::FileChunk {
                transfer_id: 99,
                file_name: "../../evil/relatorio.txt".into(),
                total_size: 21,
                offset: 0,
                data: b"Veyronix ".to_vec(),
                eof: false,
            })
            .await
            .unwrap();
        client
            .send(&WireMessage::FileChunk {
                transfer_id: 99,
                file_name: "../../evil/relatorio.txt".into(),
                total_size: 21,
                offset: 9,
                data: b"E2E File OK!".to_vec(),
                eof: true,
            })
            .await
            .unwrap();

        // Sync with Ping/Pong so host has processed both chunks
        client.send(&WireMessage::Ping(777)).await.unwrap();
        for _ in 0..10 {
            match client.recv().await.unwrap() {
                WireMessage::Pong(777) => break,
                _ => continue,
            }
        }

        let expected = dl_dir.join("relatorio.txt");
        let content = std::fs::read_to_string(&expected).expect("sanitized file must exist");
        assert_eq!(content, "Veyronix E2E File OK!");
        assert_eq!(sanitize_filename("../../a/b\\c.txt"), "c.txt");
        assert_eq!(sanitize_filename(".."), "arquivo_recebido.bin");

        let _ = client.send(&WireMessage::Disconnect("done".into())).await;
        let _ = std::fs::remove_dir_all(&dl_dir);
    }

    #[test]
    fn contact_pubkey_pinning_detects_mitm() {
        let mut data = PersistedData::default();
        let peer = NodeIdentity::generate();
        let attacker = NodeIdentity::generate();
        data.add_contact(
            "SERVIDOR".into(),
            peer.veyronix_id.clone(),
            "Prod".into(),
            String::new(),
            false,
        );

        let peer_pk = peer.signing_key.verifying_key().to_bytes();
        let attacker_pk = attacker.signing_key.verifying_key().to_bytes();

        // First connection pins the key
        assert!(data
            .verify_or_pin_contact_key(&peer.veyronix_id, peer_pk)
            .is_ok());
        assert_eq!(data.contacts[0].pinned_pubkey, Some(peer_pk));

        // Reconnect with same key succeeds
        assert!(data
            .verify_or_pin_contact_key(&peer.veyronix_id, peer_pk)
            .is_ok());

        // MITM with different Ed25519 key is rejected!
        let err = data
            .verify_or_pin_contact_key(&peer.veyronix_id, attacker_pk)
            .unwrap_err();
        assert!(err.contains("ALERTA DE SEGURANÇA"));

        // Regression test: IP:port with 9 digits ("10.0.0.1:7070" -> "100017070")
        // MUST NOT be treated as a 9-digit Veyronix ID!
        assert_eq!(PersistedData::extract_pure_veyronix_id("10.0.0.1:7070"), None);
        assert_eq!(
            PersistedData::extract_pure_veyronix_id("140 413 488"),
            Some("140413488".to_string())
        );

        // IP-based contact pins key via connected_target and detects MITM
        data.add_contact(
            "NAS-LOCAL".into(),
            "192.168.1.50:7070".into(),
            "LAN".into(),
            String::new(),
            false,
        );
        let nas = NodeIdentity::generate();
        let nas_pk = nas.signing_key.verifying_key().to_bytes();
        assert!(data
            .verify_or_pin_contact_key_with_target(&nas.veyronix_id, Some("192.168.1.50:7070"), nas_pk)
            .is_ok());
        assert!(data
            .verify_or_pin_contact_key_with_target(&nas.veyronix_id, Some("192.168.1.50:7070"), attacker_pk)
            .is_err());
    }
}
