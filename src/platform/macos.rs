use super::Signals;
use block2::RcBlock;
use glam::{DVec2, dvec2};
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSApplicationActivationPolicy, NSCursor, NSEvent, NSEventMask, NSPasteboard, NSPasteboardTypeString, NSView,
    NSWindow, NSWindowCollectionBehavior, NSWorkspace,
};
use objc2_core_foundation::{CFBoolean, CFRetained, CFString, CFType};
use objc2_core_graphics::{
    CGDisplayHideCursor, CGDisplayShowCursor, CGError, CGEvent, CGEventSource, CGEventSourceStateID, CGEventType,
    CGMainDisplayID, CGMouseButton,
};
use objc2_foundation::NSString;
use std::{
    ffi::c_void,
    path::PathBuf,
    process::Command,
    ptr::{self, NonNull},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicI32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use winit::{
    event_loop::EventLoopBuilder,
    platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS, WindowAttributesExtMacOS},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Window, WindowAttributes},
};

/// Above menus and the Dock, below nothing but the system's own cursor.
const LEVEL: isize = 2001;

/// Whether the system shows our own point as its cursor.
pub const POINT_IS_CURSOR: bool = false;

/// The system gives the arrow back by itself when a process ends, however it
/// ends, so nothing needs to stand guard here.
pub fn run_guard() -> bool {
    false
}

/// What it prints goes to whatever started it.
pub fn attach_console() {}

pub fn open_folder(folder: PathBuf) {
    // `open` is done in a moment, but not in the middle of a frame.
    thread::spawn(move || Command::new("open").arg(folder).status());
}

/// Puts `text` on the clipboard.
pub fn copy(text: &str) {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    // SAFETY: the type is a constant of the system.
    board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
}

/// The event loop goes on while a menu is open.
pub fn before_menu() {}

pub fn prepare(builder: &mut EventLoopBuilder<()>) {
    builder.with_activation_policy(ActivationPolicy::Accessory).with_activate_ignoring_other_apps(false);
}

pub fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    attributes.with_has_shadow(false)
}

fn ns_window(window: &Window) -> Option<Retained<NSWindow>> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: winit's handle is its live content view, and winit only hands it
    // out on the main thread.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    view.window()
}

fn set_overlay_level(window: &Window, level: isize, bring_front: bool) {
    if let Some(window) = ns_window(window) {
        if window.level() != level {
            window.setLevel(level);
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle
                    | NSWindowCollectionBehavior::FullScreenAuxiliary,
            );
        }
        if bring_front {
            // Accessory apps are never active, so plain `set_visible(true)` (`orderFront:`)
            // can leave a previously hidden overlay behind other apps or occluded.
            window.orderFrontRegardless();
        }
    }
}

pub fn keep_on_top(window: &Window) {
    set_overlay_level(window, LEVEL, false);
}

/// Keeps the corner cat bed above all normal windows/Dock while staying strictly beneath the cat.
pub fn keep_below_cat(window: &Window) {
    set_overlay_level(window, LEVEL - 1, false);
}

/// Brings an overlay window cleanly back on screen after being hidden.
pub fn show_overlay(window: &Window, below_cat: bool) {
    set_overlay_level(window, if below_cat { LEVEL - 1 } else { LEVEL }, true);
}

pub fn pointer() -> Option<DVec2> {
    let event = CGEvent::new(None)?;
    let at = CGEvent::location(Some(&event));
    Some(dvec2(at.x, at.y))
}

#[repr(C)]
struct AudioProperty {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(
        object: u32,
        property: *const AudioProperty,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
}

/// A property of an audio device that is four bytes long.
fn audio(object: u32, selector: &[u8; 4], scope: &[u8; 4]) -> Option<[u8; 4]> {
    let property =
        AudioProperty { selector: u32::from_be_bytes(*selector), scope: u32::from_be_bytes(*scope), element: 0 };
    let (mut size, mut data) = (4, [0; 4]);
    // SAFETY: it writes at most `size` bytes, and every pointer is live.
    let status =
        unsafe { AudioObjectGetPropertyData(object, &property, 0, ptr::null(), &mut size, data.as_mut_ptr().cast()) };
    (status == 0 && size == 4).then_some(data)
}

/// The device sound goes to, how loud that is and whether it is muted.
type Volume = (Option<[u8; 4]>, Option<[u8; 4]>, Option<[u8; 4]>);

fn volume() -> Volume {
    const SYSTEM: u32 = 1;
    let device = audio(SYSTEM, b"dOut", b"glob");
    let of = |selector| device.and_then(|d| audio(u32::from_ne_bytes(d), selector, b"outp"));
    (device, of(b"vmvc"), of(b"mute"))
}

/// Whether an app is bouncing in the Dock.
fn launching() -> bool {
    // Some never say that they are done.
    const AT_MOST: f64 = 15.0;
    NSWorkspace::sharedWorkspace().runningApplications().iter().any(|app| {
        !app.isFinishedLaunching()
            && app.activationPolicy() == NSApplicationActivationPolicy::Regular
            && app.launchDate().is_some_and(|date| -date.timeIntervalSinceNow() < AT_MOST)
    })
}

pub struct Senses {
    /// Passive global scroll monitor (never blocks or delays events in Chrome/other apps).
    scroll_monitor: Option<Retained<AnyObject>>,
    /// Signed scroll delta accumulated in fixed-point hundredths of a pixel.
    scroll_delta: Arc<AtomicI32>,
    scrolls: u32,
    volume: Volume,
    volume_checked: Instant,
    loading: bool,
    loading_checked: Instant,
}

impl Senses {
    pub fn new() -> Self {
        let now = Instant::now();
        let scroll_delta = Arc::new(AtomicI32::new(0));
        let scroll_monitor = MainThreadMarker::new().and_then(|_| {
            let accum = Arc::clone(&scroll_delta);
            let handler = RcBlock::new(move |event: NonNull<NSEvent>| {
                // SAFETY: AppKit passes a valid NSEvent pointer to the monitor handler.
                let event = unsafe { event.as_ref() };
                let dy = event.scrollingDeltaY();
                let dx = event.scrollingDeltaX();
                // Negate macOS scrollingDeltaY so scrolling down a page is positive
                // (matching browser WheelEvent.deltaY for both trackpad and mouse wheel).
                let raw = if dy.abs() >= 1e-4 { -dy } else { -dx };
                let scale = if event.hasPreciseScrollingDeltas() { 1.0 } else { 18.0 };
                let px = raw * scale;
                if px.abs() >= 0.4 {
                    let fixed = (px * 100.0).round().clamp(-500_000.0, 500_000.0) as i32;
                    accum.fetch_add(fixed, Ordering::Relaxed);
                }
            });
            NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::ScrollWheel, &handler)
        });
        Senses {
            scroll_monitor,
            scroll_delta,
            scrolls: scrolls(),
            volume: volume(),
            volume_checked: now,
            loading: false,
            loading_checked: now,
        }
    }

    pub fn read(&mut self) -> Signals {
        let now = Instant::now();
        let held = |button| CGEventSource::button_state(CGEventSourceStateID::CombinedSessionState, button);
        let mut signals = Signals {
            buttons: [CGMouseButton::Left, CGMouseButton::Right, CGMouseButton::Center].map(held),
            ..Default::default()
        };
        let delta = self.scroll_delta.swap(0, Ordering::Relaxed);
        if delta != 0 {
            signals.scroll = delta as f32 / 100.0;
        } else if self.scroll_monitor.is_none() {
            let scrolls = scrolls();
            if scrolls != self.scrolls {
                signals.scroll = 40.0;
            }
            self.scrolls = scrolls;
        }
        if now - self.volume_checked > Duration::from_millis(100) {
            self.volume_checked = now;
            let volume = volume();
            // Another device has another volume without anyone changing it.
            signals.volume = volume != self.volume && volume.0 == self.volume.0;
            self.volume = volume;
        }
        if now - self.loading_checked > Duration::from_millis(500) {
            self.loading_checked = now;
            self.loading = launching();
        }
        signals.loading = self.loading;
        signals
    }
}

impl Drop for Senses {
    fn drop(&mut self) {
        if let Some(monitor) = self.scroll_monitor.take() {
            // SAFETY: `monitor` is the exact token returned by `addGlobalMonitorForEventsMatchingMask_handler`.
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
    }
}

fn scrolls() -> u32 {
    CGEventSource::counter_for_event_type(CGEventSourceStateID::CombinedSessionState, CGEventType::ScrollWheel)
}

/// Desktop units a cat unit takes on the display `at` is on.
pub fn scale_at(_at: DVec2) -> f64 {
    1.0
}

/// Pixels a desktop unit takes in `window`.
pub fn pixels(window: &Window) -> f64 {
    window.scale_factor()
}

type Connection = unsafe extern "C" fn() -> i32;
type SetProperty = unsafe extern "C" fn(i32, i32, *const CFString, *const CFType) -> CGError;
type IsVisible = unsafe extern "C" fn() -> u32;

unsafe extern "C" {
    fn dlsym(handle: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
}

fn symbol(name: &std::ffi::CStr) -> Option<*mut c_void> {
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    // SAFETY: the name is a C string, and any image may be searched.
    let found = unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

/// Only the app in front may hide the cursor, unless its connection to the
/// window server says otherwise. There is no public way to say so.
fn may_hide() -> bool {
    static MAY: OnceLock<bool> = OnceLock::new();
    *MAY.get_or_init(|| {
        let (Some(connection), Some(set)) = (symbol(c"CGSMainConnectionID"), symbol(c"CGSSetConnectionProperty"))
        else {
            return false;
        };
        let key: CFRetained<CFString> = CFString::from_static_str("SetsCursorInBackground");
        // SAFETY: these are the functions' signatures in every macOS that has
        // them, and both objects live through the call.
        unsafe {
            let connection = std::mem::transmute::<*mut c_void, Connection>(connection)();
            let set = std::mem::transmute::<*mut c_void, SetProperty>(set);
            let yes: &CFType = CFBoolean::new(true);
            set(connection, connection, &*key, yes) == CGError::Success
        }
    })
}

fn visible() -> bool {
    static VISIBLE: OnceLock<Option<IsVisible>> = OnceLock::new();
    let function = VISIBLE.get_or_init(|| {
        // SAFETY: CGCursorIsVisible takes nothing and returns a boolean_t.
        symbol(c"CGCursorIsVisible").map(|f| unsafe { std::mem::transmute::<*mut c_void, IsVisible>(f) })
    });
    // SAFETY: as above.
    function.is_none_or(|f| unsafe { f() } != 0)
}

fn cursor_geom(cursor: &NSCursor) -> (i64, i64, i64, i64) {
    let (spot, size) = (cursor.hotSpot(), cursor.image().size());
    let round = |v: f64| (v * 4.0) as i64;
    (round(spot.x), round(spot.y), round(size.width), round(size.height))
}

fn signature(cursor: &NSCursor) -> (i64, i64, i64, i64, usize) {
    let (sx, sy, sw, sh) = cursor_geom(cursor);
    let bytes = cursor.image().TIFFRepresentation().map_or(0, |d| d.length());
    (sx, sy, sw, sh, bytes)
}

/// Takes the arrow off the screen, and only the arrow: a text or resize cursor
/// says something the cat does not.
#[derive(Default)]
pub struct Arrow {
    hidden: bool,
    own: Option<(i64, i64, i64, i64, usize)>,
}

impl Arrow {
    /// See `POINT_IS_CURSOR`.
    pub fn wants_point(&self, _scale: f64) -> Option<u32> {
        None
    }

    pub fn set_point(&mut self, _side: u32, _pixels: Vec<u8>) {}

    /// Hides the arrow if it is `wanted`, and says whether the caller has to
    /// draw the point instead.
    pub fn replace(&mut self, wanted: bool) -> bool {
        if wanted && self.is_current() {
            self.hide();
        } else {
            self.show();
        }
        self.hidden
    }

    /// Whether the system shows the arrow now, or would.
    fn is_current(&mut self) -> bool {
        if MainThreadMarker::new().is_none() {
            return false;
        }
        let own = *self.own.get_or_insert_with(|| signature(&NSCursor::arrowCursor()));
        #[expect(deprecated, reason = "nothing else tells what other apps set")]
        NSCursor::currentSystemCursor().is_none_or(|c| {
            // Skip expensive TIFF encoding whenever hotspot/size already rule out the arrow cursor.
            let geom = cursor_geom(&c);
            geom == (own.0, own.1, own.2, own.3)
                && c.image().TIFFRepresentation().map_or(0, |d| d.length()) == own.4
        })
    }

    fn hide(&mut self) {
        if !may_hide() {
            return;
        }
        let display = CGMainDisplayID();
        if self.hidden {
            // The system brings it back as apps come to the front and the Dock
            // or Mission Control shows. Hides are counted, so undo ours first.
            if !visible() {
                return;
            }
            CGDisplayShowCursor(display);
        }
        self.hidden = CGDisplayHideCursor(display) == CGError::Success;
    }

    pub fn show(&mut self) {
        if self.hidden {
            CGDisplayShowCursor(CGMainDisplayID());
            self.hidden = false;
        }
    }
}

impl Drop for Arrow {
    fn drop(&mut self) {
        self.show();
    }
}
