use super::Signals;
use cat_cursor::volume::{Change, Volume};
mod output;
use glam::{DVec2, dvec2};
use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    ptr::{null, null_mut},
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
    thread,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, LRESULT, POINT, WPARAM},
    Graphics::Gdi::{CreateBitmap, DeleteObject, MONITOR_DEFAULTTONEAREST, MonitorFromPoint},
    System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE},
    System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
    System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
    System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
    System::Ole::CF_UNICODETEXT,
    System::Threading::{CREATE_NO_WINDOW, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::{
            GetRawInputData, HRAWINPUT,
            KeyboardAndMouse::{
                GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
            },
            RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEMOUSE,
            RegisterRawInputDevices,
        },
        WindowsAndMessaging::{
            CURSORINFO, CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyCursor, DispatchMessageW, GA_ROOT,
            GWL_EXSTYLE, GetAncestor, GetCursorInfo, GetCursorPos, GetIconInfo, GetMessageW, GetSystemMetrics,
            GetWindowLongPtrW, HCURSOR, HWND_MESSAGE, HWND_TOPMOST, ICONINFO, IDC_APPSTARTING, IDC_ARROW, IDC_WAIT,
            LoadCursorW, MSG, OCR_APPSTARTING, OCR_NORMAL, RI_MOUSE_HWHEEL, RI_MOUSE_WHEEL, RegisterClassW,
            SM_SWAPBUTTON, SPI_SETCURSORS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetSystemCursor, SetWindowLongPtrW,
            SetWindowPos, SystemParametersInfoW, WM_INPUT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WindowFromPoint,
        },
    },
};
use winit::{
    event_loop::EventLoopBuilder,
    platform::windows::WindowAttributesExtWindows,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowAttributes},
};

/// Whether the system shows our own point as its cursor.
pub const POINT_IS_CURSOR: bool = true;

const GUARD: &str = "--guard";

/// Loads the user's own cursors again, whatever replaced them.
fn restore() {
    // SAFETY: SPI_SETCURSORS takes no parameters.
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), 0) };
}

static RESTORED_FOR_MENU: AtomicBool = AtomicBool::new(false);

/// A menu runs a loop of its own, during which nothing else of the app may: the
/// cat stands still, so the arrow comes back. `Arrow` replaces it again after.
pub fn before_menu() {
    restore();
    RESTORED_FOR_MENU.store(true, Ordering::Relaxed);
}

/// A replaced system cursor outlives the process that replaced it, so a second
/// process waits for the first to end, even by a crash, and puts it back.
/// Returns whether this process was that guard and is done.
pub fn run_guard() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(GUARD) {
        return false;
    }
    if let Some(id) = args.next().and_then(|id| id.parse().ok()) {
        // SAFETY: the handle is checked before use and closed once.
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
            if !process.is_null() {
                WaitForSingleObject(process, INFINITE);
                CloseHandle(process);
            }
        }
    }
    restore();
    true
}

/// What it prints goes to the console it was started from. A program with
/// windows of its own has none by itself, unless its output is sent elsewhere.
pub fn attach_console() {
    // SAFETY: neither of them takes a pointer.
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if out.is_null() || out == INVALID_HANDLE_VALUE {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

pub fn open_folder(folder: PathBuf) {
    let _ = Command::new("explorer").arg(folder).spawn();
}

/// Puts `text` on the clipboard.
pub fn copy(text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the memory is as large as the text, and belongs to the clipboard
    // once that has taken it.
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return;
        }
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(text.as_slice()));
        let to = if memory.is_null() { null_mut() } else { GlobalLock(memory) };
        if !to.is_null() {
            to.cast::<u16>().copy_from_nonoverlapping(text.as_ptr(), text.len());
            GlobalUnlock(memory);
            SetClipboardData(CF_UNICODETEXT.into(), memory);
        }
        CloseClipboard();
    }
}

pub fn prepare(_builder: &mut EventLoopBuilder<()>) {
    let earlier = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        earlier(info);
    }));
}

pub fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    // Without its own bitmap the window is only what DirectComposition shows.
    attributes.with_no_redirection_bitmap(true).with_undecorated_shadow(false).with_skip_taskbar(true)
}

fn hwnd(window: &Window) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

/// Puts the window above other topmost ones, out of Alt+Tab.
pub fn keep_on_top(window: &Window) {
    let Some(hwnd) = hwnd(window) else { return };
    // SAFETY: winit's window is alive for the call.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let wanted = style | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) as isize;
        if style != wanted {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted);
        }
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// Keeps the corner cat bed topmost (raised before the cat window so the cat stays in front).
pub fn keep_below_cat(window: &Window) {
    keep_on_top(window);
}

/// Ensures an overlay window is placed at the right topmost Z-order when shown.
pub fn show_overlay(window: &Window, below_cat: bool) {
    if below_cat {
        keep_below_cat(window);
    } else {
        keep_on_top(window);
    }
}

/// None while the desktop is not ours to read, as on the lock screen.
pub fn pointer() -> Option<DVec2> {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: the pointer is to a live POINT.
    (unsafe { GetCursorPos(&mut at) } != 0).then(|| dvec2(at.x.into(), at.y.into()))
}

/// Signed scroll wheel delta in hundredths of a web-like pixel.
static SCROLL_DELTA: AtomicI32 = AtomicI32::new(0);

unsafe extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_INPUT {
        // SAFETY: the buffer is as long as it says, and zeros are a RAWINPUT.
        // The mouse part is only read from a message of a mouse.
        unsafe {
            let mut input: RAWINPUT = std::mem::zeroed();
            let mut size = size_of::<RAWINPUT>() as u32;
            let header = size_of::<RAWINPUTHEADER>() as u32;
            let read = GetRawInputData(l as HRAWINPUT, RID_INPUT, (&raw mut input).cast(), &mut size, header);
            if read != u32::MAX && input.header.dwType == RIM_TYPEMOUSE {
                let flags = u32::from(input.data.mouse.Anonymous.Anonymous.usButtonFlags);
                if flags & (RI_MOUSE_WHEEL | RI_MOUSE_HWHEEL) != 0 {
                    let raw = input.data.mouse.Anonymous.Anonymous.usButtonData as i16;
                    // On Windows, vertical wheel +120 scrolls UP (-deltaY in browsers),
                    // -120 scrolls DOWN (+deltaY in browsers).
                    let signed = if flags & RI_MOUSE_WHEEL != 0 { -i32::from(raw) } else { i32::from(raw) };
                    // Convert WHEEL_DELTA (120) -> 100 web pixels, stored in hundredths (x100).
                    let fixed = (signed * 10_000) / 120;
                    SCROLL_DELTA.fetch_add(fixed, Ordering::Relaxed);
                }
            }
        }
    }
    // SAFETY: the arguments are passed on as they came.
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

/// Learns of the wheel, whichever window it turns. A hook would do it too, but
/// the whole system's mouse would wait for it.
fn watch_wheel() {
    // SAFETY: the class and the name live through the calls, and the window
    // belongs to this thread, which runs its messages until the process ends.
    unsafe {
        let name = windows_sys::w!("Cat Cursor Wheel");
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: name,
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(0, name, name, 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), class.hInstance, null());
        if hwnd.is_null() {
            return;
        }
        // 1 and 2 are a mouse in the HID tables.
        let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        RegisterRawInputDevices(&mouse, 1, size_of::<RAWINPUTDEVICE>() as u32);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}

fn current_cursor() -> HCURSOR {
    // SAFETY: the structure is live and says its size.
    unsafe {
        let mut info: CURSORINFO = std::mem::zeroed();
        info.cbSize = size_of::<CURSORINFO>() as u32;
        if GetCursorInfo(&mut info) == 0 { null_mut() } else { info.hCursor }
    }
}

pub struct Senses {
    volume: output::Watch,
    fallback: Option<(std::time::Instant, Change)>,
    keys: [bool; 3],
    last_key: Option<std::time::Instant>,
}

impl Senses {
    pub fn new() -> Self {
        thread::spawn(watch_wheel);
        Senses { volume: output::watch(), fallback: None, keys: [false; 3], last_key: None }
    }

    pub fn read(&mut self) -> Signals {
        // SAFETY: none of these calls takes a pointer to our memory. The key
        // states are of the physical buttons, so swapped ones swap here.
        unsafe {
            // The high bit means held. The low bit can also catch a short tap between polls.
            let pressed = |key: u16| GetAsyncKeyState(key.into()) != 0;
            let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
            let (left, right) = if swapped { (VK_RBUTTON, VK_LBUTTON) } else { (VK_LBUTTON, VK_RBUTTON) };
            let current = current_cursor();
            let is = |id| !current.is_null() && current == LoadCursorW(null_mut(), id);
            let mut volume = self.volume.events.try_iter().last();
            let now = std::time::Instant::now();
            for (i, (key, change)) in
                [(VK_VOLUME_UP, Change::Up), (VK_VOLUME_DOWN, Change::Down), (VK_VOLUME_MUTE, Change::ToggleMute)]
                    .into_iter()
                    .enumerate()
            {
                let state = GetAsyncKeyState(key.into());
                let repeat = i != 2 && self.last_key.is_none_or(|last| now.duration_since(last).as_millis() >= 140);
                if state != 0 && (!self.keys[i] || repeat) {
                    self.last_key = Some(now);
                    self.fallback = Some((now, change));
                }
                self.keys[i] = state < 0;
            }
            if volume.is_some() {
                self.fallback = None;
            } else if let Some((pressed, change)) = self.fallback
                && now.duration_since(pressed).as_millis() >= 100
            {
                volume = Some(Volume::key(change));
                self.fallback = None;
            }
            Signals {
                buttons: [pressed(left), pressed(right), pressed(VK_MBUTTON)],
                scroll: SCROLL_DELTA.swap(0, Ordering::Relaxed) as f32 / 100.0,
                loading: is(IDC_APPSTARTING) || is(IDC_WAIT),
                volume,
            }
        }
    }
}

/// Desktop units a cat unit takes on the display `at` is on.
pub fn scale_at(at: DVec2) -> f64 {
    let (mut x, mut y) = (96, 96);
    let point = POINT { x: at.x as i32, y: at.y as i32 };
    // SAFETY: the nearest monitor always exists, and x and y are live.
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    f64::from(x) / 96.0
}

/// Pixels a desktop unit takes in `window`.
pub fn pixels(_window: &Window) -> f64 {
    1.0
}

type GetWindowBand = unsafe extern "system" fn(HWND, *mut u32) -> i32;

/// Whether the window under the pointer is one that always lies over ours, such
/// as a notification or the start menu: they have layers of their own, above
/// any that an ordinary program can put a window in.
fn covered() -> bool {
    /// The layer of ordinary windows, topmost ones included.
    const DESKTOP: u32 = 1;
    static BAND: OnceLock<Option<GetWindowBand>> = OnceLock::new();
    // SAFETY: the function has had this signature since Windows 8, though it is
    // not in the documentation. The other calls take plain values, and any
    // window may be gone by the time it is asked about.
    unsafe {
        let band = BAND.get_or_init(|| {
            let user32 = GetModuleHandleW(windows_sys::w!("user32.dll"));
            GetProcAddress(user32, windows_sys::s!("GetWindowBand"))
                .map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, GetWindowBand>(f))
        });
        let mut at = POINT { x: 0, y: 0 };
        let (Some(band), true) = (band, GetCursorPos(&mut at) != 0) else { return false };
        let mut layer = DESKTOP;
        band(GetAncestor(WindowFromPoint(at), GA_ROOT), &mut layer) != 0 && layer > DESKTOP
    }
}

/// The point's image, as BGRA, on a square of `side` pixels.
struct Point {
    side: u32,
    pixels: Vec<u8>,
}

impl Point {
    /// The caller owns the cursor, if there is one.
    fn cursor(&self) -> Option<HCURSOR> {
        let side = self.side as i32;
        // A row of the mask is a whole number of 16-bit words.
        let mask = vec![0xFFu8; (self.side.div_ceil(16) * 2 * self.side) as usize];
        // SAFETY: both bitmaps have as many bits as their sizes say, and the
        // cursor keeps copies of them.
        unsafe {
            let color = CreateBitmap(side, side, 1, 32, self.pixels.as_ptr().cast());
            let mask = CreateBitmap(side, side, 1, 1, mask.as_ptr().cast());
            let info =
                ICONINFO { fIcon: 0, xHotspot: self.side / 2, yHotspot: self.side / 2, hbmMask: mask, hbmColor: color };
            let cursor = CreateIconIndirect(&info);
            DeleteObject(color);
            DeleteObject(mask);
            (!cursor.is_null()).then_some(cursor)
        }
    }

    /// Whether the system's arrow looks like this now.
    fn is_shown(&self) -> bool {
        // SAFETY: the bitmaps it fills in are ours to delete.
        unsafe {
            let mut info: ICONINFO = std::mem::zeroed();
            if GetIconInfo(LoadCursorW(null_mut(), IDC_ARROW), &mut info) == 0 {
                return false;
            }
            DeleteObject(info.hbmColor);
            DeleteObject(info.hbmMask);
            (info.xHotspot, info.yHotspot) == (self.side / 2, self.side / 2)
        }
    }
}

/// Turns the arrow, and only the arrow, into the point: a text or resize cursor
/// says something the cat does not. As a cursor the point is over everything,
/// and never late.
#[derive(Default)]
pub struct Arrow {
    point: Option<Point>,
    replaced: bool,
    guarded: bool,
    /// Whether `Point::is_shown` can be believed.
    can_tell: bool,
    looked: u32,
}

impl Arrow {
    /// How large an image of the point it wants for a display, in pixels a side,
    /// unless it has that already.
    pub fn wants_point(&self, scale: f64) -> Option<u32> {
        // The size of a cursor there, so that nothing has a reason to scale it.
        let side = (scale * 16.0).round() as u32 * 2;
        self.point.as_ref().is_none_or(|p| p.side != side).then_some(side)
    }

    /// Takes the image as RGBA.
    pub fn set_point(&mut self, side: u32, mut pixels: Vec<u8>) {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        self.point = Some(Point { side, pixels });
        if self.replaced {
            self.put();
        }
    }

    /// Turns the arrow into the point if that is `wanted`, and says whether the
    /// caller has to draw the point instead.
    pub fn replace(&mut self, wanted: bool) -> bool {
        if !wanted || covered() {
            self.show();
            return false;
        }
        if RESTORED_FOR_MENU.swap(false, Ordering::Relaxed) {
            self.replaced = false;
        }
        // The system loads its own again when its settings or displays change.
        self.looked = (self.looked + 1) % 16;
        let lost = self.can_tell && self.looked == 0 && self.point.as_ref().is_some_and(|p| !p.is_shown());
        if !self.replaced || lost {
            self.put();
        }
        false
    }

    fn put(&mut self) {
        let Some(point) = &self.point else { return };
        if !self.guarded {
            // Without a guard a crash would leave no arrow, so keep it then.
            let guard = std::env::current_exe().and_then(|exe| {
                Command::new(exe)
                    .args([GUARD, &std::process::id().to_string()])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
            });
            if guard.is_err() {
                return;
            }
            self.guarded = true;
        }
        let set = |which| {
            let Some(cursor) = point.cursor() else { return false };
            // SAFETY: it takes the cursor over, and only one it refused is ours
            // to destroy.
            unsafe {
                let done = SetSystemCursor(cursor, which) != 0;
                if !done {
                    DestroyCursor(cursor);
                }
                done
            }
        };
        self.replaced = set(OCR_NORMAL);
        if self.replaced {
            // The arrow with a busy sign: the cat shows that itself.
            set(OCR_APPSTARTING);
            self.can_tell = point.is_shown();
        }
    }

    pub fn show(&mut self) {
        if self.replaced {
            restore();
            self.replaced = false;
        }
    }
}

impl Drop for Arrow {
    fn drop(&mut self) {
        self.show();
    }
}
