//! Keep COM and endpoint queries off the pointer loop. A replacement endpoint
//! establishes its own baseline instead of looking like a gain change.
use cat_cursor::volume::{Output, Volume};
use std::{
    sync::mpsc::{self, Receiver, TrySendError},
    thread,
    time::Duration,
};
use windows::Win32::{
    Media::Audio::{Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender},
    System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
};

pub(super) struct Watch {
    pub events: Receiver<Volume>,
    _alive: std::sync::Arc<()>,
}

pub(super) fn watch() -> Watch {
    let alive = std::sync::Arc::new(());
    let running = std::sync::Arc::downgrade(&alive);
    let (tx, rx) = mpsc::sync_channel(4);
    // SAFETY: all COM objects live on the worker thread and are dropped before CoUninitialize.
    thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        if let Ok(devices) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            let mut endpoint = None;
            let mut last = None;
            let mut id = String::new();
            while running.strong_count() != 0 {
                let sample = (|| {
                    let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
                    let ptr = device.GetId().ok()?;
                    let name = ptr.to_string();
                    CoTaskMemFree(Some(ptr.0.cast()));
                    let name = name.ok()?;
                    if id != name || endpoint.is_none() {
                        last = None;
                        endpoint = Some(device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()?);
                        id = name;
                    }
                    let volume = endpoint.as_ref()?;
                    Some(Output {
                        level: volume.GetMasterVolumeLevelScalar().ok(),
                        muted: volume.GetMute().ok().map(|v| v.as_bool()),
                    })
                })();
                if sample.is_none_or(|s| s.level.is_none() && s.muted.is_none()) {
                    endpoint = None;
                }
                if let (Some(current), Some(previous)) = (sample, last)
                    && let Some(event) = current.changed_from(previous)
                    && matches!(tx.try_send(event), Err(TrySendError::Disconnected(_)))
                {
                    break;
                }
                last = sample;
                thread::sleep(Duration::from_millis(75));
            }
        }
        CoUninitialize();
    });
    Watch { events: rx, _alive: alive }
}
