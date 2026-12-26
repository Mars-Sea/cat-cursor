//! How the cat moves and plays with the black cursor dot: watching it before
//! stepping, backing up or sidestepping when poked, taking world-pinned
//! micro-steps when turning, leaning into dashes with inertia, resting, and
//! reacting to clicks, scrolling, shaking, and volume changes.
//!
//! Everything here is in cat units (0.9 points at 100 % scale). The ground is a
//! plane seen from 22 degrees above (`GROUND_Y = sin 22°`, `HEIGHT_Y = cos 22°`),
//! so `to_ground` and `to_screen` convert between screen pixels and ground space.

mod events;
mod motion;
mod yarn;
pub use yarn::Yarn;

use crate::pet::{Action, Channel, Effect, Gait, Manner, PoseName, Trigger};
use crate::pose::{self, Body, Pose, deg};
use crate::signals::Shake;
#[cfg(test)]
use crate::volume::Change;
use crate::volume::Volume;
use glam::{Vec2, Vec3, vec2, vec3};
use std::collections::VecDeque;
use std::{
    f32::consts::{FRAC_PI_2, PI, TAU},
    f64,
    sync::Arc,
};

/// Camera elevation 22°: `sin(22°)` and `cos(22°)`.
pub const GROUND_Y: f32 = 0.3746066;
pub const HEIGHT_Y: f32 = 0.9271839;

/// Stand-off distance from the middle of the body to the pointer dot on the
/// ground: close enough to bat cleanly on click without obscuring it.
pub const REACH: f32 = 36.0;

/// A resting cat watches small pointer moves inside this leash before getting up.
const LEASH: f32 = 16.0;

const MAX_SPEED: f32 = 4500.0;
/// Ground distance traveled per stride at a walk and at a gallop.
const STEP: [f32; 2] = [36.0, 82.0];
/// Stride frequency bounds (cycles/sec): calm walk -> official fast walk (3.5 Hz) & gallop (4.8 Hz).
const HZ_MIN: [f32; 2] = [1.25, 2.35];
const HZ_MAX: [f32; 2] = [3.50, 4.80];

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Where the pointer is on screen.
    pub pointer: Vec2,
    /// Left, right, middle.
    pub buttons: [bool; 3],
    /// Signed scroll delta in web-like pixels (+down/forward roll, -up/backward roll).
    pub scroll: f32,
    /// Something the user waits for is going on.
    pub loading: bool,
    /// The volume changed.
    pub volume: Option<Volume>,
    pub shake: Option<Shake>,
}

impl Input {
    pub fn at(pointer: Vec2) -> Self {
        Input { pointer, ..Default::default() }
    }
}

/// How much is going on, for the caller to pick a frame rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Activity {
    Asleep,
    Idle,
    Settling,
    Moving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// A joyful 360° turn with kneading paws, purring, and hearts.
    Purr,
    /// Rapid dizzy spin onto its back.
    Fall,
    /// Full-body forepaw slap on the pointer dot (`mask`: bit 0 = L, bit 1 = R).
    Paw(u8),
    Stretch,
    /// One of the pet's own actions.
    Custom(usize),
}

impl Act {
    fn seconds(self, manner: &Manner) -> f32 {
        match self {
            Act::Purr => 2.6,
            Act::Fall => 2.7,
            Act::Paw(mask) if (mask & 0b11) == 0b11 => 0.52,
            Act::Paw(_) => 0.42,
            Act::Stretch => 2.8,
            Act::Custom(i) => manner.actions[i].seconds,
        }
    }
}

/// World-pinned foot state used for natural micro-steps when turning in place.
#[derive(Clone, Copy, Debug, Default)]
struct MicroPaw {
    world: Vec2,
    from: Vec2,
    to: Vec2,
    step_t: f32, // 0.0 when planted, 0..1 while airborne
    stepping: bool,
}

/// Simple 2D critically-damped inertia spring.
#[derive(Clone, Copy, Debug, Default)]
struct Spring2 {
    pos: Vec2,
    vel: Vec2,
}

impl Spring2 {
    fn step(&mut self, target: Vec2, stiffness: f32, damping: f32, dt: f32) {
        let sub = 4;
        let h = dt / sub as f32;
        for _ in 0..sub {
            let acc = (target - self.pos) * stiffness - self.vel * damping;
            self.vel += acc * h;
            self.pos += self.vel * h;
        }
    }
}

/// Whether the cat is actively following the cursor or resting in its corner cat bed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NestMode {
    Active,
    GoingToNest(Vec2),
    InNest(Vec2),
}

#[derive(Clone)]
pub struct Cat {
    /// The middle of the body, on the ground.
    pub at: Vec2,
    /// How fast it goes over the ground.
    pub speed: f32,
    /// Current spring-integrated 3D skeleton pose.
    pub pose: Pose,
    pub sit: f32,
    pub lie: f32,
    pub sleep: f32,
    pub loading: f32,
    /// Stretching forepaws toward the pointer while dragging.
    pub stretch: f32,
    pub yarn_enabled: bool,
    pub yarn: Option<Yarn>,
    /// Normalized reach (`0..1`) of left and right forepaws during a slap.
    pub tap: [f32; 2],
    pub since_hit: [f32; 2],
    /// Radiating impact burst strength (`0..1`) right when a slap hits the dot.
    pub impact: f32,
    /// Curled up in a ball, and how far it has tumbled (+forward, -backward).
    pub ball: f32,
    pub rolled: f32,
    /// How far one of the pet's own actions has turned it head over heels, and
    /// over its side.
    pub flip: f32,
    pub barrel: f32,
    /// How far such an action opens its mouth, and what it shows around it.
    pub mouth: f32,
    pub hearts: f32,
    pub stars: f32,
    roll_dir: f32,
    roll_vel: f32,
    pub purr: f32,
    /// Belly-up fall progress (`0..1`).
    pub fall: f32,
    pub dizzy: f32,
    /// Seconds into a meow.
    pub meow: Option<f32>,
    /// How far the eyes are shut (`0..1`).
    pub blink: f32,
    /// Seconds since the start. An `f32` would stand still after a week.
    clock: f64,
    /// Radians into a breath. How fast it breathes changes, so this has to add
    /// up; the clock times the rate would leap further the longer it runs.
    breath: f32,
    /// Gait cycle phase (`0..1`).
    pub stride: f32,
    heading: f32,
    /// Extra turn angle added by Purr / Fall spins.
    spin: f32,
    /// Extra angle so a Fall lands across the viewer's sightline.
    lands: f32,
    body: Body,
    act: Option<(Act, f32)>,
    clicks: VecDeque<(u8, Trigger, f64)>,
    paw_speed: f32,
    pub volume: Option<Volume>,
    volume_age: f32,
    wake: f32,
    release: f32,
    pointer: Vec2,
    pointer_vel: Vec2,
    held: [bool; 3],
    pressed_at: Vec2,
    dragging: bool,
    scrolled: f32,
    still: f32,
    rest_at: Vec2,
    /// Last reliable direction of pointer travel in the ground plane.
    way: f32,
    turn_side: f32,
    dash: f32,
    trail: Vec2,
    pace: f32,
    /// Gait state with hysteresis (`running` switches smoothly without jitter).
    running: bool,
    run_hold: f32,
    run_blend: f32,
    /// Ground velocity & inertia springs for organic starts, stops, and turns.
    vel: Vec2,
    vel_lag: Spring2,
    yaw_rate: f32,
    yaw_lag: f32,
    yaw_lag_vel: f32,
    /// Gaze smoothing (cat turns head & eyes to watch the dot before stepping).
    gaze_yaw: f32,
    gaze_look: Vec2,
    /// World-pinned micro-stepping paws.
    micro_paws: [MicroPaw; 4],
    /// Random timers for blinks, ear flicks, and idle stretches.
    next_blink: f64,
    next_twitch: f64,
    next_stretch: f64,
    /// How it rests, and what of its own it will do when.
    next_trick: Option<(Trigger, usize, f64)>,
    twitch: [f32; 2],
    dice: u32,
    events: events::Events,
    nest: NestMode,
    manner: Arc<Manner>,
}

pub fn dir(angle: f32) -> Vec2 {
    Vec2::from_angle(angle)
}

pub fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// Frame-rate independent exponential smoothing.
fn ease(value: f32, goal: f32, rate: f32, dt: f32) -> f32 {
    goal + (value - goal) * (-rate * dt).exp()
}

pub fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn to_screen(ground: Vec2, height: f32) -> Vec2 {
    vec2(ground.x, ground.y * GROUND_Y - height * HEIGHT_Y)
}

fn to_ground(screen: Vec2) -> Vec2 {
    vec2(screen.x, screen.y / GROUND_Y)
}

impl Cat {
    /// A cat standing to the left of the pointer, facing it.
    pub fn new(pointer: Vec2) -> Self {
        let pointer = to_ground(pointer);
        let at = pointer - vec2(REACH, 0.0);
        let stand = pose::stand();
        let mut cat = Cat {
            at,
            speed: 0.0,
            pose: stand,
            sit: 0.0,
            lie: 0.0,
            sleep: 0.0,
            loading: 0.0,
            stretch: 0.0,
            yarn_enabled: false,
            yarn: None,
            tap: [0.0; 2],
            since_hit: [9.0; 2],
            impact: 0.0,
            ball: 0.0,
            rolled: 0.0,
            flip: 0.0,
            barrel: 0.0,
            mouth: 0.0,
            hearts: 0.0,
            stars: 0.0,
            roll_dir: 1.0,
            roll_vel: 0.0,
            purr: 0.0,
            fall: 0.0,
            dizzy: 0.0,
            meow: None,
            blink: 0.0,
            clock: 0.0,
            breath: 0.0,
            stride: 0.0,
            heading: 0.0,
            spin: 0.0,
            lands: 0.0,
            body: Body::new(stand),
            act: None,
            clicks: VecDeque::new(),
            paw_speed: 1.0,
            volume: None,
            volume_age: 0.0,
            wake: 0.0,
            release: 0.0,
            pointer,
            pointer_vel: Vec2::ZERO,
            held: [false; 3],
            pressed_at: pointer,
            dragging: false,
            scrolled: 9.0,
            still: 0.0,
            rest_at: pointer,
            way: 0.0,
            turn_side: 0.0,
            dash: 0.0,
            trail: Vec2::ZERO,
            pace: 0.0,
            running: false,
            run_hold: 0.0,
            run_blend: 0.0,
            vel: Vec2::ZERO,
            vel_lag: Spring2::default(),
            yaw_rate: 0.0,
            yaw_lag: 0.0,
            yaw_lag_vel: 0.0,
            gaze_yaw: 0.0,
            gaze_look: Vec2::ZERO,
            micro_paws: [MicroPaw::default(); 4],
            next_blink: 2.6,
            next_twitch: 3.4,
            next_stretch: 10.0,
            next_trick: None,
            twitch: [0.0; 2],
            dice: 0x9e37_79b9,
            events: Default::default(),
            nest: NestMode::Active,
            manner: Arc::default(),
        };
        cat.reset_micro_paws();
        cat
    }

    /// Makes it carry itself as another pet does.
    pub fn set_manner(&mut self, manner: Arc<Manner>) {
        self.end_act();
        self.meow = None;
        self.volume = None;
        self.clicks.clear();
        self.yarn = None;
        self.next_trick = None;
        (self.flip, self.barrel, self.hearts, self.stars) = (0., 0., 0., 0.);
        (self.impact, self.purr, self.fall, self.dizzy) = (0., 0., 0., 0.);
        (self.ball, self.rolled, self.roll_vel, self.scrolled) = (0., 0., 0., 9.);
        self.tap = [0.; 2];
        self.since_hit = [9.; 2];
        self.reset_events();
        self.manner = manner;
    }

    /// The angle now of something that turns `rate` radians a second.
    pub fn phase(&self, rate: f32) -> f32 {
        (self.clock * f64::from(rate)).rem_euclid(f64::consts::TAU) as f32
    }

    /// How far into its round something is now that goes around `rate` times a second.
    pub fn round(&self, rate: f32) -> f32 {
        (self.clock * f64::from(rate)).fract() as f32
    }

    /// How it goes over the ground.
    pub fn velocity(&self) -> Vec2 {
        self.vel
    }

    /// Whether the pointer has only just stopped.
    pub fn is_watching(&self) -> bool {
        self.still < 1.2
    }

    pub fn is_repositioning(&self) -> bool {
        self.still > 0.45 && self.dash == 0.0 && self.nest == NestMode::Active
    }

    pub fn volume_opacity(&self) -> f32 {
        1.0 - smooth(0.95, 1.2, self.volume_age)
    }

    /// What it says, and how far the bubble has opened.
    pub fn says(&self) -> Option<(&str, f32)> {
        if let Some((a, u)) = self.layers().filter(|(a, _)| !a.say.is_empty()).last() {
            return Some((&a.say, smooth(0., 0.1, u) * (1. - smooth(0.8, 1., u))));
        }
        if let Some(t) = self.meow {
            let voice = if self.volume.is_some_and(|v| !v.loud()) {
                self.manner.voice.trim_end_matches('!')
            } else {
                &self.manner.voice
            };
            return Some((voice, smooth(0.0, 0.1, t) * (1.0 - smooth(0.85, 1.1, t))));
        }
        let (Act::Custom(i), t) = self.act? else { return None };
        let action = &self.manner.actions[i];
        let voice = if action.on == Trigger::Volume { self.manner.voice.as_str() } else { "" };
        let text = if action.say.is_empty() { voice } else { &action.say };
        let open = smooth(0.0, 0.1, t) * (1.0 - smooth(action.seconds - 0.2, action.seconds, t));
        (!text.is_empty()).then_some((text, open))
    }

    /// Has it rest the way `trigger` says from now on, without waiting for that.
    pub fn rest(&mut self, trigger: Trigger) {
        let habits = &self.manner.habits;
        self.still = match trigger {
            Trigger::Sitting => habits.sit_after,
            Trigger::Lying => habits.lie_after,
            Trigger::Sleeping => habits.sleep_after,
            _ => return,
        } + 0.01;
    }

    /// Does one of the pet's own actions, whatever it is for.
    pub fn perform(&mut self, action: usize) {
        self.emit_feedback(self.manner.actions[action].on);
        self.begin(Act::Custom(action));
    }

    pub fn screen(&self) -> Vec2 {
        to_screen(self.at, 0.0)
    }

    /// The pointer, on the ground.
    pub fn target(&self) -> Vec2 {
        self.pointer
    }

    pub fn facing(&self) -> f32 {
        self.heading + self.spin + self.pose.root_yaw + self.extra(Channel::Turn).to_radians()
    }

    /// Sends the cat running to its cozy cat bed at `screen_pos` (in cat units).
    pub fn go_to_nest(&mut self, screen_pos: Vec2) {
        let ground = to_ground(screen_pos);
        self.reset_events();
        self.nest = NestMode::GoingToNest(ground);
        self.emit(Trigger::NestStart);
        self.events.pending = self.events.fired;
        self.end_act();
        self.meow = None;
        self.volume = None;
        self.clicks.clear();
        (self.flip, self.barrel, self.hearts, self.stars) = (0.0, 0.0, 0.0, 0.0);
        self.dragging = false;
        self.stretch = 0.0;
        self.yarn = None;
        self.release = 0.0;
        self.wake = 0.0;
        self.ball = 0.0;
        self.rolled = 0.0;
        self.roll_vel = 0.0;
        self.fall = 0.0;
        self.dizzy = 0.0;
        self.purr = 0.0;
        self.still = 0.0;
        self.dash = 0.0;
        self.pointer_vel = Vec2::ZERO;
        self.trail = Vec2::ZERO;
        if self.native(Trigger::NestStart) {
            self.body.kick(|p| p.squash += 0.08);
        }
    }

    /// Updates the cat bed's screen position (e.g. after size change or display move) without interrupting rest.
    pub fn set_nest_screen(&mut self, screen_pos: Vec2) {
        let ground = to_ground(screen_pos);
        match &mut self.nest {
            NestMode::GoingToNest(pos) | NestMode::InNest(pos) => *pos = ground,
            NestMode::Active => {}
        }
    }

    /// Wakes the cat from its cat bed with a lively hop back toward the cursor.
    pub fn wake_from_nest(&mut self) {
        if self.nest == NestMode::Active {
            return;
        }
        self.nest = NestMode::Active;
        self.reset_events();
        self.emit(Trigger::NestLeave);
        self.events.pending = self.events.fired;
        self.still = 0.0;
        self.rest_at = self.pointer;
        self.wake = f32::from(self.native(Trigger::NestLeave));
        self.start_dash();
        self.run_hold = 0.0;
        if !self.native(Trigger::NestLeave) {
            return;
        }
        self.body.kick(|p| {
            p.squash += 0.14;
            p.chest.y += 18.0;
            p.head.y += 22.0;
        });
    }

    /// True while heading to the cat bed or sleeping inside it (system cursor should stay normal).
    pub fn is_resting_in_nest(&self) -> bool {
        self.nest != NestMode::Active
    }

    /// True once the cat has arrived and is curled up inside the cat bed.
    pub fn is_settled_in_nest(&self) -> bool {
        matches!(self.nest, NestMode::InNest(_))
    }

    /// Takes the cat to a display of another scale, or changes its size: every
    /// place on screen is multiplied by `ratio`, while its own shape stays.
    pub fn rescale(&mut self, ratio: f32) {
        let moved = (self.pointer * ratio + (self.at - self.pointer)) - self.at;
        self.pointer *= ratio;
        self.rest_at *= ratio;
        self.pressed_at *= ratio;
        self.at += moved;
        match &mut self.nest {
            NestMode::GoingToNest(pos) | NestMode::InNest(pos) => *pos *= ratio,
            NestMode::Active => {}
        }
        for mp in &mut self.micro_paws {
            mp.world += moved;
            mp.from += moved;
            mp.to += moved;
        }
    }

    pub fn resting(&self) -> bool {
        self.still > self.manner.habits.sit_after
    }

    pub fn activity(&self) -> Activity {
        match self.nest {
            NestMode::GoingToNest(_) => return Activity::Moving,
            NestMode::InNest(_) => {
                return if self.sleep > 0.96
                    && self.speed < 1.0
                    && self.volume.is_none()
                    && self.events.layers.is_empty()
                {
                    Activity::Asleep
                } else {
                    Activity::Settling
                };
            }
            NestMode::Active => {}
        }
        let blending = |v: f32| v > 0.01 && v < 0.99;
        let shown = |v: f32| v > 0.01;
        let busy = !self.events.layers.is_empty()
            || self.act.is_some()
            || self.meow.is_some()
            || self.volume.is_some()
            || self.yarn.is_some()
            || self.held.contains(&true)
            || self.since_hit.iter().any(|&s| s < 0.5)
            || self.micro_paws.iter().any(|m| m.stepping)
            || [self.tap[0], self.tap[1], self.ball, self.stretch, self.purr, self.fall, self.impact]
                .into_iter()
                .chain([self.flip.abs(), self.barrel.abs(), self.hearts, self.stars])
                .any(shown);
        if self.still < 0.15 || self.speed > 2.0 || busy {
            Activity::Moving
        } else if [self.sit, self.lie, self.loading].into_iter().any(blending) {
            Activity::Settling
        } else if self.sleep > 0.9 && self.loading < 0.5 {
            Activity::Asleep
        } else {
            Activity::Idle
        }
    }

    /// Triggers a stretch on demand, as if it had been sitting a while.
    pub fn begin_stretch(&mut self) {
        if self.act.is_none() {
            self.begin(Act::Stretch);
        }
    }

    /// Stops what it does, keeping the way it has turned to by now.
    fn end_act(&mut self) {
        self.act = None;
        self.paw_speed = 1.0;
        self.heading = wrap(self.heading + self.spin);
        self.spin = 0.0;
    }

    fn begin(&mut self, act: Act) {
        self.end_act();
        if let Act::Custom(i) = act {
            self.record_action(i);
            let on = self.manner.actions[i].on;
            if on.rests() {
                self.emit_feedback(on);
            }
        }
        self.act = Some((act, 0.0));
    }

    /// The pet's own action in the works.
    pub fn feedback(&self) -> &crate::pet::Feedback {
        &self.manner.feedback
    }
    pub(crate) fn library(&self) -> Option<&crate::sprite::Library> {
        self.manner.library.as_deref()
    }
    pub(crate) fn is_dragging(&self) -> bool {
        self.dragging
    }
    pub(crate) fn is_loading(&self) -> bool {
        self.events.loading
    }
    pub fn action_index(&self) -> Option<usize> {
        if let Some((Act::Custom(i), _)) = self.act { Some(i) } else { None }
    }

    fn custom(&self) -> Option<&Action> {
        match self.act {
            Some((Act::Custom(i), _)) => Some(&self.manner.actions[i]),
            _ => None,
        }
    }

    pub fn update(&mut self, dt: f32, input: Input) {
        // Clamp huge gaps (machine sleep) so the physics stay calm.
        self.events.fired = std::mem::take(&mut self.events.pending);
        let total = dt.clamp(0.0, 0.25);
        let mut left = total;
        let mut input = input;
        let total_scroll = input.scroll;
        while left > 0.0 {
            let step = left.min(1.0 / 60.0);
            input.scroll = if total > 0.0 { total_scroll * (step / total) } else { 0.0 };
            self.step(step, input);
            left -= step;
            (input.volume, input.shake) = (None, None);
        }
    }

    /// Converts a world ground point into cat-local `(left, 0, forward)` space.
    pub fn local(&self, ground: Vec2) -> Vec3 {
        let d = ground - self.at;
        let f = dir(self.heading);
        let left = vec2(f.y, -f.x);
        vec3(d.dot(left), 0.0, d.dot(f))
    }

    /// Converts a cat-local `(left, _, forward)` point back into world ground space.
    fn world_ground(&self, local: Vec3) -> Vec2 {
        let f = dir(self.heading);
        let left = vec2(f.y, -f.x);
        self.at + f * local.z + left * local.x
    }

    fn reset_micro_paws(&mut self) {
        let stand = self.manner.stand();
        let worlds = stand.paws.map(|p| self.world_ground(p));
        for (mp, w) in self.micro_paws.iter_mut().zip(worlds) {
            *mp = MicroPaw { world: w, from: w, to: w, step_t: 0.0, stepping: false };
        }
    }

    fn step(&mut self, dt: f32, input: Input) {
        self.tick_layers(dt);
        self.clock += f64::from(dt);
        self.breath = (self.breath + dt * mix(1.7, 2.3, self.sleep) * self.manner.idle.breath_rate).rem_euclid(TAU);
        let pointer = to_ground(input.pointer);
        let gone = pointer - self.pointer;
        self.pointer = pointer;

        self.volume_age += dt;
        if self.volume_age > 1.2 {
            self.volume = None;
        }
        if let Some(event) = input.volume {
            self.volume = Some(event);
            self.volume_age = 0.0;
        }
        if self.nest != NestMode::Active {
            self.step_nest(dt);
            return;
        }

        self.track(gone, dt);

        let scrolled_now = input.scroll.abs() > 1e-3;
        let moved = to_screen(gone, 0.0).length() > 0.2;
        let active = input.buttons.contains(&true) || scrolled_now || input.volume.is_some();
        let was_asleep = self.lie > 0.5 && self.resting();
        if active && !moved && !scrolled_now {
            // A stationary click should not undo a completed turn to the viewer.
            self.still = self.still.min(1.3).min(self.manner.habits.sit_after - 0.1);
        } else if active {
            self.still = 0.0;
        } else if self.resting() && to_screen(self.rest_at - pointer, 0.0).length() < LEASH && input.shake.is_none() {
            // Watches small moves curiously without getting up; clicks wake it.
            self.still = if moved { self.still.min(self.manner.habits.sit_after + 0.01) } else { self.still + dt };
        } else if moved || self.resting() || input.shake.is_some() {
            self.still = 0.0;
        } else {
            self.still += dt;
        }
        if !self.resting() {
            self.rest_at = pointer;
        }

        self.wake = (self.wake - dt * if self.pace > 220.0 { 3.8 } else { 1.8 }).max(0.0);
        if was_asleep && !self.resting() && self.native(Trigger::Wake) {
            self.wake = 1.0;
        }
        if matches!(self.act, Some((Act::Stretch, _))) && (active || self.pace > 20.0) {
            self.end_act();
        }
        self.react(dt, input);
        let before = self.screen();
        self.follow(dt);

        let rest = |after: f32| if self.still > after { 1.0 } else { 0.0 };
        let habits = &self.manner.habits;
        let (mut sit, lie, sleep) = (rest(habits.sit_after), rest(habits.lie_after), rest(habits.sleep_after));
        if input.loading && self.native(Trigger::Loading) && self.still > 0.3 && self.speed < 2.0 {
            sit = 1.0;
        }
        let up = if sit == 0.0 { 7.0 } else { 5.0 };
        self.sit = ease(self.sit, sit, up, dt);
        self.lie = ease(self.lie, lie, if lie == 0.0 { up } else { 3.0 }, dt);
        self.sleep = ease(self.sleep, sleep, if sleep == 0.0 { 10.0 } else { 1.1 }, dt);
        self.loading = ease(self.loading, f32::from(input.loading && self.native(Trigger::Loading)), 10.0, dt);
        self.transitions(gone, dt);

        self.blink = self.blinking();
        self.twitch = self.twitching(dt);
        self.update_gaze(dt);
        self.update_micro_paws(dt);
        self.mouth = self.opens_mouth();

        let goal = self.wanted();
        let urgency = smooth(120.0, 900.0, self.pace.max(self.speed));
        let haste = if matches!(self.act, Some((Act::Paw(_), _))) {
            2.6
        } else if self.custom().is_some() {
            2.2
        } else if self.speed > 14.0 || self.ball > 0.2 {
            mix(1.75, 2.95, urgency)
        } else if self.sleep > 0.4 || self.sit > 0.4 || self.lie > 0.4 {
            0.72
        } else {
            1.15
        };
        self.body.toward(&goal, haste * self.manner.motion.reaction_speed, dt);
        self.pose = self.body.pose;
        self.play_yarn(dt, self.screen() - before);
    }

    /// Runs briskly to the corner cat bed, then curls up and sleeps peacefully inside it.
    fn step_nest(&mut self, dt: f32) {
        let arrived = self.is_settled_in_nest();
        let before = self.at;
        self.held = [false; 3];
        self.tap = [0.0; 2];
        self.impact = ease(self.impact, 0.0, 18.0, dt);
        self.stretch = ease(self.stretch, 0.0, 14.0, dt);
        self.loading = ease(self.loading, 0.0, 10.0, dt);
        self.purr = ease(self.purr, 0.0, 14.0, dt);
        self.fall = ease(self.fall, 0.0, 14.0, dt);
        self.dizzy = ease(self.dizzy, 0.0, 14.0, dt);

        match self.nest {
            NestMode::GoingToNest(nest_at) => {
                let to = nest_at - self.at;
                let dist = to.length();
                if dist > 0.5 {
                    let desired = to * (1.0 - (-10.5 * dt).exp());
                    // Cap sprint speed so the user enjoys watching the cat gallop briskly into its bed.
                    let step = desired.clamp_length_max(1350.0 * dt);
                    self.at += step;
                }
                let inst_vel = (self.at - before) / dt.max(1e-4);
                self.vel = self.vel.lerp(inst_vel.clamp_length_max(MAX_SPEED), 1.0 - (-20.0 * dt).exp());
                self.vel_lag.step(self.vel, 300.0, 17.0, dt);
                self.speed = self.vel.length();
                if self.speed < 0.8 {
                    self.speed = 0.0;
                }
                self.pace = self.speed;

                let fast_enough = self.speed > 155.0;
                if fast_enough {
                    self.run_hold += dt;
                    if self.run_hold > 0.03 {
                        self.running = true;
                    }
                } else if self.speed < 100.0 {
                    self.run_hold = 0.0;
                    self.running = false;
                }
                self.run_blend = ease(self.run_blend, f32::from(self.running), 14.0, dt);
                self.stride = (self.stride + dt * self.stride_rate()).rem_euclid(1.0);

                let prev_heading = self.heading;
                if dist > 4.0 {
                    let goal = wrap(to.to_angle());
                    let mut turn = wrap(goal - self.heading);
                    if turn.abs() > 2.65 {
                        let front_sign = if wrap(FRAC_PI_2 - self.heading) >= 0.0 { 1.0 } else { -1.0 };
                        turn = front_sign * turn.abs();
                    }
                    let step = (16.0 * dt).min(turn.abs());
                    self.heading = wrap(self.heading + turn.signum() * step);
                }
                self.yaw_rate = wrap(self.heading - prev_heading) / dt.max(1e-4);

                self.sit = ease(self.sit, 0.0, 8.0, dt);
                self.lie = ease(self.lie, 0.0, 8.0, dt);
                self.sleep = ease(self.sleep, 0.0, 10.0, dt);

                if dist < 5.0 && self.speed < 55.0 {
                    self.nest = NestMode::InNest(nest_at);
                    self.still = self.manner.habits.sleep_after + 1.0;
                    self.running = false;
                    self.run_hold = 0.0;
                    if self.native(Trigger::NestArrive) {
                        self.body.kick(|p| p.squash -= 0.05);
                    }
                }
            }
            NestMode::InNest(nest_at) => {
                self.at = self.at.lerp(nest_at, 1.0 - (-10.0 * dt).exp());
                let inst_vel = (self.at - before) / dt.max(1e-4);
                self.vel = self.vel.lerp(inst_vel, 1.0 - (-18.0 * dt).exp());
                self.vel_lag.step(self.vel, 300.0, 17.0, dt);
                self.speed = self.vel.length();
                if self.speed < 0.8 {
                    self.speed = 0.0;
                }
                self.pace = 0.0;
                self.run_blend = ease(self.run_blend, 0.0, 14.0, dt);

                // Curl along the oval cat bed (`sleep()` adds +0.55 head_yaw, turning the sleeping face straight toward the viewer!).
                let goal = FRAC_PI_2 + 0.48;
                let turn = wrap(goal - self.heading);
                self.heading = wrap(self.heading + turn.signum() * (6.0 * dt).min(turn.abs()));
                self.yaw_rate = 0.0;
                self.yaw_lag = ease(self.yaw_lag, 0.0, 12.0, dt);

                // Curl smoothly straight into sleep inside the bed (~0.8s).
                self.still = self.manner.habits.sleep_after + 1.0;
                self.sit = ease(self.sit, 1.0, 6.0, dt);
                self.lie = ease(self.lie, 1.0, 4.5, dt);
                self.sleep = ease(self.sleep, 1.0, 3.0, dt);
            }
            NestMode::Active => return,
        }

        self.nest_edges(!arrived && self.is_settled_in_nest());
        self.blink = self.blinking();
        self.twitch = self.twitching(dt);
        self.gaze_yaw = ease(self.gaze_yaw, 0.0, 12.0, dt);
        self.gaze_look = self.gaze_look.lerp(Vec2::ZERO, 1.0 - (-12.0 * dt).exp());
        self.reset_micro_paws();
        self.mouth = self.opens_mouth();

        let goal = self.wanted();
        let haste = if matches!(self.nest, NestMode::GoingToNest(_)) { 2.0 } else { 0.85 };
        self.body.toward(&goal, haste * self.manner.motion.reaction_speed, dt);
        self.pose = self.body.pose;
    }

    /// Updates curious head & pupil gaze tracking toward the black cursor dot.
    fn update_gaze(&mut self, dt: f32) {
        let to_dot = self.pointer - self.at;
        let dist = to_dot.length();
        let awake = 1.0 - self.sleep;
        let lead = (self.pointer_vel * 0.115).clamp_length_max(85.0);
        let settled = 1.0 - smooth(12.0, 38.0, self.speed);

        let aim = to_dot + lead;
        let delta = wrap(aim.to_angle() - self.heading - self.spin);
        // Looking straight back is ambiguous. Let the eyes lead along the committed arc.
        let bearing = if delta.abs() > 2.55 && self.turn_side != 0.0 { self.turn_side * delta.abs() } else { delta };
        let lead_turn = smooth(1.0, 3.0, self.yaw_rate.abs())
            * (1.0 - smooth(100.0, 180.0, self.pace))
            * (1.0 - smooth(0.02, 0.14, self.still));
        let anticipation = -self.yaw_rate.signum() * wrap(self.way - self.heading).abs().min(0.85);
        let dot_yaw = mix(-bearing.clamp(-0.85, 0.85), anticipation, lead_turn);
        let attention = smooth(4.0, 16.0, aim.length()) * (1.0 - self.lie) * (1.0 - self.fall);
        let viewer = wrap(self.heading - FRAC_PI_2).clamp(-0.65, 0.65);
        let target_yaw =
            mix(dot_yaw * 0.83 * attention, viewer * 0.62, smooth(0.46, 1.2, self.still).max(self.sit)) * awake;
        self.gaze_yaw = ease(self.gaze_yaw, target_yaw, 24.0, dt);

        // Pupils dart slightly ahead of head turn to stare straight at the black dot!
        let look_x = (dot_yaw * 1.4).clamp(-1.0, 1.0) * awake * attention;
        let look_y = -((REACH - dist) / REACH).clamp(0.0, 0.55) * awake - 0.14 * settled * awake;
        let target_look = vec2(look_x, look_y.clamp(-0.7, 0.4));
        self.gaze_look = self.gaze_look.lerp(target_look, 1.0 - (-40.0 * dt).exp());
    }

    /// Keeps paws anchored to the desk while turning in place or settling, lifting
    /// one paw at a time in a snappy arc whenever stretched too far.
    fn update_micro_paws(&mut self, dt: f32) {
        let active_gait = (self.speed > 10.0 && !self.is_repositioning())
            || self.ball > 0.05
            || self.fall > 0.05
            || self.sit > 0.15
            || self.lie > 0.15
            || self.stretch > 0.1
            || self.act.is_some();
        if active_gait {
            self.reset_micro_paws();
            return;
        }
        let stand = self.manner.stand();
        let turning_now = self.speed > 1.5 || self.yaw_rate.abs() > 0.4;
        let thresh = if turning_now { 7.5 } else { 2.4 };

        let mut airborne = 0usize;
        for mp in &mut self.micro_paws {
            if mp.stepping {
                mp.step_t += dt / 0.11;
                if mp.step_t >= 1.0 {
                    mp.world = mp.to;
                    mp.stepping = false;
                    mp.step_t = 0.0;
                } else {
                    let u = mp.step_t;
                    let h = u * u * (3.0 - 2.0 * u);
                    mp.world = mp.from.lerp(mp.to, h);
                    airborne += 1;
                }
            }
        }
        // Trigger at most one new micro-step, never pairing opposite corners simultaneously.
        const OPP: [usize; 4] = [3, 2, 1, 0];
        for i in 0..4 {
            if airborne >= 2 || self.micro_paws[i].stepping || self.micro_paws[OPP[i]].stepping {
                continue;
            }
            let ideal = self.world_ground(stand.paws[i]);
            if self.micro_paws[i].world.distance(ideal) > thresh {
                self.micro_paws[i].from = self.micro_paws[i].world;
                self.micro_paws[i].to = ideal;
                self.micro_paws[i].step_t = 0.0;
                self.micro_paws[i].stepping = true;
                airborne += 1;
            }
        }
    }

    /// Computes the instantaneous target `Pose` before the 240Hz joint springs.
    fn wanted(&self) -> Pose {
        let side = 1.0;
        let base = pose::stand();
        let own = |name, pose| self.manner.own(name, pose);
        let stand = own(PoseName::Stand, base);
        let mut pose = stand;
        pose = pose.lerp(&own(PoseName::Sit, pose::sit(side)), self.sit);
        pose = pose.lerp(&own(PoseName::Lie, pose::loaf(side)), self.lie);
        pose = pose.lerp(&own(PoseName::Sleep, pose::sleep(side)), self.sleep);

        // Walk & rotary gallop with speed-driven stride stretch (1.3x..1.55x) and hysteresis.
        let moving = self.moving();
        if moving > 0.001 {
            let eff_speed = self.speed.max(self.pace * 0.65);
            let walk_stretch = mix(0.84, 1.55, smooth(25.0, 260.0, eff_speed));
            let run_stretch = mix(1.00, 1.42, smooth(160.0, 720.0, eff_speed));
            let (walk_pose, run_pose) = match self.manner.habits.gait {
                Gait::Float | Gait::Glide => (base, base),
                Gait::Step => (pose::walk(self.stride, walk_stretch), pose::gallop(self.stride, run_stretch)),
                Gait::Hop => (pose::hop(self.stride, walk_stretch, false), pose::hop(self.stride, run_stretch, true)),
            };
            pose = pose.add_delta(&walk_pose, &base, moving * (1.0 - self.run_blend));
            pose = pose.add_delta(&run_pose, &base, moving * self.run_blend);
            for (action, weight) in self.steps() {
                action.add_to(&mut pose, self.stride, weight);
            }
        }

        // World-pinned micro-steps when turning/adjusting in place while standing.
        if !matches!(self.manner.habits.gait, Gait::Float | Gait::Glide)
            && (self.speed <= 10.0 || self.is_repositioning())
            && self.ball < 0.05
            && self.fall < 0.05
            && self.sit < 0.15
            && self.lie < 0.15
            && self.stretch < 0.1
            && self.act.is_none()
        {
            for (i, mp) in self.micro_paws.iter().enumerate() {
                let mut loc = self.local(mp.world);
                // Keep within natural hip reach so wild teleportation never stretches a leg.
                let ideal = stand.paws[i];
                let delta = vec2(loc.x - ideal.x, loc.z - ideal.z).clamp_length_max(12.0);
                loc.x = ideal.x + delta.x;
                loc.z = ideal.z + delta.y;
                if mp.stepping {
                    let lift = (mp.step_t * PI).sin();
                    // Turning back after a tap is a low shuffle. A full lift
                    // here looks like a second strike on the same button.
                    let height = if self.is_repositioning() { 1.7 } else { 6.5 };
                    loc.y = height * lift;
                    pose.paw_curl[i] = 0.08 * loc.y;
                }
                pose.paws[i] = loc;
            }
        }

        // Inertia lean from ground acceleration & turn rate (gives real physical mass!).
        let fwd = dir(self.heading);
        let left = vec2(fwd.y, -fwd.x);
        let lag = (self.vel_lag.pos - self.vel) * self.manner.motion.inertia;
        let lag_fwd = (lag.dot(fwd) * 0.022).clamp(-6.5, 7.5) * (1.0 - self.ball) * (1.0 - self.fall);
        let lag_left = (lag.dot(left) * 0.018).clamp(-5.0, 5.0) * (1.0 - self.ball) * (1.0 - self.fall);
        pose.pelvis.z += lag_fwd * 0.40;
        pose.chest.z += lag_fwd * 0.80;
        pose.head.z += lag_fwd * 1.35;
        pose.pelvis.x += lag_left * 0.30;
        pose.chest.x += lag_left * 0.60;
        pose.head.x += lag_left * 1.10;
        pose.chest_roll += (-lag_left * 0.015 + self.yaw_lag * 0.08).clamp(-0.18, 0.18);
        pose.tail_side += (lag_left * 0.05 - self.yaw_lag * 0.18).clamp(-0.65, 0.65);
        pose.tail_curl_side += (lag_left * 0.08 - self.yaw_lag * 0.32).clamp(-0.95, 0.95);

        let effort = (1.0 - self.sit) * (1.0 - self.fall) * (1.0 - self.ball);
        pose.head.y -= lag_fwd.abs() * 0.24 * effort;
        pose.head_pitch += lag_fwd * 0.019 * effort;
        pose.head_roll -= lag_left * 0.025 * effort;
        pose.tail_curl_up += (lag_fwd * 0.04).clamp(-0.26, 0.26) * effort;
        for ear in &mut pose.ear_pitch {
            *ear += (-lag_fwd).max(0.0) * 0.035 * effort;
        }
        let idle = smooth(0.65, 1.6, self.still) * effort;
        let sway = self.phase(1.85);
        let style = self.manner.idle;
        pose.tail_side += sway.sin() * 0.21 * idle * style.tail_sway;
        pose.tail_curl_side += (sway - 0.9).sin() * 0.45 * idle * style.tail_sway;
        let idle = idle * style.sway;
        pose.head_roll += self.phase(2.1).sin() * 0.07 * idle;
        pose.chest.x += sway.sin() * 0.75 * idle;
        pose.head.x += (sway - 0.3).sin() * idle;
        let turn = smooth(8.0, 15.0, self.yaw_rate.abs()) * effort;
        let landing = smooth(4.0, 7.0, self.yaw_lag.abs()) * (1.0 - turn) * effort;
        pose.squash -= 0.075 * landing;
        Channel::Jump.add(&mut pose, 4.2 * turn * self.manner.motion.bounce);

        // Subtle breathing & happy purr vibration + kneading paws!
        let breath = style.breathing * self.breath.sin() * mix(0.65, 1.15, self.sleep);
        pose.chest.y += breath * 0.7;
        pose.head.y += breath * 0.6;
        if self.purr > 0.02 {
            pose.pelvis.x += self.phase(48.0).sin() * 0.35 * self.purr;
            pose.eye_happy = pose.eye_happy.max(self.purr);
            // Kneading front paws rhythmically while purring!
            let k0 = self.phase(8.0).sin().max(0.0) * self.purr;
            let k1 = (-self.phase(8.0).sin()).max(0.0) * self.purr;
            pose.paws[0].y += 4.5 * k0;
            pose.paws[1].y += 4.5 * k1;
            pose.paw_curl[0] = pose.paw_curl[0].max(0.45 * k0);
            pose.paw_curl[1] = pose.paw_curl[1].max(0.45 * k1);
        }

        // Loading: attentive gentle head tilt side-to-side.
        if self.loading > 0.02 {
            pose.head_roll += self.phase(2.6).sin() * deg(9.0) * self.loading;
        }

        // Curled ball roll (overrides torso/legs cleanly; `cat.rolled` is applied directly in
        // `figure.rs` outside `Body`'s linear spring so finishing a multi-turn roll never rewinds!).
        if self.ball > 0.0 {
            pose = pose.lerp(&own(PoseName::Ball, pose::ball()), self.ball);
        }

        // Full-body energetic paw slap aimed right at the black cursor dot!
        if let Some((Act::Paw(mask), t)) = self.act {
            let dur = Act::Paw(mask).seconds(&self.manner);
            let u = (t / dur).clamp(0.0, 1.0);
            let target = self.local(self.pointer);
            let slap = own(PoseName::Stand, pose::paw_slap(mask, u, target));
            pose = pose.lerp(&slap, 1.0 - self.ball);
        }

        // Dragging: eager forward reach with forepaws while hind legs (and on fast drags,
        // all 4 legs) actively walk / gallop in sync with cursor speed!
        if self.stretch > 0.0 {
            let target = self.local(self.pointer);
            let aim = vec3(target.x.clamp(-20.0, 20.0), 0.0, target.z.clamp(24.0, 44.0));
            let fast_drag = smooth(150.0, 380.0, self.speed);
            let pin = self.stretch * (1.0 - fast_drag * 0.78);
            // Lean chest/head gently forward without wiping out the walk/gallop bounce.
            pose.chest.y -= 5.5 * self.stretch * (1.0 - 0.55 * fast_drag);
            pose.head.y -= 7.0 * self.stretch * (1.0 - 0.55 * fast_drag);
            pose.head_pitch += deg(10.0) * self.stretch;
            for (i, sx) in [(0usize, 5.0f32), (1, -5.0)] {
                let holds_prop = self.yarn_enabled && self.feedback().prop != crate::pet::Prop::Off;
                let lift = if holds_prop { 7.0 } else { 0.0 };
                pose.paws[i] = pose.paws[i].lerp(vec3(aim.x + sx, lift, aim.z), pin);
                if holds_prop {
                    pose.paw_curl[i] = pose.paw_curl[i].max(0.65 * pin);
                }
            }
        }

        if self.release > 0.0 {
            let spring = (self.release * PI).sin();
            pose.head.y += 3.0 * spring;
            pose.head_pitch -= 0.12 * spring;
            for paw in &mut pose.paws[..2] {
                paw.y += 5.5 * spring;
                paw.z -= 4.0 * spring;
            }
        }
        if self.wake > 0.0 {
            let rise = (self.wake * PI).sin();
            pose.head_pitch -= deg(14.0) * rise;
            pose.ear_splay = [-0.12 * rise; 2];
            pose.chest.y += 5.0 * rise;
            pose.head.y += 7.0 * rise;
            Channel::Jump.add(&mut pose, rise * smooth(120.0, 350.0, self.pace) * 7.0);
        }
        // Periodic yoga bow stretch while sitting.
        if let Some((Act::Stretch, t)) = self.act {
            let k = smooth(0.0, 0.55, t) * (1.0 - smooth(2.1, 2.8, t));
            pose = pose.lerp(&own(PoseName::Stretch, pose::stretch()), k);
        }

        // Curious gaze tracking (suppressed when asleep or inside a full-body paw slap).
        let in_slap = matches!(self.act, Some((Act::Paw(_), _)));
        if style.look_at_cursor && !in_slap && self.ball < 0.3 {
            pose.head_yaw += self.gaze_yaw;
            pose.head_roll += -self.gaze_yaw * 0.14;
            pose.look = self.gaze_look;
        }

        // Meow: lift chin and open mouth.
        if let Some(t) = self.meow {
            let k = smooth(0.0, 0.2, t) * (1.0 - smooth(0.7, 1.1, t));
            let reach = if self.volume.is_some_and(Volume::loud) { 1.0 } else { 0.58 };
            pose.head_pitch -= deg(19.0) * k * reach;
            pose.head.y += 5.0 * k * reach;
            pose.chest.y += 3.0 * k * reach;
            pose.head_roll += 0.05 * (t * 38.0).sin() * reach * k;
            pose.head_yaw *= 1.0 - k * 0.8;
            pose.eye_happy = pose.eye_happy.max(k);
        }

        // The pet's own action, on top of whatever it is doing.
        if let Some((Act::Custom(i), t)) = self.act {
            let action = &self.manner.actions[i];
            let u = t / action.seconds;
            let weight = 1.0 - self.ball;
            action.add_to(&mut pose, u, weight);
            let target = self.local(self.pointer);
            let aim = vec3(target.x.clamp(-24.0, 24.0), 0.0, target.z.clamp(22.0, 46.0));
            for (paw, channel) in [Channel::ReachLeft, Channel::ReachRight].into_iter().enumerate() {
                let near = aim + vec3(if paw == 0 { 4.0 } else { -4.0 }, pose.paws[paw].y, 0.0);
                pose.paws[paw] = pose.paws[paw].lerp(near, action.value(channel, u) * weight);
            }
        }

        for (a, u) in self.layers() {
            a.add_to(&mut pose, u, 1.);
            for (i, ch) in [Channel::ReachLeft, Channel::ReachRight].into_iter().enumerate() {
                if a.moves(ch) {
                    let v = self.local(self.pointer);
                    pose.paws[i] = pose.paws[i]
                        .lerp(vec3(v.x.clamp(-24., 24.), pose.paws[i].y, v.z.clamp(22., 46.)), a.value(ch, u));
                }
            }
        }
        // Resolve the landing last so idle gaze and movement cannot turn the
        // face away. Use the final heading even while the spin is winding down.
        if self.fall > 0.0 {
            let side = (self.heading + self.lands).cos().signum();
            let landed = pose::fallen_toward(side, |rate| self.phase(rate));
            pose = pose.lerp(&own(PoseName::Fallen, landed), self.fall);
        }

        if self.manner.habits.gait == Gait::Float {
            let lift = (10. + 3. * self.phase(2.5).sin()) * (1. - self.sit) * (1. - self.ball) * (1. - self.fall);
            Channel::Jump.add(&mut pose, lift);
        }
        // Ear twitch and blinking.
        pose.ear_pitch[0] += self.twitch[0] * 0.55;
        pose.ear_pitch[1] += self.twitch[1] * 0.55;
        pose.ear_splay[0] += self.twitch[0] * 0.30;
        pose.ear_splay[1] += self.twitch[1] * 0.30;
        pose.eye_open = (pose.eye_open * (1.0 - self.blink)).max(0.06);
        pose
    }

    /// How much of a walk or a run it is in.
    fn moving(&self) -> f32 {
        if self.is_repositioning() {
            return 0.0;
        }
        smooth(4.0, 18.0, self.speed) * (1.0 - self.ball) * (1.0 - self.fall) * (1.0 - self.sit * 0.85)
    }

    /// The pet's own actions that go along with its steps, and how much.
    fn steps(&self) -> impl Iterator<Item = (&Action, f32)> {
        let moving = self.moving();
        self.manner.actions.iter().filter_map(move |action| match action.on {
            Trigger::Walk => Some((action, moving * (1.0 - self.run_blend))),
            Trigger::Run => Some((action, moving * self.run_blend)),
            _ => None,
        })
    }

    pub(crate) fn part_actions(&self) -> impl Iterator<Item = (&Action, f32, f32)> {
        let main = self.act.and_then(|(a, t)| {
            if let Act::Custom(i) = a {
                let a = &self.manner.actions[i];
                Some((a, t / a.seconds, 1. - self.ball))
            } else {
                None
            }
        });
        self.steps().map(|(a, w)| (a, self.stride, w)).chain(main).chain(self.layers().map(|(a, u)| (a, u, 1.)))
    }

    fn opens_mouth(&self) -> f32 {
        let steps: f32 = self.steps().map(|(a, weight)| a.value(Channel::Mouth, self.stride) * weight).sum();
        let steps = steps.max(self.extra(Channel::Mouth));
        match self.act {
            Some((Act::Custom(i), t)) => {
                let action = &self.manner.actions[i];
                steps.max(action.value(Channel::Mouth, t / action.seconds))
            }
            _ => steps,
        }
    }

    /// Whether what it does keeps it where it is.
    fn stays(&self) -> bool {
        match self.act {
            Some((Act::Purr | Act::Fall | Act::Stretch, _)) => true,
            Some((Act::Custom(i), _)) => matches!(self.manner.actions[i].on, Trigger::Shake | Trigger::HardShake),
            _ => false,
        }
    }

    /// Whether it swings at the pointer, and so has to face it.
    fn aims(&self) -> bool {
        matches!(self.act, Some((Act::Paw(_), _)))
            || self.custom().is_some_and(|a| a.moves(Channel::ReachLeft) || a.moves(Channel::ReachRight))
    }

    /// Whether it still rests the way `trigger` says.
    fn rests_as(&self, trigger: Trigger) -> bool {
        match trigger {
            Trigger::Standing => self.still > 0.1 && self.sit < 0.5,
            Trigger::Sitting => self.sit > 0.5 && self.lie < 0.5 && self.still > 0.1,
            Trigger::Lying => self.lie > 0.5 && self.sleep < 0.5,
            Trigger::Sleeping => self.sleep > 0.5,
            _ => true,
        }
    }

    /// Now and then does one of the pet's own actions for how it rests.
    fn play_tricks(&mut self) {
        let busy = self.act.is_some()
            || self.meow.is_some()
            || (self.speed > 2.0 && !self.is_repositioning())
            || self.ball.max(self.stretch).max(self.loading) > 0.05;
        let way = if busy {
            None
        } else if self.sleep > 0.95 {
            Some(Trigger::Sleeping)
        } else if self.lie > 0.95 && self.sleep < 0.05 {
            Some(Trigger::Lying)
        } else if self.sit > 0.95 && self.lie < 0.05 {
            Some(Trigger::Sitting)
        } else if self.sit < 0.05 && self.still > 0.5 {
            Some(Trigger::Standing)
        } else {
            None
        };
        if way != self.next_trick.map(|(way, ..)| way) {
            self.next_trick = way.and_then(|way| {
                let action = self.pick(way)?;
                let [soon, late] = self.manner.actions[action].every;
                Some((way, action, self.clock + f64::from(mix(soon, late, self.roll_dice()))))
            });
        }
        if let Some((_, action, at)) = self.next_trick
            && self.clock > at
        {
            self.begin(Act::Custom(action));
        }
    }

    /// Handles clicks (including rapid chaining), dragging, scrolling, shaking, and meow.
    fn react(&mut self, dt: f32, input: Input) {
        for i in 0..2 {
            let hit = |now: [bool; 3]| now[i] || now[2];
            let (held, was) = (hit(input.buttons), hit(self.held));
            self.since_hit[i] = if held && !was { 0.0 } else { self.since_hit[i] + dt };
        }
        if input.buttons[0] && !(self.held[0] || self.held[2]) {
            self.pressed_at = self.pointer;
        }
        self.release = (self.release - dt * 3.5).max(0.0);
        let was_dragging = self.dragging;
        if self.dragging && !input.buttons[0] && self.native(Trigger::DragEnd) {
            self.release = 1.0;
        }
        if input.buttons[0] && (self.dragging || to_screen(self.pressed_at - self.pointer, 0.0).length() > 6.0) {
            self.dragging = true;
            self.release = 0.0;
            self.clicks.clear();
            // Release a held click-slap as soon as a drag starts so the cat walks / gallops
            // with all legs (especially hind legs!) instead of freezing in the slap pose.
            let clicked = self.custom().is_some_and(|a| a.on == Trigger::LeftClick);
            if clicked || matches!(self.act, Some((Act::Paw(_), _))) {
                self.end_act();
            }
        } else if !input.buttons[0] {
            self.dragging = false;
        }
        self.gesture_edges(input, dt, was_dragging);
        self.stretch = ease(self.stretch, f32::from(self.dragging && self.native(Trigger::Drag)), 12.0, dt);

        // Keep edges, not held frames. Middle is its own event, even if another key is down.
        let pressed = |i: usize| input.buttons[i] && !self.held[i];
        let mask = if pressed(2) { 3 } else { u8::from(pressed(0)) | (u8::from(pressed(1)) << 1) };
        let blocked =
            matches!(self.act, Some((Act::Fall, _))) || self.custom().is_some_and(|a| a.on == Trigger::HardShake);
        if blocked || input.shake == Some(Shake::Hard) {
            self.clicks.clear();
            self.meow = None;
        } else if mask != 0 && !self.dragging {
            let trigger = match mask {
                3 => Trigger::MiddleClick,
                2 => Trigger::RightClick,
                _ => Trigger::LeftClick,
            };
            // History, feedback and sprite playback use physical press times,
            // even while a previous pose delays the skeletal reaction.
            self.flag(trigger);
            if self.clicks.len() == 3 {
                self.clicks.pop_back();
            }
            self.clicks.push_back((mask, trigger, self.clock));
        }
        let ready = match self.act {
            Some((act @ Act::Paw(_), t)) => t >= act.seconds(&self.manner) * 0.52,
            Some((Act::Custom(i), _)) => self.manner.actions[i].interruptible.unwrap_or_else(|| {
                !matches!(
                    self.manner.actions[i].on,
                    Trigger::LeftClick | Trigger::RightClick | Trigger::MiddleClick | Trigger::HardShake
                )
            }),
            Some((Act::Fall, _)) => false,
            _ => true,
        };
        if ready
            && self.dash == 0.0
            && let Some((mask, trigger, at)) = self.clicks.pop_front()
        {
            let chained = matches!(self.act, Some((Act::Paw(_), _)));
            let own = self.select_primary(trigger, at);
            if own.is_some() || self.native(trigger) {
                self.begin(own.map_or(Act::Paw(mask), Act::Custom));
                self.paw_speed = if chained { 1.45 } else { 1.0 };
                self.body.kick(|p| p.squash -= 0.08 * self.manner.motion.bounce);
            }
        }
        self.held = input.buttons;

        // Built-in voice is an overlay. Repeated signals sustain an open
        // mouth, including when the press lands during the release.
        if let Some(t) = self.meow {
            self.meow = (t + dt < 1.1).then_some(t + dt);
        }
        if let Some(v) = input.volume
            && !blocked
            && input.shake != Some(Shake::Hard)
        {
            let on = self.volume_trigger(v);
            self.flag(on);
            if let Some((Act::Custom(i), ref mut t)) = self.act
                && self.manner.actions[i].on == on
            {
                *t = t.min(self.manner.actions[i].seconds * 0.55);
            } else if let Some(action) = self.select_primary(on, self.clock) {
                self.begin(Act::Custom(action));
            } else if self.native(on) {
                self.meow = Some(self.meow.unwrap_or(0.0).min(0.5));
            }
        }

        // Scroll wheel -> directional curled furball roll (forward on scroll down, backward on scroll up)
        // that scales speed with scroll intensity and always finishes cleanly upright without rewinding.
        if input.scroll.abs() > 1e-3 && self.scroll_native() {
            self.scrolled = 0.0;
            let dir_sign = input.scroll.signum();
            self.roll_dir = dir_sign;
            let rate_px = (input.scroll.abs() / dt.max(1e-3)).clamp(0.0, 5000.0);
            let omega = mix(8.5, 19.5, smooth(250.0, 3200.0, rate_px));
            let target_vel = dir_sign * omega;
            if self.ball < 0.15 {
                self.roll_vel = target_vel;
            } else {
                self.roll_vel = ease(self.roll_vel, target_vel, 18.0, dt);
            }
        } else {
            self.scrolled += dt;
        }
        let rolling = self.scrolled < 0.16 && !matches!(self.act, Some((Act::Fall, _)));
        if rolling {
            self.ball = ease(self.ball, 1.0, 18.0, dt);
            if input.scroll.abs() <= 1e-3 {
                self.roll_vel = ease(self.roll_vel, self.roll_dir * 8.5, 6.0, dt);
            }
            self.rolled += self.roll_vel * self.ball * dt;
        } else if self.ball > 0.0 {
            let rem = self.rolled.rem_euclid(TAU);
            let upright = !(0.05..TAU - 0.05).contains(&rem);
            if !upright {
                let finish_speed = self.roll_vel.abs().max(21.0);
                if self.roll_dir >= 0.0 {
                    let left = TAU - rem;
                    if finish_speed * dt >= left {
                        self.rolled = 0.0;
                    } else {
                        self.rolled += finish_speed * dt;
                    }
                } else {
                    let left = rem;
                    if finish_speed * dt >= left {
                        self.rolled = 0.0;
                    } else {
                        self.rolled -= finish_speed * dt;
                    }
                }
            } else {
                self.rolled = ease(wrap(self.rolled), 0.0, 22.0, dt);
                self.ball = ease(self.ball, 0.0, 22.0, dt);
                if self.ball < 0.005 {
                    (self.ball, self.rolled, self.roll_vel) = (0.0, 0.0, 0.0);
                }
            }
        }

        // Gentle shake -> happy purr spin; Hard shake -> dizzy spin & fall onto back.
        let shaken = self.custom().is_some_and(|a| a.on == Trigger::HardShake);
        let idle = self.custom().is_none_or(|a| a.on.rests());
        match (input.shake, self.act) {
            (Some(Shake::Hard), Some((Act::Fall, _))) => {}
            (Some(Shake::Hard), _) if shaken => {}
            (Some(Shake::Hard), _) => match self.primary(Trigger::HardShake) {
                Some(action) => self.begin(Act::Custom(action)),
                None if !self.native(Trigger::HardShake) => {}
                None => {
                    self.begin(Act::Fall);
                    let side = if self.heading.cos() >= 0.0 { 0.0 } else { PI };
                    self.lands = wrap(side - self.heading);
                }
            },
            (Some(Shake::Gentle), None | Some((Act::Custom(_), _))) if idle => {
                let action = self.primary(Trigger::Shake);
                if action.is_some() || self.native(Trigger::Shake) {
                    self.begin(action.map_or(Act::Purr, Act::Custom));
                }
            }
            _ => {}
        }

        let (mut purr, mut fall, mut dizzy, mut impact) = (0.0, 0.0, 0.0, 0.0);
        let mut tap = [0.0; 2];
        let (mut hearts, mut stars) = (0.0, 0.0);
        if let Some((act, mut t)) = self.act {
            match act {
                Act::Purr => {
                    t += dt;
                    self.spin = TAU * smooth(0.35, 2.2, t);
                    purr = smooth(0.0, 0.2, t) * (1.0 - smooth(2.3, 2.6, t));
                }
                Act::Fall => {
                    t += dt;
                    // Finish the turn, tip over, then roll upright before steering resumes.
                    self.spin = (2.0 * TAU + self.lands) * smooth(0.0, 0.72, t);
                    fall = smooth(0.69, 0.99, t) * (1.0 - smooth(2.18, 2.58, t));
                    dizzy = smooth(0.2, 0.4, t) * (1.0 - smooth(2.4, 2.7, t));
                }
                Act::Paw(mask) => {
                    let dur = act.seconds(&self.manner);
                    let down = |i: usize| mask & (1 << i) != 0 && (self.held[i] || self.held[2]);
                    let holds = down(0) || down(1);
                    let previous = t;
                    let hold_t = dur * 0.55;
                    if !self.clicks.is_empty() {
                        self.paw_speed = 1.55;
                    }
                    t = if holds { (t + dt * self.paw_speed).min(hold_t) } else { t + dt * self.paw_speed };
                    let u = (t / dur).clamp(0.0, 1.0);
                    let reach = pose::tap_reach(u);
                    for (i, out) in tap.iter_mut().enumerate() {
                        if mask & (1 << i) != 0 {
                            *out = reach;
                        }
                    }
                    // Emit once on contact. A held paw stays planted without
                    // freezing the burst or pulsing again when released.
                    if previous < 0.40 * dur && t >= 0.40 * dur {
                        impact = 1.0;
                    }
                }
                Act::Stretch => t += dt,
                Act::Custom(i) => {
                    t += dt;
                    let action = &self.manner.actions[i];
                    let u = (t / action.seconds).min(1.0);
                    let turned = |channel| action.value(channel, u).to_radians();
                    self.spin = turned(Channel::Turn);
                    self.flip = turned(Channel::Flip);
                    self.barrel = turned(Channel::Roll);
                    let shown = smooth(0.0, 0.2, t) * (1.0 - smooth(action.seconds - 0.25, action.seconds, t));
                    match action.effect {
                        Some(Effect::Hearts) => hearts = shown,
                        Some(Effect::Stars) => stars = shown,
                        Some(Effect::Burst) => {
                            let since = (u - action.hit()) * action.seconds / 0.16;
                            if (0.0..1.0).contains(&since) {
                                impact = (1.0 - since).powf(1.4);
                            }
                        }
                        _ => {}
                    }
                }
            }
            let done = t >= act.seconds(&self.manner);
            let can_be_left = act != Act::Fall && act != Act::Stretch && self.stays();
            let left_behind = can_be_left && self.pointer.distance(self.at) > 260.0 && self.pace < 200.0;
            let stirred = self.custom().is_some_and(|a| !self.rests_as(a.on));
            if done
                && !left_behind
                && !stirred
                && let Act::Custom(i) = act
                && let Some(next) = self.next_action(i)
            {
                self.begin(Act::Custom(next));
            } else if done || left_behind || stirred {
                self.end_act();
            } else {
                self.act = Some((act, t));
            }
        }
        if self.custom().is_none() {
            // Whatever was cut short comes down the nearest way.
            for turned in [&mut self.flip, &mut self.barrel] {
                *turned = ease(wrap(*turned), 0.0, 14.0, dt);
                if turned.abs() < 0.004 {
                    *turned = 0.0;
                }
            }
        }
        self.hearts = if hearts > 0.0 { hearts } else { ease(self.hearts, 0.0, 14.0, dt) };
        self.stars = if stars > 0.0 { stars } else { ease(self.stars, 0.0, 14.0, dt) };
        self.tap = tap;
        self.impact = if impact > 0.0 { impact } else { ease(self.impact, 0.0, 18.0, dt) };
        self.purr = if purr > 0.0 { purr } else { ease(self.purr, 0.0, 14.0, dt) };
        self.fall = fall;
        self.dizzy = dizzy;

        self.play_tricks();
        // Occasional relaxing bow stretch while sitting.
        if self.manner.idle.stretch
            && self.resting()
            && self.sit > 0.9
            && self.lie < 0.1
            && self.fall == 0.0
            && self.meow.is_none()
            && self.act.is_none()
            && self.clock > self.next_stretch
        {
            self.next_stretch = self.clock + 30.0 + 25.0 * f64::from(self.roll_dice());
            if !self.manner.actions.iter().any(|a| a.on == Trigger::Sitting) {
                self.begin(Act::Stretch);
                self.body.kick(|p| p.squash += 0.06);
            }
        }
    }

    /// How many strides it takes in a second.
    pub fn stride_rate(&self) -> f32 {
        let step = mix(STEP[0], STEP[1], self.run_blend);
        let lo = mix(HZ_MIN[0], HZ_MIN[1], self.run_blend);
        let hi = mix(HZ_MAX[0], HZ_MAX[1], self.run_blend);
        // Couple animation speed directly to both cat speed and pointer velocity
        // so fast sweeps & drags visibly accelerate the legs right away.
        let drive = self.speed.max(self.pace * 0.72);
        let boost = 1.0 + 0.35 * smooth(240.0, 1100.0, self.pace);
        ((drive / step) * boost).clamp(lo, hi) * self.manner.motion.stride_rate
    }

    fn roll_dice(&mut self) -> f32 {
        let mut x = self.dice;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.dice = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    fn blinking(&mut self) -> f32 {
        if !self.manner.idle.blinking {
            return self.sleep;
        }
        if self.clock > self.next_blink {
            let [lo, hi] = self.manner.idle.blink_interval;
            self.next_blink = self.clock + f64::from(lo) + f64::from(hi - lo) * f64::from(self.roll_dice());
        }
        let left = (self.next_blink - self.clock) as f32;
        let shut = if left < 0.16 { ((1.0 - left / 0.16) * PI).sin() } else { 0.0 };
        shut.max(self.sleep)
    }

    fn twitching(&mut self, dt: f32) -> [f32; 2] {
        if self.clock > self.next_twitch {
            self.next_twitch = self.clock + 2.5 + 3.5 * f64::from(self.roll_dice());
            let which = (self.roll_dice() * 2.0) as usize;
            self.twitch[which.min(1)] = 0.5 * self.manner.idle.ear_twitch;
        }
        for t in &mut self.twitch {
            *t = ease(*t, 0.0, 6.0, dt);
        }
        self.twitch
    }

    /// A cat sitting cleanly and facing the viewer (for the tray icon).
    pub fn portrait() -> Self {
        Self::facing_viewer(Arc::default())
    }

    /// A pet with `manner` sitting and facing the viewer.
    pub fn facing_viewer(manner: Arc<Manner>) -> Self {
        let mut cat = Cat::new(Vec2::ZERO);
        cat.manner = manner;
        (cat.heading, cat.way, cat.sit) = (FRAC_PI_2, FRAC_PI_2, 1.0);
        cat.at = cat.pointer - dir(FRAC_PI_2) * REACH;
        cat.pose = cat.wanted();
        cat.body.hold(cat.pose);
        cat.clock = 1.0;
        cat.next_blink = 3.0;
        cat.next_twitch = 4.0;
        cat.next_stretch = 30.0;
        cat.blink = 0.0;
        cat
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::Pet;

    const DT: f32 = 1.0 / 120.0;

    /// A cat with actions of its own.
    fn acting(actions: &str) -> Cat {
        let text = format!(
            "format = 1\nname = \"T\"\n[colors]\nfur = \"#111111\"\nline = \"#222222\"\neye = \"#333333\"\nlid = \"#444444\"\n{actions}"
        );
        let mut cat = Cat::new(Vec2::ZERO);
        cat.set_manner(Pet::from_toml("t", &text).unwrap_or_else(|e| panic!("{e}")).manner);
        cat
    }

    fn at(x: f32, y: f32) -> Input {
        Input::at(vec2(x, y))
    }

    fn run(cat: &mut Cat, input: Input, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            cat.update(DT, input);
        }
    }

    fn sweep(cat: &mut Cat, from: Vec2, to: Vec2, wait: f32) {
        for i in 1..=40 {
            cat.update(DT, Input::at(from.lerp(to, i as f32 / 40.0)));
        }
        run(cat, Input::at(to), wait);
    }

    #[test]
    fn stands_by_the_pointer_without_covering_it() {
        for i in 0..16 {
            let mut cat = Cat::new(Vec2::ZERO);
            sweep(&mut cat, Vec2::ZERO, dir(i as f32 * TAU / 16.0) * 600.0, 1.4);
            let gap = cat.target().distance(cat.at) - REACH;
            assert!(gap.abs() < 1.5, "side {i}: {gap} units from its place");
            let under = cat.at.y - cat.target().y;
            assert!(under < 1.5, "side {i}: it stands {under} units over the pointer");
            assert!(cat.facing().sin() > 0.7, "side {i}: it looks away at {}", cat.facing());
        }
    }

    #[test]
    fn chases_the_pointer_the_way_it_goes() {
        for i in 0..12 {
            let mut cat = Cat::new(Vec2::ZERO);
            let way = dir(i as f32 * TAU / 12.0);
            let mut pointer = Vec2::ZERO;
            let mut moved = 0;
            for _ in 0..960 {
                let before = cat.at;
                pointer += way * vec2(1.0, GROUND_Y) * 340.0 * DT;
                cat.update(DT, Input::at(pointer));
                if (cat.at - before).length() > 0.05 {
                    moved += 1;
                }
            }
            assert!(moved > 900, "way {i}: it only moved {moved} frames");
            let gap = (cat.target() - cat.at).length();
            assert!(gap < REACH + 45.0, "way {i}: it trails {gap} units behind");
            assert!(cat.stride.is_finite());
        }
    }

    #[test]
    fn the_feet_step_at_a_walk_and_rest_again() {
        let mut cat = Cat::new(Vec2::ZERO);
        let mut pointer = Vec2::ZERO;
        let mut lifts = 0;
        for _ in 0..900 {
            pointer.x += 60.0 * DT;
            cat.update(DT, Input::at(pointer));
            if cat.pose.paws.iter().any(|p| p.y > 2.5) {
                lifts += 1;
            }
        }
        assert!(lifts > 300, "only {lifts} frames with a foot up");
        run(&mut cat, Input::at(pointer), 1.8);
        let stand = pose::stand();
        for (paw, under) in cat.pose.paws.iter().zip(stand.paws) {
            assert!(paw.distance(under) < 3.5, "{paw} is not near {under}");
        }
    }

    #[test]
    fn accelerates_follow_and_gait_with_mouse_speed() {
        let mut slow = Cat::new(Vec2::ZERO);
        let mut fast = Cat::new(Vec2::ZERO);
        let (mut ps, mut pf) = (Vec2::ZERO, Vec2::ZERO);
        for _ in 0..120 {
            ps.x += 75.0 * DT;
            pf.x += 620.0 * DT;
            slow.update(DT, Input::at(ps));
            fast.update(DT, Input::at(pf));
        }
        assert!(fast.speed > slow.speed * 5.0, "fast={} slow={}", fast.speed, slow.speed);
        assert!(
            fast.stride_rate() > slow.stride_rate() * 1.8,
            "fast_hz={} slow_hz={}",
            fast.stride_rate(),
            slow.stride_rate()
        );
        assert!(fast.run_blend > 0.85 && slow.run_blend < 0.05);
        // Even at 620 units/s, fast follow stays close behind the cursor instead of trailing far behind.
        assert!((fast.target() - fast.at).length() < REACH + 30.0);

        // Fast drag also accelerates chase & gait cleanly.
        let mut drag = Cat::new(Vec2::ZERO);
        let mut pd = Vec2::ZERO;
        for _ in 0..120 {
            pd.x += 540.0 * DT;
            drag.update(DT, Input { buttons: [true, false, false], ..Input::at(pd) });
        }
        assert!(drag.stride_rate() > 3.5, "fast drag stride_rate={}", drag.stride_rate());
        assert!((drag.target() - drag.at).length() < REACH + 25.0);
    }

    #[test]
    fn turns_smoothly_to_follow_slow_backward_moves_without_moonwalking() {
        let mut cat = Cat::new(Vec2::ZERO);
        run(&mut cat, at(0.0, 0.0), 0.3);
        // Move slowly leftward (backward toward the cat at 45 units/s).
        let mut px = 0.0f32;
        for _ in 0..360 {
            px -= 45.0 * DT;
            cat.update(DT, at(px, 0.0));
        }
        // Cat must have turned around to face leftward (cos < -0.5) and walked forward, not backwards!
        assert!(
            cat.heading.cos() < -0.5,
            "expected cat to turn around leftward on slow backward move, heading={}",
            cat.heading
        );
        assert!(cat.vel.dot(dir(cat.heading)) > 15.0, "expected forward travel along heading");
        assert!(cat.at.y <= cat.target().y + 1.5, "cat dipped below cursor while turning");
    }

    #[test]
    fn dragging_keeps_hind_legs_walking_and_accelerates_with_speed() {
        let mut cat = Cat::new(Vec2::ZERO);
        let mut px = 0.0f32;
        let mut hind_lifts = 0;
        let mut max_hind_y = 0.0f32;
        let mut min_hind_z = f32::INFINITY;
        let mut max_hind_z = f32::NEG_INFINITY;
        for _ in 0..240 {
            px += 110.0 * DT;
            cat.update(DT, Input { buttons: [true, false, false], ..at(px, 0.0) });
            for p in &cat.pose.paws[2..4] {
                max_hind_y = max_hind_y.max(p.y);
                min_hind_z = min_hind_z.min(p.z);
                max_hind_z = max_hind_z.max(p.z);
                if p.y > 3.0 {
                    hind_lifts += 1;
                }
            }
        }
        assert!(cat.dragging && cat.stretch > 0.9, "should be in drag pose");
        assert!(hind_lifts > 40, "hind legs were frozen while dragging: lifts={hind_lifts}");
        assert!(max_hind_y > 5.0, "hind legs barely lifted while dragging: max_y={max_hind_y}");
        assert!(
            max_hind_z - min_hind_z > 14.0,
            "hind legs barely strode while dragging: span={}",
            max_hind_z - min_hind_z
        );
    }

    #[test]
    fn stands_still_when_the_hand_trembles() {
        let mut cat = Cat::new(Vec2::ZERO);
        run(&mut cat, at(0.0, 0.0), 0.5);
        for i in 0..360 {
            cat.update(DT, at((i as f32 * 0.9).sin() * 1.5, (i as f32 * 0.7).cos() * 1.5));
            assert!(cat.speed < 60.0, "it ran at {}", cat.speed);
        }
    }

    #[test]
    fn sits_lies_down_sleeps_and_wakes() {
        let mut cat = Cat::new(Vec2::ZERO);
        run(&mut cat, at(0.0, 0.0), 5.0);
        assert!(cat.sit < 0.01);
        run(&mut cat, at(0.0, 0.0), 3.0);
        assert!(cat.sit > 0.95 && cat.lie < 0.01, "{} {}", cat.sit, cat.lie);
        run(&mut cat, at(0.0, 0.0), 8.0);
        assert!(cat.lie > 0.95 && cat.sleep < 0.01);
        run(&mut cat, at(0.0, 0.0), 30.0);
        assert_eq!(cat.activity(), Activity::Asleep);

        let place = cat.at;
        run(&mut cat, at(5.0, 0.0), 0.5);
        assert_eq!(cat.at, place, "a small move does not make it stand up");
        assert!(cat.sleep < 0.05, "but it wakes");
        sweep(&mut cat, vec2(5.0, 0.0), vec2(300.0, 0.0), 1.0);
        assert!(cat.sit < 0.01 && cat.lie < 0.01);
        assert!(cat.at.x > place.x + 200.0);
    }

    #[test]
    fn a_click_winds_up_slaps_with_impact_and_returns() {
        for (button, paws) in [(0, [true, false]), (1, [false, true]), (2, [true, true])] {
            let mut cat = Cat::new(Vec2::ZERO);
            let mut input = at(0.0, 0.0);
            input.buttons[button] = true;
            cat.update(DT, input);
            cat.update(DT, at(0.0, 0.0));
            let mut most = [0.0f32; 2];
            let mut peak_y = 0.0f32;
            let mut peak_impact = 0.0f32;
            for _ in 0..95 {
                cat.update(DT, at(0.0, 0.0));
                most = [most[0].max(cat.tap[0]), most[1].max(cat.tap[1])];
                peak_y = peak_y.max(cat.pose.paws[0].y).max(cat.pose.paws[1].y);
                peak_impact = peak_impact.max(cat.impact);
            }
            assert_eq!(most.map(|m| m > 0.95), paws, "button {button}: {most:?}");
            assert!(peak_y > 20.0, "button {button}: paw barely lifted ({peak_y})");
            assert!(peak_impact > 0.6, "button {button}: missing impact burst ({peak_impact})");
            assert!(cat.tap[0] < 0.05 && cat.tap[1] < 0.05);
        }
    }

    #[test]
    fn rolls_forward_and_backward_follows_cursor_and_never_rewinds() {
        // 1. Forward scroll (+scroll) spins positively and finishes cleanly upright without rewinding.
        let mut cat = Cat::new(Vec2::ZERO);
        run(&mut cat, Input { scroll: 40.0, ..at(0.0, 0.0) }, 1.0);
        assert!(cat.ball > 0.95 && cat.rolled > TAU, "forward roll: ball={} rolled={}", cat.ball, cat.rolled);
        for _ in 0..(1.8 / DT) as usize {
            cat.update(DT, at(0.0, 0.0));
            // `pose.root_pitch` must stay near zero (no spring rewind while standing!).
            assert!(cat.pose.root_pitch.abs() < 0.05, "unexpected spring pitch rewind: {}", cat.pose.root_pitch);
            // Once uncurling begins (ball < 0.9), rolled must already be near upright (0 mod TAU).
            if cat.ball < 0.9 {
                let err = wrap(cat.rolled).abs();
                assert!(err < 0.1, "spinning while uncurling: ball={} rolled={} err={}", cat.ball, cat.rolled, err);
            }
        }
        assert_eq!((cat.ball, cat.rolled), (0.0, 0.0));

        // 2. Backward scroll (-scroll) spins negatively and finishes cleanly upright without rewinding.
        let mut back = Cat::new(Vec2::ZERO);
        run(&mut back, Input { scroll: -40.0, ..at(0.0, 0.0) }, 1.0);
        assert!(back.ball > 0.95 && back.rolled < -TAU, "backward roll: ball={} rolled={}", back.ball, back.rolled);
        for _ in 0..(1.8 / DT) as usize {
            back.update(DT, at(0.0, 0.0));
            assert!(back.pose.root_pitch.abs() < 0.05, "unexpected spring pitch rewind: {}", back.pose.root_pitch);
            if back.ball < 0.9 {
                let err = wrap(back.rolled).abs();
                assert!(err < 0.1, "spinning while uncurling: ball={} rolled={} err={}", back.ball, back.rolled, err);
            }
        }
        assert_eq!((back.ball, back.rolled), (0.0, 0.0));

        // 3. Rolling cat still follows a moving cursor cleanly!
        let mut follow = Cat::new(Vec2::ZERO);
        let mut ptr = Vec2::ZERO;
        for _ in 0..120 {
            ptr.x += 260.0 * DT;
            follow.update(DT, Input { scroll: 35.0, ..Input::at(ptr) });
        }
        assert!(follow.ball > 0.95, "should stay curled while rolling");
        assert!(follow.at.x > 160.0, "rolling cat did not follow cursor: at.x={}", follow.at.x);
        assert!((follow.target() - follow.at).length() < REACH + 40.0);
    }

    #[test]
    fn shaking_makes_it_purr_or_fall_and_it_comes_back() {
        let mut cat = Cat::new(Vec2::ZERO);
        cat.update(DT, Input { shake: Some(Shake::Gentle), ..at(0.0, 0.0) });
        run(&mut cat, at(0.0, 0.0), 1.0);
        assert!(cat.purr > 0.9 && cat.fall == 0.0);
        cat.update(DT, Input { shake: Some(Shake::Hard), ..at(0.0, 0.0) });
        run(&mut cat, at(0.0, 0.0), 1.2);
        assert!(cat.fall > 0.95 && cat.dizzy > 0.95);
        run(&mut cat, at(0.0, 0.0), 2.5);
        assert!(cat.purr < 0.01 && cat.fall == 0.0 && cat.dizzy == 0.0);
        assert!(wrap(cat.facing() - FRAC_PI_2).abs() < 0.7);
    }

    #[test]
    fn falls_and_lies_across_the_view() {
        for heading in [-2.6, -1.6, -0.4, 0.9, 3.0] {
            let mut cat = Cat::new(Vec2::ZERO);
            cat.heading = heading;
            cat.update(DT, Input { shake: Some(Shake::Hard), ..at(0.0, 0.0) });
            run(&mut cat, at(0.0, 0.0), 1.2);
            assert!(cat.facing().cos().abs() > 0.9, "{heading}");
            assert!(cat.fall > 0.9, "{heading}");
            run(&mut cat, at(0.0, 0.0), 2.0);
            assert!(cat.fall < 0.05 && cat.act.is_none(), "{heading}");
        }
    }

    #[test]
    fn sits_while_something_loads() {
        let mut cat = Cat::new(Vec2::ZERO);
        run(&mut cat, Input { loading: true, ..at(0.0, 0.0) }, 1.5);
        assert!(cat.sit > 0.95 && cat.loading > 0.95);
        run(&mut cat, at(0.0, 0.0), 1.0);
        assert!(cat.sit < 0.01 && cat.loading < 0.01);
    }

    #[test]
    fn the_frame_rate_does_not_change_where_it_ends() {
        let mut slow = Cat::new(Vec2::ZERO);
        let mut fast = Cat::new(Vec2::ZERO);
        let input = at(500.0, 200.0);
        for _ in 0..60 {
            slow.update(1.0 / 30.0, input);
        }
        for _ in 0..320 {
            fast.update(1.0 / 160.0, input);
        }
        assert!(slow.at.distance(fast.at) < 6.0, "{} {}", slow.at, fast.at);
    }

    #[test]
    fn rescaling_keeps_the_pose_and_the_place_by_the_pointer() {
        let mut cat = Cat::new(vec2(400.0, 300.0));
        sweep(&mut cat, vec2(400.0, 300.0), vec2(600.0, 380.0), 1.0);
        let from = cat.at - cat.target();
        cat.rescale(1.5);
        assert!((cat.at - cat.target()).distance(from) < 0.01);
        assert!(to_screen(cat.target(), 0.0).distance(vec2(900.0, 570.0)) < 0.01);
    }

    #[test]
    fn runs_to_nest_sleeps_and_wakes_back_to_cursor() {
        let mut cat = Cat::new(vec2(100.0, 100.0));
        run(&mut cat, at(100.0, 100.0), 0.2);

        // Send to bottom-right cat bed at screen (800, 600).
        cat.go_to_nest(vec2(800.0, 600.0));
        assert!(cat.is_resting_in_nest());
        assert!(!cat.is_settled_in_nest());

        // Move user cursor wildly elsewhere while cat runs to bed — cat must ignore mouse & go to bed!
        for i in 0..360 {
            let mouse = vec2(50.0 + (i as f32) * 0.5, 40.0);
            cat.update(DT, Input { buttons: [true, false, false], scroll: 30.0, ..Input::at(mouse) });
        }
        assert!(cat.is_settled_in_nest(), "cat should have reached the cat bed");
        assert!(cat.screen().distance(vec2(800.0, 600.0)) < 6.0, "at {:?}", cat.screen());
        assert!(cat.sleep > 0.9, "cat should be curled asleep in the bed: sleep={}", cat.sleep);
        assert_eq!(cat.activity(), Activity::Asleep);

        // Wake from nest -> cat hops out and runs back to the user's cursor!
        cat.wake_from_nest();
        assert!(!cat.is_resting_in_nest());
        run(&mut cat, at(200.0, 180.0), 1.5);
        assert!(cat.sleep < 0.05 && cat.sit < 0.05);
        assert!(cat.screen().distance(vec2(200.0, 180.0)) < REACH + 10.0, "at {:?}", cat.screen());
    }

    #[test]
    fn keeps_time_and_breath_for_weeks() {
        let mut cat = Cat::new(Vec2::ZERO);
        let mut young = cat.clone();
        for cat in [&mut cat, &mut young] {
            run(cat, at(0.0, 0.0), 30.0);
        }
        cat.clock += 30.0 * 86400.0;
        (cat.next_blink, cat.next_twitch) = (cat.clock + 1.0, cat.clock + 1.0);
        let start = cat.clock;
        let mut blinks = 0;
        let mut most = 0.0f32;
        let mut before = cat.pose.chest.y;
        for _ in 0..(20.0 / DT) as usize {
            let was = cat.blink;
            cat.update(DT, at(0.0, 0.0));
            blinks += usize::from(was < 0.5 && cat.blink >= 0.5);
            most = most.max((cat.pose.chest.y - before).abs() / DT);
            before = cat.pose.chest.y;
        }
        assert!((cat.clock - start - 20.0).abs() < 0.01, "{} seconds went by", cat.clock - start);
        assert!(blinks >= 3, "it blinked {blinks} times");
        assert!(most < 12.0, "its chest moves at {most} units a second as it falls asleep");
    }

    #[test]
    fn its_own_actions_take_the_place_of_the_built_in_ones() {
        let keys = "[[0, 0], [0.5, 20], [1, 0]]";
        let mut cat = acting(&format!(
            "[[actions]]\non = \"left_click\"\nseconds = 0.8\nsay = \"yip!\"\neffect = \"burst\"\n[actions.tracks]\njump = {keys}\n\
             [[actions]]\non = \"shake\"\nseconds = 1.0\neffect = \"hearts\"\n[actions.tracks]\nflip = [[0, 0], [1, 360]]\nmouth = [[0, 0], [0.5, 1], [1, 0]]\n"
        ));
        run(&mut cat, at(0.0, 0.0), 0.5);
        let stood = cat.pose.pelvis.y;
        cat.update(DT, Input { buttons: [true, false, false], ..at(0.0, 0.0) });
        run(&mut cat, at(0.0, 0.0), 0.4);
        assert!(cat.pose.pelvis.y > stood + 14.0, "{} from {stood}", cat.pose.pelvis.y);
        assert_eq!(cat.says().map(|(text, _)| text), Some("YIP!"));
        assert_eq!(cat.tap, [0.0; 2]);
        run(&mut cat, at(0.0, 0.0), 1.0);
        assert!(cat.act.is_none() && cat.says().is_none() && (cat.pose.pelvis.y - stood).abs() < 1.0);

        // The buttons it has nothing for still slap.
        cat.update(DT, Input { buttons: [false, true, false], ..at(0.0, 0.0) });
        run(&mut cat, at(0.0, 0.0), 0.2);
        assert!(cat.tap[1] > 0.5);
        run(&mut cat, at(0.0, 0.0), 1.0);

        cat.update(DT, Input { shake: Some(Shake::Gentle), ..at(0.0, 0.0) });
        run(&mut cat, at(0.0, 0.0), 0.5);
        assert!(cat.purr == 0.0 && cat.hearts > 0.9 && cat.mouth > 0.9, "{} {}", cat.hearts, cat.mouth);
        assert!((cat.flip - PI).abs() < 0.3, "{}", cat.flip);
        // Falling over cuts it short, and it comes down again.
        cat.update(DT, Input { shake: Some(Shake::Hard), ..at(0.0, 0.0) });
        run(&mut cat, at(0.0, 0.0), 0.6);
        assert_eq!((cat.flip, cat.mouth), (0.0, 0.0));
    }

    #[test]
    fn plays_tricks_only_while_it_rests_that_way() {
        let mut cat = acting(
            "[[actions]]\non = \"standing\"\nseconds = 1.0\nevery = [1, 1]\n[actions.tracks]\nturn = [[0, 0], [1, 360]]\n\
             [[actions]]\non = \"sleeping\"\nseconds = 2.0\nevery = [3, 3]\nsay = \"zz\"\n",
        );
        run(&mut cat, at(0.0, 0.0), 1.7);
        assert!(cat.custom().is_some_and(|a| a.on == Trigger::Standing), "it does a trick after a while");
        let way = cat.facing();
        // It drops it to follow the pointer, without snapping back.
        cat.update(DT, at(30.0, 0.0));
        cat.update(DT, at(60.0, 0.0));
        assert!(cat.act.is_none() && wrap(cat.facing() - way).abs() < 0.4, "{way} {}", cat.facing());
        cat.rest(Trigger::Sleeping);
        run(&mut cat, at(60.0, 0.0), 7.5);
        assert_eq!(cat.says().map(|(text, _)| text), Some("ZZ"));
        assert!(cat.sleep > 0.9);
    }

    #[test]
    fn a_shake_in_the_middle_of_a_meow_ends_it() {
        let mut cat = Cat::new(Vec2::ZERO);
        cat.update(DT, Input { volume: Some(Volume::key(Change::Up)), ..at(0.0, 0.0) });
        run(&mut cat, at(0.0, 0.0), 0.3);
        cat.update(DT, Input { shake: Some(Shake::Hard), ..at(0.0, 0.0) });
        run(&mut cat, at(0.0, 0.0), 4.0);
        assert!(cat.says().is_none() && cat.activity() != Activity::Moving);
    }

    #[test]
    fn hops_with_its_hind_legs_together() {
        let mut cat = acting("[habits]\ngait = \"hop\"\n");
        let mut pointer = Vec2::ZERO;
        let (mut apart, mut highest) = (0.0f32, 0.0f32);
        for _ in 0..360 {
            pointer.x += 90.0 * DT;
            cat.update(DT, Input::at(pointer));
            let [.., left, right] = cat.pose.paws;
            apart = apart.max((left.z - right.z).abs());
            highest = highest.max(cat.pose.pelvis.y);
        }
        assert!(apart < 1.0 && highest > 31.0, "{apart} {highest}");
    }

    #[test]
    fn survives_long_gaps_and_wild_input() {
        let mut cat = Cat::new(Vec2::ZERO);
        for i in 0..8000usize {
            let far = (i % 97) as f32 * 60.0;
            let input = Input {
                pointer: dir(i as f32 * 2.399) * far,
                buttons: [i % 7 == 0, i % 11 == 0, i % 13 == 0],
                scroll: if i % 400 < 60 { if i % 800 < 400 { 25.0 } else { -25.0 } } else { 0.0 },
                loading: i % 900 < 200,
                volume: (i % 333 == 0).then_some(Volume::key(Change::Up)),
                shake: [None, Some(Shake::Gentle), Some(Shake::Hard)][(i % 1000 == 0) as usize * (1 + i / 1000 % 2)],
            };
            cat.update(if i % 50 == 0 { 9.0 } else { DT }, input);
            assert!(cat.at.is_finite() && cat.facing().is_finite() && cat.at.length() < 30_000.0);
            assert!(cat.pose.paws.iter().all(|p| p.is_finite()));
        }
    }
}
