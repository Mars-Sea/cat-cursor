//! Extended atlases are opt-in. No row has implicit meaning unless the
//! creator explicitly reserves the first 9 or 11 rows for legacy playback.
use super::*;
use crate::pet::{Habits, Motion, Response, Trigger};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Library {
    pub version: u8,
    #[serde(default)]
    pub base_rows: u8,
    pub animations: BTreeMap<String, Clip>,
    events: BTreeMap<String, Binding>,
    #[serde(default)]
    pub feedback: crate::pet::Feedback,
    #[serde(default)]
    pub habits: Habits,
    #[serde(default)]
    pub motion: Motion,
    #[serde(default)]
    pub responses: BTreeMap<Trigger, Response>,
    pub anchor: Option<[f32; 2]>,
    pub prop_anchor: Option<[f32; 2]>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Binding {
    One(String),
    Many(Vec<String>),
}
impl Binding {
    fn names(&self) -> &[String] {
        match self {
            Self::One(s) => std::slice::from_ref(s),
            Self::Many(v) => v,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Playback {
    #[default]
    Once,
    Loop,
    Hold,
    PingPong,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    row: u8,
    #[serde(default)]
    column: u8,
    frames: u16,
    durations: Option<Vec<u16>>,
    fps: Option<f32>,
    #[serde(default)]
    playback: Playback,
    anchor: Option<[f32; 2]>,
    #[serde(default)]
    priority: i16,
}
impl Clip {
    pub fn cells(&self) -> std::ops::Range<usize> {
        let start = self.row as usize * 8 + self.column as usize;
        start..start + self.frames as usize
    }
    fn frame(&self, mut ms: f32) -> Option<usize> {
        let n = self.frames as usize;
        let duration =
            |i: usize| self.durations.as_ref().map_or_else(|| 1000. / self.fps.unwrap_or(10.), |d| f32::from(d[i]));
        let reverse = if self.playback == Playback::PingPong { n.saturating_sub(2) } else { 0 };
        let indices = || (0..n).chain((1..1 + reverse).rev());
        let length = indices().map(duration).sum::<f32>();
        if ms >= length {
            match self.playback {
                Playback::Once => return None,
                Playback::Hold => return Some(n - 1),
                _ => ms %= length,
            }
        }
        indices()
            .find(|&i| {
                ms -= duration(i);
                ms < 0.
            })
            .or(Some(n - 1))
    }
}
impl Library {
    pub(crate) fn bound(&self, on: Trigger) -> bool {
        self.events.contains_key(on.name())
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 2 || !matches!(self.base_rows, 0 | 9 | 11) {
            return Err("catCursor requires version 2, baseRows 0, 9 or 11".into());
        }
        if self.base_rows == 0 && !self.events.contains_key("idle") {
            return Err("events.idle required without legacy rows".into());
        }
        if self.animations.is_empty() || self.animations.len() > 128 {
            return Err("expected 1..128 animations".into());
        }
        for pt in self
            .anchor
            .iter()
            .chain(&self.prop_anchor)
            .chain(self.animations.values().filter_map(|c| c.anchor.as_ref()))
        {
            if !(0.0..=192.).contains(&pt[0]) || !(0.0..=208.).contains(&pt[1]) {
                return Err("anchor outside cell".into());
            }
        }
        for (id, c) in &self.animations {
            if id.trim().is_empty()
                || id.len() > 64
                || c.column >= 8
                || c.frames == 0
                || c.cells().end > 256
                || c.fps.is_some_and(|f| !(1.0..=60.).contains(&f))
                || c.durations.as_ref().is_some_and(|d| {
                    c.fps.is_some() || d.len() != c.frames as usize || d.iter().any(|ms| !(16..=10000).contains(ms))
                })
            {
                return Err(format!("invalid frames or timing of animation {id}"));
            }
        }
        for (on, mode) in &self.responses {
            if matches!(mode, Response::Replace | Response::Overlay) && !self.bound(*on) {
                return Err(format!("missing animation for {}", on.name()));
            }
        }
        for (event, binding) in &self.events {
            if !["idle", "move_left", "move_right"].contains(&event.as_str())
                && !Trigger::ALL.iter().any(|t| t.name() == event)
            {
                return Err(format!("unknown sprite event {event}"));
            }
            if binding.names().is_empty() || binding.names().iter().any(|n| !self.animations.contains_key(n)) {
                return Err(format!("unknown or missing animation for {event}"));
            }
        }
        Ok(())
    }
    pub(super) fn idle_frame(&self) -> Option<(usize, Option<[f32; 2]>)> {
        let clip = self.animations.get(self.events.get("idle")?.names().first()?)?;
        Some((clip.cells().start, clip.anchor.or(self.anchor)))
    }
    pub fn idle_cells(&self) -> Option<std::ops::Range<usize>> {
        let name = self.events.get("idle")?.names().first()?;
        Some(self.animations[name].cells())
    }
}
#[derive(Default, Clone, Debug)]
pub(super) struct PlaybackState {
    active: Option<(String, String, f32)>,
    previous_state: Option<&'static str>,
    variant: BTreeMap<String, usize>,
    pub(super) cell: Option<(usize, Option<[f32; 2]>)>,
}

impl Player {
    #[cfg(feature = "desktop")]
    pub(crate) fn show_frame(&mut self, lib: &Library, id: &str, i: usize) {
        let clip = &lib.animations[id];
        self.clips.cell = Some((clip.cells().start + i, clip.anchor.or(lib.anchor)));
    }
    pub fn clip_name(&self) -> Option<&str> {
        self.clips.active.as_ref().map(|(_, name, _)| name.as_str())
    }
    fn state(&self, c: &Cat) -> &'static str {
        if c.is_settled_in_nest() {
            "in_nest"
        } else if c.is_resting_in_nest() {
            "nest_start"
        } else if c.is_dragging() {
            "drag"
        } else if c.is_loading() {
            "loading"
        } else if c.sleep > 0.5 {
            "sleeping"
        } else if c.lie > 0.5 {
            "lying"
        } else if c.sit > 0.5 {
            "sitting"
        } else if c.speed > 14. && !c.is_repositioning() {
            if self.leftward { "move_left" } else { "move_right" }
        } else {
            "standing"
        }
    }
    pub(super) fn play_clips(&mut self, c: &Cat, dt: f32) {
        use Trigger::*;
        let Some(lib) = c.library() else {
            self.clips.cell = None;
            self.clips.active = None;
            return;
        };
        let state = self.state(c);
        let bound = |key: &str| {
            lib.events.contains_key(key)
                && !lib
                    .responses
                    .iter()
                    .any(|(on, mode)| on.name() == key && matches!(mode, Response::Disable | Response::Inherit))
        };
        let priority = |key: &str| {
            let names = lib.events[key].names();
            let i = self.clips.variant.get(key).copied().unwrap_or_default() % names.len();
            lib.animations[&names[i]].priority
        };
        let base = if bound(state) {
            Some(state)
        } else if matches!(state, "move_left" | "move_right") && bound(if c.speed > 180. { "run" } else { "walk" }) {
            Some(if c.speed > 180. { "run" } else { "walk" })
        } else if bound("idle") && (lib.base_rows == 0 || self.row == Row::Idle) {
            Some("idle")
        } else {
            None
        };
        let event = Trigger::ALL
            .iter()
            .filter(|&&on| c.fired(on) && !matches!(on, Drag | Loading | InNest | NestStart) && bound(on.name()))
            .max_by_key(|on| priority(on.name()))
            .map(|on| (on.name(), priority(on.name())));
        let hold = |key: &str| {
            matches!(
                key,
                "idle"
                    | "standing"
                    | "sitting"
                    | "lying"
                    | "sleeping"
                    | "walk"
                    | "run"
                    | "move_left"
                    | "move_right"
                    | "drag"
                    | "loading"
                    | "in_nest"
                    | "nest_start"
            )
        };
        let p = &mut self.clips;
        let changed = p.previous_state.replace(state) != Some(state);
        p.cell = None;
        if let Some((key, name, t)) = &mut p.active {
            *t += dt * 1000.;
            let clip = lib.animations.get(name);
            if clip.is_none_or(|clip| {
                clip.frame(*t).is_none() || (changed && !hold(key) && clip.playback != Playback::Once)
            }) || (hold(key) && Some(key.as_str()) != base)
                || (c.is_resting_in_nest() && !matches!(key.as_str(), "nest_start" | "nest_arrive" | "in_nest"))
                || (!c.is_resting_in_nest() && key == "nest_arrive")
                || (c.is_dragging() && key == "left_click")
            {
                p.active = None;
            }
        }
        let select = event
            .filter(|&(_, rank)| {
                p.active.as_ref().is_none_or(|(key, name, _)| hold(key) || rank >= lib.animations[name].priority)
            })
            .map(|(key, _)| key)
            .or_else(|| if p.active.is_none() { base } else { None });
        if let Some(key) = select {
            let names = lib.events[key].names();
            let n = p.variant.entry(key.to_owned()).or_default();
            p.active = Some((key.to_owned(), names[*n % names.len()].clone(), 0.));
            *n = n.wrapping_add(1);
        }
        if let Some((_, id, t)) = &p.active {
            let clip = &lib.animations[id];
            if let Some(i) = clip.frame(*t) {
                p.cell = Some((clip.cells().start + i, clip.anchor.or(lib.anchor)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{cat::Input, pet::Pet};
    #[test]
    fn standalone_sheet_uses_its_own_idle_anchor_priority_and_variants() {
        let data = r#"{"displayName":"Mail","spritesheetPath":"mail.png","catCursor":{
            "version":2,"anchor":[64,190],
            "animations":{
                "idle":{"row":0,"column":2,"frames":1,"playback":"hold"},
                "flash":{"row":0,"frames":2,"priority":2},
                "bow":{"row":0,"column":3,"frames":3,"fps":10}
            },
            "events":{"idle":"idle","left_click":["flash","bow"],"right_click":"bow"}
        }}"#;
        let p = Pet::from_sheet("mail", data, &blocks(1, Some((0, 6)))).unwrap();
        let mut player = Player::default();
        let (uv, rect) = p.atlas().unwrap().frame(&player);
        assert_eq!(uv[0], 384.);
        assert!((rect[0] * 2. + rect[2]).abs() < 0.001);
        let mut c = Cat::new(Vec2::ZERO);
        c.set_manner(p.manner.clone());
        let mut step = |dt, buttons| {
            c.update(dt, Input { buttons, ..Default::default() });
            player.step(&c, dt);
            player.clip_name().unwrap().to_owned()
        };
        assert_eq!(step(0.02, [true, false, false]), "flash");
        assert_eq!(step(0.02, [false, true, false]), "flash");
        assert_eq!(step(0.21, [false; 3]), "idle");
        assert_eq!(step(0.02, [true, false, false]), "bow");
    }

    #[test]
    fn playback_respects_nonuniform_frame_times_and_endpoints() {
        let mut clip: Clip = serde_json::from_str(r#"{"row":0,"frames":3,"durations":[50,100,150]}"#).unwrap();
        assert_eq!(clip.frame(300.), None);
        clip.playback = Playback::Hold;
        assert_eq!(clip.frame(500.), Some(2));
        clip.playback = Playback::PingPong;
        assert_eq!([0., 50., 150., 300., 400.].map(|t| clip.frame(t).unwrap()), [0, 1, 2, 1, 0]);
        clip.playback = Playback::Loop;
        assert_eq!(clip.frame(300.), Some(0));
    }
}
