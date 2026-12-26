//! Short, opt-in cues. All samples live in the executable. No audio device is
//! opened during startup, preview rendering or silent use.
use cat_cursor::{cat::Cat, volume::Change};

use cat_cursor::pet::Cue;
trait Sample {
    fn bytes(self) -> &'static [u8];
}
impl Sample for Cue {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Meow => include_bytes!("../assets/audio/meow.wav"),
            Self::Mew => include_bytes!("../assets/audio/mew.wav"),
            Self::Pat => include_bytes!("../assets/audio/pat.wav"),
            Self::Brush => include_bytes!("../assets/audio/brush.wav"),
            Self::Fall => include_bytes!("../assets/audio/fall.wav"),
            Self::Purr => include_bytes!("../assets/audio/purr.wav"),
            Self::Off => &[],
            Self::Sleep => include_bytes!("../assets/audio/sleep.wav"),
        }
    }
}

#[derive(Default)]
struct Events {
    contact: bool,
    brushing: bool,
    fallen: bool,
    purring: bool,
    sleeping: bool,
    voice_wait: f32,
    source: Option<Cue>,
    event_wait: f32,
}
impl Events {
    fn step(&mut self, cat: &Cat, dt: f32, volume_changed: bool) -> Option<Cue> {
        let cue = self.original(cat, dt, volume_changed);
        let f = cat.feedback();
        self.source = None;
        self.event_wait = (self.event_wait - dt).max(0.);
        if f.silent {
            return None;
        }
        if let Some(&sound) = f.event_sounds.iter().rev().find_map(|(t, c)| cat.fired(*t).then_some(c)) {
            if self.event_wait > 0. || sound == Cue::Off {
                return None;
            }
            self.event_wait = 0.08;
            return Some(sound);
        }
        self.source = cue;
        cue.map(|c| f.sounds.get(&c).copied().unwrap_or(c)).filter(|c| *c != Cue::Off)
    }
    fn original(&mut self, cat: &Cat, dt: f32, volume_changed: bool) -> Option<Cue> {
        let edge = |was: &mut bool, now| !std::mem::replace(was, now) && now;
        let pat = edge(&mut self.contact, cat.impact > 0.45);
        let brush = edge(&mut self.brushing, cat.ball > 0.35 || cat.stretch > 0.5);
        let fall = edge(&mut self.fallen, cat.fall > 0.75);
        let purr = edge(&mut self.purring, cat.purr > 0.35 || cat.hearts > 0.35);
        let sleep = edge(&mut self.sleeping, cat.sleep > 0.9);
        self.voice_wait = (self.voice_wait - dt).max(0.0);
        if volume_changed
            && let Some(event) = cat.volume
            && self.voice_wait == 0.0
            && !matches!(event.change, Change::Muted | Change::ToggleMute)
            && event.level != Some(0.0)
        {
            self.voice_wait = 1.35;
            return Some(if event.loud() { Cue::Meow } else { Cue::Mew });
        }
        if pat {
            Some(Cue::Pat)
        } else if fall {
            Some(Cue::Fall)
        } else if brush {
            Some(Cue::Brush)
        } else if purr {
            Some(Cue::Purr)
        } else if sleep {
            Some(Cue::Sleep)
        } else {
            None
        }
    }
}

#[derive(Default)]
pub struct Sounds {
    events: Events,
    current: Option<Cue>,
    source: Option<Cue>,
    #[cfg(target_os = "macos")]
    sound: Option<objc2::rc::Retained<objc2_app_kit::NSSound>>,
}

impl Sounds {
    pub fn update(&mut self, cat: &Cat, dt: f32, volume_changed: bool, enabled: bool) {
        if !enabled
            || cat.feedback().silent
            || cat
                .volume
                .is_some_and(|v| matches!(v.change, Change::Muted | Change::ToggleMute) || v.level == Some(0.0))
        {
            self.stop();
            return;
        }
        let next = self.events.step(cat, dt, volume_changed);
        if (self.source == Some(Cue::Purr) && !self.events.purring)
            || (self.source == Some(Cue::Sleep) && !self.events.sleeping)
        {
            self.stop();
        }
        if let Some(cue) = next {
            self.stop();
            self.current = Some(cue);
            self.source = self.events.source;
            self.play(cue.bytes());
        }
    }

    pub fn stop(&mut self) {
        self.source = None;
        if self.current.take().is_none() {
            return;
        }
        #[cfg(target_os = "macos")]
        if let Some(sound) = self.sound.take() {
            sound.stop();
        }
        #[cfg(windows)]
        // SAFETY: null sound and no flags stop our previous asynchronous sound.
        unsafe {
            windows_sys::Win32::Media::Audio::PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
        }
    }

    #[cfg(target_os = "macos")]
    fn play(&mut self, bytes: &'static [u8]) {
        use objc2::AnyThread;
        use objc2_app_kit::NSSound;
        use objc2_foundation::NSData;
        self.sound = NSSound::initWithData(NSSound::alloc(), &NSData::with_bytes(bytes));
        if let Some(sound) = &self.sound {
            sound.play();
        }
    }

    #[cfg(windows)]
    fn play(&mut self, bytes: &'static [u8]) {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        // SAFETY: SND_MEMORY takes the WAV byte buffer. Embedded samples are
        // static and remain alive throughout async playback.
        unsafe {
            PlaySoundW(bytes.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
        }
    }
}

impl Drop for Sounds {
    fn drop(&mut self) {
        self.stop();
    }
}

#[test]
fn holding_a_key_does_not_replay_the_sound_every_frame() {
    use cat_cursor::{cat::Input, volume::Volume};
    let mut events = Events::default();
    let mut cat = Cat::new(glam::Vec2::ZERO);
    let mut calls = 0;
    for _ in 0..45 {
        cat.update(1.0 / 60.0, Input { volume: Some(Volume::key(Change::Up)), ..Default::default() });
        if events.step(&cat, 1.0 / 60.0, true) == Some(Cue::Meow) {
            calls += 1;
        }
    }
    for _ in 0..70 {
        cat.update(1.0 / 60.0, Input::default());
        assert_eq!(events.step(&cat, 1.0 / 60.0, false), None);
    }
    assert_eq!(calls, 1);
}

#[test]
fn feedback_selects_samples_and_respects_silence_without_opening_a_device() {
    use cat_cursor::{
        cat::Input,
        pet::{Manner, Trigger},
        volume::Volume,
    };
    use std::sync::Arc;
    let mut events = Events::default();
    let mut cat = Cat::new(glam::Vec2::ZERO);
    let mut m = Manner::default();
    m.feedback.sounds.insert(Cue::Meow, Cue::Brush);
    m.feedback.sounds.insert(Cue::Pat, Cue::Off);
    m.feedback.event_sounds.insert(Trigger::Loading, Cue::Purr);
    cat.set_manner(Arc::new(m.clone()));
    cat.update(0.02, Input { volume: Some(Volume::key(Change::Up)), ..Default::default() });
    assert_eq!(events.step(&cat, 0.02, true), Some(Cue::Brush));
    cat.impact = 1.;
    assert_eq!(events.step(&cat, 0.02, false), None);
    for i in 0..20 {
        cat.update(0.05, Input { loading: true, ..Default::default() });
        assert_eq!(events.step(&cat, 0.05, false), (i == 0).then_some(Cue::Purr));
        if i == 0 {
            assert_eq!(events.source, None);
        }
    }
    m.feedback.silent = true;
    cat.set_manner(Arc::new(m));
    cat.update(0.2, Input { loading: true, ..Default::default() });
    assert_eq!(events.step(&cat, 0.2, false), None);
}
