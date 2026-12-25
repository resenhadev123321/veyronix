use jni::objects::{JByteArray, JClass, JIntArray, JString};
use jni::sys::{jboolean, jfloat, jint, jstring, JNI_TRUE};
use jni::JNIEnv;
use serde::Serialize;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use veyronix_media::{FrameDecoder, FrameEncoder};
use veyronix_net::EncryptedStream;
use veyronix_proto::{
    MouseBtn, NodeIdentity, RemoteInputEvent, SessionPermissions, WireMessage, DEFAULT_PORT,
};

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static IDENTITY: Mutex<Option<NodeIdentity>> = Mutex::new(None);
static ENCODER: Mutex<Option<FrameEncoder>> = Mutex::new(None);
static DISCOVERED: Mutex<Vec<DiscoveredPeerInfo>> = Mutex::new(Vec::new());
static DISCOVERY_STARTED: OnceLock<()> = OnceLock::new();
static SESSION_STATUS: Mutex<SessionStatusSnapshot> = Mutex::new(SessionStatusSnapshot::idle());
static LATEST_FRAME: Mutex<Option<DecodedArgbFrame>> = Mutex::new(None);
static CMD_TX: Mutex<Option<mpsc::UnboundedSender<ClientCmd>>> = Mutex::new(None);

#[derive(Clone, Serialize)]
struct DiscoveredPeerInfo {
    veyronix_id: String,
    device_name: String,
    platform: String,
    addr: String,
}

#[derive(Clone, Serialize)]
struct SessionStatusSnapshot {
    state: String, // "idle", "connecting", "connected", "error"
    message: String,
    peer_name: String,
    access_level: String,
    frame_width: u32,
    frame_height: u32,
    fps: f32,
}

impl SessionStatusSnapshot {
    const fn idle() -> Self {
        Self {
            state: String::new(),
            message: String::new(),
            peer_name: String::new(),
            access_level: String::new(),
            frame_width: 0,
            frame_height: 0,
            fps: 0.0,
        }
    }
}

struct DecodedArgbFrame {
    width: u32,
    height: u32,
    argb: Vec<i32>,
}

enum ClientCmd {
    Input(RemoteInputEvent),
    Clipboard(String),
    Disconnect,
}

fn runtime() -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime")
    })
}

fn get_str(env: &mut JNIEnv, s: JString) -> String {
    env.get_string(&s)
        .map(|js| js.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn ensure_identity(files_dir: Option<&str>) -> NodeIdentity {
    let mut guard = IDENTITY.lock().unwrap();
    if let Some(id) = guard.as_ref() {
        return id.clone();
    }
    let id = if let Some(dir) = files_dir {
        let key_path = PathBuf::from(dir).join("veyronix_node.key");
        if let Ok(bytes) = std::fs::read(&key_path) {
            if bytes.len() == 32 {
                let seed: [u8; 32] = bytes.try_into().unwrap();
                NodeIdentity::from_seed(seed)
            } else {
                let gen = NodeIdentity::generate();
                let _ = std::fs::create_dir_all(dir);
                let _ = std::fs::write(&key_path, gen.signing_key.to_bytes());
                gen
            }
        } else {
            let gen = NodeIdentity::generate();
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(&key_path, gen.signing_key.to_bytes());
            gen
        }
    } else {
        NodeIdentity::generate()
    };
    *guard = Some(id.clone());
    id
}

fn start_discovery_once(local_id: String) {
    DISCOVERY_STARTED.get_or_init(|| {
        runtime().spawn(veyronix_net::run_discovery_listener(
            local_id,
            move |beacon, src| {
                let peer_addr = SocketAddr::new(src.ip(), beacon.port).to_string();
                let mut list = DISCOVERED.lock().unwrap();
                if let Some(existing) = list.iter_mut().find(|p| p.veyronix_id == beacon.veyronix_id) {
                    existing.addr = peer_addr;
                    existing.device_name = beacon.device_name;
                    existing.platform = beacon.platform;
                } else {
                    list.push(DiscoveredPeerInfo {
                        veyronix_id: beacon.veyronix_id,
                        device_name: beacon.device_name,
                        platform: beacon.platform,
                        addr: peer_addr,
                    });
                }
            },
        ));
    });
}

fn set_status(state: &str, message: impl Into<String>, peer_name: &str, access_level: &str) {
    let mut s = SESSION_STATUS.lock().unwrap();
    s.state = state.to_string();
    s.message = message.into();
    s.peer_name = peer_name.to_string();
    s.access_level = access_level.to_string();
}

fn resolve_target_addr(input: &str) -> (String, String) {
    let trimmed = input.trim();
    let pure_id = if !trimmed.contains('.') && !trimmed.contains(':') {
        let d: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
        if d.len() == 9 { d } else { String::new() }
    } else {
        String::new()
    };
    if !pure_id.is_empty() {
        let peers = DISCOVERED.lock().unwrap();
        if let Some(p) = peers.iter().find(|p| p.veyronix_id == pure_id) {
            return (p.addr.clone(), pure_id);
        }
    }
    let addr = if trimmed.contains(':') {
        trimmed.to_string()
    } else {
        format!("{trimmed}:{DEFAULT_PORT}")
    };
    (addr, pure_id)
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_initNode<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    files_dir: JString<'local>,
) -> jstring {
    let dir = get_str(&mut env, files_dir);
    let id = ensure_identity(if dir.is_empty() { None } else { Some(&dir) });
    start_discovery_once(id.veyronix_id.clone());
    env.new_string(id.formatted_id())
        .expect("failed to allocate jstring")
        .into_raw()
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_generateNodeId<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    let id = ensure_identity(None);
    env.new_string(id.formatted_id())
        .expect("failed to allocate jstring")
        .into_raw()
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_getDiscoveredPeersJson<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    let list = DISCOVERED.lock().unwrap().clone();
    let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
    env.new_string(json)
        .expect("failed to allocate jstring")
        .into_raw()
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_connectToPeer<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    target: JString<'local>,
    device_name: JString<'local>,
    relay_addr: JString<'local>,
    password: JString<'local>,
) {
    let target_str = get_str(&mut env, target);
    let dev_name_str = get_str(&mut env, device_name);
    let relay_str = get_str(&mut env, relay_addr);
    let pw_str = get_str(&mut env, password);
    let pw_opt = if pw_str.is_empty() { None } else { Some(pw_str) };

    if let Some(old_tx) = CMD_TX.lock().unwrap().take() {
        let _ = old_tx.send(ClientCmd::Disconnect);
    }
    *LATEST_FRAME.lock().unwrap() = None;

    let identity = ensure_identity(None);
    let (resolved, digits) = resolve_target_addr(&target_str);
    set_status(
        "connecting",
        format!("Aguardando aprovação em {resolved}..."),
        "",
        "",
    );

    let (tx, mut rx) = mpsc::unbounded_channel::<ClientCmd>();
    *CMD_TX.lock().unwrap() = Some(tx);

    runtime().spawn(async move {
        let connect_fut = async {
            let direct = EncryptedStream::connect(
                &resolved,
                &identity,
                dev_name_str.clone(),
                "android".to_string(),
            )
            .await;

            match direct {
                Ok(enc) => Ok(enc),
                Err(direct_err) => {
                    if !relay_str.trim().is_empty() && digits.len() == 9 {
                        set_status(
                            "connecting",
                            format!("Conectando via Relay ({relay_str})..."),
                            "",
                            "",
                        );
                        EncryptedStream::connect_via_relay(
                            relay_str.trim(),
                            &digits,
                            &identity,
                            dev_name_str,
                            "android".to_string(),
                        )
                        .await
                        .map_err(|re| format!("Direto: {direct_err} | Relay: {re}"))
                    } else {
                        Err(direct_err.to_string())
                    }
                }
            }
        };

        let conn_res = tokio::select! {
            r = connect_fut => r,
            cmd = rx.recv() => {
                if matches!(cmd, Some(ClientCmd::Disconnect) | None) {
                    set_status("idle", "Conexão cancelada.", "", "");
                    return;
                }
                Err("Conexão interrompida".to_string())
            }
        };

        let mut enc = match conn_res {
            Ok(e) => e,
            Err(err) => {
                set_status("error", format!("Falha ao conectar em {resolved}: {err}"), "", "");
                return;
            }
        };

        set_status(
            "connecting",
            format!("Aguardando aprovação no PC ({resolved})..."),
            "",
            "",
        );

        if let Err(e) = enc
            .send(&WireMessage::AuthRequest {
                password: pw_opt,
                requested_permissions: SessionPermissions::default(),
            })
            .await
        {
            set_status("error", format!("Erro ao enviar solicitação: {e}"), "", "");
            return;
        }

        let auth_reply = tokio::select! {
            r = tokio::time::timeout(std::time::Duration::from_secs(65), enc.recv()) => {
                match r {
                    Ok(inner) => inner,
                    Err(_) => Err(anyhow::anyhow!("tempo esgotado aguardando aprovação")),
                }
            }
            cmd = rx.recv() => {
                if matches!(cmd, Some(ClientCmd::Disconnect) | None) {
                    let _ = enc.send(&WireMessage::Disconnect("Cancelado pelo celular".into())).await;
                    set_status("idle", "Solicitação cancelada.", "", "");
                    return;
                }
                Err(anyhow::anyhow!("Solicitação interrompida"))
            }
        };

        match auth_reply {
            Ok(WireMessage::AuthResponse {
                accepted: true,
                access_level,
                ..
            }) => {
                let peer_name = enc.peer_hello.device_name.clone();
                let level_str = format!("{access_level:?}");
                set_status(
                    "connected",
                    format!("Conectado a {peer_name} ({level_str})"),
                    &peer_name,
                    &level_str,
                );

                // Split into independent reader & writer tasks so sending mouse/keyboard
                // NEVER cancels an in-flight VideoFrame read!
                let (mut reader, mut writer) = enc.into_split();

                let writer_task = tokio::spawn(async move {
                    while let Some(cmd) = rx.recv().await {
                        match cmd {
                            ClientCmd::Input(ev) => {
                                if writer.send(&WireMessage::InputEvent(ev)).await.is_err() {
                                    break;
                                }
                            }
                            ClientCmd::Clipboard(txt) => {
                                if writer.send(&WireMessage::ClipboardText(txt)).await.is_err() {
                                    break;
                                }
                            }
                            ClientCmd::Disconnect => {
                                let _ = writer
                                    .send(&WireMessage::Disconnect("Encerrado pelo celular".into()))
                                    .await;
                                break;
                            }
                        }
                    }
                });

                let mut decoder = FrameDecoder::new();
                let mut frames = 0u32;
                let mut timer = std::time::Instant::now();

                loop {
                    match reader.recv().await {
                        Ok(WireMessage::VideoFrame {
                            width,
                            height,
                            is_keyframe,
                            payload,
                        }) => {
                            if let Ok(rgba) = decoder.decode(width, height, is_keyframe, &payload) {
                                let argb: Vec<i32> = rgba
                                    .chunks_exact(4)
                                    .map(|px| {
                                        let r = px[0] as i32;
                                        let g = px[1] as i32;
                                        let b = px[2] as i32;
                                        let a = px[3] as i32;
                                        (a << 24) | (r << 16) | (g << 8) | b
                                    })
                                    .collect();
                                *LATEST_FRAME.lock().unwrap() = Some(DecodedArgbFrame {
                                    width,
                                    height,
                                    argb,
                                });
                                frames += 1;
                                let mut st = SESSION_STATUS.lock().unwrap();
                                st.frame_width = width;
                                st.frame_height = height;
                                let elapsed = timer.elapsed().as_secs_f32();
                                if elapsed >= 1.0 {
                                    st.fps = frames as f32 / elapsed;
                                    frames = 0;
                                    timer = std::time::Instant::now();
                                }
                            }
                        }
                        Ok(WireMessage::Disconnect(reason)) => {
                            set_status("idle", format!("Desconectado: {reason}"), "", "");
                            break;
                        }
                        Err(e) => {
                            set_status("error", format!("Conexão encerrada: {e}"), "", "");
                            break;
                        }
                        _ => {}
                    }
                }
                writer_task.abort();
                *LATEST_FRAME.lock().unwrap() = None;
            }
            Ok(WireMessage::AuthResponse { reason, .. }) => {
                set_status(
                    "error",
                    format!(
                        "Acesso recusado: {}",
                        reason.unwrap_or_else(|| "Negado".into())
                    ),
                    "",
                    "",
                );
            }
            Err(e) => {
                set_status("error", format!("Falha na autenticação: {e}"), "", "");
            }
            _ => {}
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_pollSessionStatusJson<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    let snap = SESSION_STATUS.lock().unwrap().clone();
    let state_str = if snap.state.is_empty() {
        "idle".to_string()
    } else {
        snap.state
    };
    let msg_str = if snap.message.is_empty() {
        "Pronto para conectar · E2E ChaCha20-Poly1305".to_string()
    } else {
        snap.message
    };
    let out = SessionStatusSnapshot {
        state: state_str,
        message: msg_str,
        ..snap
    };
    let json = serde_json::to_string(&out).unwrap_or_else(|_| "{}".to_string());
    env.new_string(json)
        .expect("failed to allocate jstring")
        .into_raw()
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_takeLatestFrameArgb<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> JIntArray<'local> {
    let frame = LATEST_FRAME.lock().unwrap().take();
    match frame {
        Some(f) => {
            let mut packed = Vec::with_capacity(2 + f.argb.len());
            packed.push(f.width as i32);
            packed.push(f.height as i32);
            packed.extend_from_slice(&f.argb);
            let arr = env.new_int_array(packed.len() as i32).expect("int array");
            let _ = env.set_int_array_region(&arr, 0, &packed);
            arr
        }
        None => env.new_int_array(0).expect("empty int array"),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_sendMouseMove<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    norm_x: jfloat,
    norm_y: jfloat,
) {
    if let Some(tx) = CMD_TX.lock().unwrap().as_ref() {
        let _ = tx.send(ClientCmd::Input(RemoteInputEvent::MouseMove {
            norm_x,
            norm_y,
        }));
    }
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_sendMouseClick<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    button: jint,
    pressed: jboolean,
) {
    if let Some(tx) = CMD_TX.lock().unwrap().as_ref() {
        let btn = match button {
            1 => MouseBtn::Right,
            2 => MouseBtn::Middle,
            _ => MouseBtn::Left,
        };
        let _ = tx.send(ClientCmd::Input(RemoteInputEvent::MouseButton {
            button: btn,
            pressed: pressed == JNI_TRUE,
        }));
    }
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_sendKey<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    key_name: JString<'local>,
    pressed: jboolean,
) {
    let k = get_str(&mut env, key_name);
    if !k.is_empty() {
        if let Some(tx) = CMD_TX.lock().unwrap().as_ref() {
            let _ = tx.send(ClientCmd::Input(RemoteInputEvent::Key {
                key_name: k,
                pressed: pressed == JNI_TRUE,
            }));
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_sendText<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
) {
    let s = get_str(&mut env, text);
    if let Some(tx) = CMD_TX.lock().unwrap().as_ref() {
        for ch in s.chars() {
            let key_name = match ch {
                '\n' => "Enter".to_string(),
                '\t' => "Tab".to_string(),
                ' ' => "Space".to_string(),
                c => c.to_string(),
            };
            let _ = tx.send(ClientCmd::Input(RemoteInputEvent::Key {
                key_name: key_name.clone(),
                pressed: true,
            }));
            let _ = tx.send(ClientCmd::Input(RemoteInputEvent::Key {
                key_name,
                pressed: false,
            }));
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_sendMouseScroll<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    delta_x: jint,
    delta_y: jint,
) {
    if let Some(tx) = CMD_TX.lock().unwrap().as_ref() {
        let _ = tx.send(ClientCmd::Input(RemoteInputEvent::MouseScroll {
            delta_x,
            delta_y,
        }));
    }
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_sendClipboardText<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
) {
    let s = get_str(&mut env, text);
    if !s.is_empty() {
        if let Some(tx) = CMD_TX.lock().unwrap().as_ref() {
            let _ = tx.send(ClientCmd::Clipboard(s));
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_disconnectSession<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    if let Some(tx) = CMD_TX.lock().unwrap().take() {
        let _ = tx.send(ClientCmd::Disconnect);
    }
    set_status("idle", "Sessão encerrada", "", "");
}

#[no_mangle]
pub extern "system" fn Java_com_veyronix_app_VeyronixNative_encodeRgbaFrame<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    width: jint,
    height: jint,
    rgba: JByteArray<'local>,
) -> JByteArray<'local> {
    let bytes = env.convert_byte_array(rgba).unwrap_or_default();
    let mut guard = ENCODER.lock().unwrap();
    let enc = guard.get_or_insert_with(|| FrameEncoder::new(3));
    let payload = match enc.encode(width as u32, height as u32, &bytes) {
        Ok((_, data)) => data,
        Err(_) => Vec::new(),
    };
    env.byte_array_from_slice(&payload)
        .expect("failed to allocate JByteArray")
}
