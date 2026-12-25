//! Turns the cat's state into continuous analytic 2.5D SDF primitives
//! (uneven tapered capsules, 3D skull ellipsoid, 3D rounded-pyramid ears),
//! curved leaf tabby stripes, expressive eyes, and screen-space effects.

use crate::cat::{Cat, GROUND_Y, HEIGHT_Y, dir, to_screen, wrap};
use crate::pet::{self, Bone, Colors, EarShape, Hex, MAX_PART_COLORS, MarkShape, Rig, Surface};
use crate::pose::{self, Pose};
use crate::sprite::{Atlas, Player};
use glam::{Vec2, Vec3, vec2, vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub const MAX_PRIMS: usize = 72;
pub const MAX_STROKES: usize = 192;

/// Half the side of the square the cat is drawn in, and where in it the
/// ground under its body sits.
pub const HALF_SIZE: f32 = 98.0;
pub const ANCHOR: Vec2 = vec2(98.0, 134.0);

const PRIM_CAPSULE: f32 = 0.0;
const PRIM_ELLIP: f32 = 1.0;
const PRIM_TRI: f32 = 2.0;

const DISC: f32 = 1.0;
const STAR: f32 = 2.0;
const RING: f32 = 3.0;
const LEAF: f32 = 4.0;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Body = 0,
    Skull = 1,
    EarL = 2,
    EarR = 3,
    LegFL = 4,
    LegFR = 5,
    LegBL = 6,
    LegBR = 7,
    Tail = 8,
}

impl Part {
    const fn bit(self) -> u32 {
        1u32 << (self as u32)
    }
}

/// Each part has a color group of its own number, and these come after them.
const PAWS: usize = 9;
const TAIL_TIP: usize = 10;
const PART_COLORS: usize = 11;
pub const GROUPS: usize = PART_COLORS + MAX_PART_COLORS;
/// Set in the tag of what a pet has on top of the built-in skeleton.
const EXTRA: u32 = 1 << 10;

/// Set in the mask of a mark to keep it on the head, or on the body.
const ON_SKULL: u32 = 1 << 16;
const ON_BODY: u32 = 1 << 17;

/// Continuous analytic SDF primitive evaluated by `figure.wgsl`:
/// - `PRIM_CAPSULE`: `a = (ax, ay, az, ra)`, `b = (bx, by, bz, rb)`, `c = (0, 0, 0, tag)`
/// - `PRIM_ELLIP`:   `a = (cx, cy, cz, max_r)`, `b = (mxx, mxy, myy, inv_pzz)`, `c = (pxz, pyz, pzz, tag)`
/// - `PRIM_TRI`:     `a = (ax, ay, az, r_round)`, `b = (bx, by, bz, 0)`, `c = (cx, cy, cz, tag)`
///
/// `tag` is the part, 16 times the kind, 64 times the color group, and `EXTRA`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Prim {
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub c: [f32; 4],
}

/// Surface decal or screen-space effect drawn by `figure.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Stroke {
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub color: [f32; 4],
    pub more: [f32; 4],
}

impl Prim {
    fn tag(&self) -> u32 {
        (self.c[3] + 0.5) as u32
    }

    /// 0 for a capsule, 1 for an ellipsoid and 2 for a triangle.
    pub fn kind(&self) -> u32 {
        self.tag() >> 4 & 3
    }

    fn colored(mut self, group: usize) -> Self {
        self.c[3] = (self.tag() & !(15 << 6) | (group as u32) << 6) as f32;
        self
    }

    /// Lies over what is right under it. Two surfaces this close would share
    /// their colors in the shader otherwise.
    fn over(mut self) -> Self {
        self.a[2] += 1.2;
        self.b[2] += 1.2;
        self
    }

    fn extra(mut self) -> Self {
        self.c[3] = (self.tag() | EXTRA) as f32;
        self
    }
}

type Color = [f32; 3];

/// A cell of a sprite sheet and where it goes, as left, top, right and bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sprite {
    /// In pixels of the sheet.
    pub from: [f32; 4],
    pub to: [f32; 4],
}

const AMBER: Color = [0.918, 0.718, 0.235];
const STICKER: Color = [0.965, 0.965, 0.953]; // #F6F6F3
const INK: Color = [0.07, 0.07, 0.08];
const WHITE: Color = [1.0, 1.0, 1.0];
const GREY: Color = [0.32, 0.32, 0.34];
const TONGUE: Color = [0.949, 0.529, 0.549]; // #F2878C

#[derive(Clone, Debug, Default)]
pub struct Figure {
    /// Continuous 2.5D SDF primitives making up the cat's smooth body silhouette.
    pub prims: Vec<Prim>,
    /// Surface marks first (`0..marks`), then screen-space effects (`marks..`).
    pub strokes: Vec<Stroke>,
    pub marks: usize,
    pub fur: Color,
    pub line: Color,
    pub outline_w: f32,
    /// Elliptical ground shadow: center `(x, y)`, half-axes `(rx, ry)`, and alpha.
    pub shadow_center: Vec2,
    pub shadow_radii: Vec2,
    pub shadow_alpha: f32,
    /// Kept so `tray.rs` can zero the shadow cleanly (`shadow_radius = 0.0`).
    pub shadow_radius: f32,
    /// Crouch factor `g` controlling leg-to-body smooth fusion (`0.5 + 4.5*(1-g)`).
    pub crouch_g: f32,
    /// Curled ball progress (`0..1`) so the shader keeps the rolling ball clean & fast.
    pub ball: f32,
    /// Projected 2D ear tip positions `(left, right)` for sharp tip preservation.
    pub ear_tips: [Vec2; 2],
    /// Soft paw contact shadows `(x, y, radius, alpha)`.
    pub pads: Vec<[f32; 4]>,
    /// The color of each group, and whether any of them is not just `fur`.
    pub tints: [Color; GROUPS],
    pub tinted: bool,
    /// Whether there are solids besides the built-in ones.
    pub extras: bool,
    /// Whether the ears lie on the head, so that they need an edge there.
    pub loose_ears: bool,
    /// Drawn instead of the primitives.
    pub sprite: Option<Sprite>,
}

/// Converts a world point `(world_x, world_y_ground, world_z_up)` into camera space
/// `(screen_x, screen_y_down, depth_toward_viewer)` at 22° elevation.
#[inline]
fn seen_world(w: Vec3) -> Vec3 {
    vec3(w.x, w.y * GROUND_Y - w.z * HEIGHT_Y, w.y * HEIGHT_Y + w.z * GROUND_Y)
}

#[inline]
fn rot_x(p: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    vec3(p.x, p.y * c - p.z * s, p.y * s + p.z * c)
}

#[inline]
fn rot_y(p: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    vec3(p.x * c + p.z * s, p.y, -p.x * s + p.z * c)
}

#[inline]
fn rot_z(p: Vec3, a: f32) -> Vec3 {
    let (s, c) = a.sin_cos();
    vec3(p.x * c - p.y * s, p.x * s + p.y * c, p.z)
}

#[inline]
fn quad_bez(a: Vec3, b: Vec3, c: Vec3, t: f32) -> Vec3 {
    let u = 1.0 - t;
    a * (u * u) + b * (2.0 * u * t) + c * (t * t)
}

/// 2-bone analytic IK in cat-local `(left, up, forward)` space.
fn solve_ik(root: Vec3, target: Vec3, l1: f32, l2: f32, pole: Vec3) -> Vec3 {
    let diff = target - root;
    let d = diff.length().clamp((l1 - l2).abs() + 0.2, l1 + l2 - 0.15);
    let dir = diff.normalize_or_zero();
    let cos_a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
    let along = l1 * cos_a;
    let perp_len = (l1 * l1 - along * along).max(0.0).sqrt();
    let perp = (pole - dir * pole.dot(dir)).normalize_or_zero();
    root + dir * along + perp * perp_len
}

/// Transforms cat-local `(x=left, y=up, z=forward)` into world `(x, y_ground, z_up)`.
#[derive(Clone, Copy)]
struct CatSpace {
    fwd: Vec2,
    left: Vec2,
    sq_y: f32,
    sq_xz: f32,
    pitch: f32,
    roll: f32,
    pivot_y: f32,
    lift_y: f32,
}

impl CatSpace {
    fn new(facing: f32, pose: &Pose, rolled: f32, barrel: f32, lift_y: f32) -> Self {
        let fwd = dir(facing);
        let left = vec2(fwd.y, -fwd.x);
        let sq_y = pose.squash.clamp(0.72, 1.32);
        let sq_xz = 1.0 / sq_y.sqrt();
        Self {
            fwd,
            left,
            sq_y,
            sq_xz,
            pitch: pose.root_pitch + rolled,
            roll: pose.root_roll + barrel,
            pivot_y: 22.0,
            lift_y,
        }
    }

    fn point(&self, local: Vec3) -> Vec3 {
        let mut q = vec3(local.x * self.sq_xz, local.y * self.sq_y, local.z * self.sq_xz);
        if self.pitch.abs() > 1e-4 {
            let r = rot_x(vec3(q.x, q.y - self.pivot_y, q.z), self.pitch);
            q = vec3(r.x, r.y + self.pivot_y, r.z);
        }
        if self.roll.abs() > 1e-4 {
            let r = rot_z(vec3(q.x, q.y - self.pivot_y, q.z), self.roll);
            q = vec3(r.x, r.y + self.pivot_y, r.z);
        }
        q.y += self.lift_y;
        let g = self.fwd * q.z + self.left * q.x;
        vec3(g.x, g.y, q.y)
    }

    fn dir(&self, local_dir: Vec3) -> Vec3 {
        let mut q = local_dir;
        if self.pitch.abs() > 1e-4 {
            q = rot_x(q, self.pitch);
        }
        if self.roll.abs() > 1e-4 {
            q = rot_z(q, self.roll);
        }
        let g = self.fwd * q.z + self.left * q.x;
        vec3(g.x, g.y, q.y).normalize_or_zero()
    }

    fn seen(&self, local: Vec3) -> Vec3 {
        seen_world(self.point(local))
    }
}

/// The head's local ellipsoid frame (`[26, 20, 21.5] * 0.8 = [20.8, 16.0, 17.2]`).
const HEAD_SCALE: f32 = 0.8;
const SKULL: Vec3 = vec3(26.0 * HEAD_SCALE, 20.0 * HEAD_SCALE, 21.5 * HEAD_SCALE);

#[derive(Clone, Copy)]
struct HeadFrame {
    space: CatSpace,
    origin: Vec3,
    /// How large the head is next to the built-in cat's.
    size: Vec3,
    radii: Vec3,
    yaw: f32,
    pitch: f32,
    roll: f32,
    ax_w: Vec3,
    ay_w: Vec3,
    az_w: Vec3,
}

impl HeadFrame {
    fn new(space: CatSpace, raw_origin: Vec3, size: Vec3, pose: &Pose) -> Self {
        let radii = SKULL * size;
        let rot = |v: Vec3| rot_y(rot_x(rot_z(v, pose.head_roll), pose.head_pitch), pose.head_yaw);
        let ax_w = space.dir(rot(Vec3::X));
        let ay_w = space.dir(rot(Vec3::Y));
        let az_w = space.dir(rot(Vec3::Z));
        let min_y = (ax_w.z * radii.x).hypot(ay_w.z * radii.y).hypot(az_w.z * radii.z) * 0.90;
        let origin = vec3(raw_origin.x, raw_origin.y.max(min_y), raw_origin.z);
        Self {
            space,
            origin,
            size,
            radii,
            yaw: pose.head_yaw,
            pitch: pose.head_pitch,
            roll: pose.head_roll,
            ax_w,
            ay_w,
            az_w,
        }
    }

    fn rot(&self, v: Vec3) -> Vec3 {
        rot_y(rot_x(rot_z(v, self.roll), self.pitch), self.yaw)
    }

    fn place(&self, local: Vec3) -> Vec3 {
        self.space.point(self.origin + self.rot(local))
    }

    fn seen(&self, local: Vec3) -> Vec3 {
        seen_world(self.place(local))
    }

    fn dir_cam(&self, local_n: Vec3) -> Vec3 {
        seen_world(self.space.dir(self.rot(local_n)))
    }

    fn skull(&self, az: f32, el: f32) -> (Vec3, Vec3) {
        let Vec3 { x: rx, y: ry, z: rz } = self.radii;
        let lx = rx * el.cos() * az.sin();
        let ly = ry * el.sin();
        let lz = rz * el.cos() * az.cos();
        let n = vec3(lx / (rx * rx), ly / (ry * ry), lz / (rz * rz)).normalize_or_zero();
        (vec3(lx, ly, lz), n)
    }

    fn tangent_point(&self, az: f32, el: f32, right_off: f32, up_off: f32) -> Vec3 {
        let (c, n) = self.skull(az, el);
        let right = Vec3::Y.cross(n).normalize_or_zero();
        let up = n.cross(right).normalize_or_zero();
        let p = c + right * right_off + up * up_off;
        let norm_e = ((p.x / self.radii.x).powi(2) + (p.y / self.radii.y).powi(2) + (p.z / self.radii.z).powi(2))
            .sqrt()
            .max(0.1);
        p / norm_e
    }

    /// `side` is 1 on the left of the head and -1 on its right.
    fn spot(&self, side: f32, az: f32, el: f32) -> Spot<'_> {
        Spot { head: self, az: side * az, el, lift: Vec3::ZERO }
    }
}

/// A place on the head to draw around.
struct Spot<'a> {
    head: &'a HeadFrame,
    az: f32,
    el: f32,
    lift: Vec3,
}

impl Spot<'_> {
    /// What is `right` and `up` from it on the surface, as the camera sees it.
    fn seen(&self, right: f32, up: f32) -> Vec3 {
        self.head.seen(self.head.tangent_point(self.az, self.el, right, up) + self.lift)
    }

    /// How much it faces the camera.
    fn faces(&self) -> f32 {
        self.head.dir_cam(self.head.skull(self.az, self.el).1).z
    }
}

/// The torso: its spine, how thick it is along it, and how it lies.
struct Trunk {
    space: CatSpace,
    spine: [Vec3; 3],
    radii: [f32; 3],
    dorsal: Vec3,
    ahead: Vec3,
}

impl Trunk {
    fn along(&self, t: f32) -> Vec3 {
        quad_bez(self.spine[0], self.spine[1], self.spine[2], t)
    }

    fn radius(&self, t: f32) -> f32 {
        let [a, b, c] = self.radii;
        let u = 1.0 - t;
        u * u * a + 2.0 * u * t * b + t * t * c
    }

    /// The way the body goes at `t`, and what is up and left of it there.
    fn frame(&self, t: f32) -> (Vec3, Vec3, Vec3) {
        let ahead = (self.along((t + 0.04).min(1.0)) - self.along((t - 0.04).max(0.0))).normalize_or_zero();
        let mut up = ahead.cross(Vec3::X).normalize_or_zero();
        if up.y < 0.0 {
            up = -up;
        }
        (ahead, up, up.cross(ahead).normalize_or_zero())
    }

    /// Where on the fur `angle` from the spine is, and how much it faces the
    /// camera. Before 0 and after 1 it goes around the ends of the body.
    fn skin(&self, t: f32, angle: f32) -> (Vec3, f32) {
        let on = t.clamp(0.0, 1.0);
        let (ahead, up, left) = self.frame(on);
        let mut out = up * angle.cos() + left * angle.sin();
        let end = (t - on) * PI;
        if end != 0.0 {
            out = out * end.cos() + ahead * end.sin();
        }
        let place = self.along(on) + out * (self.radius(on) * 1.01);
        (self.space.seen(place), seen_world(self.space.dir(out)).z)
    }

    /// Places something given from the hips or the shoulders: x to the left,
    /// y away from the belly and z toward the head.
    fn place(&self, from: Vec3, at: Vec3) -> Vec3 {
        let left = self.dorsal.cross(self.ahead);
        self.space.point(from + left * at.x + self.dorsal * at.y + self.ahead * at.z)
    }
}

/// Encodes the kind and the part, which is its own color group, into a single float.
#[inline]
fn encode_meta(kind: f32, part: Part) -> f32 {
    kind * 16.0 + (part as u8) as f32 * 65.0
}

fn make_capsule(a_w: Vec3, ra: f32, b_w: Vec3, rb: f32, part: Part) -> Prim {
    let a = seen_world(a_w);
    let b = seen_world(b_w);
    Prim {
        a: [a.x, a.y, a.z, ra],
        b: [b.x, b.y, b.z, rb],
        c: [0.0, 0.0, 0.0, encode_meta(PRIM_CAPSULE, part)],
    }
}

fn make_ellipsoid(center_w: Vec3, axes_w: [Vec3; 3], radii: Vec3, part: Part) -> Prim {
    let c = seen_world(center_w);
    let u0 = seen_world(axes_w[0]) / radii.x.max(0.15);
    let u1 = seen_world(axes_w[1]) / radii.y.max(0.15);
    let u2 = seen_world(axes_w[2]) / radii.z.max(0.15);
    let pxx = u0.x * u0.x + u1.x * u1.x + u2.x * u2.x;
    let pxy = u0.x * u0.y + u1.x * u1.y + u2.x * u2.y;
    let pxz = u0.x * u0.z + u1.x * u1.z + u2.x * u2.z;
    let pyy = u0.y * u0.y + u1.y * u1.y + u2.y * u2.y;
    let pyz = u0.y * u0.z + u1.y * u1.z + u2.y * u2.z;
    let pzz = (u0.z * u0.z + u1.z * u1.z + u2.z * u2.z).max(1e-6);
    let inv_pzz = 1.0 / pzz;
    let mxx = pxx - pxz * pxz * inv_pzz;
    let mxy = pxy - pxz * pyz * inv_pzz;
    let myy = pyy - pyz * pyz * inv_pzz;
    Prim {
        a: [c.x, c.y, c.z, radii.max_element() + 14.0],
        b: [mxx, mxy, myy, inv_pzz],
        c: [pxz, pyz, pzz, encode_meta(PRIM_ELLIP, part)],
    }
}

fn make_tri(p0_w: Vec3, p1_w: Vec3, tip_w: Vec3, r_round: f32, part: Part) -> Prim {
    let p0 = seen_world(p0_w);
    let p1 = seen_world(p1_w);
    let tip = seen_world(tip_w);
    Prim {
        a: [p0.x, p0.y, p0.z, r_round],
        b: [p1.x, p1.y, p1.z, 0.0],
        c: [tip.x, tip.y, tip.z, encode_meta(PRIM_TRI, part)],
    }
}

fn stroke(a: Vec3, ra: f32, b: Vec3, rb: f32, [r, g, bl]: Color, alpha: f32, mask: u32) -> Stroke {
    Stroke {
        a: a.extend(ra).into(),
        b: b.extend(rb).into(),
        color: [r, g, bl, alpha],
        more: [0.0, 0.0, 0.0, mask as f32],
    }
}

impl Figure {
    fn push_prim(&mut self, p: Prim) {
        if self.prims.len() < MAX_PRIMS {
            self.prims.push(p);
        }
    }

    fn push_stroke(&mut self, s: Stroke) {
        if self.strokes.len() < MAX_STROKES {
            self.strokes.push(s);
        }
    }

    /// Single smooth curved brush stroke through three places, pointed at both ends (`LEAF`, a
    /// parabola: `b.w` and `more.yz` hold how far its middle bends off the line between the ends).
    fn leaf_stripe(&mut self, places: [Vec3; 3], r: f32, color: Color, alpha: f32, exclude_mask: u32) {
        let [a, middle, b] = places;
        let bend = middle - a.midpoint(b);
        let mut s = stroke(a, r, b, bend.y, color, alpha, exclude_mask);
        s.more = [LEAF, bend.x, bend.z, exclude_mask as f32];
        self.push_stroke(s);
    }

    /// An ellipse painted around `spot`, `off` to the right and up of it.
    fn skull_disc(&mut self, spot: &Spot, off: Vec2, r: Vec2, color: Color, alpha: f32) {
        let mid = spot.seen(off.x, off.y);
        let wide = spot.seen(off.x + r.x, off.y) - mid;
        let tall = spot.seen(off.x, off.y + r.y) - mid;
        self.ellipse([DISC, 0.0], [mid, wide, tall], color, alpha, Part::Skull.bit());
    }

    fn skull_ring(&mut self, spot: &Spot, r: Vec2, half_w: f32, color: Color, alpha: f32) {
        let mid = spot.seen(0.0, 0.0);
        let (wide, tall) = (spot.seen(r.x, 0.0) - mid, spot.seen(0.0, r.y) - mid);
        self.ellipse([RING, half_w], [mid, wide, tall], color, alpha, Part::Skull.bit());
    }

    /// A filled or a hollow ellipse, given by its middle and its two half-axes.
    fn ellipse(&mut self, [kind, half_w]: [f32; 2], [mid, wide, tall]: [Vec3; 3], color: Color, alpha: f32, mask: u32) {
        self.push_stroke(Stroke {
            a: mid.extend(half_w).into(),
            b: [wide.x, wide.y, tall.x, tall.y],
            color: [color[0], color[1], color[2], alpha],
            more: [kind, wide.z, tall.z, mask as f32],
        });
    }

    fn disc2(&mut self, c: Vec2, r: Vec2, color: Color, alpha: f32) {
        self.push_stroke(Stroke {
            a: [c.x, c.y, 1e4, 0.0],
            b: [r.x, 0.0, 0.0, r.y],
            color: [color[0], color[1], color[2], alpha],
            more: [DISC, 0.0, 0.0, 0.0],
        });
    }

    /// Says what color each group has.
    fn paint(&mut self, colors: &Colors, parts: &[pet::Part]) {
        let Hex(fur) = colors.fur;
        let or = |own: Option<Hex>, other: Color| own.map_or(other, |Hex(color)| color);
        let (body, head) = (or(colors.body, fur), or(colors.head, fur));
        let (front, back) = (or(colors.front_legs, body), or(colors.back_legs, body));
        let (ears, tail) = (or(colors.ears, head), or(colors.tail, body));
        self.fur = fur;
        self.line = colors.line.0;
        self.tints = [fur; GROUPS];
        self.tints[..PART_COLORS].copy_from_slice(&[
            body,
            head,
            ears,
            ears,
            front,
            front,
            back,
            back,
            tail,
            or(colors.paws, body),
            or(colors.tail_tip, tail),
        ]);
        let mut count = PART_COLORS;
        for Hex(color) in parts.iter().filter_map(|p| p.color) {
            if count < GROUPS && !self.tints[PART_COLORS..count].contains(&color) {
                self.tints[count] = color;
                count += 1;
            }
        }
        self.tinted = self.tints.iter().any(|t| *t != fur);
        self.extras = !parts.is_empty();
    }

    /// The group that has the color of `part`: the one it sits on without one.
    fn group_of(&self, part: &pet::Part, bare: usize) -> usize {
        let own = part.color.and_then(|Hex(color)| self.tints[PART_COLORS..].iter().position(|t| *t == color));
        own.map_or(bare, |i| PART_COLORS + i)
    }

    /// Builds the complete continuous-surface figure for `cat`, looking as `rig` says.
    pub fn of(cat: &Cat, rig: &Rig) -> Self {
        let pose = cat.pose;
        let facing = cat.facing();
        let shape = &rig.shape;
        let head_size = vec3(shape.head_width, shape.head_height, shape.head_depth);
        let foot = vec3(0.0, pose::FOOT * shape.leg_width, 0.0);

        let rolled = cat.rolled + cat.flip;
        let mut space = CatSpace::new(facing, &pose, rolled, cat.barrel, 0.0);
        let tumbling = smooth(0.0, 0.4, wrap(cat.flip).abs().max(wrap(cat.barrel).abs()));
        let over = cat.ball.max(cat.fall).max(tumbling);
        if over > 0.02 {
            let mut low =
                (space.point(pose.pelvis).z - 15.0 * shape.hips).min(space.point(pose.chest).z - 14.5 * shape.chest);
            low = low.min(space.point(pose.chest.lerp(pose.head, 0.85)).z - SKULL.y * head_size.y);
            for paw in pose.paws {
                low = low.min(space.point(paw + foot).z - 5.0);
            }
            let lift = (-low * over).max(0.0);
            space = CatSpace::new(facing, &pose, rolled, cat.barrel, lift);
        }

        let mut fig = Figure {
            prims: Vec::with_capacity(MAX_PRIMS),
            strokes: Vec::with_capacity(MAX_STROKES),
            outline_w: 3.1,
            shadow_radius: 1.0,
            ball: cat.ball,
            ..Default::default()
        };
        fig.paint(&rig.colors, &rig.parts);

        // 1. Torso: 4 continuous tangent-matched tapered capsules along the auto-arching spine!
        let spine_vec = pose.chest - pose.pelvis;
        let sl = spine_vec.length().max(8.0);
        let spine_dir = spine_vec.normalize_or_zero();
        let stretch_r = (28.0 / sl).powf(0.25).clamp(0.93, 1.13);
        let up_blend = smooth(0.05, 0.85, spine_dir.y);
        let r_pelvis = mix(14.8, 19.0, up_blend) * stretch_r * shape.hips;
        let r_mid = mix(14.4, 19.0, up_blend) * stretch_r * shape.belly;
        let r_chest = mix(14.6, 16.4, up_blend) * stretch_r * shape.chest;
        let r_neck = mix(10.6, 12.6, up_blend) * stretch_r * shape.chest;

        let mut dorsal = spine_dir.cross(Vec3::X).normalize_or_zero();
        if dorsal.y < 0.0 {
            dorsal = -dorsal;
        }
        let arch_w = (1.5 + (28.0 - sl) * 0.35).clamp(-2.0, 7.0);
        let mid = pose.pelvis.lerp(pose.chest, 0.5) + dorsal * arch_w;
        let trunk = Trunk {
            space,
            spine: [pose.pelvis, mid, pose.chest],
            radii: [r_pelvis, r_mid, r_chest],
            dorsal,
            ahead: spine_dir,
        };
        for i in 0..4 {
            let [(p0, r0), (p1, r1)] =
                [i, i + 1].map(|i| i as f32 / 4.0).map(|t| (space.point(trunk.along(t)), trunk.radius(t)));
            fig.push_prim(make_capsule(p0, r0, p1, r1, Part::Body));
        }

        // 2. Seamless flared neck: 2 continuous tapered capsules (`sqrt(t)` flare into skull).
        let raw_head = pose.chest.lerp(pose.head, 0.85);
        let neck_ctrl = pose.chest + spine_dir * 6.0;
        let neck_at = |t: f32| {
            let pt = space.point(quad_bez(pose.chest, neck_ctrl, raw_head, t));
            (pt, mix(r_chest, r_neck, t.sqrt()))
        };
        for i in 0..2 {
            let (p0, r0) = neck_at(i as f32 / 2.0);
            let (p1, r1) = neck_at((i + 1) as f32 / 2.0);
            fig.push_prim(make_capsule(p0, r0, p1, r1, Part::Body));
        }

        // 3. Skull ellipsoid (`[20.8, 16.0, 17.2]`) and ears.
        let head = HeadFrame::new(space, raw_head, head_size, &pose);
        fig.skull(&head);
        fig.ears(&head, rig, &pose, cat.ball);

        // 4. Four continuous 2-bone IK legs (root->knee, knee->paw, paw->toe capsules).
        let grounded = cat.ball.max(cat.fall).max(tumbling) < 0.1;
        let leg_beziers = fig.legs(rig, &space, &pose, up_blend, grounded);

        // 5. 12 continuous tapered tail capsules (silky ribbon taper, zero bead bumps!).
        let tail_pts = fig.tail(cat, rig, &space, &pose);

        // 6. What the pet has besides.
        let tail_end = tail_pts[pose::TAIL] - tail_pts[pose::TAIL - 1];
        let behind = tail_end.normalize_or_zero();
        let mut above = behind.cross(Vec3::X).normalize_or_zero();
        if above.y < 0.0 {
            above = -above;
        }
        let beside = above.cross(behind);
        let tip_group = if rig.colors.tail_tip.is_some() { TAIL_TIP } else { Part::Tail as usize };
        fig.add_parts(&rig.parts, |bone, at| match bone {
            Bone::Head => (head.place(at), Part::Skull, Part::Skull as usize),
            Bone::Chest => (trunk.place(pose.chest, at), Part::Body, Part::Body as usize),
            Bone::Hips => (trunk.place(pose.pelvis, at), Part::Body, Part::Body as usize),
            Bone::Tail => {
                let from = tail_pts[pose::TAIL] + beside * at.x + above * at.y + behind * at.z;
                (space.point(from), Part::Tail, tip_group)
            }
        });

        // Crouch factor `g` modulates leg-to-body smooth fusion in the shader.
        fig.crouch_g = (1.0 - smooth(17.0, 24.0, pose.pelvis.y)) * (1.0 - smooth(0.2, 0.6, wrap(space.roll).abs()));

        // 7. Surface marks (curved LEAF tabby stripes, painted marks, eyes, mouth, forehead spinner).
        if let Some(Hex(color)) = rig.colors.stripe {
            fig.stripes(color, rig, &trunk, &head, &leg_beziers, &tail_pts, cat.loading);
        }
        fig.painted(&rig.marks, &head, Some(&trunk));
        fig.face(cat, &head, rig);
        fig.marks = fig.strokes.len();

        // 8. Screen-space effects.
        let crown = head.seen(Vec3::ZERO).truncate();
        fig.effects(cat, crown);

        // 9. Ground shadow ellipse (softened when nested inside the plush cat bed).
        let front_x = space.seen(vec3(0.0, 0.0, 22.0)).x;
        let back_x = space.seen(vec3(0.0, 0.0, -22.0)).x;
        fig.shadow_center = vec2(0.0, 3.0);
        fig.shadow_radii = vec2(
            ((front_x - back_x).abs() * 0.54).max(20.0) * pose.shadow_scale,
            10.5 * pose.shadow_scale,
        );
        fig.shadow_alpha = shadow_alpha(cat);

        debug_assert!(fig.prims.len() <= MAX_PRIMS, "{} prims", fig.prims.len());
        debug_assert!(fig.strokes.len() <= MAX_STROKES, "{} strokes", fig.strokes.len());
        fig
    }

    /// The pet on a sprite sheet, with the same shadow and effects as the others.
    pub fn sprite(cat: &Cat, atlas: &Atlas, player: &Player) -> Self {
        let (from, to) = atlas.frame(player);
        let mut fig = Figure {
            strokes: Vec::with_capacity(MAX_STROKES),
            sprite: Some(Sprite { from, to }),
            shadow_center: vec2(0.0, 1.0),
            shadow_radii: vec2(26.0, 8.5),
            shadow_radius: 1.0,
            shadow_alpha: shadow_alpha(cat),
            ..Default::default()
        };
        fig.effects(cat, atlas.head());
        fig
    }

    fn skull(&mut self, head: &HeadFrame) {
        let axes = [head.ax_w, head.ay_w, head.az_w];
        self.push_prim(make_ellipsoid(head.place(Vec3::ZERO), axes, head.radii, Part::Skull));
    }

    /// Pointed ears are smooth 3D rounded pyramids (2 crossed analytic triangles seated
    /// into the skull: `outer-inner-tip` for front width and `front-back-tip` for
    /// side-profile thickness), rounded by `r = 2.0` -> 100% smooth at any zoom!
    /// The others are capsules, or a flat ellipsoid if they are round.
    fn ears(&mut self, head: &HeadFrame, rig: &Rig, pose: &Pose, tuck: f32) {
        let pet::Ears { shape, length, width } = rig.ears;
        self.ear_tips = [Vec2::splat(1e4); 2];
        self.loose_ears = matches!(shape, EarShape::Floppy | EarShape::Long);
        let inner = rig.colors.ear_inner.map(|Hex(color)| color);
        for (idx, sx) in [1.0f32, -1.0].into_iter().enumerate() {
            let part = [Part::EarL, Part::EarR][idx];
            let epitch = pose.ear_pitch[idx];
            let esplay = pose.ear_splay[idx];
            let turned = |v: Vec3, factor: f32| rot_x(rot_z(v, -sx * esplay * factor), -epitch * factor);
            let bend = |pivot: Vec3, p: Vec3, factor: f32| (pivot + turned(p - pivot, factor)) * HEAD_SCALE * head.size;
            let faces = smooth(0.05, 0.35, head.dir_cam(turned(Vec3::Z, 0.8)).z);
            match shape {
                EarShape::Pointed => {
                    // Wide asymmetric cat-ear base seated inside the skull + softly rounded apex tip.
                    let bend = |p, factor| bend(vec3(sx * 14.0, 12.0, -1.8), p, factor);
                    let tip_y = 12.0 + (mix(34.0, 22.5, tuck) - 12.0) * length;
                    let base_outer = head.place(bend(vec3(sx * (14.0 + 8.0 * width), 7.0, -1.8), 0.08));
                    let base_inner = head.place(bend(vec3(sx * (14.0 - 9.0 * width), 13.6, -1.2), 0.08));
                    let base_front = head.place(bend(vec3(sx * 13.6, 8.8, 8.6 * width), 0.10));
                    let base_back = head.place(bend(vec3(sx * 14.0, 8.5, -10.6 * width), 0.10));
                    let tip = head.place(bend(vec3(sx * 14.0, tip_y, -2.2), 1.0));

                    self.ear_tips[idx] = seen_world(tip).truncate();
                    let round_r = 2.1;
                    self.push_prim(make_tri(base_outer, base_inner, tip, round_r, part));
                    self.push_prim(make_tri(base_front, base_back, tip, round_r, part));
                    if let Some(color) = inner {
                        let low = head.seen(bend(vec3(sx * 13.2, mix(12.0, tip_y, 0.22), 0.4), 0.25));
                        let high = head.seen(bend(vec3(sx * 13.8, mix(12.0, tip_y, 0.70), -0.8), 0.8));
                        self.push_stroke(stroke(low, 3.9 * width, high, 0.7, color, faces, part.bit()));
                    }
                }
                EarShape::Round => {
                    let pivot = vec3(sx * 14.5, 11.5, -2.0);
                    let at = |p| bend(pivot, p, 1.0);
                    let mid = vec3(sx * 16.5, 11.5 + 7.5 * length, -2.0);
                    let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|v| head.space.dir(head.rot(turned(v, 1.0))));
                    let radii = vec3(8.6 * width, 8.6 * length, 4.2) * HEAD_SCALE * head.size;
                    self.push_prim(make_ellipsoid(head.place(at(mid)), axes, radii, part));
                    if let Some(color) = inner {
                        let front = mid + vec3(0.0, -0.4, 4.2);
                        let seen = |p| head.seen(at(p));
                        let c = seen(front);
                        let wide = seen(front + vec3(5.0 * width, 0.0, 0.0)) - c;
                        let tall = seen(front + vec3(0.0, 5.0 * length, 0.0)) - c;
                        self.ellipse([DISC, 0.0], [c, wide, tall], color, faces, part.bit());
                    }
                }
                EarShape::Floppy => {
                    // What hangs swings back and out the other way around than what stands.
                    let pivot = vec3(sx * 14.0, 14.0, -1.5);
                    let hang = |p: Vec3, factor: f32| {
                        let rel = rot_x(rot_z(p - pivot, sx * esplay * factor), epitch * 0.8 * factor);
                        head.place((pivot + rel) * HEAD_SCALE * head.size)
                    };
                    let points = [
                        (hang(pivot, 0.0), 3.4),
                        (hang(vec3(sx * 22.5, 12.0, -0.5), 0.35), 4.4),
                        (hang(vec3(sx * 26.0, 12.0 - 10.0 * length, 0.8), 0.8), 5.0),
                        (hang(vec3(sx * 25.0, 12.0 - 21.0 * length, 2.0), 1.0), 3.8),
                    ];
                    for pair in points.windows(2) {
                        let [(a, ra), (b, rb)] = [pair[0], pair[1]].map(|(p, r)| (p, r * width * head.size.x));
                        self.push_prim(make_capsule(a, ra, b, rb, part));
                    }
                }
                EarShape::Long => {
                    let pivot = vec3(sx * 8.5, 13.0, -2.0);
                    let at = |out: f32, up: f32, back: f32, factor: f32| {
                        bend(pivot, vec3(sx * (8.5 + out), 13.0 + up * length, -2.0 - back), factor)
                    };
                    let points = [
                        (at(0.0, 0.0, 0.0, 0.0), 3.0),
                        (at(1.6, 13.0, 0.4, 0.45), 4.0),
                        (at(3.2, 26.0, 1.4, 0.8), 3.9),
                        (at(4.0, 36.0, 3.0, 1.0), 2.5),
                    ];
                    let thick = width * head.size.x;
                    for pair in points.windows(2) {
                        let [(a, ra), (b, rb)] = [pair[0], pair[1]].map(|(p, r)| (head.place(p), r * thick));
                        self.push_prim(make_capsule(a, ra, b, rb, part));
                    }
                    if let Some(color) = inner {
                        let front = turned(Vec3::Z, 0.8) * 3.4 * thick;
                        let line = [points[1], points[2], points[3]].map(|(p, _)| head.seen(p + front));
                        let low = line[0].lerp(line[1], -0.5);
                        for (a, ra, b, rb) in [(low, 1.6, line[1], 2.0), (line[1], 2.0, line[2], 0.7)] {
                            self.push_stroke(stroke(a, ra * thick, b, rb * thick, color, faces, part.bit()));
                        }
                    }
                }
                EarShape::None => {}
            }
        }
    }

    fn legs(
        &mut self,
        rig: &Rig,
        space: &CatSpace,
        pose: &Pose,
        up_blend: f32,
        grounded: bool,
    ) -> [(Vec3, Vec3, Vec3); 4] {
        let leg_parts = [Part::LegFL, Part::LegFR, Part::LegBL, Part::LegBR];
        let mut beziers = [(Vec3::ZERO, Vec3::ZERO, Vec3::ZERO); 4];
        let (long, wide) = (rig.shape.leg_length, rig.shape.leg_width);
        for i in 0..4 {
            let fore = i < 2;
            let sx = if i % 2 == 0 { 1.0 } else { -1.0 };
            let roll_a = if fore { pose.chest_roll } else { pose.pelvis_roll };
            let attach = rot_z(vec3(sx * if fore { 8.8 } else { 9.5 }, -4.5, if fore { 0.5 } else { 0.0 }), roll_a);
            let root = (if fore { pose.chest } else { pose.pelvis }) + attach;
            let paw = pose.paws[i] + vec3(0.0, pose::FOOT * wide, 0.0);
            let (l1, l2, pole) = if fore {
                (10.5, 10.5, -Vec3::Z)
            } else {
                (11.5, 11.0, Vec3::Z)
            };
            let knee = solve_ik(root, paw, l1 * long, l2 * long, pole);
            beziers[i] = (root, knee, paw);

            // Continuous tapered upper leg -> knee -> ankle -> toe!
            let (r_top, r_knee, r_paw) = if fore {
                (7.4, 6.2, 5.1)
            } else {
                (mix(8.8, 12.2, up_blend * 0.5 + 0.45), mix(7.2, 9.4, up_blend * 0.5 + 0.35), 5.1)
            };
            let [r_top, r_knee, r_paw, r_toe] = [r_top, r_knee, r_paw, 4.7].map(|r| r * wide);
            let root_w = space.point(root);
            let knee_w = space.point(knee);
            let paw_w = space.point(paw);
            let foot_pitch = pose.paw_curl[i] * 0.85;
            let toe_w = space.point(paw + rot_x(vec3(0.0, -0.5, 4.4), foot_pitch));

            self.push_prim(make_capsule(root_w, r_top, knee_w, r_knee, leg_parts[i]));
            self.push_prim(make_capsule(knee_w, r_knee, paw_w, r_paw, leg_parts[i]));
            let toe = make_capsule(paw_w, r_paw, toe_w, r_toe, leg_parts[i]);
            if rig.colors.paws.is_some() {
                // A sock over the ankle, only just wider than what is in it.
                let (ankle, r) = (knee_w.lerp(paw_w, 0.62), mix(r_knee, r_paw, 0.62) + 0.25);
                self.push_prim(make_capsule(ankle, r, paw_w, r_paw + 0.25, leg_parts[i]).colored(PAWS).over());
                self.push_prim(toe.colored(PAWS).over());
            } else {
                self.push_prim(toe);
            }

            if grounded {
                let alpha = 0.12 * (1.0 - smooth(6.0, 18.0, pose.paws[i].y));
                if alpha > 0.01 {
                    let g = space.seen(vec3(pose.paws[i].x, 0.0, pose.paws[i].z));
                    self.pads.push([g.x, g.y, 4.8 * (0.65 + 0.35 * alpha / 0.12), alpha]);
                }
            }
        }
        beziers
    }

    fn tail(&mut self, cat: &Cat, rig: &Rig, space: &CatSpace, pose: &Pose) -> [Vec3; pose::TAIL + 1] {
        let n = pose::TAIL;
        let seg_len = pose::TAIL_LENGTH * rig.tail.length * (1.0 - 0.58 * cat.ball) / n as f32;
        let mut pts = [Vec3::ZERO; pose::TAIL + 1];
        let mut cur = pose.pelvis + vec3(0.0, mix(2.0, -2.0, cat.ball), mix(-11.5, -6.5, cat.ball));
        pts[0] = cur;
        let wave_phase = cat.phase(3.0);
        for i in 0..n {
            let u0 = i as f32 / n as f32;
            let u1 = (i + 1) as f32 / n as f32;
            let wv = (wave_phase - u0 * 3.5).sin() * pose.tail_wave * (0.2 + 0.8 * u0);
            let elev = pose.tail_lift + pose.tail_curl_up * u0.powf(1.2) + wv;
            let side = pose.tail_side + pose.tail_curl_side * u0.powf(1.15);
            let dir = vec3(elev.cos() * side.sin(), elev.sin(), -elev.cos() * side.cos());
            let r0 = tail_radius(rig, u0);
            let r1 = tail_radius(rig, u1);
            let rests = if rig.tail.radius.is_some() { (r1 * 0.9).max(2.6) } else { 2.6 };
            let floor_y = mix(rests, -40.0, smooth(0.05, 0.35, cat.ball));
            let mut next = cur + dir * seg_len;
            next.y = next.y.max(floor_y);
            pts[i + 1] = next;

            let prim = make_capsule(space.point(cur), r0, space.point(next), r1, Part::Tail);
            let at_tip = rig.colors.tail_tip.is_some() && i * 10 >= n * 7;
            self.push_prim(if at_tip { prim.colored(TAIL_TIP).over() } else { prim });
            cur = next;
        }
        pts
    }

    /// Adds the pet's own solids. `place` tells where one on a bone goes, what
    /// part of the body that is, and which group it has its color from.
    fn add_parts(&mut self, parts: &[pet::Part], place: impl Fn(Bone, Vec3) -> (Vec3, Part, usize)) {
        for part in parts {
            for side in if part.mirror { &[1.0, -1.0][..] } else { &[1.0] } {
                let at = |p: [f32; 3]| place(part.on, vec3(p[0] * side, p[1], p[2]));
                let (from, on, bare) = at(part.from);
                let to = part.to.map_or(from, |to| at(to).0);
                let group = self.group_of(part, bare);
                let prim = make_capsule(from, part.radius, to, part.radius_to.unwrap_or(part.radius), on);
                self.push_prim(prim.colored(group).extra());
            }
        }
    }

    /// The tabby stripes on the cheeks and the forehead, `wider` than usual by so much.
    fn face_stripes(&mut self, color: Color, head: &HeadFrame, wider: f32, loading: f32) {
        // 1. Two curved cheek stripes on each side of the face.
        for sx in [1.0f32, -1.0] {
            for (az0, el0, az1, el1, hw) in [
                (0.95f32, -0.04f32, 1.46f32, -0.24f32, 1.40f32),
                (0.92, -0.34, 1.38, -0.64, 1.25),
            ] {
                let sample = |s: f32| {
                    let spot = head.spot(sx, mix(az0, az1, s), mix(el0, el1, s));
                    (spot.seen(0.0, 0.0), spot.faces())
                };
                let (p0, z0) = sample(0.0);
                let (p1, z1) = sample(0.5);
                let (p2, z2) = sample(1.0);
                if z1 > 0.08 && z0.min(z2) > -0.18 {
                    self.leaf_stripe([p0, p1, p2], hw + wider, color, 0.92, Part::Skull.bit());
                }
            }
        }

        // 2. Three smooth forehead M-stripes.
        let fh_alpha = 0.92 * (1.0 - loading * 0.85);
        if fh_alpha > 0.05 {
            for (az, el0, el1, hw) in
                [(-0.27f32, 0.42f32, 0.94f32, 1.35f32), (0.0, 0.38, 1.02, 1.45), (0.27, 0.42, 0.94, 1.35)]
            {
                let sample = |s: f32| {
                    let spot = head.spot(1.0, az, mix(el0, el1, s));
                    (spot.seen(0.0, 0.0), spot.faces())
                };
                let (p0, z0) = sample(0.0);
                let (p1, z1) = sample(0.5);
                let (p2, z2) = sample(1.0);
                if z0.max(z1).max(z2) > 0.02 {
                    self.leaf_stripe([p0, p1, p2], hw + wider, color, fh_alpha, Part::Skull.bit());
                }
            }
        }
    }

    #[expect(clippy::too_many_arguments, reason = "smooth curved leaf orange tabby markings")]
    fn stripes(
        &mut self,
        color: Color,
        rig: &Rig,
        trunk: &Trunk,
        head: &HeadFrame,
        leg_beziers: &[(Vec3, Vec3, Vec3); 4],
        tail_pts: &[Vec3; pose::TAIL + 1],
        loading: f32,
    ) {
        let space = &trunk.space;
        // 1. Five curved dorsal-wrapped tabby stripes on each flank (smooth pointed LEAF strokes!).
        for (u, half_w) in [(0.08f32, 1.65f32), (0.27, 1.85), (0.48, 1.95), (0.69, 1.85), (0.89, 1.55)] {
            for flank in [-1.0f32, 1.0] {
                let (p0, z0) = trunk.skin(u, flank * 0.12);
                let (p1, z1) = trunk.skin(u, flank * 0.76);
                let (p2, z2) = trunk.skin(u, flank * 1.42);
                if z0.max(z1).max(z2) > -0.08 {
                    self.leaf_stripe([p0, p1, p2], half_w, color, 0.94, Part::Body.bit());
                }
            }
        }

        // 2. The face.
        self.face_stripes(color, head, 0.0, loading);

        // 3. Two smooth bands on each leg.
        let leg_parts = [Part::LegFL, Part::LegFR, Part::LegBL, Part::LegBR];
        for (i, &(r0, k0, p0)) in leg_beziers.iter().enumerate() {
            let sx = if i % 2 == 0 { 1.0 } else { -1.0 };
            for t in [0.52f32, 0.80] {
                let c = quad_bez(r0, k0, p0, t);
                let rad = if i < 2 { mix(7.4, 5.1, t) } else { mix(9.0, 5.1, t) } * rig.shape.leg_width;
                let on = |a: f32| {
                    let off = vec3(sx * rad * a.cos(), 0.0, rad * a.sin());
                    (space.seen(c + off), seen_world(space.dir(off.normalize_or_zero())).z)
                };
                let (q0, z0) = on(-1.15);
                let (q1, z1) = on(0.0);
                let (q2, z2) = on(1.15);
                if z0.max(z1).max(z2) > -0.08 {
                    self.leaf_stripe([q0, q1, q2], 1.40, color, 0.90, leg_parts[i].bit());
                }
            }
        }

        // 4. Four tail rings + dark tail tip.
        for idx_f in [2.5f32, 4.7, 6.9, 9.1, 11.2] {
            let i0 = (idx_f.floor() as usize).min(pose::TAIL - 1);
            let frac = idx_f - i0 as f32;
            let c = tail_pts[i0].lerp(tail_pts[i0 + 1], frac);
            let tan = (tail_pts[i0 + 1] - tail_pts[i0]).normalize_or_zero();
            let mut perp = tan.cross(Vec3::Z);
            if perp.length() < 0.1 {
                perp = tan.cross(Vec3::X);
            }
            perp = perp.normalize_or_zero();
            let perp2 = tan.cross(perp).normalize_or_zero();
            let r = tail_radius(rig, idx_f / pose::TAIL as f32);
            let hw = if idx_f > 10.5 { 2.5 } else { 1.65 };
            let on = |a: f32| {
                let mut pc = space.seen(c + perp * (a.cos() * r * 1.15) + perp2 * (a.sin() * r * 1.15));
                pc.z += 1.4;
                pc
            };
            self.leaf_stripe([on(-1.55), on(0.0), on(1.55)], hw, color, 0.92, Part::Tail.bit());
        }
    }

    /// The pet's own marks, on the head and, if there is one, on the body.
    fn painted(&mut self, marks: &[pet::Mark], head: &HeadFrame, trunk: Option<&Trunk>) {
        for mark in marks {
            let Hex(color) = mark.color;
            for &side in if mark.mirror { &[1.0f32, -1.0][..] } else { &[1.0] } {
                // Where `at` is, `right` and `up` from it, and how much it faces the camera.
                let on = |at: [f32; 2], right: f32, up: f32| -> Option<(Vec3, f32)> {
                    match mark.on {
                        Surface::Head => {
                            let spot = head.spot(side, at[0].to_radians(), at[1].to_radians());
                            Some((spot.seen(right, up), spot.faces()))
                        }
                        Surface::Body => {
                            let trunk = trunk?;
                            let long = (trunk.spine[2] - trunk.spine[0]).length().max(8.0);
                            let angle = side * at[1].to_radians() + up / trunk.radius(at[0].clamp(0.0, 1.0));
                            // The ends are as far around as half a turn of their radius.
                            let place = at[0] + right / long;
                            Some(trunk.skin(place.clamp(-0.5, 1.5), angle))
                        }
                    }
                };
                let mask = match mark.on {
                    Surface::Head => Part::Skull.bit() | ON_SKULL,
                    Surface::Body => Part::Body.bit() | ON_BODY,
                };
                match (mark.shape, mark.size, mark.to) {
                    (MarkShape::Oval, Some([rx, ry]), _) => {
                        let (Some((mid, faces)), Some((a, _)), Some((b, _))) =
                            (on(mark.at, 0.0, 0.0), on(mark.at, rx, 0.0), on(mark.at, 0.0, ry))
                        else {
                            continue;
                        };
                        let alpha = mark.opacity * smooth(-0.05, 0.2, faces);
                        if alpha > 0.01 {
                            self.ellipse([DISC, 0.0], [mid, a - mid, b - mid], color, alpha, mask);
                        }
                    }
                    (MarkShape::Stripe, _, Some(to)) => {
                        let between = [0, 1].map(|i| (mark.at[i] + to[i]) / 2.0);
                        let (Some(a), Some(b), Some(c)) =
                            (on(mark.at, 0.0, 0.0), on(between, 0.0, 0.0), on(to, 0.0, 0.0))
                        else {
                            continue;
                        };
                        let alpha = mark.opacity * smooth(-0.1, 0.1, a.1.max(b.1).max(c.1));
                        if alpha > 0.01 {
                            self.leaf_stripe([a.0, b.0, c.0], mark.width.unwrap_or(1.4), color, alpha, mask);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn face(&mut self, cat: &Cat, head: &HeadFrame, rig: &Rig) {
        let colors = &rig.colors;
        let (Hex(eye), Hex(lid)) = (colors.eye, colors.lid);
        let open = cat.pose.eye_open.clamp(0.06, 1.18);
        let happy = cat.pose.eye_happy > 0.5 || cat.purr > 0.5 || cat.meow.is_some();
        let asleep = cat.sleep > 0.55 || cat.ball > 0.7;
        let size = rig.eyes.size;
        let r_eye = 5.6 * HEAD_SCALE * size; // 4.48

        for sx in [1.0f32, -1.0] {
            let spot = head.spot(sx, 0.485 * rig.eyes.spread, 0.12 + rig.eyes.up.to_radians());
            let n_z = spot.faces();
            let alpha = smooth(0.08, 0.26, n_z);
            if alpha < 0.02 {
                continue;
            }
            let foreshorten = (n_z * 1.15).clamp(0.35, 1.0);
            let stroke_w = 1.5 * (0.45 + 0.55 * foreshorten) * size.max(0.7);

            if cat.dizzy > 0.3 {
                let mut prev = None;
                for i in 0..=18 {
                    let t = i as f32 / 18.0;
                    let ang = t * 1.75 * TAU + cat.phase(7.0);
                    let rr = (0.4 + 4.1 * t) * size;
                    let pt = spot.seen(ang.cos() * rr, ang.sin() * rr);
                    if let Some(p) = prev {
                        self.push_stroke(stroke(p, 0.55, pt, 0.55, eye, alpha, Part::Skull.bit()));
                    }
                    prev = Some(pt);
                }
            } else if happy || asleep {
                let bow = if happy { 1.0 } else { -1.0 };
                let mut prev = None;
                for i in 0..=6 {
                    let u = i as f32 / 6.0 * 2.0 - 1.0;
                    let off_r = u * r_eye * 0.92;
                    let off_u = bow * (1.0 - u * u).max(0.0).sqrt() * r_eye * 0.55 - 0.5 * bow;
                    let pt = spot.seen(off_r, off_u);
                    if let Some(p) = prev {
                        self.push_stroke(stroke(p, stroke_w * 0.55, pt, stroke_w * 0.55, lid, alpha, Part::Skull.bit()));
                    }
                    prev = Some(pt);
                }
            } else if let Some(Hex(pupil)) = colors.pupil {
                self.skull_disc(&spot, Vec2::ZERO, vec2(r_eye, r_eye * open), eye, alpha);
                let px = cat.pose.look.x * 1.45 * size;
                let py = cat.pose.look.y * 1.25 * size;
                self.skull_disc(&spot, vec2(px, py), vec2(r_eye * 0.72, r_eye * 0.72 * open), pupil, alpha);
                if open > 0.45 {
                    let glint = spot.seen(px - 0.9 * size, py + size) + Vec3::Z;
                    let r = 0.95 * size;
                    self.ellipse([DISC, 0.0], [glint, Vec3::X * r, Vec3::Y * r], WHITE, alpha, Part::Skull.bit());
                }
            } else {
                self.skull_ring(&spot, vec2(r_eye, r_eye * open), stroke_w * 0.55, eye, alpha);
            }
        }

        let meow = cat.meow.map_or(0.0, |t| smooth(0.0, 0.15, t) * (1.0 - smooth(0.75, 1.05, t)));
        let mouth = meow.max(cat.mouth);
        let mut spot = head.spot(1.0, 0.0, -0.34);
        if mouth > 0.04 && spot.faces() > 0.15 {
            let size = rig.mouth.size;
            spot.lift = vec3(0.0, rig.mouth.up, rig.mouth.forward);
            self.skull_disc(&spot, Vec2::ZERO, vec2(3.2, 3.6 * mouth) * size, colors.mouth.0, 1.0);
            self.skull_disc(&spot, vec2(0.0, -1.2 * mouth) * size, vec2(2.2, 1.8 * mouth) * size, TONGUE, 1.0);
            if mouth > 0.35 {
                for sx in [-1.5f32, 1.5] {
                    let a = spot.seen(sx * size, 2.2 * mouth * size);
                    let b = spot.seen(sx * 0.85 * size, 0.5 * mouth * size);
                    self.push_stroke(stroke(a, 0.75 * size, b, 0.25, WHITE, 1.0, Part::Skull.bit()));
                }
            }
        }

        if cat.loading > 0.02 {
            let spot = head.spot(1.0, 0.0, 0.78);
            if spot.faces() > 0.08 {
                for i in 0..8 {
                    let a = i as f32 * TAU / 8.0;
                    let age = (cat.round(1.15) + i as f32 / 8.0).fract();
                    let from = spot.seen(a.cos() * 3.0, a.sin() * 3.0);
                    let to = spot.seen(a.cos() * 5.8, a.sin() * 5.8);
                    let alpha = (0.18 + 0.82 * age) * cat.loading;
                    self.push_stroke(stroke(from, 0.85, to, 0.85, WHITE, alpha, Part::Skull.bit()));
                }
            }
        }
    }

    fn effects(&mut self, cat: &Cat, head: Vec2) {
        let mut flat = |shape: &[(Vec2, f32, Vec2, f32)], color: Color, alpha: f32, rim: f32| {
            for (more, col) in [(rim, STICKER), (0.0, color)].into_iter().skip(usize::from(rim == 0.0)) {
                for &(a, ra, b, rb) in shape {
                    self.push_stroke(stroke(a.extend(0.0), ra + more, b.extend(0.0), rb + more, col, alpha, 0));
                }
            }
        };

        if cat.sleep > 0.6 {
            for i in 0..3 {
                let t = (cat.round(1.0 / 3.2) + i as f32 / 3.0).fract();
                let c = head + vec2(10.0 + 12.0 * t, -20.0 - 26.0 * t);
                let r = 1.6 + 3.0 * t;
                let p = |x: f32, y: f32| c + vec2(x, y - x * 0.22) * r;
                let (w, corners) = (0.75, [p(-0.8, -1.0), p(0.8, -1.0), p(-0.8, 1.0), p(0.8, 1.0)]);
                let shape = [0, 1, 2].map(|k| (corners[k], w, corners[k + 1], w));
                flat(&shape, GREY, (t * PI).sin().min(0.8) * 1.2 * smooth(0.6, 1.0, cat.sleep), 1.1);
            }
        }

        let hearts = cat.purr.max(cat.hearts);
        if hearts > 0.02 {
            for i in 0..3 {
                let t = (cat.round(1.0 / 1.3) + i as f32 / 3.0).fract();
                let c = head + vec2([-17.0, 15.0, 21.0][i], -14.0 - 24.0 * t);
                let r = (1.4 + 1.1 * (i % 2) as f32) * smooth(0.0, 0.25, t) * hearts;
                let heart = [-1.0, 1.0].map(|s| (c + vec2(s * 0.95, -0.6) * r, r, c + vec2(0.0, 1.9) * r, 0.2));
                flat(&heart, AMBER, 1.0 - smooth(0.7, 1.0, t), 1.3);
            }
        }
        if cat.purr > 0.02 {
            for s in [-1.0, 1.0] {
                for k in 0..3 {
                    let x = 28.0 + 3.0 * k as f32 + cat.phase(40.0).sin() * 0.7;
                    let p = |y: f32| vec2(s * (x - y * y * 0.022), y - 27.0);
                    let arc = [-7.5, -2.5, 2.5].map(|y| (p(y), 0.55, p(y + 5.0), 0.55));
                    flat(&arc, GREY, [0.35, 0.75, 0.35][k] * cat.purr, 0.0);
                }
            }
        }

        if cat.impact > 0.02 && cat.fall == 0.0 {
            let point = to_screen(cat.target() - cat.at, 0.0);
            let prog = 1.0 - cat.impact.powf(0.7);
            let r0 = mix(5.5, 13.0, prog);
            let r1 = mix(11.5, 19.5, prog);
            for i in 0..6 {
                let ang = i as f32 * TAU / 6.0 + 0.35;
                let out = vec2(ang.cos(), ang.sin() * 0.55);
                flat(&[(point + out * r0, 0.9, point + out * r1, 0.9)], GREY, cat.impact, 0.9);
            }
        }

        let stars = cat.dizzy.max(cat.stars);
        if stars > 0.02 {
            for i in 0..5 {
                let a = cat.phase(4.0) + i as f32 * TAU / 5.0;
                let c = head + vec2(a.cos() * 20.0, a.sin() * 6.0 - 20.0 - 8.0 * cat.fall);
                for (r, color) in [(4.4, STICKER), (2.9, AMBER)] {
                    self.push_stroke(Stroke {
                        a: [c.x, c.y, 0.0, r * stars],
                        b: [c.x, c.y, 0.0, 0.0],
                        color: [color[0], color[1], color[2], 1.0],
                        more: [STAR, 0.0, 0.0, 0.0],
                    });
                }
            }
        }

        if let Some((text, open)) = cat.says()
            && open > 0.02
        {
            self.bubble(head, text, open);
        }
    }

    fn bubble(&mut self, head: Vec2, text: &str, open: f32) {
        let long = text.chars().map(|c| letter(c).0 + LETTER_GAP).sum::<f32>() - LETTER_GAP;
        let c = vec2(head.x * 0.75 + 12.0, head.y - 38.0);
        let step = (c - head) * vec2(0.35, 1.0);
        for (t, r) in [(0.50, 1.6), (0.65, 2.4)] {
            for (more, color) in [(2.1, STICKER), (1.0, INK), (0.0, WHITE)] {
                self.disc2(head + step * t, Vec2::splat((r + more) * open), color, 1.0);
            }
        }
        for (more, color) in [(1.0, STICKER), (0.0, INK), (-1.25, WHITE)] {
            self.disc2(c, (vec2((long * 0.42 + 5.5).max(13.0), 9.0) + more) * open, color, 1.0);
        }
        self.write(c + vec2((0.9 - long / 2.0) * 0.84, 0.0) * open, text, open);
    }

    /// Writes `text` from `at` on, half as high above it as below.
    fn write(&mut self, at: Vec2, text: &str, size: f32) {
        let mut x = 0.0;
        for (wide, lines) in text.chars().map(letter) {
            let place = |&(px, py): &(f32, f32)| {
                (at + vec2(x + px * wide, (py - 0.5) * 7.4) * 0.84 * size).extend(0.0)
            };
            for pair in lines.iter().flat_map(|line| line.windows(2)) {
                let r = 0.72 * size;
                self.push_stroke(stroke(place(&pair[0]), r, place(&pair[1]), r, INK, 1.0, 0));
            }
            x += wide + LETTER_GAP;
        }
    }

    /// Clean standalone cat-head badge (skull + ears + face, no cropped torso) for menu bar / tray icons.
    pub fn tray_icon(rig: &Rig) -> Self {
        let cat = Cat::portrait();
        let mut pose = cat.pose;
        pose.head = Vec3::ZERO;
        pose.head_yaw = 0.0;
        pose.head_pitch = 0.0;
        pose.head_roll = 0.0;
        pose.look = Vec2::ZERO;
        let space = CatSpace::new(FRAC_PI_2, &pose, 0.0, 0.0, 0.0);
        let size = vec3(rig.shape.head_width, rig.shape.head_height, rig.shape.head_depth);
        let head = HeadFrame { origin: Vec3::ZERO, ..HeadFrame::new(space, Vec3::ZERO, size, &pose) };
        let mut fig = Figure {
            prims: Vec::with_capacity(8),
            strokes: Vec::with_capacity(32),
            outline_w: 2.8,
            ..Default::default()
        };
        let parts: Vec<pet::Part> = rig.parts.iter().filter(|p| p.on == Bone::Head).cloned().collect();
        fig.paint(&rig.colors, &parts);
        fig.skull(&head);
        fig.ears(&head, rig, &pose, 0.0);
        fig.add_parts(&parts, |_, at| (head.place(at), Part::Skull, Part::Skull as usize));
        if let Some(Hex(color)) = rig.colors.stripe {
            fig.face_stripes(color, &head, 0.05, 0.0);
        }
        fig.painted(&rig.marks, &head, None);
        fig.face(&cat, &head, rig);
        fig.marks = fig.strokes.len();
        fig
    }

    /// The pet of a sprite sheet, by itself.
    pub fn sprite_icon(atlas: &Atlas) -> Self {
        let (from, to) = atlas.frame(&Player::default());
        Figure { sprite: Some(Sprite { from, to }), ..Default::default() }
    }

    /// Cozy plush cat bed (猫窝) in the same cel-shaded die-cut sticker style as the cat.
    /// Centered at `(0, 0)` where the sleeping cat curls up; `scale` animates appear/disappear (`0..1`).
    pub fn cat_bed(scale: f32) -> Self {
        let s = scale.clamp(0.02, 1.15);
        const BOLSTER: Color = [0.937, 0.890, 0.816];     // #EFE3D0 warm oatmeal linen
        const BOLSTER_SHADE: Color = [0.855, 0.788, 0.690]; // #DAC9B0 inner rim shadow
        const BOLSTER_FOLD: Color = [0.808, 0.725, 0.616];  // #CEB99D soft quilting crease
        const PILLOW_DEEP: Color = [0.435, 0.557, 0.506];   // #6F8E81 recessed pillow rim
        const PILLOW: Color = [0.537, 0.659, 0.608];        // #89A89B muted sage inner cushion
        const PILLOW_HI: Color = [0.635, 0.753, 0.702];     // #A2C0B3 soft top highlight
        const TAG_BROWN: Color = [0.714, 0.525, 0.361];     // #B6865C woven front label
        const TAG_DOT: Color = [0.969, 0.945, 0.898];       // #F7F1E5 tiny label detail

        let mut fig = Figure {
            prims: Vec::with_capacity(20),
            strokes: Vec::with_capacity(24),
            fur: BOLSTER,
            line: BOLSTER_FOLD,
            outline_w: 3.1 * s.min(1.0),
            shadow_center: vec2(0.0, 5.0 * s),
            shadow_radii: vec2(50.0 * s, 21.5 * s),
            shadow_alpha: 0.15 * s.min(1.0),
            shadow_radius: 1.0,
            ball: 1.0,
            ..Default::default()
        };

        // 1. Plump bolster ring (16 smooth-min capsules) + solid center fill so interior marks stay inside fur.
        let center_y = -4.0 * s;
        let (rx, ry) = (40.0 * s, 17.0 * s);
        let ring_pt = |i: usize| -> (Vec2, f32) {
            let a = i as f32 * TAU / 16.0;
            let x = a.cos() * rx;
            let y = center_y + a.sin() * ry;
            // Puffier backrest (sin < 0), gently dipped front entry lip (sin > 0).
            let r = mix(10.4, 7.2, (a.sin() * 0.5 + 0.5).powf(1.4)) * s;
            (vec2(x, y), r)
        };
        for i in 0..16 {
            let (p0, r0) = ring_pt(i);
            let (p1, r1) = ring_pt((i + 1) % 16);
            fig.push_prim(Prim {
                a: [p0.x, p0.y, 0.0, r0],
                b: [p1.x, p1.y, 0.0, r1],
                c: [0.0, 0.0, 0.0, encode_meta(PRIM_CAPSULE, Part::Body)],
            });
        }
        fig.push_prim(Prim {
            a: [-19.0 * s, center_y, 0.0, 15.5 * s],
            b: [19.0 * s, center_y, 0.0, 15.5 * s],
            c: [0.0, 0.0, 0.0, encode_meta(PRIM_CAPSULE, Part::Body)],
        });

        // 2. Plush layered inner cushion & bolster shading (surface marks, no occlusion needed).
        fig.disc2(vec2(0.0, -3.2 * s), vec2(37.5 * s, 15.6 * s), BOLSTER_SHADE, 1.0);
        fig.disc2(vec2(0.0, -2.0 * s), vec2(34.0 * s, 13.8 * s), PILLOW_DEEP, 1.0);
        fig.disc2(vec2(0.0, -0.8 * s), vec2(32.5 * s, 12.6 * s), PILLOW, 1.0);
        fig.disc2(vec2(-2.0 * s, 0.2 * s), vec2(23.5 * s, 8.2 * s), PILLOW_HI, 0.72);

        // 3. Soft stuffed-bolster quilting folds along the outer rim.
        for ang_deg in [-148.0f32, -112.0, -68.0, -32.0, 26.0, 154.0] {
            let a = ang_deg.to_radians();
            let p_in = vec3(a.cos() * 34.5 * s, center_y + a.sin() * 14.5 * s, 25.0);
            let p_mid = vec3(a.cos() * 41.0 * s, center_y + a.sin() * 18.2 * s - 0.8 * s, 25.0);
            let p_out = vec3(a.cos() * 46.5 * s, center_y + a.sin() * 21.0 * s, 25.0);
            fig.leaf_stripe([p_in, p_mid, p_out], 1.15 * s, BOLSTER_FOLD, 0.85, 0);
        }

        // 4. Tiny woven label on the front entry rim with cute mini paw-dot accent.
        let tag_y = center_y + ry + 3.2 * s;
        fig.push_stroke(stroke(
            vec3(-3.6 * s, tag_y, 20.0),
            2.4 * s,
            vec3(3.6 * s, tag_y, 20.0),
            2.4 * s,
            TAG_BROWN,
            1.0,
            0,
        ));
        fig.disc2(vec2(0.0, tag_y + 0.5 * s), vec2(1.3 * s, 1.1 * s), TAG_DOT, 0.95);
        for (dx, dy) in [(-1.8f32, -0.8f32), (0.0, -1.2), (1.8, -0.8)] {
            fig.disc2(vec2(dx * s, tag_y + dy * s), vec2(0.55 * s, 0.55 * s), TAG_DOT, 0.95);
        }

        fig.marks = fig.strokes.len();
        fig
    }

    /// Dark letters from the origin to the right, as in the speech bubble.
    pub fn text(text: &str) -> Self {
        let mut fig = Figure::default();
        fig.write(Vec2::ZERO, text, 1.0);
        fig
    }

    /// Where the pointer is.
    pub fn dot() -> Self {
        let disc = |r: f32, color| stroke(Vec3::ZERO, r, Vec3::ZERO, r, color, 1.0, 0);
        Figure { strokes: vec![disc(4.7, STICKER), disc(3.2, INK)], ..Default::default() }
    }
}

/// How dark the ground under `cat` is.
fn shadow_alpha(cat: &Cat) -> f32 {
    0.14 * cat.pose.shadow_alpha.max(0.0) * if cat.is_settled_in_nest() { 0.45 } else { 1.0 }
}

/// How thick the tail is at `u`, from its root at 0 to its tip at 1.
fn tail_radius(rig: &Rig, u: f32) -> f32 {
    match rig.tail.radius {
        None => mix(4.6, 1.9, u.powf(0.88)),
        Some([root, middle, tip]) => {
            let through = root * (1.0 - u) * (1.0 - 2.0 * u) + middle * 4.0 * u * (1.0 - u) + tip * u * (2.0 * u - 1.0);
            through.max(0.8)
        }
    }
}

const LETTER_GAP: f32 = 2.7;

type Lines = &'static [&'static [(f32, f32)]];

/// How wide a letter is and the lines it is written with, from the left and the
/// top at 0 to the right and the bottom at 1.
fn letter(c: char) -> (f32, Lines) {
    const O: &[(f32, f32)] = &[
        (1.0, 0.5),
        (0.854, 0.854),
        (0.5, 1.0),
        (0.146, 0.854),
        (0.0, 0.5),
        (0.146, 0.146),
        (0.5, 0.0),
        (0.854, 0.146),
        (1.0, 0.5),
    ];
    const P: &[(f32, f32)] = &[(0.0, 1.0), (0.0, 0.0), (0.7, 0.0), (1.0, 0.27), (0.7, 0.54), (0.0, 0.54)];
    match c {
        'A' => (6.2, &[&[(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)], &[(0.2, 0.66), (0.8, 0.66)]]),
        'B' => (5.0, &[&[(0.0, 0.48), (0.7, 0.48), (0.92, 0.24), (0.7, 0.0), (0.0, 0.0), (0.0, 1.0), (0.75, 1.0), (1.0, 0.74), (0.7, 0.48)]]),
        'C' => (5.6, &[&[(1.0, 0.14), (0.6, 0.0), (0.18, 0.14), (0.0, 0.5), (0.18, 0.86), (0.6, 1.0), (1.0, 0.86)]]),
        'D' => (5.4, &[&[(0.0, 0.0), (0.0, 1.0), (0.55, 1.0), (0.9, 0.8), (1.0, 0.5), (0.9, 0.2), (0.55, 0.0), (0.0, 0.0)]]),
        'E' => (4.6, &[&[(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)], &[(0.0, 0.5), (0.85, 0.5)]]),
        'F' => (4.6, &[&[(1.0, 0.0), (0.0, 0.0), (0.0, 1.0)], &[(0.0, 0.5), (0.8, 0.5)]]),
        'G' => (5.8, &[&[(1.0, 0.14), (0.6, 0.0), (0.18, 0.14), (0.0, 0.5), (0.18, 0.86), (0.6, 1.0), (1.0, 0.86), (1.0, 0.54), (0.6, 0.54)]]),
        'H' => (5.4, &[&[(0.0, 0.0), (0.0, 1.0)], &[(1.0, 0.0), (1.0, 1.0)], &[(0.0, 0.5), (1.0, 0.5)]]),
        'I' => (0.6, &[&[(0.5, 0.0), (0.5, 1.0)]]),
        'J' => (4.0, &[&[(1.0, 0.0), (1.0, 0.74), (0.7, 1.0), (0.3, 1.0), (0.0, 0.78)]]),
        'K' => (5.0, &[&[(0.0, 0.0), (0.0, 1.0)], &[(1.0, 0.0), (0.0, 0.6)], &[(0.32, 0.42), (1.0, 1.0)]]),
        'L' => (4.4, &[&[(0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]]),
        'M' => (7.0, &[&[(0.0, 1.0), (0.12, 0.0), (0.5, 0.72), (0.88, 0.0), (1.0, 1.0)]]),
        'N' => (5.6, &[&[(0.0, 1.0), (0.0, 0.0), (1.0, 1.0), (1.0, 0.0)]]),
        'O' => (6.4, &[O]),
        'P' => (5.0, &[P]),
        'Q' => (6.4, &[O, &[(0.62, 0.68), (1.0, 1.06)]]),
        'R' => (5.2, &[P, &[(0.45, 0.54), (1.0, 1.0)]]),
        'S' => (4.8, &[&[(0.95, 0.14), (0.55, 0.0), (0.1, 0.1), (0.08, 0.36), (0.9, 0.62), (0.95, 0.86), (0.5, 1.0), (0.0, 0.88)]]),
        'T' => (5.4, &[&[(0.0, 0.0), (1.0, 0.0)], &[(0.5, 0.0), (0.5, 1.0)]]),
        'U' => (5.4, &[&[(0.0, 0.0), (0.0, 0.7), (0.25, 1.0), (0.75, 1.0), (1.0, 0.7), (1.0, 0.0)]]),
        'V' => (5.8, &[&[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]]),
        'W' => (7.0, &[&[(0.0, 0.0), (0.2, 1.0), (0.5, 0.3), (0.8, 1.0), (1.0, 0.0)]]),
        'X' => (5.2, &[&[(0.0, 0.0), (1.0, 1.0)], &[(1.0, 0.0), (0.0, 1.0)]]),
        'Y' => (5.4, &[&[(0.0, 0.0), (0.5, 0.5), (1.0, 0.0)], &[(0.5, 0.5), (0.5, 1.0)]]),
        'Z' => (5.0, &[&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]]),
        '!' => (1.0, &[&[(0.3, 0.0), (0.0, 0.62)], &[(0.0, 1.0), (0.01, 1.0)]]),
        '?' => (4.0, &[&[(0.0, 0.2), (0.3, 0.0), (0.75, 0.0), (1.0, 0.22), (0.9, 0.42), (0.5, 0.58), (0.5, 0.68)], &[(0.5, 1.0), (0.51, 1.0)]]),
        '~' => (5.0, &[&[(0.0, 0.58), (0.25, 0.4), (0.5, 0.5), (0.75, 0.6), (1.0, 0.42)]]),
        '.' => (0.6, &[&[(0.5, 1.0), (0.51, 1.0)]]),
        _ => (2.0, &[]),
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cat::Input;
    use crate::pet::{BUILT_IN, Look, Manner, Pet, busiest};
    use crate::signals::Shake;
    use std::{fs, path::Path, sync::Arc};

    const DT: f32 = 1.0 / 60.0;

    fn assert_valid(fig: &Figure, label: &str) {
        assert!(!fig.prims.is_empty(), "{label}: no primitives");
        assert!(fig.prims.len() <= MAX_PRIMS, "{label}: {} prims", fig.prims.len());
        assert!(fig.strokes.len() <= MAX_STROKES, "{label}: {} strokes", fig.strokes.len());
        assert!(fig.marks <= fig.strokes.len(), "{label}: marks out of range");
        for p in &fig.prims {
            assert!(
                p.a.iter().chain(&p.b).chain(&p.c).all(|v| v.is_finite()),
                "{label}: non-finite prim"
            );
        }
        for s in &fig.strokes {
            assert!(
                s.a.iter().chain(&s.b).chain(&s.color).chain(&s.more).all(|v| v.is_finite()),
                "{label}: non-finite stroke"
            );
        }
    }

    fn assert_all_valid(rig: &Rig, manner: &Arc<Manner>) {
        assert_valid(&Figure::of(&Cat::facing_viewer(manner.clone()), rig), "facing the viewer");
        assert_valid(&Figure::tray_icon(rig), "tray icon");

        let mut cat = Cat::new(Vec2::ZERO);
        cat.set_manner(manner.clone());
        let mut ptr = Vec2::ZERO;
        for step in 0..120 {
            ptr.x += 220.0 * DT;
            cat.update(DT, Input::at(ptr));
            if step % 20 == 0 {
                assert_valid(&Figure::of(&cat, rig), "gallop");
            }
        }
        let mut then = |label: &str, input: Input, steps: usize| {
            cat.update(DT, input);
            for _ in 0..steps {
                cat.update(DT, Input::at(ptr));
            }
            assert_valid(&Figure::of(&cat, rig), label);
        };
        then("both paws", Input { buttons: [false, false, true], ..Input::at(ptr) }, 16);
        then("meow", Input { meow: true, ..Input::at(ptr) }, 15);
        then("purr", Input { shake: Some(Shake::Gentle), ..Input::at(ptr) }, 60);
        then("dizzy", Input { shake: Some(Shake::Hard), ..Input::at(ptr) }, 70);
        then("sleep", Input::at(ptr), 2700);
        for (number, action) in manner.actions.iter().enumerate() {
            cat.perform(number);
            for _ in 0..12 {
                cat.update(DT, Input::at(ptr));
                assert_valid(&Figure::of(&cat, rig), action.on.name());
            }
        }
    }

    fn rig(pet: &Pet) -> &Rig {
        match &pet.look {
            Look::Rig(rig) => rig,
            Look::Sheet(_) => panic!("{} is not a rig", pet.id),
        }
    }

    #[test]
    fn builds_valid_figures_of_all_pets_in_all_poses() {
        for (id, _) in BUILT_IN {
            let pet = Pet::built_in(id).expect("a built-in pet");
            assert_all_valid(rig(&pet), &pet.manner);
        }
        for ears in ["pointed", "round", "floppy", "long", "none"] {
            let pet = Pet::from_toml("busy", &busiest(ears)).unwrap_or_else(|e| panic!("{e}"));
            assert_all_valid(rig(&pet), &pet.manner);
        }
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pets");
        for folder in fs::read_dir(examples).expect("there are examples") {
            let path = folder.expect("it can be read").path();
            if !path.is_dir() {
                continue;
            }
            let pet = Pet::open(&path).unwrap_or_else(|e| panic!("{e}"));
            assert_all_valid(rig(&pet), &pet.manner);
        }
        assert_valid(&Figure::cat_bed(1.0), "cat bed");
        let dot = Figure::dot();
        assert!(dot.prims.is_empty() && dot.strokes.len() == 2);
    }

    #[test]
    fn writes_every_letter_there_is() {
        for c in ('A'..='Z').chain("!?~.".chars()) {
            let fig = Figure::text(&c.to_string());
            assert!(!fig.strokes.is_empty(), "{c}");
        }
        assert!(Figure::text(" ").strokes.is_empty());
    }
}
