//! Linux X11 desktop integration: click-through override-redirect overlays,
//! global pointer/button/wheel sensing via X11 + XInput2, arrow hiding via
//! XFixes, and PipeWire/PulseAudio volume feedback.

use super::Signals;
use cat_cursor::volume::{Output, Volume};
use glam::{DVec2, dvec2};
use std::{
    env,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicI32, AtomicU8, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};
use winit::{
    event_loop::EventLoopBuilder,
    platform::x11::{EventLoopBuilderExtX11, WindowAttributesExtX11, WindowType},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowAttributes},
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event, shape, xfixes, xinput,
        xproto::{self, ClipOrdering, ConfigureWindowAux, ConnectionExt as _, KeyButMask, StackMode},
    },
    resource_manager,
    rust_connection::RustConnection,
};

/// Whether the system shows our own point as its cursor.
/// Like macOS, XFixes hides the cursor per-client and the X server restores it
/// automatically if the process exits or crashes, so we draw our own dot stage.
pub const POINT_IS_CURSOR: bool = false;

/// XFixes automatically restores the cursor when the X11 client disconnects.
pub fn run_guard() -> bool {
    false
}

/// Output goes directly to the terminal it was launched from.
pub fn attach_console() {}

/// StatusNotifierItem menus run asynchronously over D-Bus without blocking our loop.
pub fn before_menu() {}

pub fn open_folder(folder: PathBuf) {
    thread::spawn(move || {
        let _ = Command::new("xdg-open")
            .arg(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

/// Copies `text` to the clipboard using `xclip`, `xsel`, or `wl-copy`.
pub fn copy(text: &str) {
    let text = text.to_string();
    thread::spawn(move || {
        for (program, args) in [
            ("xclip", &["-selection", "clipboard"][..]),
            ("xsel", &["--clipboard", "--input"][..]),
            ("wl-copy", &[][..]),
        ] {
            let Ok(mut child) = Command::new(program)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            else {
                continue;
            };
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().is_ok_and(|status| status.success()) {
                return;
            }
        }
    });
}

pub fn prepare(builder: &mut EventLoopBuilder<()>) {
    builder.with_x11();
    let session = env::var("XDG_SESSION_TYPE").unwrap_or_default();
    let has_display = env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
    if !has_display {
        eprintln!(
            "[PawCursor] 未检测到 X11 显示环境（DISPLAY 未设置）。Linux 桌面版目前需要 X11 / Xorg 会话；若在 Wayland 下运行，请启用 XWayland 或在登录界面切换到 Xorg 会话。"
        );
    } else if session.eq_ignore_ascii_case("wayland") {
        eprintln!(
            "[PawCursor] 检测到当前为 Wayland 会话（将通过 XWayland 运行）：Wayland 安全模型限制跨窗口追踪光标与隐藏系统箭头，部分交互可能受限。建议在登录界面切换为 X11 / Xorg 会话以获得完整体验。"
        );
    }
}

pub fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    attributes
        .with_override_redirect(true)
        .with_x11_window_type(vec![WindowType::Dnd, WindowType::Tooltip])
        .with_name("PawCursor", "pawcursor")
}

struct X11State {
    conn: RustConnection,
    root: xproto::Window,
    has_xfixes: bool,
}

fn x11() -> Option<&'static X11State> {
    static STATE: OnceLock<Option<X11State>> = OnceLock::new();
    STATE
        .get_or_init(|| {
            let (conn, screen_num) = RustConnection::connect(None).ok()?;
            let root = conn.setup().roots.get(screen_num)?.root;
            let has_xfixes = xfixes::query_version(&conn, 4, 0)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .is_some_and(|reply| reply.major_version >= 4);
            Some(X11State { conn, root, has_xfixes })
        })
        .as_ref()
}

fn x_window(window: &Window) -> Option<xproto::Window> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => Some(handle.window as xproto::Window),
        RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
        _ => None,
    }
}

fn apply_click_through(state: &X11State, win: xproto::Window) {
    let _ = shape::rectangles(
        &state.conn,
        shape::SO::SET,
        shape::SK::INPUT,
        ClipOrdering::UNSORTED,
        win,
        0,
        0,
        &[],
    );
}

fn raise_window(window: &Window, enforce_click_through: bool) {
    let (Some(state), Some(win)) = (x11(), x_window(window)) else { return };
    if enforce_click_through {
        apply_click_through(state, win);
    }
    let _ = state.conn.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
    let _ = state.conn.flush();
}

pub fn keep_on_top(window: &Window) {
    raise_window(window, false);
}

/// Keeps the corner cat bed above normal windows; `app.rs` raises the cat right after.
pub fn keep_below_cat(window: &Window) {
    raise_window(window, false);
}

pub fn show_overlay(window: &Window, _below_cat: bool) {
    raise_window(window, true);
}

pub fn pointer() -> Option<DVec2> {
    let state = x11()?;
    let reply = state.conn.query_pointer(state.root).ok()?.reply().ok()?;
    Some(dvec2(f64::from(reply.root_x), f64::from(reply.root_y)))
}

/// Desktop units a cat unit takes on the display `at` is on.
pub fn scale_at(_at: DVec2) -> f64 {
    static SCALE: OnceLock<f64> = OnceLock::new();
    *SCALE.get_or_init(|| {
        for var in ["PAWCURSOR_SCALE", "GDK_SCALE", "QT_SCALE_FACTOR"] {
            if let Ok(raw) = env::var(var)
                && let Some(scale) = parse_scale_factor(&raw)
            {
                return scale;
            }
        }
        if let Some(state) = x11()
            && let Ok(db) = resource_manager::new_from_default(&state.conn)
            && let Ok(Some(dpi)) = db.get_value::<f64>("Xft.dpi", "")
            && let Some(scale) = scale_from_dpi(dpi)
        {
            return scale;
        }
        1.0
    })
}

/// Pixels a desktop unit takes in `window`. X11 coordinates are physical pixels.
pub fn pixels(_window: &Window) -> f64 {
    1.0
}

fn parse_scale_factor(raw: &str) -> Option<f64> {
    let value: f64 = raw.trim().parse().ok()?;
    (value.is_finite() && (0.5..=4.0).contains(&value)).then_some(value)
}

fn scale_from_dpi(dpi: f64) -> Option<f64> {
    let scale = dpi / 96.0;
    (scale.is_finite() && (0.5..=4.0).contains(&scale)).then_some(scale)
}

fn is_arrow_cursor_name(name: &str) -> bool {
    matches!(name.trim().to_ascii_lowercase().as_str(), "left_ptr" | "default" | "arrow" | "top_left_arrow")
}

fn is_busy_cursor_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "watch" | "wait" | "left_ptr_watch" | "progress" | "half-busy"
    )
}

fn current_cursor_name() -> Option<String> {
    let state = x11()?;
    if !state.has_xfixes {
        return None;
    }
    let reply = xfixes::get_cursor_image_and_name(&state.conn).ok()?.reply().ok()?;
    Some(String::from_utf8_lossy(&reply.name).into_owned())
}

/// Signed scroll wheel delta in hundredths of a web-like pixel.
static SCROLL_DELTA: AtomicI32 = AtomicI32::new(0);
/// Latched left/right/middle raw presses so fast clicks between polls are never dropped.
static PRESSED_LATCH: AtomicU8 = AtomicU8::new(0);

fn watch_xinput() {
    let Ok((conn, screen_num)) = RustConnection::connect(None) else { return };
    let Some(screen) = conn.setup().roots.get(screen_num) else { return };
    let root = screen.root;
    if xinput::xi_query_version(&conn, 2, 0).ok().and_then(|c| c.reply().ok()).is_none() {
        return;
    }
    let mask = xinput::EventMask {
        deviceid: u16::from(xinput::Device::ALL_MASTER),
        mask: vec![xinput::XIEventMask::RAW_BUTTON_PRESS],
    };
    if xinput::xi_select_events(&conn, root, &[mask]).is_err() || conn.flush().is_err() {
        return;
    }
    while let Ok(event) = conn.wait_for_event() {
        if let Event::XinputRawButtonPress(ev) = event {
            match ev.detail {
                1 => {
                    PRESSED_LATCH.fetch_or(1 << 0, Ordering::Relaxed);
                }
                3 => {
                    PRESSED_LATCH.fetch_or(1 << 1, Ordering::Relaxed);
                }
                2 => {
                    PRESSED_LATCH.fetch_or(1 << 2, Ordering::Relaxed);
                }
                // X11 vertical/horizontal wheel buttons: 4=up, 5=down, 6=left, 7=right.
                4 | 6 => {
                    SCROLL_DELTA.fetch_add(-10_000, Ordering::Relaxed);
                }
                5 | 7 => {
                    SCROLL_DELTA.fetch_add(10_000, Ordering::Relaxed);
                }
                _ => {}
            }
        }
    }
}

fn find_program(name: &str) -> bool {
    let Some(paths) = env::var_os("PATH") else { return false };
    env::split_paths(&paths).any(|dir| dir.join(name).is_file())
}

fn query_pactl_output() -> Option<Output> {
    let vol_out = Command::new("pactl")
        .args(["get-sink-volume", "@DEFAULT_SINK@"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let mute_out = Command::new("pactl")
        .args(["get-sink-mute", "@DEFAULT_SINK@"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let level = vol_out.status.success().then(|| parse_pactl_volume(&String::from_utf8_lossy(&vol_out.stdout)))?;
    let muted = mute_out.status.success().then(|| parse_pactl_mute(&String::from_utf8_lossy(&mute_out.stdout)))?;
    Some(Output { level, muted })
}

fn parse_pactl_volume(text: &str) -> Option<f32> {
    let mut sum = 0.0f32;
    let mut count = 0u32;
    for token in text.split_whitespace() {
        let Some(pct) = token.trim_end_matches(',').strip_suffix('%') else { continue };
        if let Ok(value) = pct.parse::<f32>()
            && value.is_finite()
            && value >= 0.0
        {
            sum += (value / 100.0).clamp(0.0, 1.5);
            count += 1;
        }
    }
    (count > 0).then(|| (sum / count as f32).clamp(0.0, 1.0))
}

fn parse_pactl_mute(text: &str) -> Option<bool> {
    let value = text.split(':').nth(1).unwrap_or(text).trim().to_ascii_lowercase();
    match value.as_str() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

fn watch_volume() -> Receiver<Volume> {
    let (tx, rx) = mpsc::channel();
    if !find_program("pactl") {
        return rx;
    }
    thread::spawn(move || {
        let mut last = query_pactl_output();
        let Ok(mut child) = Command::new("pactl")
            .arg("subscribe")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return;
        };
        let Some(stdout) = child.stdout.take() else { return };
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if !line.contains("on sink") && !line.contains("on server") {
                continue;
            }
            if let Some(next) = query_pactl_output() {
                if let Some(prev) = last
                    && let Some(event) = next.changed_from(prev)
                    && tx.send(event).is_err()
                {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                last = Some(next);
            }
        }
        let _ = child.wait();
    });
    rx
}

pub struct Senses {
    volume: Receiver<Volume>,
    loading: bool,
    loading_checked: Instant,
}

impl Senses {
    pub fn new() -> Self {
        static XINPUT_STARTED: OnceLock<()> = OnceLock::new();
        XINPUT_STARTED.get_or_init(|| {
            thread::spawn(watch_xinput);
        });
        let now = Instant::now();
        Senses {
            volume: watch_volume(),
            loading: false,
            loading_checked: now - Duration::from_millis(200),
        }
    }

    pub fn read(&mut self) -> Signals {
        let held = x11()
            .and_then(|state| state.conn.query_pointer(state.root).ok()?.reply().ok())
            .map_or([false; 3], |reply| {
                [
                    reply.mask.contains(KeyButMask::BUTTON1),
                    reply.mask.contains(KeyButMask::BUTTON3),
                    reply.mask.contains(KeyButMask::BUTTON2),
                ]
            });
        let latch = PRESSED_LATCH.swap(0, Ordering::Relaxed);
        let buttons = [
            held[0] || (latch & (1 << 0)) != 0,
            held[1] || (latch & (1 << 1)) != 0,
            held[2] || (latch & (1 << 2)) != 0,
        ];
        let now = Instant::now();
        if now - self.loading_checked >= Duration::from_millis(150) {
            self.loading_checked = now;
            self.loading = current_cursor_name().is_some_and(|name| is_busy_cursor_name(&name));
        }
        Signals {
            buttons,
            scroll: SCROLL_DELTA.swap(0, Ordering::Relaxed) as f32 / 100.0,
            loading: self.loading,
            volume: self.volume.try_iter().last(),
        }
    }
}

/// Hides the system arrow via XFixes when it is an arrow cursor; leaves text,
/// hand, resize, and custom cursors untouched.
#[derive(Default)]
pub struct Arrow {
    hidden: bool,
}

impl Arrow {
    pub fn wants_point(&self, _scale: f64) -> Option<u32> {
        None
    }

    pub fn set_point(&mut self, _side: u32, _pixels: Vec<u8>) {}

    /// Hides the arrow if `wanted` and the current cursor is an arrow, returning
    /// whether the caller should draw the small dot overlay.
    pub fn replace(&mut self, wanted: bool) -> bool {
        if wanted && current_cursor_name().is_some_and(|name| is_arrow_cursor_name(&name)) {
            self.hide();
        } else {
            self.show();
        }
        self.hidden
    }

    fn hide(&mut self) {
        if self.hidden {
            return;
        }
        let Some(state) = x11().filter(|s| s.has_xfixes) else { return };
        if xfixes::hide_cursor(&state.conn, state.root).is_ok() && state.conn.flush().is_ok() {
            self.hidden = true;
        }
    }

    pub fn show(&mut self) {
        if !self.hidden {
            return;
        }
        if let Some(state) = x11().filter(|s| s.has_xfixes) {
            let _ = xfixes::show_cursor(&state.conn, state.root);
            let _ = state.conn.flush();
        }
        self.hidden = false;
    }
}

impl Drop for Arrow {
    fn drop(&mut self) {
        self.show();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pactl_volume_and_mute_outputs() {
        let sample = "Volume: front-left: 42598 /  65% / -11.24 dB,   front-right: 49152 /  75% / -7.49 dB\n        balance 0.00\n";
        let level = parse_pactl_volume(sample).expect("volume parsed");
        assert!((level - 0.70).abs() < 0.001, "level was {level}");
        assert_eq!(parse_pactl_volume("Volume: mono: 0 / 0% / -inf dB"), Some(0.0));
        assert_eq!(parse_pactl_volume("Volume: front-left: 98304 / 150% / +10.5 dB"), Some(1.0));
        assert_eq!(parse_pactl_volume("no percentages here"), None);
        assert_eq!(parse_pactl_mute("Mute: yes\n"), Some(true));
        assert_eq!(parse_pactl_mute("Mute: no\n"), Some(false));
        assert_eq!(parse_pactl_mute("unknown"), None);
    }

    #[test]
    fn matches_arrow_and_busy_cursor_names() {
        for arrow in ["left_ptr", "default", "arrow", "top_left_arrow", "LEFT_PTR"] {
            assert!(is_arrow_cursor_name(arrow), "{arrow}");
            assert!(!is_busy_cursor_name(arrow), "{arrow}");
        }
        for busy in ["watch", "wait", "left_ptr_watch", "progress", "half-busy"] {
            assert!(is_busy_cursor_name(busy), "{busy}");
            assert!(!is_arrow_cursor_name(busy), "{busy}");
        }
        for other in ["", "xterm", "text", "hand2", "pointer", "sb_h_double_arrow"] {
            assert!(!is_arrow_cursor_name(other), "{other}");
            assert!(!is_busy_cursor_name(other), "{other}");
        }
    }

    #[test]
    fn validates_scale_and_dpi_values() {
        assert_eq!(parse_scale_factor("2"), Some(2.0));
        assert_eq!(parse_scale_factor(" 1.5 "), Some(1.5));
        assert_eq!(parse_scale_factor("0"), None);
        assert_eq!(parse_scale_factor("10"), None);
        assert_eq!(scale_from_dpi(96.0), Some(1.0));
        assert_eq!(scale_from_dpi(144.0), Some(1.5));
        assert_eq!(scale_from_dpi(192.0), Some(2.0));
        assert_eq!(scale_from_dpi(0.0), None);
    }
}
