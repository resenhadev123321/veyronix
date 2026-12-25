use anyhow::Result;
use veyronix_proto::{MouseBtn, RemoteInputEvent};

/// Captured RGBA8 frame.
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Cross-platform screen capture trait.
pub trait ScreenCapturer: Send {
    fn capture_rgba(&mut self) -> Result<CapturedFrame>;
}

/// Cross-platform remote input injector trait.
pub trait InputInjector: Send {
    fn inject(&mut self, event: &RemoteInputEvent, screen_w: u32, screen_h: u32) -> Result<()>;
}

/// Returns a human-readable platform identifier.
pub fn current_platform_name() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland") {
            return "linux-wayland";
        }
        return "linux-x11";
    }
    #[cfg(target_os = "windows")]
    {
        return "windows";
    }
    #[cfg(target_os = "android")]
    {
        return "android";
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
    {
        "unknown"
    }
}

pub fn get_clipboard_text() -> Option<String> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        arboard::Clipboard::new().ok()?.get_text().ok()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

pub fn set_clipboard_text(text: &str) -> Result<()> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        let mut cb = arboard::Clipboard::new()?;
        cb.set_text(text.to_owned())?;
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = text;
    }
    Ok(())
}

// ============================================================================
// LINUX (X11 via x11rb + XTest)
// ============================================================================
#[cfg(target_os = "linux")]
pub mod linux_impl {
    use super::*;
    use anyhow::anyhow;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;

    pub struct X11Capturer {
        conn: RustConnection,
        root: u32,
        width: u16,
        height: u16,
    }

    impl X11Capturer {
        pub fn new() -> Result<Self> {
            let (conn, screen_num) = x11rb::connect(None)?;
            let screen = &conn.setup().roots[screen_num];
            Ok(Self {
                root: screen.root,
                width: screen.width_in_pixels,
                height: screen.height_in_pixels,
                conn,
            })
        }
    }

    impl ScreenCapturer for X11Capturer {
        fn capture_rgba(&mut self) -> Result<CapturedFrame> {
            let reply = self
                .conn
                .get_image(
                    ImageFormat::Z_PIXMAP,
                    self.root,
                    0,
                    0,
                    self.width,
                    self.height,
                    !0,
                )?
                .reply()?;

            // X11 ZPixmap 32-bit is typically BGRA -> convert to RGBA8.
            let mut rgba = reply.data;
            for px in rgba.chunks_exact_mut(4) {
                px.swap(0, 2);
                px[3] = 255;
            }
            Ok(CapturedFrame {
                width: self.width as u32,
                height: self.height as u32,
                rgba,
            })
        }
    }

    pub struct X11Injector {
        conn: RustConnection,
        root: u32,
        keysym_to_keycode: std::collections::HashMap<u32, u8>,
    }

    impl X11Injector {
        pub fn new() -> Result<Self> {
            let (conn, screen_num) = x11rb::connect(None)?;
            let setup = conn.setup();
            let root = setup.roots[screen_num].root;
            let min_kc = setup.min_keycode;
            let max_kc = setup.max_keycode;
            let mut keysym_to_keycode = std::collections::HashMap::new();
            if max_kc >= min_kc {
                let count = max_kc - min_kc + 1;
                if let Ok(cookie) = conn.get_keyboard_mapping(min_kc, count) {
                    if let Ok(reply) = cookie.reply() {
                        let per = reply.keysyms_per_keycode as usize;
                        if per > 0 {
                            for (i, chunk) in reply.keysyms.chunks(per).enumerate() {
                                let kc = min_kc.saturating_add(i as u8);
                                // Prefer unshifted keysym (index 0) and shifted (index 1)
                                for &ks in chunk.iter().take(2) {
                                    if ks != 0 {
                                        keysym_to_keycode.entry(ks).or_insert(kc);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Ok(Self {
                conn,
                root,
                keysym_to_keycode,
            })
        }

        fn resolve_keycode(&self, name: &str) -> Option<u8> {
            if let Some(ks) = key_name_to_x11_keysym(name) {
                if let Some(&kc) = self.keysym_to_keycode.get(&ks) {
                    return Some(kc);
                }
            }
            fallback_evdev_keycode(name)
        }
    }

    impl InputInjector for X11Injector {
        fn inject(&mut self, event: &RemoteInputEvent, screen_w: u32, screen_h: u32) -> Result<()> {
            match event {
                RemoteInputEvent::MouseMove { norm_x, norm_y } => {
                    let x = ((*norm_x).clamp(0.0, 1.0) * screen_w as f32) as i16;
                    let y = ((*norm_y).clamp(0.0, 1.0) * screen_h as f32) as i16;
                    self.conn.xtest_fake_input(6, 0, 0, self.root, x, y, 0)?;
                }
                RemoteInputEvent::MouseButton { button, pressed } => {
                    let code = match button {
                        MouseBtn::Left => 1,
                        MouseBtn::Middle => 2,
                        MouseBtn::Right => 3,
                    };
                    let ev_type = if *pressed { 4 } else { 5 };
                    self.conn.xtest_fake_input(ev_type, code, 0, self.root, 0, 0, 0)?;
                }
                RemoteInputEvent::MouseScroll { delta_x, delta_y } => {
                    if *delta_y != 0 {
                        let code = if *delta_y > 0 { 4 } else { 5 };
                        let steps = (*delta_y).unsigned_abs().clamp(1, 5);
                        for _ in 0..steps {
                            self.conn.xtest_fake_input(4, code, 0, self.root, 0, 0, 0)?;
                            self.conn.xtest_fake_input(5, code, 0, self.root, 0, 0, 0)?;
                        }
                    }
                    if *delta_x != 0 {
                        let code = if *delta_x > 0 { 7 } else { 6 };
                        let steps = (*delta_x).unsigned_abs().clamp(1, 5);
                        for _ in 0..steps {
                            self.conn.xtest_fake_input(4, code, 0, self.root, 0, 0, 0)?;
                            self.conn.xtest_fake_input(5, code, 0, self.root, 0, 0, 0)?;
                        }
                    }
                }
                RemoteInputEvent::Key { key_name, pressed } => {
                    if let Some(keycode) = self.resolve_keycode(key_name) {
                        let ev_type = if *pressed { 2 } else { 3 };
                        self.conn
                            .xtest_fake_input(ev_type, keycode, 0, self.root, 0, 0, 0)?;
                    } else {
                        return Err(anyhow!("unmapped key: {key_name}"));
                    }
                }
            }
            self.conn.flush()?;
            Ok(())
        }
    }

    pub fn key_name_to_x11_keysym(name: &str) -> Option<u32> {
        let k = name;
        if k == " " {
            return Some(0x0020);
        }
        let trimmed = k.trim();
        let mut chars = trimmed.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            let cp = ch as u32;
            if (0x20..=0x7e).contains(&cp) || (0xa0..=0xff).contains(&cp) {
                return Some(cp);
            }
            if cp > 0xff {
                return Some(0x0100_0000 | cp);
            }
        }
        if let Some(d) = trimmed.strip_prefix("Num") {
            if d.len() == 1 {
                let ch = d.chars().next()?;
                if ch.is_ascii_digit() {
                    return Some(ch as u32);
                }
            }
        }
        match trimmed {
            "Enter" | "Return" => Some(0xff0d),
            "Escape" => Some(0xff1b),
            "Backspace" => Some(0xff08),
            "Tab" => Some(0xff09),
            "Space" => Some(0x0020),
            "ArrowUp" | "Up" => Some(0xff52),
            "ArrowDown" | "Down" => Some(0xff54),
            "ArrowLeft" | "Left" => Some(0xff51),
            "ArrowRight" | "Right" => Some(0xff53),
            "Home" => Some(0xff50),
            "End" => Some(0xff57),
            "PageUp" => Some(0xff55),
            "PageDown" => Some(0xff56),
            "Insert" => Some(0xff63),
            "Delete" => Some(0xffff),
            "Shift" | "ShiftLeft" => Some(0xffe1),
            "ShiftRight" => Some(0xffe2),
            "Control" | "Ctrl" | "ControlLeft" => Some(0xffe3),
            "ControlRight" => Some(0xffe4),
            "Alt" | "AltLeft" => Some(0xffe9),
            "AltRight" => Some(0xffea),
            "Super" | "Meta" | "SuperLeft" => Some(0xffeb),
            "F1" => Some(0xffbe),
            "F2" => Some(0xffbf),
            "F3" => Some(0xffc0),
            "F4" => Some(0xffc1),
            "F5" => Some(0xffc2),
            "F6" => Some(0xffc3),
            "F7" => Some(0xffc4),
            "F8" => Some(0xffc5),
            "F9" => Some(0xffc6),
            "F10" => Some(0xffc7),
            "F11" => Some(0xffc8),
            "F12" => Some(0xffc9),
            "Minus" => Some(0x002d),
            "Plus" | "Equals" => Some(0x003d),
            "Comma" => Some(0x002c),
            "Period" => Some(0x002e),
            "Slash" => Some(0x002f),
            "Semicolon" => Some(0x003b),
            "Quote" => Some(0x0027),
            "OpenBracket" => Some(0x005b),
            "CloseBracket" => Some(0x005d),
            "Backslash" => Some(0x005c),
            "Backtick" => Some(0x0060),
            _ => None,
        }
    }

    fn fallback_evdev_keycode(name: &str) -> Option<u8> {
        match name {
            "Enter" | "Return" => Some(36),
            "Escape" => Some(9),
            "Backspace" => Some(22),
            "Tab" => Some(23),
            "Space" => Some(65),
            _ => None,
        }
    }

    const WAYLAND_PORTAL_PY: &str = r#"
import os, sys, struct, time, threading
import gi
gi.require_version('Gst', '1.0')
from gi.repository import Gio, GLib, Gst

Gst.init(None)
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
sender = bus.get_unique_name().lstrip(':').replace('.', '_')
counter = 0

def next_token():
    global counter
    counter += 1
    return f"veyronix_{os.getpid()}_{counter}"

def call_and_wait(iface, method, make_params):
    tok = next_token()
    req_path = f"/org/freedesktop/portal/desktop/request/{sender}/{tok}"
    loop = GLib.MainLoop()
    out = {}
    def on_sig(conn, sender_name, obj_path, iface_name, sig, params):
        code, results = params.unpack()
        out['code'] = code
        out['results'] = results
        loop.quit()
    sub = bus.signal_subscribe(
        "org.freedesktop.portal.Desktop",
        "org.freedesktop.portal.Request",
        "Response",
        req_path,
        None,
        Gio.DBusSignalFlags.NONE,
        on_sig,
    )
    GLib.timeout_add_seconds(60, loop.quit)
    bus.call_sync(
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        iface,
        method,
        make_params(tok),
        GLib.VariantType("(o)"),
        Gio.DBusCallFlags.NONE,
        -1,
        None,
    )
    if 'code' not in out:
        loop.run()
    bus.signal_unsubscribe(sub)
    return out.get('code', 1), out.get('results', {})

RD = "org.freedesktop.portal.RemoteDesktop"
SC = "org.freedesktop.portal.ScreenCast"

token_file = os.path.expanduser("~/.config/veyronix/wayland_remotedesktop.token")
os.makedirs(os.path.dirname(token_file), exist_ok=True)
initial_tok = None
if os.path.exists(token_file):
    try:
        initial_tok = open(token_file, "r").read().strip() or None
    except Exception:
        pass

def start_portal_session(restore_tok):
    code, res = call_and_wait(
        RD,
        "CreateSession",
        lambda tok: GLib.Variant("(a{sv})", ({
            "handle_token": GLib.Variant("s", tok),
            "session_handle_token": GLib.Variant("s", f"vey_{os.getpid()}_{counter}"),
        },)),
    )
    if code != 0:
        return code, None, {}
    sh = res["session_handle"]

    def make_select_devices(tok):
        opts = {
            "handle_token": GLib.Variant("s", tok),
            "types": GLib.Variant("u", 1 | 2),  # keyboard (1) + pointer (2)
            "persist_mode": GLib.Variant("u", 2),
        }
        if restore_tok:
            opts["restore_token"] = GLib.Variant("s", restore_tok)
        return GLib.Variant("(oa{sv})", (sh, opts))

    code, _ = call_and_wait(RD, "SelectDevices", make_select_devices)
    if code != 0:
        return code, None, {}

    code, _ = call_and_wait(
        SC,
        "SelectSources",
        lambda tok: GLib.Variant("(oa{sv})", (sh, {
            "handle_token": GLib.Variant("s", tok),
            "types": GLib.Variant("u", 1),  # monitor
            "multiple": GLib.Variant("b", False),
            "cursor_mode": GLib.Variant("u", 2),
        })),
    )
    if code != 0:
        return code, None, {}

    code, res = call_and_wait(
        RD,
        "Start",
        lambda tok: GLib.Variant("(osa{sv})", (sh, "", {"handle_token": GLib.Variant("s", tok)})),
    )
    return code, sh, res

code, session_handle, res = start_portal_session(initial_tok)
if code != 0 and initial_tok:
    try:
        os.remove(token_file)
    except Exception:
        pass
    code, session_handle, res = start_portal_session(None)

if code != 0 or not session_handle:
    sys.stderr.write(f"RemoteDesktop Start failed/cancelled: {code}\n")
    sys.exit(5)

if "restore_token" in res and res["restore_token"]:
    try:
        open(token_file, "w").write(str(res["restore_token"]))
    except Exception:
        pass

streams = res.get("streams", [])
if not streams:
    sys.stderr.write("No streams returned\n")
    sys.exit(6)

node_id = int(streams[0][0])
stream_props = streams[0][1] if len(streams[0]) > 1 else {}
orig_size = stream_props.get("size", (1920, 1080))
stream_w = float(orig_size[0]) if orig_size[0] else 1920.0
stream_h = float(orig_size[1]) if orig_size[1] else 1080.0

dbus_lock = threading.Lock()

def input_worker():
    for raw_line in sys.stdin:
        parts = raw_line.strip().split()
        if not parts:
            continue
        cmd = parts[0]
        try:
            with dbus_lock:
                if cmd == "M" and len(parts) == 3:
                    nx = max(0.0, min(1.0, float(parts[1])))
                    ny = max(0.0, min(1.0, float(parts[2])))
                    bus.call_sync(
                        "org.freedesktop.portal.Desktop",
                        "/org/freedesktop/portal/desktop",
                        RD,
                        "NotifyPointerMotionAbsolute",
                        GLib.Variant("(oa{sv}udd)", (session_handle, {}, node_id, nx * stream_w, ny * stream_h)),
                        None,
                        Gio.DBusCallFlags.NONE,
                        -1,
                        None,
                    )
                elif cmd == "B" and len(parts) == 3:
                    btn = int(parts[1])
                    state = int(parts[2])
                    bus.call_sync(
                        "org.freedesktop.portal.Desktop",
                        "/org/freedesktop/portal/desktop",
                        RD,
                        "NotifyPointerButton",
                        GLib.Variant("(oa{sv}iu)", (session_handle, {}, btn, state)),
                        None,
                        Gio.DBusCallFlags.NONE,
                        -1,
                        None,
                    )
                elif cmd == "S" and len(parts) == 3:
                    axis = int(parts[1])
                    steps = int(parts[2])
                    bus.call_sync(
                        "org.freedesktop.portal.Desktop",
                        "/org/freedesktop/portal/desktop",
                        RD,
                        "NotifyPointerAxisDiscrete",
                        GLib.Variant("(oa{sv}ui)", (session_handle, {}, axis, steps)),
                        None,
                        Gio.DBusCallFlags.NONE,
                        -1,
                        None,
                    )
                elif cmd == "K" and len(parts) == 3:
                    ks = int(parts[1])
                    state = int(parts[2])
                    bus.call_sync(
                        "org.freedesktop.portal.Desktop",
                        "/org/freedesktop/portal/desktop",
                        RD,
                        "NotifyKeyboardKeysym",
                        GLib.Variant("(oa{sv}iu)", (session_handle, {}, ks, state)),
                        None,
                        Gio.DBusCallFlags.NONE,
                        -1,
                        None,
                    )
        except Exception as e:
            sys.stderr.write(f"input err ({cmd}): {e}\n")

t_in = threading.Thread(target=input_worker, daemon=True)
t_in.start()

reply_var, fd_list = bus.call_with_unix_fd_list_sync(
    "org.freedesktop.portal.Desktop",
    "/org/freedesktop/portal/desktop",
    SC,
    "OpenPipeWireRemote",
    GLib.Variant("(oa{sv})", (session_handle, {})),
    GLib.VariantType("(h)"),
    Gio.DBusCallFlags.NONE,
    -1,
    None,
    None,
)
fd_idx = reply_var.unpack()[0]
pw_fd = fd_list.get(fd_idx)

pipeline_str = (
    f"pipewiresrc fd={pw_fd} path={node_id} do-timestamp=true ! "
    "videoconvert ! videoscale ! "
    "video/x-raw,format=RGBA,width=1280,height=720 ! "
    "appsink name=sink emit-signals=false max-buffers=1 drop=true sync=false"
)
pipeline = Gst.parse_launch(pipeline_str)
sink = pipeline.get_by_name("sink")
pipeline.set_state(Gst.State.PLAYING)

out = sys.stdout.buffer
while True:
    sample = sink.emit("try-pull-sample", 500 * Gst.MSECOND)
    if sample is None:
        continue
    buf = sample.get_buffer()
    caps = sample.get_caps().get_structure(0)
    w = caps.get_int("width")[1]
    h = caps.get_int("height")[1]
    ok, mapinfo = buf.map(Gst.MapFlags.READ)
    if ok:
        try:
            data = mapinfo.data
            out.write(struct.pack("<II", w, h))
            out.write(data)
            out.flush()
        except BrokenPipeError:
            break
        finally:
            buf.unmap(mapinfo)
    time.sleep(0.05)

pipeline.set_state(Gst.State.NULL)
"#;

    struct WaylandPortalProcess {
        child: std::process::Child,
        stdin: std::process::ChildStdin,
    }

    impl Drop for WaylandPortalProcess {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    pub struct WaylandPortalCapturer {
        _proc: std::sync::Arc<std::sync::Mutex<WaylandPortalProcess>>,
        latest: std::sync::Arc<std::sync::Mutex<Option<CapturedFrame>>>,
    }

    pub struct WaylandPortalInjector {
        proc: std::sync::Arc<std::sync::Mutex<WaylandPortalProcess>>,
    }

    impl WaylandPortalCapturer {
        pub fn new_pair() -> Result<(Self, WaylandPortalInjector)> {
            use std::io::Read;
            use std::process::{Command, Stdio};

            let mut child = Command::new("python3")
                .args(["-u", "-c", WAYLAND_PORTAL_PY])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .spawn()?;

            let stdin = child
                .stdin
                .take()
                .ok_or_else(|| anyhow!("failed to open Wayland portal stdin"))?;
            let mut stdout = child
                .stdout
                .take()
                .ok_or_else(|| anyhow!("failed to open Wayland portal stdout"))?;
            let latest = std::sync::Arc::new(std::sync::Mutex::new(None));
            let latest_bg = latest.clone();

            std::thread::spawn(move || {
                let mut hdr = [0u8; 8];
                while stdout.read_exact(&mut hdr).is_ok() {
                    let w = u32::from_le_bytes(hdr[0..4].try_into().unwrap());
                    let h = u32::from_le_bytes(hdr[4..8].try_into().unwrap());
                    let byte_len = (w as usize).saturating_mul(h as usize).saturating_mul(4);
                    if byte_len == 0 || byte_len > 32 * 1024 * 1024 {
                        break;
                    }
                    let mut rgba = vec![0u8; byte_len];
                    if stdout.read_exact(&mut rgba).is_err() {
                        break;
                    }
                    *latest_bg.lock().unwrap() = Some(CapturedFrame {
                        width: w,
                        height: h,
                        rgba,
                    });
                }
            });

            let shared = std::sync::Arc::new(std::sync::Mutex::new(WaylandPortalProcess {
                child,
                stdin,
            }));
            Ok((
                Self {
                    _proc: shared.clone(),
                    latest,
                },
                WaylandPortalInjector { proc: shared },
            ))
        }

        pub fn new() -> Result<Self> {
            Ok(Self::new_pair()?.0)
        }
    }

    impl ScreenCapturer for WaylandPortalCapturer {
        fn capture_rgba(&mut self) -> Result<CapturedFrame> {
            if let Some(frame) = self.latest.lock().unwrap().take() {
                return Ok(frame);
            }
            Err(anyhow!("waiting for Wayland PipeWire frame"))
        }
    }

    impl InputInjector for WaylandPortalInjector {
        fn inject(&mut self, event: &RemoteInputEvent, _w: u32, _h: u32) -> Result<()> {
            use std::io::Write;
            let line = match event {
                RemoteInputEvent::MouseMove { norm_x, norm_y } => {
                    format!("M {:.6} {:.6}\n", norm_x.clamp(0.0, 1.0), norm_y.clamp(0.0, 1.0))
                }
                RemoteInputEvent::MouseButton { button, pressed } => {
                    let code = match button {
                        MouseBtn::Left => 272,   // BTN_LEFT
                        MouseBtn::Right => 273,  // BTN_RIGHT
                        MouseBtn::Middle => 274, // BTN_MIDDLE
                    };
                    format!("B {} {}\n", code, if *pressed { 1 } else { 0 })
                }
                RemoteInputEvent::MouseScroll { delta_x, delta_y } => {
                    let mut out = String::new();
                    if *delta_y != 0 {
                        out.push_str(&format!("S 0 {}\n", -(*delta_y)));
                    }
                    if *delta_x != 0 {
                        out.push_str(&format!("S 1 {}\n", *delta_x));
                    }
                    out
                }
                RemoteInputEvent::Key { key_name, pressed } => {
                    if let Some(ks) = key_name_to_x11_keysym(key_name) {
                        format!("K {} {}\n", ks, if *pressed { 1 } else { 0 })
                    } else {
                        return Ok(());
                    }
                }
            };
            if !line.is_empty() {
                if let Ok(mut guard) = self.proc.lock() {
                    let _ = guard.stdin.write_all(line.as_bytes());
                    let _ = guard.stdin.flush();
                }
            }
            Ok(())
        }
    }
}

// ============================================================================
// WINDOWS (GDI BitBlt + SendInput)
// ============================================================================
#[cfg(target_os = "windows")]
pub mod windows_impl {
    use super::*;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
        MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    pub struct WinCapturer;

    impl WinCapturer {
        pub fn new() -> Result<Self> {
            Ok(Self)
        }
    }

    impl ScreenCapturer for WinCapturer {
        fn capture_rgba(&mut self) -> Result<CapturedFrame> {
            unsafe {
                let w = GetSystemMetrics(SM_CXSCREEN);
                let h = GetSystemMetrics(SM_CYSCREEN);
                let hdc_screen = GetDC(None);
                let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
                let hbm = CreateCompatibleBitmap(hdc_screen, w, h);
                let old = SelectObject(hdc_mem, hbm.into());
                let _ = BitBlt(hdc_mem, 0, 0, w, h, Some(hdc_screen), 0, 0, SRCCOPY);

                let mut bmi = BITMAPINFO::default();
                bmi.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                };

                let mut buf = vec![0u8; (w * h * 4) as usize];
                GetDIBits(
                    hdc_mem,
                    hbm,
                    0,
                    h as u32,
                    Some(buf.as_mut_ptr() as *mut _),
                    &mut bmi,
                    DIB_RGB_COLORS,
                );

                for px in buf.chunks_exact_mut(4) {
                    px.swap(0, 2);
                    px[3] = 255;
                }

                SelectObject(hdc_mem, old);
                let _ = DeleteObject(hbm.into());
                let _ = DeleteDC(hdc_mem);
                ReleaseDC(None, hdc_screen);

                Ok(CapturedFrame {
                    width: w as u32,
                    height: h as u32,
                    rgba: buf,
                })
            }
        }
    }

    pub struct WinInjector;

    impl WinInjector {
        pub fn new() -> Result<Self> {
            Ok(Self)
        }
    }

    impl InputInjector for WinInjector {
        fn inject(&mut self, event: &RemoteInputEvent, _w: u32, _h: u32) -> Result<()> {
            match event {
                RemoteInputEvent::MouseMove { norm_x, norm_y } => {
                    let mut mi = MOUSEINPUT::default();
                    mi.dx = ((*norm_x).clamp(0.0, 1.0) * 65535.0) as i32;
                    mi.dy = ((*norm_y).clamp(0.0, 1.0) * 65535.0) as i32;
                    mi.dwFlags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE;
                    let input = INPUT {
                        r#type: INPUT_MOUSE,
                        Anonymous: INPUT_0 { mi },
                    };
                    unsafe {
                        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
                    }
                }
                RemoteInputEvent::MouseButton { button, pressed } => {
                    let mut mi = MOUSEINPUT::default();
                    mi.dwFlags = match (button, pressed) {
                        (MouseBtn::Left, true) => MOUSEEVENTF_LEFTDOWN,
                        (MouseBtn::Left, false) => MOUSEEVENTF_LEFTUP,
                        (MouseBtn::Right, true) => MOUSEEVENTF_RIGHTDOWN,
                        (MouseBtn::Right, false) => MOUSEEVENTF_RIGHTUP,
                        (MouseBtn::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
                        (MouseBtn::Middle, false) => MOUSEEVENTF_MIDDLEUP,
                    };
                    let input = INPUT {
                        r#type: INPUT_MOUSE,
                        Anonymous: INPUT_0 { mi },
                    };
                    unsafe {
                        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
                    }
                }
                RemoteInputEvent::MouseScroll { delta_x, delta_y } => {
                    if *delta_y != 0 {
                        let mut mi = MOUSEINPUT::default();
                        mi.dwFlags = MOUSEEVENTF_WHEEL;
                        mi.mouseData = (*delta_y * 120) as u32;
                        let input = INPUT {
                            r#type: INPUT_MOUSE,
                            Anonymous: INPUT_0 { mi },
                        };
                        unsafe {
                            SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
                        }
                    }
                    if *delta_x != 0 {
                        let mut mi = MOUSEINPUT::default();
                        mi.dwFlags = MOUSEEVENTF_HWHEEL;
                        mi.mouseData = (*delta_x * 120) as u32;
                        let input = INPUT {
                            r#type: INPUT_MOUSE,
                            Anonymous: INPUT_0 { mi },
                        };
                        unsafe {
                            SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
                        }
                    }
                }
                RemoteInputEvent::Key { key_name, pressed } => {
                    if let Some(vk) = key_name_to_win_vk(key_name) {
                        let ki = KEYBDINPUT {
                            wVk: VIRTUAL_KEY(vk),
                            wScan: 0,
                            dwFlags: if *pressed {
                                KEYBD_EVENT_FLAGS(0)
                            } else {
                                KEYEVENTF_KEYUP
                            },
                            time: 0,
                            dwExtraInfo: 0,
                        };
                        let input = INPUT {
                            r#type: INPUT_KEYBOARD,
                            Anonymous: INPUT_0 { ki },
                        };
                        unsafe {
                            SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
                        }
                    }
                }
            }
            Ok(())
        }
    }

    fn key_name_to_win_vk(name: &str) -> Option<u16> {
        let k = name.trim();
        if k.len() == 1 {
            let ch = k.chars().next()?;
            if ch.is_ascii_alphabetic() {
                return Some(ch.to_ascii_uppercase() as u16);
            }
            if ch.is_ascii_digit() {
                return Some(ch as u16);
            }
        }
        if let Some(d) = k.strip_prefix("Num") {
            if d.len() == 1 {
                let ch = d.chars().next()?;
                if ch.is_ascii_digit() {
                    return Some(ch as u16);
                }
            }
        }
        match k {
            "Enter" | "Return" => Some(0x0D),
            "Escape" => Some(0x1B),
            "Backspace" => Some(0x08),
            "Tab" => Some(0x09),
            "Space" => Some(0x20),
            "ArrowLeft" | "Left" => Some(0x25),
            "ArrowUp" | "Up" => Some(0x26),
            "ArrowRight" | "Right" => Some(0x27),
            "ArrowDown" | "Down" => Some(0x28),
            "Home" => Some(0x24),
            "End" => Some(0x23),
            "PageUp" => Some(0x21),
            "PageDown" => Some(0x22),
            "Insert" => Some(0x2D),
            "Delete" => Some(0x2E),
            "Shift" | "ShiftLeft" | "ShiftRight" => Some(0x10),
            "Control" | "Ctrl" | "ControlLeft" | "ControlRight" => Some(0x11),
            "Alt" | "AltLeft" | "AltRight" => Some(0x12),
            "Super" | "Meta" | "SuperLeft" => Some(0x5B),
            "F1" => Some(0x70),
            "F2" => Some(0x71),
            "F3" => Some(0x72),
            "F4" => Some(0x73),
            "F5" => Some(0x74),
            "F6" => Some(0x75),
            "F7" => Some(0x76),
            "F8" => Some(0x77),
            "F9" => Some(0x78),
            "F10" => Some(0x79),
            "F11" => Some(0x7A),
            "F12" => Some(0x7B),
            "Minus" => Some(0xBD),
            "Plus" | "Equals" => Some(0xBB),
            "Comma" => Some(0xBC),
            "Period" => Some(0xBE),
            "Slash" => Some(0xBF),
            "Semicolon" => Some(0xBA),
            "Quote" => Some(0xDE),
            "OpenBracket" => Some(0xDB),
            "CloseBracket" => Some(0xDD),
            "Backslash" => Some(0xDC),
            "Backtick" => Some(0xC0),
            _ => None,
        }
    }
}

pub fn create_default_session_io(
) -> (Option<Box<dyn ScreenCapturer>>, Option<Box<dyn InputInjector>>) {
    #[cfg(target_os = "linux")]
    {
        if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
            || std::env::var("WAYLAND_DISPLAY").is_ok()
        {
            if let Ok((cap, inj)) = linux_impl::WaylandPortalCapturer::new_pair() {
                return (Some(Box::new(cap)), Some(Box::new(inj)));
            }
        }
    }
    (
        create_default_capturer().ok(),
        create_default_injector().ok(),
    )
}

pub fn create_default_capturer() -> Result<Box<dyn ScreenCapturer>> {
    #[cfg(target_os = "linux")]
    {
        if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
            || std::env::var("WAYLAND_DISPLAY").is_ok()
        {
            if let Ok(wc) = linux_impl::WaylandPortalCapturer::new() {
                return Ok(Box::new(wc));
            }
        }
        Ok(Box::new(linux_impl::X11Capturer::new()?))
    }
    #[cfg(target_os = "windows")]
    {
        Ok(Box::new(windows_impl::WinCapturer::new()?))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err(anyhow::anyhow!("screen capture requires Android MediaProjection or supported OS"))
    }
}

pub fn create_default_injector() -> Result<Box<dyn InputInjector>> {
    #[cfg(target_os = "linux")]
    {
        Ok(Box::new(linux_impl::X11Injector::new()?))
    }
    #[cfg(target_os = "windows")]
    {
        Ok(Box::new(windows_impl::WinInjector::new()?))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err(anyhow::anyhow!("input injection requires Android AccessibilityService or supported OS"))
    }
}
