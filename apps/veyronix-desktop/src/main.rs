#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod icons;
mod session;
mod shot;
mod storage;
mod ui;
mod updater;

use anyhow::Result;
use clap::Parser;
use session::{run_client_controller, run_host_listener, SharedAppState, UiCommand};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use tracing_subscriber::EnvFilter;
use ui::VeyronixApp;
use veyronix_proto::NodeIdentity;

const LOGO_ICON_PNG: &[u8] = include_bytes!("../assets/logo_icon.png");

#[derive(Parser, Debug)]
#[command(
    name = "veyronix",
    version,
    about = "Veyronix — Open-Source Cross-Platform Remote Desktop"
)]
struct Cli {
    /// Print this node's 9-digit Veyronix ID and exit.
    #[arg(long)]
    get_id: bool,

    /// Run headless background host service without opening GUI.
    #[arg(long)]
    service: bool,

    /// Run as a TCP relay server on the specified bind address (e.g. 0.0.0.0:7071).
    #[arg(long)]
    relay: Option<String>,

    /// Immediately connect to a remote host:port on startup.
    #[arg(long)]
    connect: Option<String>,

    /// Optional password for --connect.
    #[arg(long)]
    with_password: Option<String>,

    /// Override host listening port (default 7070).
    #[arg(long)]
    port: Option<u16>,
}

fn load_or_create_identity() -> NodeIdentity {
    if let Some(proj) = directories::ProjectDirs::from("com", "veyronix", "Veyronix") {
        let dir = proj.config_dir();
        let key_path = dir.join("node.key");
        if let Ok(bytes) = std::fs::read(&key_path) {
            if bytes.len() == 32 {
                let seed: [u8; 32] = bytes.try_into().unwrap();
                return NodeIdentity::from_seed(seed);
            }
        }
        let id = NodeIdentity::generate();
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&key_path, id.signing_key.to_bytes());
        return id;
    }
    NodeIdentity::generate()
}

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(LOGO_ICON_PNG).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

use eframe::egui;

/// Fictional data used only for visual QA screenshots (VEYRONIX_DEMO=1).
fn seed_demo(state: &Arc<Mutex<SharedAppState>>) {
    use session::DiscoveredPeer;
    use storage::{Contact, RecentConnection};
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut s = state.lock().unwrap();
    s.persisted.recents = vec![
        RecentConnection {
            label: "DESKTOP-7F3KQ2A".into(),
            target: "192.168.1.15:7070".into(),
            veyronix_id: Some("418902331".into()),
            platform: "windows".into(),
            last_seen_unix: now,
        },
        RecentConnection {
            label: "LAPTOP-4B6D9P1".into(),
            target: "192.168.1.24:7070".into(),
            veyronix_id: Some("772190845".into()),
            platform: "linux-x11".into(),
            last_seen_unix: now,
        },
        RecentConnection {
            label: "PC-GAMER".into(),
            target: "192.168.1.40:7070".into(),
            veyronix_id: Some("851344912".into()),
            platform: "windows".into(),
            last_seen_unix: now,
        },
    ];
    s.persisted.contacts = vec![
        Contact {
            id: 1,
            name: "PC-GAMER".into(),
            target: "192.168.1.40:7070".into(),
            veyronix_id: Some("851344912".into()),
            tag: "Casa".into(),
            notes: "Desktop principal".into(),
            trusted_auto_accept: true,
            pinned_pubkey: None,
        },
        Contact {
            id: 2,
            name: "SERVIDOR-LINUX".into(),
            target: "192.168.1.10:7070".into(),
            veyronix_id: None,
            tag: "Trabalho".into(),
            notes: "Ubuntu 24.04".into(),
            trusted_auto_accept: false,
            pinned_pubkey: None,
        },
    ];
    for (id, name, plat, addr) in [
        ("418902331", "DESKTOP-7F3KQ2A", "windows", "192.168.1.15:7070"),
        ("851344912", "PC-GAMER", "windows", "192.168.1.40:7070"),
    ] {
        s.discovered_peers.push(DiscoveredPeer {
            veyronix_id: id.into(),
            device_name: name.into(),
            platform: plat.into(),
            addr: addr.parse().unwrap(),
        });
    }
}

fn main() -> Result<()> {
    updater::cleanup_old_binary();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();

    let cli = Cli::parse();
    let identity = load_or_create_identity();

    if cli.get_id {
        println!("{}", identity.veyronix_id);
        return Ok(());
    }

    let rt = tokio::runtime::Runtime::new()?;

    if let Some(relay_addr) = cli.relay {
        return rt.block_on(veyronix_net::run_relay_server(&relay_addr));
    }

    let state = Arc::new(Mutex::new(SharedAppState::new(identity, cli.port)));
    if std::env::var("VEYRONIX_DEMO").is_ok() {
        seed_demo(&state);
    }

    if cli.service {
        rt.block_on(run_host_listener(state));
        return Ok(());
    }

    let (tx, rx) = mpsc::unbounded_channel::<UiCommand>();
    if let Some(target) = cli.connect {
        let _ = tx.send(UiCommand::Connect {
            target,
            password: cli.with_password,
        });
    }

    let host_state = state.clone();
    rt.spawn(async move {
        run_host_listener(host_state).await;
    });

    let client_state = state.clone();
    rt.spawn(async move {
        run_client_controller(client_state, rx).await;
    });

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Veyronix")
        .with_app_id("veyronix")
        .with_inner_size([1060.0, 640.0])
        .with_min_inner_size([860.0, 560.0])
        .with_decorations(false);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Veyronix",
        native_options,
        Box::new(move |cc| Ok(Box::new(VeyronixApp::new(cc, state, tx)))),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))?;

    Ok(())
}
