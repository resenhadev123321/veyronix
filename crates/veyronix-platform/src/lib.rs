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
        let lower = name.trim();
        if lower.len() == 1 {
            let ch = lower.chars().next()?;
            if ch.is_ascii_alphabetic() {
                return Some(ch.to_ascii_lowercase() as u32);
            }
            if ch.is_ascii_digit() {
                return Some(ch as u32);
            }
        }
        if let Some(d) = lower.strip_prefix("Num") {
            if d.len() == 1 {
                let ch = d.chars().next()?;
                if ch.is_ascii_digit() {
                    return Some(ch as u32);
                }
            }
        }
        match lower {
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

pub fn create_default_capturer() -> Result<Box<dyn ScreenCapturer>> {
    #[cfg(target_os = "linux")]
    {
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
