//! A pet that somebody made: a folder with a `pet.toml`, which shapes, colors
//! and animates the built-in skeleton, or with a `pet.json` and a sprite sheet
//! as Codex has them. Both are plain data, and nothing in them is run.
//!
//! `skills/cat-cursor-pet/SKILL.md` teaches an AI to write them; what changes
//! here has to change there.

use crate::cat::Cat;
use crate::figure::Figure;
use crate::pose::{self, Pose, deg};
use crate::sprite::{Atlas, Player};
use serde::{
    Deserialize, Deserializer,
    de::{self, SeqAccess, Visitor},
};
use std::{collections::BTreeMap, fmt, fs, path::Path, sync::Arc};

pub const FORMAT: u32 = 1;
/// The pets that are always there, in the format of any other.
pub const BUILT_IN: [(&str, &str); 2] =
    [("black", include_str!("../pets/black/pet.toml")), ("orange", include_str!("../pets/orange/pet.toml"))];

pub const RIG_FILE: &str = "pet.toml";
pub const SHEET_FILE: &str = "pet.json";

const MAX_TEXT: u64 = 256 * 1024;
const MAX_IMAGE: u64 = 32 * 1024 * 1024;
const MAX_PARTS: usize = 24;
const MAX_MARKS: usize = 32;
const MAX_ACTIONS: usize = 64;
const MAX_KEYS: usize = 24;
/// Colors that `parts` may have between them; the shader has room for no more.
pub const MAX_PART_COLORS: usize = 5;
/// Letters that fit in a speech bubble.
const MAX_SPEECH: usize = 8;

pub struct Pet {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub manner: Arc<Manner>,
    pub nest: Nest,
    pub look: Look,
}

pub enum Look {
    Rig(Box<Rig>),
    Sheet(Box<Atlas>),
}

/// How the skeleton is shaped and colored.
#[derive(Clone, Debug)]
pub struct Rig {
    pub colors: Colors,
    pub shape: Shape,
    pub ears: Ears,
    pub tail: Tail,
    pub eyes: Eyes,
    pub mouth: Mouth,
    pub parts: Vec<Part>,
    pub marks: Vec<Mark>,
}

/// How it carries itself and what it does.
#[derive(Clone, Debug)]
pub struct Manner {
    /// What it says when the volume changes.
    pub voice: String,
    pub habits: Habits,
    pub motion: Motion,
    pub idle: Idle,
    pub feedback: Feedback,
    pub library: Option<Arc<crate::sprite::Library>>,
    pub(crate) grip: Option<glam::Vec2>,
    pub responses: BTreeMap<Trigger, Response>,
    /// What is added to each of the built-in poses.
    poses: [Pose; PoseName::COUNT],
    pub actions: Vec<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hex(pub [f32; 3]);

impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()));
        let value = digits.and_then(|d| u32::from_str_radix(d, 16).ok());
        let value =
            value.ok_or_else(|| de::Error::custom(format!("a color looks like \"#EE8E35\", not \"{text}\"")))?;
        Ok(Hex([16, 8, 0].map(|shift| (value >> shift & 0xFF) as f32 / 255.0)))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: u32,
    name: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default = "meow")]
    voice: String,
    colors: Colors,
    #[serde(default)]
    shape: Shape,
    #[serde(default)]
    ears: Ears,
    #[serde(default)]
    tail: Tail,
    #[serde(default)]
    eyes: Eyes,
    #[serde(default)]
    mouth: Mouth,
    #[serde(default)]
    habits: Habits,
    #[serde(default)]
    feedback: Feedback,
    #[serde(default)]
    motion: Motion,
    #[serde(default)]
    idle: Idle,
    #[serde(default)]
    responses: BTreeMap<Trigger, Response>,
    #[serde(default)]
    nest: Nest,
    #[serde(default)]
    poses: BTreeMap<PoseName, BTreeMap<Channel, f32>>,
    #[serde(default)]
    parts: Vec<Part>,
    #[serde(default)]
    marks: Vec<Mark>,
    #[serde(default)]
    actions: Vec<ActionFile>,
}

fn meow() -> String {
    "MEOW!".into()
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    pub fur: Hex,
    /// The creases where one part lies over another.
    pub line: Hex,
    pub eye: Hex,
    /// The line that a shut eye is.
    pub lid: Hex,
    #[serde(default = "red")]
    pub mouth: Hex,
    /// Without one the eyes are hollow rings.
    pub pupil: Option<Hex>,
    /// Without one there are no tabby stripes.
    pub stripe: Option<Hex>,
    pub ear_inner: Option<Hex>,
    pub head: Option<Hex>,
    pub ears: Option<Hex>,
    pub body: Option<Hex>,
    pub front_legs: Option<Hex>,
    pub back_legs: Option<Hex>,
    pub paws: Option<Hex>,
    pub tail: Option<Hex>,
    pub tail_tip: Option<Hex>,
}

fn red() -> Hex {
    Hex([0.42, 0.078, 0.125])
}

/// How large each part is, next to the built-in cat's.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shape {
    pub head_width: f32,
    pub head_height: f32,
    pub head_depth: f32,
    pub hips: f32,
    pub belly: f32,
    pub chest: f32,
    pub leg_length: f32,
    pub leg_width: f32,
}

impl Default for Shape {
    fn default() -> Self {
        Shape {
            head_width: 1.0,
            head_height: 1.0,
            head_depth: 1.0,
            hips: 1.0,
            belly: 1.0,
            chest: 1.0,
            leg_length: 1.0,
            leg_width: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EarShape {
    #[default]
    Pointed,
    Round,
    Floppy,
    Long,
    None,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ears {
    pub shape: EarShape,
    pub length: f32,
    pub width: f32,
}

impl Default for Ears {
    fn default() -> Self {
        Ears { shape: EarShape::Pointed, length: 1.0, width: 1.0 }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tail {
    pub length: f32,
    /// At its root, in its middle and at its tip.
    pub radius: Option<[f32; 3]>,
}

impl Default for Tail {
    fn default() -> Self {
        Tail { length: 1.0, radius: None }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Eyes {
    pub size: f32,
    pub spread: f32,
    /// Degrees further up the face.
    pub up: f32,
}

impl Default for Eyes {
    fn default() -> Self {
        Eyes { size: 1.0, spread: 1.0, up: 0.0 }
    }
}

/// Where the mouth opens: a muzzle in `parts` would cover it otherwise.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mouth {
    pub size: f32,
    pub forward: f32,
    pub up: f32,
}

impl Default for Mouth {
    fn default() -> Self {
        Mouth { size: 1.0, forward: 0.0, up: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gait {
    #[default]
    Step,
    Hop,
    Float,
    Glide,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Habits {
    /// Seconds without the mouse moving.
    pub sit_after: f32,
    pub lie_after: f32,
    pub sleep_after: f32,
    pub gait: Gait,
}

impl Default for Habits {
    fn default() -> Self {
        Habits { sit_after: 6.0, lie_after: 13.0, sleep_after: 40.0, gait: Gait::Step }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NestStyle {
    #[default]
    Cushion,
    Box,
    Basket,
    Grass,
    Cloud,
    Pad,
}

impl NestStyle {
    pub const ALL: [NestStyle; 6] =
        [NestStyle::Cushion, NestStyle::Box, NestStyle::Basket, NestStyle::Grass, NestStyle::Cloud, NestStyle::Pad];

    pub fn name(self) -> &'static str {
        match self {
            NestStyle::Cushion => "cushion",
            NestStyle::Box => "box",
            NestStyle::Basket => "basket",
            NestStyle::Grass => "grass",
            NestStyle::Cloud => "cloud",
            NestStyle::Pad => "pad",
        }
    }

    /// Default `(outer, inner, accent)` RGB palette and default front badge for this style.
    pub fn defaults(self) -> ([f32; 3], [f32; 3], [f32; 3], NestBadge) {
        match self {
            NestStyle::Cushion => ([0.937, 0.890, 0.816], [0.537, 0.659, 0.608], [0.714, 0.525, 0.361], NestBadge::Paw),
            NestStyle::Box => ([0.824, 0.667, 0.478], [0.953, 0.906, 0.824], [0.647, 0.467, 0.294], NestBadge::Paw),
            NestStyle::Basket => ([0.788, 0.604, 0.388], [0.925, 0.875, 0.784], [0.557, 0.369, 0.196], NestBadge::Bone),
            NestStyle::Grass => {
                ([0.475, 0.710, 0.380], [0.710, 0.855, 0.545], [0.957, 0.592, 0.663], NestBadge::Flower)
            }
            NestStyle::Cloud => ([0.941, 0.961, 0.988], [0.812, 0.890, 0.969], [0.945, 0.761, 0.349], NestBadge::Star),
            NestStyle::Pad => ([0.345, 0.384, 0.451], [0.220, 0.251, 0.306], [0.306, 0.816, 0.898], NestBadge::Bolt),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NestBadge {
    Paw,
    Star,
    Heart,
    Flower,
    Bone,
    Bolt,
    None,
}

impl NestBadge {
    pub const ALL: [NestBadge; 7] = [
        NestBadge::Paw,
        NestBadge::Star,
        NestBadge::Heart,
        NestBadge::Flower,
        NestBadge::Bone,
        NestBadge::Bolt,
        NestBadge::None,
    ];

    pub fn name(self) -> &'static str {
        match self {
            NestBadge::Paw => "paw",
            NestBadge::Star => "star",
            NestBadge::Heart => "heart",
            NestBadge::Flower => "flower",
            NestBadge::Bone => "bone",
            NestBadge::Bolt => "bolt",
            NestBadge::None => "none",
        }
    }
}

/// The corner bed the pet runs to and sleeps in.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Nest {
    pub style: NestStyle,
    pub outer: Option<Hex>,
    pub inner: Option<Hex>,
    pub accent: Option<Hex>,
    pub badge: Option<NestBadge>,
    pub scale: f32,
}

impl Default for Nest {
    fn default() -> Self {
        Nest { style: NestStyle::Cushion, outer: None, inner: None, accent: None, badge: None, scale: 1.0 }
    }
}

impl Nest {
    pub fn palette(&self) -> ([f32; 3], [f32; 3], [f32; 3], NestBadge) {
        let (outer, inner, accent, badge) = self.style.defaults();
        (
            self.outer.map_or(outer, |c| c.0),
            self.inner.map_or(inner, |c| c.0),
            self.accent.map_or(accent, |c| c.0),
            self.badge.unwrap_or(badge),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bone {
    Head,
    Chest,
    Hips,
    Tail,
    FrontLeft,
    FrontRight,
    BackLeft,
    BackRight,
    EarLeft,
    EarRight,
}

/// A solid the pet has on top of the built-in ones: a muzzle, a hat, a horn.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub id: Option<String>,
    pub tint_to: Option<Hex>,
    #[serde(default)]
    pub foreground: bool,
    pub on: Bone,
    pub from: [f32; 3],
    pub to: Option<[f32; 3]>,
    pub radius: f32,
    pub radius_to: Option<f32>,
    pub color: Option<Hex>,
    #[serde(default)]
    pub mirror: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Head,
    Body,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkShape {
    Oval,
    Stripe,
}

/// Something painted on the fur.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub on: Surface,
    pub shape: MarkShape,
    /// On the head: degrees to its left, degrees up. On the body: from the
    /// hips at 0 to the chest at 1, and degrees from the spine to the left.
    pub at: [f32; 2],
    /// Where a stripe ends.
    pub to: Option<[f32; 2]>,
    /// The half-axes of an oval.
    pub size: Option<[f32; 2]>,
    /// Half of how wide a stripe is in its middle.
    pub width: Option<f32>,
    pub color: Hex,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default)]
    pub mirror: bool,
}

fn one() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoseName {
    Stand,
    Sit,
    Lie,
    Sleep,
    Stretch,
    Ball,
    Fallen,
}

impl PoseName {
    const COUNT: usize = 7;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Response {
    Inherit,
    Replace,
    Overlay,
    Disable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    LeftClick,
    RightClick,
    MiddleClick,
    Shake,
    HardShake,
    Volume,
    /// Now and then, for as long as it rests like this.
    Standing,
    Sitting,
    Lying,
    Sleeping,
    /// Over and over, once for every stride.
    Walk,
    Run,
    DoubleClick,
    MultiClick,
    LongPress,
    Release,
    DragStart,
    Drag,
    DragEnd,
    ScrollUp,
    ScrollDown,
    ScrollEnd,
    MoveStart,
    MoveStop,
    SharpTurn,
    SuddenStop,
    SitDown,
    LieDown,
    FallAsleep,
    Wake,
    NestStart,
    NestArrive,
    InNest,
    NestLeave,
    LoadingStart,
    Loading,
    LoadingEnd,
    VolumeUp,
    VolumeDown,
    Mute,
    Unmute,
}

impl Trigger {
    pub const ALL: [Trigger; 41] = [
        Trigger::LeftClick,
        Trigger::RightClick,
        Trigger::MiddleClick,
        Trigger::Shake,
        Trigger::HardShake,
        Trigger::Volume,
        Trigger::Standing,
        Trigger::Sitting,
        Trigger::Lying,
        Trigger::Sleeping,
        Trigger::Walk,
        Trigger::Run,
        Trigger::DoubleClick,
        Trigger::MultiClick,
        Trigger::LongPress,
        Trigger::Release,
        Trigger::DragStart,
        Trigger::Drag,
        Trigger::DragEnd,
        Trigger::ScrollUp,
        Trigger::ScrollDown,
        Trigger::ScrollEnd,
        Trigger::MoveStart,
        Trigger::MoveStop,
        Trigger::SharpTurn,
        Trigger::SuddenStop,
        Trigger::SitDown,
        Trigger::LieDown,
        Trigger::FallAsleep,
        Trigger::Wake,
        Trigger::NestStart,
        Trigger::NestArrive,
        Trigger::InNest,
        Trigger::NestLeave,
        Trigger::LoadingStart,
        Trigger::Loading,
        Trigger::LoadingEnd,
        Trigger::VolumeUp,
        Trigger::VolumeDown,
        Trigger::Mute,
        Trigger::Unmute,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Trigger::LeftClick => "left_click",
            Trigger::RightClick => "right_click",
            Trigger::MiddleClick => "middle_click",
            Trigger::Shake => "shake",
            Trigger::HardShake => "hard_shake",
            Trigger::Volume => "volume",
            Trigger::Standing => "standing",
            Trigger::Sitting => "sitting",
            Trigger::Lying => "lying",
            Trigger::Sleeping => "sleeping",
            Trigger::Walk => "walk",
            Trigger::Run => "run",
            Trigger::DoubleClick => "double_click",
            Trigger::MultiClick => "multi_click",
            Trigger::LongPress => "long_press",
            Trigger::Release => "release",
            Trigger::DragStart => "drag_start",
            Trigger::Drag => "drag",
            Trigger::DragEnd => "drag_end",
            Trigger::ScrollUp => "scroll_up",
            Trigger::ScrollDown => "scroll_down",
            Trigger::ScrollEnd => "scroll_end",
            Trigger::MoveStart => "move_start",
            Trigger::MoveStop => "move_stop",
            Trigger::SharpTurn => "sharp_turn",
            Trigger::SuddenStop => "sudden_stop",
            Trigger::SitDown => "sit_down",
            Trigger::LieDown => "lie_down",
            Trigger::FallAsleep => "fall_asleep",
            Trigger::Wake => "wake",
            Trigger::NestStart => "nest_start",
            Trigger::NestArrive => "nest_arrive",
            Trigger::InNest => "in_nest",
            Trigger::NestLeave => "nest_leave",
            Trigger::LoadingStart => "loading_start",
            Trigger::Loading => "loading",
            Trigger::LoadingEnd => "loading_end",
            Trigger::VolumeUp => "volume_up",
            Trigger::VolumeDown => "volume_down",
            Trigger::Mute => "mute",
            Trigger::Unmute => "unmute",
        }
    }

    pub fn loops(self) -> bool {
        matches!(self, Trigger::Walk | Trigger::Run)
    }

    pub fn rests(self) -> bool {
        matches!(self, Trigger::Standing | Trigger::Sitting | Trigger::Lying | Trigger::Sleeping)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Spark,
    Ripple,
    Notes,
    Leaves,
    Hearts,
    Stars,
    /// Lines around the pointer, at the first `"hit"`.
    Burst,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionFile {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    weight: Option<f32>,
    #[serde(default)]
    cooldown: f32,
    #[serde(default)]
    priority: i16,
    #[serde(default)]
    avoid_repeat: bool,
    interruptible: Option<bool>,
    hold: Option<[f32; 2]>,
    when: Option<Condition>,
    then: Option<String>,

    on: Trigger,
    seconds: Option<f32>,
    every: Option<[f32; 2]>,
    #[serde(default)]
    say: String,
    effect: Option<Effect>,
    #[serde(default)]
    tracks: BTreeMap<Channel, Vec<Key>>,
    #[serde(default)]
    parts: BTreeMap<String, BTreeMap<PartChannel, Vec<Key>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cue {
    Meow,
    Mew,
    Pat,
    Brush,
    Fall,
    Purr,
    Sleep,
    Off,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prop {
    #[default]
    Yarn,
    Bone,
    Letter,
    Orb,
    Book,
    Off,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Feedback {
    pub prop: Prop,
    pub hearts: bool,
    pub stars: bool,
    pub impact: bool,
    pub sleep: bool,
    pub purr: bool,
    pub bubble: bool,
    pub volume_badge: bool,
    pub trail: bool,
    pub accent: Hex,
    pub sounds: BTreeMap<Cue, Cue>,
    pub effects: BTreeMap<Trigger, Effect>,
    pub event_sounds: BTreeMap<Trigger, Cue>,
    pub silent: bool,
}
impl Default for Feedback {
    fn default() -> Self {
        Self {
            prop: Prop::Yarn,
            hearts: true,
            stars: true,
            impact: true,
            sleep: true,
            purr: true,
            bubble: true,
            volume_badge: true,
            trail: false,
            accent: Hex([0.15, 0.75, 0.83]),
            sounds: Default::default(),
            effects: Default::default(),
            event_sounds: Default::default(),
            silent: false,
        }
    }
}
/// A moment and the value at it, and whether it gets there with a blow.
struct Key(f32, f32, bool);

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Keys;
        impl<'de> Visitor<'de> for Keys {
            type Value = Key;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("[time, value] or [time, value, \"hit\"]")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Key, A::Error> {
                let short = |n| de::Error::invalid_length(n, &self);
                let time = seq.next_element()?.ok_or_else(|| short(0))?;
                let value = seq.next_element()?.ok_or_else(|| short(1))?;
                let hit = match seq.next_element::<String>()?.as_deref() {
                    None => false,
                    Some("hit") => true,
                    Some(other) => return Err(de::Error::invalid_value(de::Unexpected::Str(other), &self)),
                };
                if seq.next_element::<de::IgnoredAny>()?.is_some() {
                    return Err(short(4));
                }
                Ok(Key(time, value, hit))
            }
        }
        from.deserialize_seq(Keys)
    }
}

/// Lists every channel once: its name in the file, the most it may be moved
/// either way, and the joints that moves. The first ones are not joints;
/// `cat.rs` applies them itself.
macro_rules! channels {
    ($($variant:ident $name:literal $most:literal |$pose:pat_param, $by:pat_param| $add:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
        pub enum Channel {
            $(#[serde(rename = $name)] $variant,)*
        }

        impl Channel {
            pub const ALL: &[Channel] = &[$(Channel::$variant,)*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Channel::$variant => $name,)*
                }
            }

            fn most(self) -> f32 {
                match self {
                    $(Channel::$variant => $most,)*
                }
            }

            /// Distances are in units and angles in degrees.
            pub fn add(self, pose: &mut Pose, by: f32) {
                match self {
                    $(Channel::$variant => {
                        let ($pose, $by) = (pose, by);
                        $add
                    })*
                }
            }
        }
    };
}

channels! {
    Turn "turn" 1080.0 |_, _| {};
    Flip "flip" 1080.0 |_, _| {};
    Roll "roll" 1080.0 |_, _| {};
    Mouth "mouth" 1.0 |_, _| {};
    ReachLeft "reach_left" 1.0 |_, _| {};
    ReachRight "reach_right" 1.0 |_, _| {};
    Jump "jump" 45.0 |p, v| {
        p.pelvis.y += v;
        p.chest.y += v;
        p.head.y += v;
        for paw in &mut p.paws {
            paw.y += v;
        }
        p.shadow_scale -= v.max(0.0) * 0.008;
        p.shadow_alpha -= v.max(0.0) * 0.012;
    };
    Squash "squash" 0.25 |p, v| p.squash += v;
    HipsX "hips_x" 25.0 |p, v| p.pelvis.x += v;
    HipsY "hips_y" 25.0 |p, v| p.pelvis.y += v;
    HipsZ "hips_z" 25.0 |p, v| p.pelvis.z += v;
    HipsRoll "hips_roll" 60.0 |p, v| p.pelvis_roll += deg(v);
    ChestX "chest_x" 25.0 |p, v| p.chest.x += v;
    ChestY "chest_y" 25.0 |p, v| p.chest.y += v;
    ChestZ "chest_z" 25.0 |p, v| p.chest.z += v;
    ChestRoll "chest_roll" 60.0 |p, v| p.chest_roll += deg(v);
    HeadX "head_x" 25.0 |p, v| p.head.x += v;
    HeadY "head_y" 25.0 |p, v| p.head.y += v;
    HeadZ "head_z" 25.0 |p, v| p.head.z += v;
    HeadYaw "head_yaw" 120.0 |p, v| p.head_yaw += deg(v);
    HeadPitch "head_pitch" 60.0 |p, v| p.head_pitch += deg(v);
    HeadRoll "head_roll" 60.0 |p, v| p.head_roll += deg(v);
    EarBack "ear_back" 100.0 |p, v| p.ear_pitch = p.ear_pitch.map(|e| e + deg(v));
    EarBackLeft "ear_back_left" 100.0 |p, v| p.ear_pitch[0] += deg(v);
    EarBackRight "ear_back_right" 100.0 |p, v| p.ear_pitch[1] += deg(v);
    EarOut "ear_out" 100.0 |p, v| p.ear_splay = p.ear_splay.map(|e| e + deg(v));
    EarOutLeft "ear_out_left" 100.0 |p, v| p.ear_splay[0] += deg(v);
    EarOutRight "ear_out_right" 100.0 |p, v| p.ear_splay[1] += deg(v);
    FrontLeftX "front_left_x" 40.0 |p, v| p.paws[0].x += v;
    FrontLeftY "front_left_y" 60.0 |p, v| p.paws[0].y += v;
    FrontLeftZ "front_left_z" 40.0 |p, v| p.paws[0].z += v;
    FrontRightX "front_right_x" 40.0 |p, v| p.paws[1].x += v;
    FrontRightY "front_right_y" 60.0 |p, v| p.paws[1].y += v;
    FrontRightZ "front_right_z" 40.0 |p, v| p.paws[1].z += v;
    BackLeftX "back_left_x" 40.0 |p, v| p.paws[2].x += v;
    BackLeftY "back_left_y" 60.0 |p, v| p.paws[2].y += v;
    BackLeftZ "back_left_z" 40.0 |p, v| p.paws[2].z += v;
    BackRightX "back_right_x" 40.0 |p, v| p.paws[3].x += v;
    BackRightY "back_right_y" 60.0 |p, v| p.paws[3].y += v;
    BackRightZ "back_right_z" 40.0 |p, v| p.paws[3].z += v;
    TailLift "tail_lift" 120.0 |p, v| p.tail_lift += deg(v);
    TailCurlUp "tail_curl_up" 270.0 |p, v| p.tail_curl_up += deg(v);
    TailSide "tail_side" 120.0 |p, v| p.tail_side += deg(v);
    TailCurlSide "tail_curl_side" 180.0 |p, v| p.tail_curl_side += deg(v);
    TailWave "tail_wave" 1.0 |p, v| p.tail_wave += v;
    LookX "look_x" 1.0 |p, v| p.look.x += v;
    LookY "look_y" 1.0 |p, v| p.look.y += v;
    EyeOpen "eye_open" 1.0 |p, v| p.eye_open += v;
    EyeLeft "eye_open_left" 1.0 |p,v| p.eye_delta[0]+=v;
    EyeRight "eye_open_right" 1.0 |p,v| p.eye_delta[1]+=v;
    EyeHappy "eye_happy" 1.0 |p, v| p.eye_happy += v;
}

impl Channel {
    /// Whether it goes all the way around, so that it may end on any full turn.
    fn is_turn(self) -> bool {
        matches!(self, Channel::Turn | Channel::Flip | Channel::Roll)
    }

    fn is_joint(self) -> bool {
        !self.is_turn() && !matches!(self, Channel::Mouth | Channel::ReachLeft | Channel::ReachRight)
    }
}

/// The keys of one channel: a time from 0 to 1, a value, and whether the
/// value is slammed into.
type Keys = Vec<(f32, f32, bool)>;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PartChannel {
    X,
    Y,
    Z,
    RotateX,
    RotateY,
    RotateZ,
    Scale,
    Opacity,
    Tint,
}

/// Something it does in answer to a trigger, instead of what it would do.
#[derive(Clone, Debug)]
pub struct Action {
    pub id: Option<String>,
    pub weight: f32,
    pub cooldown: f32,
    pub priority: i16,
    pub avoid_repeat: bool,
    pub interruptible: Option<bool>,
    pub hold: Option<[f32; 2]>,
    pub when: Option<Condition>,
    pub then: Option<String>,
    pub continuation: bool,
    pub on: Trigger,
    pub seconds: f32,
    pub every: [f32; 2],
    pub say: String,
    pub effect: Option<Effect>,
    tracks: Vec<(Channel, Keys)>,
    pub(crate) parts: Vec<(String, PartChannel, Keys)>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub posture: Option<Posture>,
    pub recent_count_min: Option<usize>,
    pub within: Option<f32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Posture {
    Stand,
    Sit,
    Lie,
    Sleep,
    Moving,
    Nest,
}
impl Action {
    pub fn phase(&self, u: f32) -> f32 {
        if let Some([a, b]) = self.hold {
            if u < a {
                0.5 * u / a
            } else if u <= b {
                0.5
            } else {
                0.5 + 0.5 * (u - b) / (1. - b)
            }
        } else {
            u
        }
    }
    pub fn moves(&self, channel: Channel) -> bool {
        self.tracks.iter().any(|(c, _)| *c == channel)
    }

    /// How far `channel` is moved at `u`, from 0 at the start to 1 at the end.
    pub fn value(&self, channel: Channel, u: f32) -> f32 {
        self.tracks.iter().find(|(c, _)| *c == channel).map_or(0.0, |(_, keys)| pose::hermite(keys, self.phase(u)))
    }

    pub fn add_to(&self, pose: &mut Pose, u: f32, weight: f32) {
        for (channel, keys) in &self.tracks {
            channel.add(pose, pose::hermite(keys, self.phase(u)) * weight);
        }
    }

    /// When its first blow lands.
    pub fn hit(&self) -> f32 {
        let hits = self
            .tracks
            .iter()
            .flat_map(|(_, keys)| keys)
            .chain(self.parts.iter().flat_map(|(_, _, keys)| keys))
            .filter(|k| k.2)
            .map(|k| k.0);
        let hit = hits.reduce(f32::min).unwrap_or(0.4);
        if let Some([a, b]) = self.hold {
            if hit <= 0.5 { hit * 2. * a } else { b + (hit - 0.5) * 2. * (1. - b) }
        } else {
            hit
        }
    }
}

impl Default for Manner {
    fn default() -> Self {
        Manner {
            voice: meow(),
            habits: Habits::default(),
            motion: Motion::default(),
            idle: Idle::default(),
            feedback: Feedback::default(),
            library: None,
            grip: None,
            responses: Default::default(),
            poses: [bytemuck::Zeroable::zeroed(); PoseName::COUNT],
            actions: vec![],
        }
    }
}

impl Manner {
    pub fn response(&self, on: Trigger) -> Response {
        self.responses.get(&on).copied().unwrap_or_else(|| {
            if self.actions.iter().any(|a| a.on == on) { Response::Replace } else { Response::Inherit }
        })
    }

    pub fn warnings(&self) -> Vec<String> {
        let h = &self.habits;
        let mut out = Vec::new();
        for (i, a) in self.actions.iter().enumerate() {
            if a.continuation {
                continue;
            }
            if a.on.loops()
                && self.actions[..i]
                    .iter()
                    .any(|b| b.on == a.on && a.tracks.iter().any(|(channel, _)| b.moves(*channel)))
            {
                out.push(format!("action {} ({}) adds to another track on the same channel", i + 1, a.on.name()));
            }
            // play_tricks waits for a 95% blend before arming a rest timer.
            let window = match a.on {
                Trigger::Standing => h.sit_after - 0.5,
                Trigger::Sitting => h.lie_after - h.sit_after - 0.6,
                Trigger::Lying => h.sleep_after - h.lie_after - 1.0,
                _ => continue,
            };
            let why = if a.every[0] >= window {
                "unreachable"
            } else if a.every[1] + a.seconds > window {
                "may not finish"
            } else {
                continue;
            };
            out.push(format!(
                "action {} ({}) {why} in normal idle, about {:.2}s available",
                i + 1,
                a.on.name(),
                window.max(0.)
            ));
        }
        out
    }

    /// The pet's own version of the built-in `pose`.
    pub fn own(&self, name: PoseName, pose: Pose) -> Pose {
        pose.plus(&self.poses[name as usize])
    }

    pub fn stand(&self) -> Pose {
        self.own(PoseName::Stand, pose::stand())
    }

    fn new(file: &File, voice: String, actions: Vec<Action>) -> Self {
        let mut manner = Manner {
            voice,
            feedback: file.feedback.clone(),
            motion: file.motion,
            idle: file.idle,
            responses: file.responses.clone(),
            habits: file.habits.clone(),
            actions,
            ..Default::default()
        };
        for (&name, changes) in &file.poses {
            for (channel, &by) in changes {
                channel.add(&mut manner.poses[name as usize], by);
            }
        }
        // The hips and shoulders are as high as the legs are long.
        let higher = (file.shape.leg_length - 1.0) * 23.5;
        for (name, hips, chest) in
            [(PoseName::Stand, 1.0, 1.0), (PoseName::Sit, 0.0, 0.6), (PoseName::Stretch, 1.0, 0.0)]
        {
            let pose = &mut manner.poses[name as usize];
            pose.pelvis.y += higher * hips;
            pose.chest.y += higher * chest;
            pose.head.y += higher * chest;
        }
        manner
    }
}

/// Everything wrong with a file, so that it can be put right in one go.
#[derive(Default)]
struct Problems(Vec<String>);

impl Problems {
    fn add(&mut self, problem: impl Into<String>) {
        self.0.push(problem.into());
    }

    fn range(&mut self, what: impl fmt::Display, value: f32, from: f32, to: f32) {
        if !(from..=to).contains(&value) {
            self.add(format!("{what} is {value}, but it goes from {from} to {to}"));
        }
    }

    /// Returns `text` in the letters the bubble can write.
    fn speech(&mut self, what: impl fmt::Display, text: &str) -> String {
        let text = text.to_uppercase();
        if text.chars().count() > MAX_SPEECH {
            self.add(format!("{what} is \"{text}\", but only {MAX_SPEECH} letters fit in the bubble"));
        }
        if let Some(c) = text.chars().find(|c| !matches!(c, 'A'..='Z' | '!' | '?' | '~' | '.' | ' ')) {
            self.add(format!("{what} has '{c}' in it, but the bubble can only write A to Z, ! ? ~ . and spaces"));
        }
        text
    }

    fn end<T>(self, value: T) -> Result<T, String> {
        if self.0.is_empty() { Ok(value) } else { Err(self.0.join("\n")) }
    }
}

fn check_look(file: &File, bad: &mut Problems) {
    let shape = &file.shape;
    for (what, value) in [
        ("shape.head_width", shape.head_width),
        ("shape.head_height", shape.head_height),
        ("shape.head_depth", shape.head_depth),
        ("shape.hips", shape.hips),
        ("shape.belly", shape.belly),
        ("shape.chest", shape.chest),
    ] {
        bad.range(what, value, 0.7, 1.35);
    }
    bad.range("shape.leg_length", shape.leg_length, 0.6, 1.25);
    bad.range("shape.leg_width", shape.leg_width, 0.6, 1.6);
    bad.range("ears.length", file.ears.length, 0.3, 2.0);
    bad.range("ears.width", file.ears.width, 0.5, 1.8);
    bad.range("tail.length", file.tail.length, 0.05, 1.5);
    for radius in file.tail.radius.into_iter().flatten() {
        bad.range("tail.radius", radius, 1.0, 10.0);
    }
    bad.range("eyes.size", file.eyes.size, 0.4, 1.6);
    bad.range("eyes.spread", file.eyes.spread, 0.5, 1.8);
    bad.range("eyes.up", file.eyes.up, -20.0, 30.0);
    bad.range("mouth.size", file.mouth.size, 0.3, 1.6);
    bad.range("mouth.forward", file.mouth.forward, -5.0, 20.0);
    bad.range("mouth.up", file.mouth.up, -10.0, 10.0);

    let count = |mirror: bool| if mirror { 2 } else { 1 };
    let mut ids = std::collections::BTreeSet::new();
    let mut colors: Vec<Hex> = vec![];
    for (i, part) in file.parts.iter().enumerate() {
        if let Some(id) = &part.id
            && (id.trim().is_empty() || !ids.insert(id))
        {
            bad.add("empty or duplicate part id");
        }
        if part.tint_to.is_some() && !part.foreground {
            bad.add("tint_to needs foreground = true");
        }
        for at in part.from.into_iter().chain(part.to.into_iter().flatten()) {
            bad.range(format_args!("a coordinate of parts[{i}]"), at, -45.0, 45.0);
        }
        for radius in [Some(part.radius), part.radius_to].into_iter().flatten() {
            bad.range(format_args!("a radius of parts[{i}]"), radius, 0.4, 16.0);
        }
        if let Some(color) = part.color.filter(|c| !colors.contains(c)) {
            colors.push(color);
        }
    }
    if colors.len() > MAX_PART_COLORS {
        bad.add(format!("parts have {} different colors, but only {MAX_PART_COLORS} fit", colors.len()));
    }
    let parts: usize = file.parts.iter().map(|p| count(p.mirror)).sum();
    if parts > MAX_PARTS {
        bad.add(format!("there are {parts} parts, counting mirrored ones twice, but only {MAX_PARTS} fit"));
    }

    for (i, mark) in file.marks.iter().enumerate() {
        for at in [Some(mark.at), mark.to].into_iter().flatten() {
            let (first, second) = match mark.on {
                Surface::Head => ((-180.0, 180.0), (-90.0, 90.0)),
                Surface::Body => ((-0.5, 1.5), (-180.0, 180.0)),
            };
            bad.range(format_args!("the first place of marks[{i}]"), at[0], first.0, first.1);
            bad.range(format_args!("the second place of marks[{i}]"), at[1], second.0, second.1);
        }
        bad.range(format_args!("marks[{i}].opacity"), mark.opacity, 0.0, 1.0);
        match (mark.shape, mark.size, mark.to, mark.width) {
            (MarkShape::Oval, Some(size), None, None) => {
                for half in size {
                    bad.range(format_args!("marks[{i}].size"), half, 0.3, 20.0);
                }
            }
            (MarkShape::Stripe, None, Some(_), Some(width)) => {
                bad.range(format_args!("marks[{i}].width"), width, 0.3, 8.0);
            }
            (MarkShape::Oval, ..) => bad.add(format!("marks[{i}] is an oval, which has at and size only")),
            (MarkShape::Stripe, ..) => bad.add(format!("marks[{i}] is a stripe, which has at, to and width only")),
        }
    }
    let marks: usize = file.marks.iter().map(|m| count(m.mirror)).sum();
    if marks > MAX_MARKS {
        bad.add(format!("there are {marks} marks, counting mirrored ones twice, but only {MAX_MARKS} fit"));
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Motion {
    pub inertia: f32,
    pub bounce: f32,
    pub turn_speed: f32,
    pub follow_distance: f32,
    pub reaction_speed: f32,
    pub stride_rate: f32,
}
impl Default for Motion {
    fn default() -> Self {
        Self { inertia: 1., bounce: 1., turn_speed: 1., follow_distance: 36., reaction_speed: 1., stride_rate: 1. }
    }
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Idle {
    pub breathing: f32,
    pub breath_rate: f32,
    pub blinking: bool,
    pub stretch: bool,
    pub ear_twitch: f32,
    pub tail_sway: f32,
    pub sway: f32,
    pub look_at_cursor: bool,
    pub blink_interval: [f32; 2],
}
impl Default for Idle {
    fn default() -> Self {
        Self {
            breathing: 1.,
            breath_rate: 1.,
            blinking: true,
            stretch: true,
            ear_twitch: 1.,
            tail_sway: 1.,
            sway: 1.,
            look_at_cursor: true,
            blink_interval: [1.8, 4.5],
        }
    }
}
fn check_motion(m: Motion, i: Idle, bad: &mut Problems) {
    for (key, value) in [
        ("motion.inertia", m.inertia),
        ("motion.bounce", m.bounce),
        ("idle.breathing", i.breathing),
        ("idle.ear_twitch", i.ear_twitch),
        ("idle.sway", i.sway),
        ("idle.tail_sway", i.tail_sway),
    ] {
        bad.range(key, value, 0., 2.);
    }
    for (key, value) in [
        ("motion.turn_speed", m.turn_speed),
        ("motion.stride_rate", m.stride_rate),
        ("motion.reaction_speed", m.reaction_speed),
        ("idle.breath_rate", i.breath_rate),
    ] {
        bad.range(key, value, 0.5, 1.5);
    }
    bad.range("motion.follow_distance", m.follow_distance, 24., 64.);
    bad.range("idle.blink_interval", i.blink_interval[0], 0.3, 300.);
    bad.range("idle.blink_interval", i.blink_interval[1], i.blink_interval[0], 300.);
}
fn check_manner(file: &File, bad: &mut Problems) {
    check_motion(file.motion, file.idle, bad);
    for (on, mode) in &file.responses {
        if on.loops() || on.rests() {
            bad.add(format!("{} uses habits or tracks, not responses", on.name()));
        }
        if matches!(mode, Response::Replace | Response::Overlay) && !file.actions.iter().any(|a| a.on == *on) {
            bad.add(format!("{} requires an action", on.name()));
        }
    }
    check_habits(&file.habits, bad);
    check_poses(file, bad);
}
fn check_habits(habits: &Habits, bad: &mut Problems) {
    bad.range("habits.sit_after", habits.sit_after, 1.0, 3600.0);
    bad.range("habits.sleep_after", habits.sleep_after, 1.0, 7200.0);
    if !(habits.sit_after < habits.lie_after && habits.lie_after < habits.sleep_after) {
        bad.add("habits: sit_after has to be less than lie_after, and that less than sleep_after");
    }
}
fn check_poses(file: &File, bad: &mut Problems) {
    for (name, changes) in &file.poses {
        for (channel, &by) in changes {
            let what = format!("{} of poses.{name:?}", channel.name()).to_lowercase();
            if channel.is_joint() {
                bad.range(what, by, -channel.most(), channel.most());
            } else {
                bad.add(format!("{what}: this channel only works in the tracks of an action"));
            }
        }
    }
}

fn check_action(i: usize, from: ActionFile, parts: &[Part], bad: &mut Problems) -> Action {
    let what = format!("actions[{i}] (on {})", from.on.name());
    if from.on.loops() {
        if from.seconds.is_some() || !from.say.is_empty() || from.effect.is_some() {
            bad.add(format!("{what} goes along with the steps, so it cannot have seconds, say or effect"));
        }
    } else if from.seconds.is_none() {
        bad.add(format!("{what} needs seconds"));
    }
    let seconds = from.seconds.unwrap_or(1.0);
    bad.range(format_args!("{what}: seconds"), seconds, 0.2, 10.0);
    if from.every.is_some() && !from.on.rests() {
        bad.add(format!("{what} cannot have every: only standing, sitting, lying and sleeping happen now and then"));
    }
    let every = from.every.unwrap_or(if from.on == Trigger::Standing { [1.5, 4.0] } else { [12.0, 30.0] });
    bad.range(format_args!("{what}: every"), every[0], 0.5, 3600.0);
    if !every[1].is_finite() || every[1] < every[0] {
        bad.add(format!("{what}: every is [shortest, longest]"));
    }
    let weight = from.weight.unwrap_or(1.);
    bad.range(format_args!("{what}.weight"), weight, 0.001, 10000.);
    bad.range(format_args!("{what}.cooldown"), from.cooldown, 0., 3600.);
    if from.on.loops()
        && (from.weight.is_some()
            || from.cooldown != 0.
            || from.priority != 0
            || from.avoid_repeat
            || from.interruptible.is_some()
            || from.when.is_some()
            || from.then.is_some()
            || from.hold.is_some())
    {
        bad.add(format!("{what}: scheduling is not available for strides"));
    }
    if let Some([a, b]) = from.hold
        && !(a > 0. && a < b && b < 1.)
    {
        bad.add(format!("{what}: hold requires 0 < start < end < 1"));
    }
    if let Some(c) = &from.when {
        if c.within.is_some() != c.recent_count_min.is_some()
            || c.recent_count_min.is_some_and(|n| !(1..=16).contains(&n) || from.on.rests())
        {
            bad.add(format!("{what}: pair recent_count_min (1..16) with within on an event"));
        }
        if let Some(w) = c.within {
            bad.range("when.within", w, 0.01, 300.);
        }
    }
    let say = bad.speech(format_args!("{what}: say"), &from.say);
    if from.tracks.is_empty() && from.parts.is_empty() && say.is_empty() && from.effect.is_none() {
        bad.add(format!("{what} does nothing: it needs tracks, say or effect"));
    }
    for (&channel, keys) in &from.tracks {
        let what = format!("{what}: {}", channel.name());
        let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
            bad.add(format!("{what} has no keys"));
            continue;
        };
        if !(2..=MAX_KEYS).contains(&keys.len()) {
            bad.add(format!("{what} has {} keys, but it takes 2 to {MAX_KEYS}", keys.len()));
        }
        if first.0 != 0.0 || last.0 != 1.0 || !keys.is_sorted_by(|a, b| a.0 < b.0) {
            bad.add(format!("{what}: the times have to rise from exactly 0 to exactly 1"));
        }
        for key in keys {
            let least = if channel.is_joint() || channel.is_turn() { -channel.most() } else { 0.0 };
            bad.range(&what, key.1, least, channel.most());
        }
        if from.on.loops() {
            if !channel.is_joint() && channel != Channel::Mouth {
                bad.add(format!("{what} does not work while it walks or runs"));
            }
            if first.1 != last.1 {
                bad.add(format!("{what} has to end where it started, because the steps repeat"));
            }
        } else if first.1 != 0.0 || (if channel.is_turn() { last.1 % 360.0 } else { last.1 }) != 0.0 {
            let end = if channel.is_turn() { "0 or a full turn, such as 360" } else { "0" };
            bad.add(format!("{what} has to start at 0 and end at {end}, or it would jerk"));
        }
    }
    let mut part_keys = vec![];
    for (id, channels) in from.parts {
        use PartChannel::*;
        let Some(part) = parts.iter().find(|p| p.id.as_ref() == Some(&id)) else {
            bad.add(format!("{what}: unknown part {id}"));
            continue;
        };
        if channels.is_empty() {
            bad.add(format!("{id}: missing tracks"));
        }
        for (ch, keys) in channels {
            let (lo, hi) = match ch {
                X | Y | Z => (-45., 45.),
                RotateX | RotateY | RotateZ => (-1080., 1080.),
                Scale => (-1., 2.),
                Opacity | Tint => {
                    if !part.foreground || (ch == Tint && part.tint_to.is_none()) {
                        bad.add(format!("{id}: opacity/tint require foreground and tint needs tint_to"));
                    }
                    if ch == Opacity { (-1., 0.) } else { (0., 1.) }
                }
            };
            if !(2..=MAX_KEYS).contains(&keys.len())
                || keys[0].0 != 0.
                || keys.last().unwrap().0 != 1.
                || !keys.is_sorted_by(|a, b| a.0 < b.0)
                || keys.iter().any(|k| !(lo..=hi).contains(&k.1))
                || keys[0].1 != keys.last().unwrap().1
                || (!from.on.loops() && keys[0].1 != 0.)
            {
                bad.add(format!("{what}: invalid {id}.{ch:?} range, keys or endpoints"));
            }
            part_keys.push((id.clone(), ch, keys.into_iter().map(|k| (k.0, k.1, k.2)).collect()));
        }
    }
    let tracks = from.tracks.into_iter().map(|(c, keys)| (c, keys.iter().map(|k| (k.0, k.1, k.2)).collect()));
    Action {
        parts: part_keys,
        id: from.id,
        weight,
        cooldown: from.cooldown,
        priority: from.priority,
        avoid_repeat: from.avoid_repeat,
        interruptible: from.interruptible,
        when: from.when,
        hold: from.hold,
        then: from.then,
        continuation: false,
        on: from.on,
        seconds,
        every,
        say,
        effect: from.effect,
        tracks: tracks.collect(),
    }
}

/// What Codex writes, and what this app can be told besides.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SheetFile {
    cat_cursor: Option<crate::sprite::Library>,
    display_name: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    spritesheet_path: String,
    #[serde(default = "one")]
    scale: f32,
    #[serde(default = "hey")]
    voice: String,
    #[serde(default)]
    nest: Nest,
}

fn hey() -> String {
    "HEY!".into()
}

fn check_name(name: &str, bad: &mut Problems) {
    if name.trim().is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
        bad.add("the name has to be 1 to 24 letters long");
    }
}

fn check_nest(nest: &Nest, bad: &mut Problems) {
    bad.range("nest.scale", nest.scale, 0.8, 1.15);
}

impl SheetFile {
    fn parse(text: &str) -> Result<Self, String> {
        let mut file: Self = serde_json::from_str(text).map_err(|e| format!("{SHEET_FILE}: {e}"))?;
        let mut bad = Problems::default();
        check_name(&file.display_name, &mut bad);
        bad.range("scale", file.scale, 0.5, 1.4);
        check_nest(&file.nest, &mut bad);
        if let Some(lib) = &file.cat_cursor {
            lib.validate()?;
            check_motion(lib.motion, Idle::default(), &mut bad);
            check_habits(&lib.habits, &mut bad);
        }
        file.voice = bad.speech("voice", &file.voice);
        // A pet has no business outside its folder.
        let path = Path::new(&file.spritesheet_path);
        if path.components().count() != 1 || path.file_name().is_none() {
            bad.add("spritesheetPath has to be a file in the same folder");
        }
        bad.end(file)
    }
}

fn read(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    let name = path.file_name().unwrap_or_default().display();
    let size = fs::metadata(path).map_err(|e| format!("{name}: {e}"))?.len();
    if size > most {
        return Err(format!("{name} is {} KB, but at most {} KB will do", size / 1024, most / 1024));
    }
    fs::read(path).map_err(|e| format!("{name}: {e}"))
}

fn read_text(path: &Path) -> Result<String, String> {
    String::from_utf8(read(path, MAX_TEXT)?).map_err(|_| format!("{} is not UTF-8 text", path.display()))
}

/// Checks whether `id` is a valid custom pet identifier (excluding built-in names).
pub fn validate_id(id: &str) -> Result<String, String> {
    // The settings keep it on a line of its own, without the space around it.
    let plain = id.trim() == id && !id.starts_with('.') && !id.chars().any(char::is_control);
    if id.is_empty() || !plain || id.chars().count() > 40 {
        return Err("the folder needs a name of 1 to 40 letters that starts with neither a dot nor a space".into());
    }
    if BUILT_IN.iter().any(|(built_in, _)| *built_in == id) {
        return Err(format!("{id} is the name of a built-in pet; call the folder something else"));
    }
    Ok(id.into())
}

/// The id of the pet in `folder`, or why it cannot have one.
pub fn id_of(folder: &Path) -> Result<String, String> {
    let id = folder.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    validate_id(id)
}

/// The name of the pet in `folder`, without looking at its images.
pub fn name_of(folder: &Path) -> Result<String, String> {
    id_of(folder)?;
    if folder.join(RIG_FILE).exists() {
        return Ok(Pet::from_toml("", &read_text(&folder.join(RIG_FILE))?)?.name);
    }
    let file = SheetFile::parse(&read_text(&folder.join(SHEET_FILE))?)?;
    if !folder.join(&file.spritesheet_path).is_file() {
        return Err(format!("there is no {}", file.spritesheet_path));
    }
    Ok(file.display_name)
}

impl Pet {
    pub fn from_toml(id: &str, text: &str) -> Result<Self, String> {
        let mut file: File = toml::from_str(text).map_err(|e| format!("{RIG_FILE}: {e}"))?;
        let mut bad = Problems::default();
        if file.format != FORMAT {
            bad.add(format!("format is {}, but this version of the app reads {FORMAT}", file.format));
        }
        check_name(&file.name, &mut bad);
        check_look(&file, &mut bad);
        check_manner(&file, &mut bad);
        check_nest(&file.nest, &mut bad);
        let voice = bad.speech("voice", &file.voice);
        if file.actions.len() > MAX_ACTIONS {
            bad.add(format!("there are {} actions, but only {MAX_ACTIONS} fit", file.actions.len()));
        }
        let actions = std::mem::take(&mut file.actions);
        let mut actions: Vec<_> =
            actions.into_iter().enumerate().map(|(i, a)| check_action(i, a, &file.parts, &mut bad)).collect();
        if actions.len() <= MAX_ACTIONS {
            let mut ids = BTreeMap::new();
            for (i, a) in actions.iter().enumerate() {
                if let Some(id) = &a.id
                    && (id.trim().is_empty() || ids.insert(id.clone(), i).is_some())
                {
                    bad.add(format!("empty or duplicate action id {id}"));
                }
            }
            for start in 0..actions.len() {
                let mut n = start;
                for depth in 0..=actions.len() {
                    let Some(target) = &actions[n].then else { break };
                    let Some(&next) = ids.get(target) else {
                        bad.add(format!("unknown action {target}"));
                        break;
                    };
                    if actions[next].on != actions[n].on || depth >= actions.len() {
                        bad.add("then must be acyclic and use the same trigger");
                        break;
                    }
                    actions[next].continuation = true;
                    n = next;
                }
            }
        }
        let manner = Arc::new(Manner::new(&file, voice, actions));
        let File { name, author, description, colors, shape, ears, tail, eyes, mouth, nest, parts, marks, .. } = file;
        let rig = Rig { colors, shape, ears, tail, eyes, mouth, parts, marks };
        bad.end(Pet { id: id.into(), name, author, description, manner, nest, look: Look::Rig(Box::new(rig)) })
    }

    pub fn from_sheet(id: &str, text: &str, image: &[u8]) -> Result<Self, String> {
        let file = SheetFile::parse(text)?;
        if image.len() as u64 > MAX_IMAGE {
            return Err(format!(
                "{} is {} KB, but at most {} KB will do",
                file.spritesheet_path,
                image.len() / 1024,
                MAX_IMAGE / 1024
            ));
        }
        let path = &file.spritesheet_path;
        let atlas =
            Atlas::load(image, path, file.scale, file.cat_cursor.as_ref()).map_err(|e| format!("{path}: {e}"))?;
        let mut manner = Manner { voice: file.voice, ..Default::default() };
        if let Some(lib) = file.cat_cursor {
            manner.grip = lib.prop_anchor.map(|pt| atlas.point(pt));
            manner.feedback = lib.feedback.clone();
            manner.habits = lib.habits.clone();
            manner.motion = lib.motion;
            manner.responses = lib.responses.clone();
            for on in Trigger::ALL {
                if lib.bound(on) {
                    manner.responses.entry(on).or_insert(Response::Replace);
                }
            }
            manner.library = Some(Arc::new(lib));
        }
        let manner = Arc::new(manner);
        Ok(Pet {
            id: id.into(),
            name: file.display_name,
            author: file.author,
            description: file.description,
            manner,
            nest: file.nest,
            look: Look::Sheet(Box::new(atlas)),
        })
    }

    pub fn built_in(id: &str) -> Option<Self> {
        let text = BUILT_IN.iter().find(|(built_in, _)| *built_in == id)?.1;
        Some(Self::from_toml(id, text).expect("the built-in pets are tested"))
    }

    /// Reads the pet in `folder`.
    pub fn open(folder: &Path) -> Result<Self, String> {
        let id = id_of(folder)?;
        let rig = folder.join(RIG_FILE);
        if rig.exists() {
            return Self::from_toml(&id, &read_text(&rig)?);
        }
        let sheet = folder.join(SHEET_FILE);
        if !sheet.exists() {
            return Err(format!("there is no {RIG_FILE} and no {SHEET_FILE} in {}", folder.display()));
        }
        let text = read_text(&sheet)?;
        let file = SheetFile::parse(&text)?;
        let image = read(&folder.join(&file.spritesheet_path), MAX_IMAGE)?;
        Self::from_sheet(&id, &text, &image)
    }

    pub fn atlas(&self) -> Option<&Atlas> {
        match &self.look {
            Look::Rig(_) => None,
            Look::Sheet(atlas) => Some(atlas),
        }
    }

    /// Gives up the images, which are large, once the renderer has them.
    pub fn drop_images(&mut self) {
        if let Look::Sheet(atlas) = &mut self.look {
            atlas.levels = vec![];
        }
    }

    /// The pet as `cat` moves it. `player` tells the frame of a sprite sheet.
    pub fn figure(&self, cat: &Cat, player: &Player) -> Figure {
        match &self.look {
            Look::Rig(rig) => Figure::of(cat, rig),
            Look::Sheet(atlas) => Figure::sprite(cat, atlas, player),
        }
    }

    /// The pet as an icon for the menu bar.
    pub fn icon(&self) -> Figure {
        match &self.look {
            Look::Rig(rig) => Figure::tray_icon(rig),
            Look::Sheet(atlas) => Figure::sprite_icon(atlas),
        }
    }

    /// The pet's corner nest, scaled by `open` (`0..1`) as it appears or disappears.
    pub fn nest_figure(&self, open: f32) -> Figure {
        Figure::nest(&self.nest, open)
    }
}

/// A pet with as much of everything as fits.
#[cfg(test)]
pub(crate) fn busiest(ears: &str) -> String {
    use fmt::Write;
    let mut text = format!(
        "format = 1\nname = \"Busy\"\nvoice = \"MMMMWWWW\"\n[colors]\nfur = \"#EE8E35\"\nline = \"#713619\"\neye = \"#371B10\"\nlid = \"#713619\"\npupil = \"#000000\"\nstripe = \"#B65718\"\near_inner = \"#FF0000\"\nhead = \"#110000\"\nears = \"#220000\"\nbody = \"#330000\"\nfront_legs = \"#440000\"\nback_legs = \"#550000\"\npaws = \"#660000\"\ntail = \"#770000\"\ntail_tip = \"#880000\"\n[ears]\nshape = \"{ears}\"\n"
    );
    for i in 0..MAX_PARTS / 2 {
        let bone = ["head", "chest", "hips", "tail"][i % 4];
        let color = i % MAX_PART_COLORS;
        writeln!(text, "[[parts]]\non = \"{bone}\"\nfrom = [4, {i}, 9]\nto = [8, {i}, 12]\nradius = 3\nradius_to = 1\ncolor = \"#00000{color}\"\nmirror = true")
            .expect("writing to a string works");
    }
    for i in 0..MAX_MARKS / 4 {
        writeln!(text, "[[marks]]\non = \"head\"\nshape = \"stripe\"\nat = [30, {i}]\nto = [60, {i}]\nwidth = 1\ncolor = \"#FFFFFF\"\nmirror = true\n[[marks]]\non = \"body\"\nshape = \"oval\"\nat = [0.5, {i}]\nsize = [4, 3]\ncolor = \"#FFFFFF\"\nopacity = 0.5\nmirror = true")
            .expect("writing to a string works");
    }
    for trigger in Trigger::ALL {
        let (more, last) =
            if trigger.loops() { ("", 0) } else { ("seconds = 0.8\nsay = \"!?~.WWMM\"\neffect = \"stars\"\n", 0) };
        writeln!(text, "[[actions]]\non = \"{}\"\n{more}[actions.tracks]", trigger.name())
            .expect("writing to a string works");
        for channel in Channel::ALL {
            if channel.is_joint() || *channel == Channel::Mouth || !trigger.loops() {
                writeln!(text, "{} = [[0, 0], [0.5, {}, \"hit\"], [1, {last}]]", channel.name(), channel.most())
                    .expect("writing to a string works");
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLORS: &str = "[colors]\nfur = \"#EE8E35\"\nline = \"#713619\"\neye = \"#371B10\"\nlid = \"#713619\"\n";

    fn pet(more: &str) -> Result<Pet, String> {
        Pet::from_toml("test", &format!("format = 1\nname = \"Test\"\n{COLORS}{more}"))
    }

    fn wrong(more: &str) -> String {
        pet(more).err().unwrap_or_else(|| panic!("this should not do: {more}"))
    }

    fn action(on: &str, more: &str) -> String {
        format!("[[actions]]\non = \"{on}\"\n{more}\n")
    }

    #[test]
    fn needs_no_more_than_a_name_and_colors() {
        let pet = pet("").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((pet.id.as_str(), pet.name.as_str(), pet.manner.voice.as_str()), ("test", "Test", "MEOW!"));
        // It stands like the cat then, to the last joint.
        assert_eq!(bytemuck::bytes_of(&pet.manner.stand()), bytemuck::bytes_of(&pose::stand()));
        for (id, _) in BUILT_IN {
            assert!(Pet::built_in(id).is_some_and(|p| p.id == id));
        }
        assert!(Pet::built_in("tiger").is_none());
    }

    #[test]
    fn changes_poses_and_leg_length() {
        let pet = pet("[shape]\nleg_length = 0.8\n[poses.stand]\nhead_y = 3\nhead_pitch = 10\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let (own, usual) = (pet.manner.stand(), pose::stand());
        assert!((own.pelvis.y - usual.pelvis.y + 4.7).abs() < 1e-4);
        assert!((own.head.y - usual.head.y - 3.0 + 4.7).abs() < 1e-4);
        assert!((own.head_pitch - usual.head_pitch - deg(10.0)).abs() < 1e-5);
        assert_eq!(own.paws, usual.paws);
    }

    #[test]
    fn says_everything_that_is_wrong_at_once() {
        let problems = wrong(
            "[shape]\nhead_width = 3.0\n[habits]\nsit_after = 20\n[poses.sit]\nturn = 9\n[[parts]]\non = \"head\"\nfrom = [0, 0, 99]\nradius = 2\n",
        );
        for part in ["shape.head_width is 3", "sit_after", "turn of poses.sit", "a coordinate of parts[0] is 99"] {
            assert!(problems.contains(part), "no \"{part}\" in: {problems}");
        }
    }

    #[test]
    fn refuses_what_it_cannot_show() {
        for (more, says) in [
            ("[colour]\nfur = \"#000000\"\n", "colour"),
            ("[ears]\nshape = \"square\"\n", "square"),
            ("[shape]\nbelly = nan\n", "belly"),
            ("[[marks]]\non = \"head\"\nshape = \"oval\"\nat = [0, 0]\nto = [9, 9]\ncolor = \"#000000\"\n", "oval"),
            (
                "[[marks]]\non = \"body\"\nshape = \"stripe\"\nat = [9, 0]\nto = [1, 9]\nwidth = 1\ncolor = \"#000000\"\n",
                "marks[0] is 9",
            ),
        ] {
            assert!(wrong(more).contains(says), "no \"{says}\" in: {}", wrong(more));
        }
        assert!(
            Pet::from_toml("t", &format!("format = 2\nname = \"T\"\n{COLORS}")).is_err_and(|e| e.contains("format"))
        );
        let color = COLORS.replace("#EE8E35", "orange");
        assert!(
            Pet::from_toml("t", &format!("format = 1\nname = \"T\"\n{color}")).is_err_and(|e| e.contains("#EE8E35"))
        );
        let many: String = (0..6)
            .map(|i| format!("[[parts]]\non = \"head\"\nfrom = [0, 0, 9]\nradius = 2\ncolor = \"#00000{i}\"\n"))
            .collect();
        assert!(wrong(&many).contains("6 different colors"));
    }

    #[test]
    fn refuses_actions_that_would_jerk_or_do_nothing() {
        for (text, says) in [
            (action("left_click", "seconds = 1"), "does nothing"),
            (action("left_click", "say = \"HI\""), "needs seconds"),
            (action("left_click", "seconds = 1\nsay = \"MUCHTOOLONG\""), "8 letters"),
            (action("left_click", "seconds = 1\nsay = \"\u{55b5}\""), "A to Z"),
            (action("left_click", "seconds = 1\nsay = \"HI\"\nevery = [1, 2]"), "every"),
            (action("walk", "seconds = 1\ntracks = { jump = [[0, 0], [1, 0]] }"), "goes along with the steps"),
            (action("run", "tracks = { jump = [[0, 0], [1, 9]] }"), "steps repeat"),
            (action("run", "tracks = { turn = [[0, 0], [1, 0]] }"), "walks or runs"),
            (action("shake", "seconds = 1\ntracks = { jump = [[0, 0], [1, 9]] }"), "jerk"),
            (action("shake", "seconds = 1\ntracks = { flip = [[0, 0], [1, 200]] }"), "full turn"),
            (action("shake", "seconds = 1\ntracks = { jump = [[0, 0], [0.5, 99], [1, 0]] }"), "99"),
            (action("shake", "seconds = 1\ntracks = { jump = [[0, 0], [0.5, 9], [0.5, 8], [1, 0]] }"), "rise"),
            (action("shake", "seconds = 1\ntracks = { jump = [[0, 0], [0.5, nan], [1, 0]] }"), "NaN"),
            (action("shake", "seconds = 1\ntracks = { jump = [[0, 0], [0.5, 9, \"bang\"], [1, 0]] }"), "bang"),
            (action("shake", "seconds = 1\ntracks = { wings = [[0, 0], [1, 0]] }"), "wings"),
        ] {
            assert!(wrong(&text).contains(says), "no \"{says}\" in: {}", wrong(&text));
        }
    }

    #[test]
    fn plays_an_action_along_its_keys() {
        let text = action(
            "shake",
            "seconds = 1\ntracks = { flip = [[0, 0], [1, 720]], jump = [[0, 0], [0.4, 20], [0.6, 5, \"hit\"], [1, 0]] }",
        );
        let pet = pet(&text).unwrap_or_else(|e| panic!("{e}"));
        let action = &pet.manner.actions[0];
        assert_eq!([0.0, 0.4, 0.6, 1.0].map(|u| action.value(Channel::Jump, u)), [0.0, 20.0, 5.0, 0.0]);
        assert_eq!((action.value(Channel::Flip, 1.0), action.hit()), (720.0, 0.6));
        assert!(action.moves(Channel::Jump) && !action.moves(Channel::Mouth));
        let mut pose = pose::stand();
        action.add_to(&mut pose, 0.4, 0.5);
        assert!((pose.head.y - pose::stand().head.y - 10.0).abs() < 1e-4);
    }

    #[test]
    fn every_channel_moves_what_its_name_says() {
        for channel in Channel::ALL.iter().filter(|c| c.is_joint()) {
            let mut pose = pose::stand();
            channel.add(&mut pose, channel.most() / 2.0);
            assert_ne!(bytemuck::bytes_of(&pose), bytemuck::bytes_of(&pose::stand()), "{}", channel.name());
        }
    }

    #[test]
    fn customizes_and_validates_nests() {
        let default = pet("").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(default.nest, Nest::default());
        for style in NestStyle::ALL {
            for badge in NestBadge::ALL {
                let text = format!(
                    "[nest]\nstyle = \"{}\"\nouter = \"#112233\"\ninner = \"#445566\"\naccent = \"#AABBCC\"\nbadge = \"{}\"\nscale = 1.1\n",
                    style.name(),
                    badge.name()
                );
                let parsed = pet(&text).unwrap_or_else(|e| panic!("{e}"));
                assert_eq!((parsed.nest.style, parsed.nest.badge, parsed.nest.scale), (style, Some(badge), 1.1));
            }
        }
        assert!(wrong("[nest]\nstyle = \"castle\"\n").contains("castle"));
        assert!(wrong("[nest]\nbadge = \"crown\"\n").contains("crown"));
        assert!(wrong("[nest]\nscale = 2.0\n").contains("nest.scale"));
        assert!(wrong("[nest]\nouter = \"red\"\n").contains("#EE8E35"));
        assert!(wrong("[nest]\nroof = true\n").contains("roof"));
    }

    #[test]
    fn reads_folders_of_either_kind() {
        let dir = std::env::temp_dir().join(format!("cat-cursor-pet-{}", std::process::id()));
        let folder = |name: &str| {
            let folder = dir.join(name);
            fs::create_dir_all(&folder).expect("the temporary folder is there to write to");
            folder
        };
        let write = |folder: &Path, name: &str, data: &[u8]| {
            fs::write(folder.join(name), data).expect("the temporary folder is there to write to");
        };
        let sprite = folder("blocky");
        write(&sprite, "pet.json", br##"{"id":"b","displayName":"Blocky","description":"","spritesheetPath":"s.png","nest":{"style":"pad","badge":"bolt","outer":"#334455"},"new":1}"##);
        assert!(name_of(&sprite).is_err_and(|e| e.contains("s.png")));
        write(&sprite, "s.png", &crate::sprite::blocks(9, None));
        let pet = Pet::open(&sprite).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((pet.id.as_str(), pet.name.as_str(), pet.manner.voice.as_str()), ("blocky", "Blocky", "HEY!"));
        assert_eq!((pet.nest.style, pet.nest.badge), (NestStyle::Pad, Some(NestBadge::Bolt)));
        assert!(pet.atlas().is_some());
        assert_eq!(name_of(&sprite), Ok("Blocky".into()));

        for path in ["../blocky/s.png", "/etc/hosts", "", ".."] {
            write(&sprite, "pet.json", format!(r#"{{"displayName":"B","spritesheetPath":"{path}"}}"#).as_bytes());
            assert!(name_of(&sprite).is_err_and(|e| e.contains("same folder")), "{path}");
        }

        let rig = folder("\u{5c0f}\u{864e}");
        write(&rig, RIG_FILE, format!("format = 1\nname = \"\u{5c0f}\u{864e}\"\n{COLORS}").as_bytes());
        assert_eq!(name_of(&rig), Ok("\u{5c0f}\u{864e}".into()));
        assert!(Pet::open(&rig).is_ok_and(|p| p.id == "\u{5c0f}\u{864e}" && p.atlas().is_none()));
        let taken = folder("black");
        write(&taken, RIG_FILE, format!("format = 1\nname = \"T\"\n{COLORS}").as_bytes());
        assert!(name_of(&taken).is_err_and(|e| e.contains("built-in")));
        assert!(Pet::open(&folder("empty")).is_err_and(|e| e.contains("pet.toml")));
        fs::remove_dir_all(&dir).expect("it was just made");
    }
}
