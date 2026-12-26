//! Input edges are independent of the built-in reactions. A replaced gesture
//! must not disable tracking, rest transitions or the nest command itself.
use super::*;
use crate::{pet::Response, volume::Change};
use Trigger::*;

#[derive(Clone, Default)]
pub(super) struct Events {
    active: u64,
    effect: Option<(Effect, f64)>,
    pub(super) layers: Vec<(usize, f32)>,
    pub(super) fired: u64,
    pub(super) pending: u64,
    history: std::collections::BTreeMap<Trigger, VecDeque<f64>>,
    used: Vec<Option<f64>>,
    last: std::collections::BTreeMap<Trigger, usize>,
    last_click: f64,
    clicks: u32,
    held: f32,
    scroll: Option<(Trigger, f64)>,
    pub(super) loading: bool,
    moving: bool,
    last_motion: f64,
    last_direction: Vec2,
    fast: f64,
    turn: f64,
    rest: u8,
}
impl Cat {
    pub fn fired(&self, on: Trigger) -> bool {
        self.events.fired & (1 << on as usize) != 0
    }
    pub fn layer_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.events.layers.iter().map(|&(i, _)| i)
    }
    pub(crate) fn native(&self, on: Trigger) -> bool {
        matches!(self.manner.response(on), Response::Inherit | Response::Overlay)
    }
    pub(super) fn emit_feedback(&mut self, on: Trigger) {
        if self.manner.response(on) == Response::Disable {
            return;
        }
        self.events.fired |= 1 << on as usize;
        if let Some(&fx) = self.feedback().effects.get(&on) {
            self.events.effect = Some((fx, self.clock));
        }
    }
    pub(crate) fn fx_strength(&self, fx: Effect) -> f32 {
        let mut v = self.extra_effect(fx);
        if let Some((f, t)) = self.events.effect
            && f == fx
        {
            let u = ((self.clock - t) / 0.65) as f32;
            v = v.max(1. - smooth(0.2, 1., u));
        }
        if let Some((Act::Custom(i), t)) = self.act {
            let a = &self.manner.actions[i];
            if a.effect == Some(fx) && !matches!(fx, Effect::Burst | Effect::Hearts | Effect::Stars) {
                let u = t / a.seconds;
                v = v.max(smooth(0., 0.2, u) * (1. - smooth(0.7, 1., u)));
            }
        }
        v
    }
    pub(super) fn flag(&mut self, on: Trigger) {
        self.emit_feedback(on);
        if self.manner.actions.iter().any(|a| a.on == on && a.when.is_some()) {
            let times = self.events.history.entry(on).or_default();
            if times.len() == 16 {
                times.pop_front();
            }
            times.push_back(self.clock);
        }
    }
    /// Existing one-shot actions retain their original slot and queue semantics.
    pub(super) fn primary(&mut self, on: Trigger) -> Option<usize> {
        self.flag(on);
        self.select_primary(on, self.clock)
    }
    pub(super) fn select_primary(&mut self, on: Trigger, at: f64) -> Option<usize> {
        match self.manner.response(on) {
            Response::Replace => self.pick_at(on, at),
            Response::Overlay => {
                self.layer(on);
                None
            }
            _ => None,
        }
    }
    fn layer(&mut self, on: Trigger) {
        if let Some(i) = self.pick(on) {
            if self.layer_indices().any(|n| {
                let a = &self.manner.actions[n];
                a.on == on && a.interruptible == Some(false) && a.priority >= self.manner.actions[i].priority
            }) {
                return;
            }
            self.record_action(i);
            self.events.layers.retain(|&(n, _)| self.manner.actions[n].on != on);
            self.events.layers.push((i, 0.));
        }
    }
    pub(super) fn emit(&mut self, on: Trigger) {
        self.flag(on);
        if matches!(self.manner.response(on), Response::Replace | Response::Overlay) {
            self.layer(on);
        }
    }
    fn sustain(&mut self, on: Trigger, active: bool) {
        let playing = self.layer_indices().any(|i| self.manner.actions[i].on == on);
        let bit = 1 << on as usize;
        let entering = self.events.active & bit == 0;
        if active {
            self.events.active |= bit;
            if entering {
                self.emit(on);
            } else if !playing && matches!(self.manner.response(on), Response::Replace | Response::Overlay) {
                self.layer(on);
            }
        } else {
            self.events.active &= !bit;
        }
        if !active && playing {
            self.events.layers.retain(|&(i, _)| self.manner.actions[i].on != on);
        }
    }
    pub(super) fn tick_layers(&mut self, dt: f32) {
        let mut j = 0;
        while j < self.events.layers.len() {
            let (i, t) = self.events.layers[j];
            if t + dt < self.manner.actions[i].seconds {
                self.events.layers[j].1 += dt;
            } else if let Some(next) = self.next_action(i) {
                self.record_action(next);
                self.events.layers[j] = (next, 0.);
            } else {
                self.events.layers.remove(j);
                continue;
            }
            j += 1;
        }
    }
    pub(super) fn layers(&self) -> impl Iterator<Item = (&Action, f32)> {
        self.events.layers.iter().map(|&(i, t)| {
            let a = &self.manner.actions[i];
            (a, t / a.seconds)
        })
    }
    pub(crate) fn extra(&self, ch: Channel) -> f32 {
        self.layers().map(|(a, u)| a.value(ch, u)).sum()
    }
    pub(crate) fn extra_effect(&self, e: Effect) -> f32 {
        self.layers()
            .filter(|(a, _)| a.effect == Some(e))
            .map(|(a, u)| {
                if e == Effect::Burst {
                    let t = (u - a.hit()) * a.seconds / 0.16;
                    if (0.0..1.0).contains(&t) { 1. - t } else { 0. }
                } else {
                    smooth(0., 0.15, u) * (1. - smooth(0.75, 1., u))
                }
            })
            .fold(0., f32::max)
    }
    pub(super) fn gesture_edges(&mut self, input: Input, dt: f32, was_dragging: bool) {
        if self.dragging != was_dragging {
            self.emit(if self.dragging { DragStart } else { DragEnd });
        }
        self.sustain(Drag, self.dragging);
        if input.buttons[0] && !self.held[0] {
            self.events.held = 0.;
            self.events.clicks =
                if self.clock - self.events.last_click <= 0.35 { self.events.clicks.saturating_add(1) } else { 1 };
            self.events.last_click = self.clock;
            match self.events.clicks {
                2 => self.emit(DoubleClick),
                3.. => self.emit(MultiClick),
                _ => {}
            }
        }
        if input.buttons[0] && !self.dragging {
            let t = self.events.held;
            self.events.held += dt;
            if t < 0.5 && self.events.held >= 0.5 {
                self.emit(LongPress);
            }
        } else if self.held[0] && !input.buttons[0] && !was_dragging {
            self.emit(Release);
        }
        if input.loading != self.events.loading {
            self.events.loading = input.loading;
            self.emit(if input.loading { LoadingStart } else { LoadingEnd });
        }
        self.sustain(Loading, input.loading);
        if input.scroll.abs() > 1e-3 {
            let on = if input.scroll < 0. { ScrollUp } else { ScrollDown };
            if self.events.scroll.is_none_or(|(prev, _)| prev != on) {
                self.emit(on);
            }
            self.events.scroll = Some((on, self.clock));
        } else if self.events.scroll.is_some_and(|(_, t)| self.clock - t >= 0.16) {
            self.events.scroll = None;
            self.emit(ScrollEnd);
        }
    }
    pub(super) fn volume_trigger(&mut self, v: crate::volume::Volume) -> Trigger {
        let on = match v.change {
            Change::Up => VolumeUp,
            Change::Down => VolumeDown,
            Change::Muted => Mute,
            Change::Unmuted => Unmute,
            Change::ToggleMute => Trigger::Volume,
        };
        if self.manner.responses.contains_key(&on) || self.manner.actions.iter().any(|a| a.on == on) {
            on
        } else {
            if on != Trigger::Volume {
                self.emit_feedback(on);
            }
            Trigger::Volume
        }
    }
    pub(super) fn reset_events(&mut self) {
        self.events = Events { rest: self.rest_stage(), ..Default::default() };
    }
    fn rest_stage(&self) -> u8 {
        if self.sleep > 0.5 {
            3
        } else if self.lie > 0.5 {
            2
        } else if self.sit > 0.5 {
            1
        } else {
            0
        }
    }
    pub(super) fn transitions(&mut self, gone: Vec2, dt: f32) {
        let v = to_screen(gone, 0.);
        if v.length() > 0.2 {
            let dir = v.normalize_or_zero();
            if !self.events.moving {
                self.events.moving = true;
                self.emit(MoveStart);
            } else if dir.dot(self.events.last_direction) < -0.5 && self.clock - self.events.turn > 0.18 {
                self.events.turn = self.clock;
                self.emit(SharpTurn);
            }
            self.events.last_direction = dir;
            self.events.last_motion = self.clock;
            if v.length() / dt > 400. {
                self.events.fast = self.clock;
            }
        } else if self.events.moving && self.clock - self.events.last_motion > 0.1 {
            self.events.moving = false;
            self.emit(MoveStop);
            if self.events.fast > 0. && self.clock - self.events.fast < 0.16 {
                self.emit(SuddenStop);
            }
        }
        let now = self.rest_stage();
        if now > self.events.rest {
            self.emit([Standing, SitDown, LieDown, FallAsleep][now as usize]);
        }
        if now == 0 && self.events.rest > 0 {
            self.emit(Wake);
        }
        self.events.rest = now;
    }
    pub(super) fn nest_edges(&mut self, arrived: bool) {
        if arrived {
            self.emit(NestArrive);
        }
        self.sustain(InNest, self.is_settled_in_nest());
    }
    pub(super) fn scroll_native(&self) -> bool {
        self.events.scroll.is_none_or(|(on, _)| self.native(on))
    }
}

impl Cat {
    fn eligible(&self, i: usize, at: f64) -> bool {
        use crate::pet::Posture;
        let a = &self.manner.actions[i];
        if self.events.used.get(i).copied().flatten().is_some_and(|last| self.clock - last < f64::from(a.cooldown)) {
            return false;
        }
        let Some(c) = &a.when else { return true };
        let state = if self.is_resting_in_nest() {
            Posture::Nest
        } else if self.sleep > 0.5 {
            Posture::Sleep
        } else if self.lie > 0.5 {
            Posture::Lie
        } else if self.sit > 0.5 {
            Posture::Sit
        } else if self.speed > 14. {
            Posture::Moving
        } else {
            Posture::Stand
        };
        if c.posture.is_some_and(|p| p != state) {
            return false;
        }
        if let (Some(count), Some(w)) = (c.recent_count_min, c.within) {
            return self
                .events
                .history
                .get(&a.on)
                .and_then(|times| times.iter().rev().filter(|&&time| time <= at).nth(count - 1))
                .is_some_and(|t| at - t <= f64::from(w));
        }
        true
    }
    pub(super) fn next_action(&self, i: usize) -> Option<usize> {
        let id = self.manner.actions[i].then.as_ref()?;
        self.manner.actions.iter().position(|a| a.id.as_ref() == Some(id)).filter(|&n| self.eligible(n, self.clock))
    }
    pub(super) fn record_action(&mut self, i: usize) {
        self.events.used.resize(self.manner.actions.len(), None);
        self.events.used[i] = Some(self.clock);
        self.events.last.insert(self.manner.actions[i].on, i);
    }
    pub(super) fn pick(&mut self, on: Trigger) -> Option<usize> {
        self.pick_at(on, self.clock)
    }
    fn pick_at(&mut self, on: Trigger, at: f64) -> Option<usize> {
        let mut top = None;
        let mut candidates = vec![];
        for (i, a) in self.manner.actions.iter().enumerate() {
            if a.on != on || a.continuation || !self.eligible(i, at) || top.is_some_and(|p| a.priority < p) {
                continue;
            }
            if top != Some(a.priority) {
                top = Some(a.priority);
                candidates.clear();
            }
            candidates.push((i, a.weight));
        }
        if candidates.len() > 1
            && let Some(&last) = self.events.last.get(&on)
            && self.manner.actions[last].avoid_repeat
        {
            candidates.retain(|&(i, _)| i != last);
        }
        if candidates.len() <= 1 {
            return candidates.first().map(|v| v.0);
        }
        let mut ticket = self.roll_dice() * candidates.iter().map(|e| e.1).sum::<f32>();
        for &(i, w) in &candidates {
            ticket -= w;
            if ticket < 0. {
                return Some(i);
            }
        }
        candidates.last().map(|v| v.0)
    }
}
