struct Prim {
    // Capsule: (ax, ay, az, ra); Ellip: (cx, cy, cz, max_r); Tri: (p0x, p0y, p0z, r_round).
    a: vec4f,
    // Capsule: (bx, by, bz, rb); Ellip: (mxx, mxy, myy, inv_pzz); Tri: (p1x, p1y, p1z, 0).
    b: vec4f,
    // Capsule: (0, 0, 0, meta); Ellip: (pxz, pyz, pzz, meta); Tri: (tipx, tipy, tipz, meta).
    // meta = part_id + kind * 16 + color_group * 64, + 1024 if it is not of the built-in skeleton.
    c: vec4f,
}

struct Stroke {
    a: vec4f,
    b: vec4f,
    color: vec4f,
    more: vec4f,
}

struct Scene {
    // (unit, prim_count, marks_count, total_strokes).
    view: vec4f,
    // (origin.x, origin.y, shadow_rx, shadow_ry).
    place: vec4f,
    // (shadow_cx, shadow_cy, shadow_alpha, crouch_g).
    shadow: vec4f,
    // (fur.rgb, outline_w).
    fur: vec4f,
    // (rim_line.rgb, pad_count).
    line: vec4f,
    // Ear tip 2D positions (left.x, left.y, right.x, right.y).
    ears: vec4f,
    // Tight cat-unit bounding box (min_x, min_y, max_x, max_y) for vertex quad culling.
    bounds: vec4f,
    // (inv_width_px, inv_height_px, ball, flags: 1 tinted, 2 extras, 4 loose ears, 8 sprite).
    screen: vec4f,
    // The cell of the sprite sheet, in its pixels, and where it goes, in units.
    sprite_from: vec4f,
    sprite_to: vec4f,
    // The color of each group.
    tints: array<vec4f, 16>,
    pads: array<vec4f, 4>,
    prims: array<Prim, 72>,
    strokes: array<Stroke, 192>,
}
@group(0) @binding(0) var<uniform> scene: Scene;
@group(1) @binding(0) var sheet: texture_2d<f32>;
@group(1) @binding(1) var smoothly: sampler;

const PRIM_CAPSULE: u32 = 0u;
const PRIM_ELLIP: u32 = 1u;
const PRIM_TRI: u32 = 2u;

const DISC = 1.0;
const STAR = 2.0;
const RING = 3.0;
const LEAF = 4.0;

const PART_BODY: u32 = 0u;
const PART_SKULL: u32 = 1u;
const PART_EAR_L: u32 = 2u;
const PART_EAR_R: u32 = 3u;
const PART_LEG_FL: u32 = 4u;
const PART_LEG_FR: u32 = 5u;
const PART_LEG_BL: u32 = 6u;
const PART_LEG_BR: u32 = 7u;
const PART_TAIL: u32 = 8u;

const TINTED: u32 = 1u;
const EXTRAS: u32 = 2u;
const LOOSE_EARS: u32 = 4u;
const SPRITE: u32 = 8u;

// In the tag of a primitive, and in the masks of the marks that are kept on a part.
const EXTRA: u32 = 1024u;
const ON_SKULL: u32 = 65536u;
const ON_BODY: u32 = 131072u;

const STICKER_COLOR = vec3f(0.965, 0.965, 0.953);

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let hi_x = i == 1u || i == 3u || i == 4u;
    let hi_y = i == 2u || i == 4u || i == 5u;
    let c = vec2f(
        select(scene.bounds.x, scene.bounds.z, hi_x),
        select(scene.bounds.y, scene.bounds.w, hi_y),
    );
    let at = c * scene.view.x + scene.place.xy;
    let ndc = vec2f(at.x * scene.screen.x * 2.0 - 1.0, 1.0 - at.y * scene.screen.y * 2.0);
    return vec4f(ndc, 0.0, 1.0);
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    if (k <= 1.0e-4) {
        return min(a, b);
    }
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

// Exact Euclidean SDF for an uneven tapered capsule (returns (dist, t)).
fn uneven_capsule(p: vec2f, pa: vec2f, pb: vec2f, ra: f32, rb: f32) -> vec2f {
    let ba = pb - pa;
    let l2 = dot(ba, ba);
    if (l2 < 1.0e-5) {
        return vec2f(length(p - pa) - max(ra, rb), 0.5);
    }
    let rr = ra - rb;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let v = p - pa;
    let y = dot(v, ba);
    let t = clamp(y * il2, 0.0, 1.0);
    if (a2 <= 1.0e-4) {
        let da = length(p - pa) - ra;
        let db = length(p - pb) - rb;
        return select(vec2f(db, 1.0), vec2f(da, 0.0), da < db);
    }
    let z = y - l2;
    let w = v * l2 - ba * y;
    let x2 = dot(w, w);
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = sign(rr) * rr * rr * x2;
    if (sign(z) * a2 * z2 > k) {
        return vec2f(sqrt(x2 + z2) * il2 - rb, 1.0);
    }
    if (sign(y) * a2 * y2 < k) {
        return vec2f(sqrt(x2 + y2) * il2 - ra, 0.0);
    }
    let d = (sqrt(x2 * a2 * il2) + y * rr) * il2 - ra;
    return vec2f(d, t);
}

// Exact Euclidean SDF to a 2D triangle minus smooth rounding radius `r`.
fn rounded_triangle(p: vec2f, p0: vec2f, p1: vec2f, p2: vec2f, r: f32) -> f32 {
    let e0 = p1 - p0;
    let e1 = p2 - p1;
    let e2 = p0 - p2;
    let v0 = p - p0;
    let v1 = p - p1;
    let v2 = p - p2;
    let pq0 = v0 - e0 * clamp(dot(v0, e0) / max(dot(e0, e0), 1.0e-5), 0.0, 1.0);
    let pq1 = v1 - e1 * clamp(dot(v1, e1) / max(dot(e1, e1), 1.0e-5), 0.0, 1.0);
    let pq2 = v2 - e2 * clamp(dot(v2, e2) / max(dot(e2, e2), 1.0e-5), 0.0, 1.0);
    let s = sign(e0.x * e2.y - e0.y * e2.x);
    let d0 = vec2f(dot(pq0, pq0), s * (v0.x * e0.y - v0.y * e0.x));
    let d1 = vec2f(dot(pq1, pq1), s * (v1.x * e1.y - v1.y * e1.x));
    let d2 = vec2f(dot(pq2, pq2), s * (v2.x * e2.y - v2.y * e2.x));
    let d = min(min(d0, d1), d2);
    return -sqrt(d.x) * sign(d.y) - r;
}

fn prim_sdf(p: vec2f, pr: Prim) -> f32 {
    let tag = u32(pr.c.w + 0.5);
    let kind = (tag >> 4u) & 3u;
    if (kind == PRIM_CAPSULE) {
        let pad = max(pr.a.w, pr.b.w) + 24.0;
        let lo = min(pr.a.xy, pr.b.xy) - pad;
        let hi = max(pr.a.xy, pr.b.xy) + pad;
        if (p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y) {
            return 1.0e4;
        }
        return uneven_capsule(p, pr.a.xy, pr.b.xy, pr.a.w, pr.b.w).x;
    }
    if (kind == PRIM_ELLIP) {
        let d = p - pr.a.xy;
        if (abs(d.x) > pr.a.w || abs(d.y) > pr.a.w) {
            return 1.0e4;
        }
        let q = pr.b.x * d.x * d.x + 2.0 * pr.b.y * d.x * d.y + pr.b.z * d.y * d.y;
        let gx = pr.b.x * d.x + pr.b.y * d.y;
        let gy = pr.b.y * d.x + pr.b.z * d.y;
        let gl = max(length(vec2f(gx, gy)), 1.0e-6);
        if (q > 1.0e-6) {
            let sq = sqrt(q);
            return (q - sq) / gl;
        }
        return -1.0 / sqrt(max(0.5 * (pr.b.x + pr.b.z), 1.0e-6));
    }
    let pad = pr.a.w + 24.0;
    let lo = min(min(pr.a.xy, pr.b.xy), pr.c.xy) - pad;
    let hi = max(max(pr.a.xy, pr.b.xy), pr.c.xy) + pad;
    if (p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y) {
        return 1.0e4;
    }
    return rounded_triangle(p, pr.a.xy, pr.b.xy, pr.c.xy, pr.a.w);
}

// How near the front of a primitive is; up to `soft` outside of it, how near its edge is.
fn prim_depth(p: vec2f, pr: Prim, soft: f32) -> f32 {
    let tag = u32(pr.c.w + 0.5);
    let kind = (tag >> 4u) & 3u;
    if (kind == PRIM_CAPSULE) {
        let rmax = max(pr.a.w, pr.b.w) + soft;
        let lo = min(pr.a.xy, pr.b.xy) - rmax;
        let hi = max(pr.a.xy, pr.b.xy) + rmax;
        if (p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y) {
            return -1.0e5;
        }
        let res = uneven_capsule(p, pr.a.xy, pr.b.xy, pr.a.w, pr.b.w);
        if (res.x < soft) {
            let c = mix(pr.a, pr.b, res.y);
            let away = length(p - c.xy);
            return c.z + sqrt(max(c.w * c.w - away * away, 0.0));
        }
        return -1.0e5;
    }
    if (kind == PRIM_ELLIP) {
        let d = p - pr.a.xy;
        if (abs(d.x) > pr.a.w || abs(d.y) > pr.a.w) {
            return -1.0e5;
        }
        let q = pr.b.x * d.x * d.x + 2.0 * pr.b.y * d.x * d.y + pr.b.z * d.y * d.y;
        // `q` grows twice as fast as the distance relative to the shortest radius.
        if (q < 1.0 + 2.0 * soft * sqrt(max(pr.b.x, pr.b.z))) {
            let b = pr.c.x * d.x + pr.c.y * d.y;
            let dz = (-b + sqrt(max((1.0 - q) * pr.c.z, 0.0))) * pr.b.w;
            return pr.a.z + dz;
        }
        return -1.0e5;
    }
    let r = pr.a.w + soft;
    let lo = min(min(pr.a.xy, pr.b.xy), pr.c.xy) - r;
    let hi = max(max(pr.a.xy, pr.b.xy), pr.c.xy) + r;
    if (p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y) {
        return -1.0e5;
    }
    let d = rounded_triangle(p, pr.a.xy, pr.b.xy, pr.c.xy, pr.a.w);
    if (d < soft) {
        // Interpolate 3D triangle plane depth via clamped barycentrics + subtle dome thickness.
        let v0 = pr.b.xy - pr.a.xy;
        let v1 = pr.c.xy - pr.a.xy;
        let v2 = p - pr.a.xy;
        let denom = v0.x * v1.y - v1.x * v0.y;
        var w1 = 0.33;
        var w2 = 0.33;
        if (abs(denom) > 1.0e-3) {
            w1 = clamp((v2.x * v1.y - v1.x * v2.y) / denom, 0.0, 1.0);
            w2 = clamp((v0.x * v2.y - v2.x * v0.y) / denom, 0.0, 1.0);
        }
        let w0 = max(1.0 - w1 - w2, 0.0);
        let sum = max(w0 + w1 + w2, 1.0e-4);
        let zp = (w0 * pr.a.z + w1 * pr.b.z + w2 * pr.c.z) / sum;
        return zp + sqrt(max(-d * 4.5, 0.0));
    }
    return -1.0e5;
}

fn hq_depth(p: vec2f, exclude_mask: u32, count: i32) -> f32 {
    var best = -1.0e5;
    for (var i = 0; i < count; i++) {
        let pr = scene.prims[i];
        let pid = u32(pr.c.w + 0.5) & 15u;
        if (((1u << pid) & exclude_mask) != 0u) {
            continue;
        }
        best = max(best, prim_depth(p, pr, 0.0));
    }
    return best;
}

// How much of what is at depth `z` the pet's own solids cover.
fn extra_cover(p: vec2f, z: f32, unit: f32, count: i32) -> f32 {
    var cover = 0.0;
    for (var i = 0; i < count; i++) {
        let pr = scene.prims[i];
        if ((u32(pr.c.w + 0.5) & EXTRA) != 0u && prim_depth(p, pr, 0.6 / unit) > z) {
            cover = max(cover, clamp(0.5 - prim_sdf(p, pr) * unit, 0.0, 1.0));
        }
    }
    return cover;
}

// The color of the fur at `p`: that of what is in front there, smooth at every edge.
fn tint(p: vec2f, unit: f32, count: i32) -> vec3f {
    var dist: array<f32, 16>;
    var depth: array<f32, 16>;
    for (var g = 0; g < 16; g++) {
        dist[g] = 1.0e4;
        depth[g] = -1.0e5;
    }
    for (var i = 0; i < count; i++) {
        let pr = scene.prims[i];
        let g = (u32(pr.c.w + 0.5) >> 6u) & 15u;
        let d = prim_sdf(p, pr);
        dist[g] = min(dist[g], d);
        if (d * unit < 0.6) {
            depth[g] = max(depth[g], prim_depth(p, pr, 0.7 / unit));
        }
    }

    // Where parts melt together nothing covers `p`, and the two nearest share it.
    var near = vec2u(0u, 0u);
    var far = vec2f(1.0e5, 1.0e5);
    for (var g = 0u; g < 16u; g++) {
        if (dist[g] < far.x) {
            near = vec2u(g, near.x);
            far = vec2f(dist[g], far.x);
        } else if (dist[g] < far.y) {
            near.y = g;
            far.y = dist[g];
        }
    }
    var color = mix(scene.tints[near.y].rgb, scene.tints[near.x].rgb, clamp(0.5 + (far.y - far.x) * unit * 0.5, 0.0, 1.0));

    // The three in front, from the back.
    var front = array<u32, 3>(16u, 16u, 16u);
    for (var n = 0; n < 3; n++) {
        var most = -1.0e4;
        for (var g = 0u; g < 16u; g++) {
            if (depth[g] > most && g != front[0] && g != front[1]) {
                most = depth[g];
                front[n] = g;
            }
        }
    }
    for (var n = 2; n >= 0; n--) {
        let g = front[n];
        if (g > 15u) {
            continue;
        }
        var cover = clamp(0.5 - dist[g] * unit, 0.0, 1.0);
        // Where one surface comes out of another, neither is quite in front.
        if (n < 2 && front[n + 1] < 16u) {
            let next = front[n + 1];
            let under = clamp(0.5 - dist[next] * unit, 0.0, 1.0);
            cover *= 1.0 - 0.5 * under * (1.0 - smoothstep(0.0, 0.9, depth[g] - depth[next]));
        }
        color = mix(color, scene.tints[g].rgb, cover);
    }
    return color;
}

// The frame of the sprite sheet at `p`, premultiplied.
fn frame(p: vec2f, unit: f32) -> vec4f {
    let to = scene.sprite_to;
    if (p.x < to.x || p.y < to.y || p.x > to.z || p.y > to.w) {
        return vec4f(0.0);
    }
    let cell = scene.sprite_from;
    let texels = (cell.zw - cell.xy) / (to.zw - to.xy);
    let level = clamp(log2(max(texels.x, texels.y) / unit), 0.0, f32(textureNumLevels(sheet) - 1u));
    // Stays off the neighboring cells by half a pixel of the smaller level.
    let edge = 0.5 * exp2(ceil(level));
    let at = clamp(cell.xy + (p - to.xy) * texels, cell.xy + edge, cell.zw - edge);
    return textureSampleLevel(sheet, smoothly, at / vec2f(textureDimensions(sheet)), level);
}

// The shadow on the ground and under each paw.
fn ground(p: vec2f) -> f32 {
    var dark = 0.0;
    if (scene.place.z > 0.0 && scene.place.w > 0.0) {
        let g = (p - scene.shadow.xy) / scene.place.zw;
        let gd = length(g);
        if (gd < 1.38) {
            dark = scene.shadow.z * (1.0 - smoothstep(0.45, 1.32, gd));
        }
    }
    let pads = i32(scene.line.w);
    for (var i = 0; i < pads; i++) {
        let g = scene.pads[i];
        let away = length(vec2f(p.x - g.x, (p.y - g.y) / 0.52)) - g.z;
        dark = max(dark, g.w * (1.0 - smoothstep(-3.0, 3.2, away)));
    }
    return dark;
}

fn safe_norm(g: vec2f) -> vec2f {
    let l = length(g);
    return select(vec2f(1.0, 0.0), g / l, l > 1.0e-5);
}

fn nearest(p: vec2f, s: Stroke) -> vec4f {
    let ab = s.b.xy - s.a.xy;
    let long = max(length(ab), 1.0e-3);
    let v = p - s.a.xy;
    let along = dot(v, ab) / long;
    let aside = abs(v.x * ab.y - v.y * ab.x) / long;
    let taper = s.a.w - s.b.w;
    let lean = taper / sqrt(max(long * long - taper * taper, 1.0e-4));
    return mix(s.a, s.b, clamp((along - aside * lean) / long, 0.0, 1.0));
}

// The distance to one half of a LEAF, from `start` on, and the depth there.
fn leaf_half(p: vec2f, s: Stroke, start: f32) -> vec2f {
    let ab = s.b.xyz - s.a.xyz;
    let bend = vec3f(s.more.y, s.b.w, s.more.z);
    var t = start + 0.25;
    for (var i = 0; i < 4; i++) {
        let off = s.a.xy + ab.xy * t + bend.xy * 4.0 * t * (1.0 - t) - p;
        let along = ab.xy + bend.xy * 4.0 * (1.0 - 2.0 * t);
        let steep = dot(along, along);
        let curve = max(steep - 8.0 * dot(off, bend.xy), 0.3 * steep + 1.0e-3);
        t = clamp(t - dot(off, along) / curve, start, start + 0.5);
    }
    let full = 4.0 * t * (1.0 - t);
    let c = s.a.xyz + ab * t + bend * full;
    return vec2f(length(p - c.xy) - s.a.w * sqrt(full), c.z);
}

fn five_points(at: vec2f, r: f32) -> f32 {
    let k1 = vec2f(0.809017, -0.587785);
    let k2 = vec2f(-k1.x, k1.y);
    var p = vec2f(abs(at.x), -at.y);
    p -= 2.0 * max(dot(k1, p), 0.0) * k1;
    p -= 2.0 * max(dot(k2, p), 0.0) * k2;
    p = vec2f(abs(p.x), p.y - r);
    let ba = 0.5 * vec2f(-k1.y, k1.x) - vec2f(0.0, 1.0);
    let h = clamp(dot(p, ba) / dot(ba, ba), 0.0, r);
    return length(p - ba * h) * sign(p.y * ba.x - p.x * ba.y);
}

fn shape(p: vec2f, s: Stroke) -> vec2f {
    if (s.more.x == DISC || s.more.x == RING) {
        let v = p - s.a.xy;
        let det = s.b.x * s.b.w - s.b.y * s.b.z;
        if (abs(det) < 1.0e-3) {
            return vec2f(1.0e5, -1.0e5);
        }
        let q = vec2f(v.x * s.b.w - v.y * s.b.z, v.y * s.b.x - v.x * s.b.y) / det;
        let l = length(q);
        let slope = vec2f(q.x * s.b.w - q.y * s.b.y, q.y * s.b.x - q.x * s.b.z) / (det * max(l, 1.0e-3));
        let sd = (l - 1.0) / max(length(slope), 1.0e-3);
        let z = s.a.z + dot(q, s.more.yz);
        if (s.more.x == RING) {
            return vec2f(abs(sd) - s.a.w, z);
        }
        return vec2f(sd, z);
    }
    if (s.more.x == STAR) {
        return vec2f(five_points(p - s.a.xy, s.a.w), s.a.z);
    }
    if (s.more.x == LEAF) {
        // Seen from the side, a stripe turns back over itself: each half has a
        // nearest point of its own, and the one in front hides the other.
        let one = leaf_half(p, s, 0.0);
        let two = leaf_half(p, s, 0.5);
        if (max(one.x, two.x) < 0.0) {
            return select(one, two, two.y > one.y);
        }
        return select(one, two, two.x < one.x);
    }
    let c = nearest(p, s);
    return vec2f(length(p - c.xy) - c.w, c.z);
}

fn over(under: vec4f, color: vec3f, alpha: f32) -> vec4f {
    let a = clamp(alpha, 0.0, 1.0);
    return vec4f(color * a, a) + under * (1.0 - a);
}

@fragment fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let unit = scene.view.x;
    let p = (at.xy - scene.place.xy) / unit;
    let prim_count = i32(scene.view.y);
    let marks = i32(scene.view.z);
    let all = i32(scene.view.w);
    let flags = u32(scene.screen.w + 0.5);
    let extras = (flags & EXTRAS) != 0u;

    var out = vec4f(0.0);

    if ((flags & SPRITE) != 0u) {
        out.a = ground(p);
        let shown = frame(p, unit);
        out = shown + out * (1.0 - shown.a);
    }
    if (prim_count > 0) {
        var d_body = 1.0e4;
        var d_skull = 1.0e4;
        var d_ear_l = 1.0e4;
        var d_ear_r = 1.0e4;
        var d_fl = 1.0e4;
        var d_fr = 1.0e4;
        var d_bl = 1.0e4;
        var d_br = 1.0e4;
        var d_tail = 1.0e4;

        // Every part uses continuous capsules/triangles -> zero pancake/bead scalloping!
        for (var i = 0; i < prim_count; i++) {
            let pr = scene.prims[i];
            let d = prim_sdf(p, pr);
            if (d > 80.0) {
                continue;
            }
            let pid = u32(pr.c.w + 0.5) & 15u;
            if (pid == PART_BODY) {
                d_body = smin(d_body, d, 2.2);
            } else if (pid == PART_SKULL) {
                d_skull = smin(d_skull, d, 1.4);
            } else if (pid == PART_EAR_L) {
                d_ear_l = smin(d_ear_l, d, 1.2);
            } else if (pid == PART_EAR_R) {
                d_ear_r = smin(d_ear_r, d, 1.2);
            } else if (pid == PART_LEG_FL) {
                d_fl = smin(d_fl, d, 1.5);
            } else if (pid == PART_LEG_FR) {
                d_fr = smin(d_fr, d, 1.5);
            } else if (pid == PART_LEG_BL) {
                d_bl = smin(d_bl, d, 1.5);
            } else if (pid == PART_LEG_BR) {
                d_br = smin(d_br, d, 1.5);
            } else {
                d_tail = smin(d_tail, d, 1.0);
            }
        }

        // Hardware 2x2 quad gradients in uniform control flow replace 4x35-prim finite-difference loops!
        let g_skull = vec2f(dpdx(d_skull), dpdy(d_skull));
        let g_fl = vec2f(dpdx(d_fl), dpdy(d_fl));
        let g_fr = vec2f(dpdx(d_fr), dpdy(d_fr));
        let g_bl = vec2f(dpdx(d_bl), dpdy(d_bl));
        let g_br = vec2f(dpdx(d_br), dpdy(d_br));
        let g_ear_l = vec2f(dpdx(d_ear_l), dpdy(d_ear_l));
        let g_ear_r = vec2f(dpdx(d_ear_r), dpdy(d_ear_r));

        // Smooth group union: ears melt cleanly into skull (k=3.2), head into body (k=4.2),
        // legs adapt to standing/crouching (E = 0.5 + 4.5*(1-g)), tail into hip (k=5.0).
        let leg_k = 0.5 + 4.5 * (1.0 - scene.shadow.w);
        let d_ears = min(d_ear_l, d_ear_r);
        let d_he = smin(d_skull, d_ears, 3.2);
        var d_fur = smin(d_body, d_he, 4.2);
        d_fur = smin(d_fur, d_fl, leg_k);
        d_fur = smin(d_fur, d_fr, leg_k);
        d_fur = smin(d_fur, d_bl, leg_k);
        d_fur = smin(d_fur, d_br, leg_k);
        d_fur = smin(d_fur, d_tail, 5.0);

        // Ultra-smooth organic sticker outline that stays crisp near the two ear tips.
        let d_tip = min(length(p - scene.ears.xy), length(p - scene.ears.zw));
        let tip_soft = smoothstep(4.0, 13.0, d_tip);
        let bonus = 2.6 * tip_soft;
        let d_he_out = smin(d_skull, d_ears, 3.2 + bonus * 0.65);
        var d_out = smin(d_body, d_he_out, 4.2 + bonus);
        d_out = smin(d_out, d_fl, leg_k + bonus * 0.6);
        d_out = smin(d_out, d_fr, leg_k + bonus * 0.6);
        d_out = smin(d_out, d_bl, leg_k + bonus * 0.6);
        d_out = smin(d_out, d_br, leg_k + bonus * 0.6);
        d_out = smin(d_out, d_tail, 5.0 + bonus);

        // Soft elliptical ground shadow + paw contact shadows.
        out.a = ground(p);

        // Soft drop halo + crisp #F6F6F3 die-cut sticker outline.
        let rim = scene.fur.w;
        out = over(out, vec3f(0.0), 0.09 * (1.0 - smoothstep(rim + 0.5, rim + 6.4, d_out)));
        out = over(out, STICKER_COLOR, clamp(0.5 - (d_out - rim) * unit, 0.0, 1.0));

        // Flat cel-shaded fur + curved leaf stripes + crisp sparse interior creases + eyes!
        let inside = clamp(0.5 - d_fur * unit, 0.0, 1.0);
        if (inside > 0.0) {
            var color = scene.fur.rgb;
            if ((flags & TINTED) != 0u) {
                color = tint(p, unit, prim_count);
            }

            // Curved pointed LEAF tabby stripes and painted marks (first pass under creases & eyes).
            for (var i = 0; i < marks; i++) {
                let s = scene.strokes[i];
                let mask = u32(s.more.w + 0.5);
                if (s.more.x == LEAF || mask >= ON_SKULL) {
                    let to = shape(p, s);
                    if (to.x * unit < 0.6) {
                        let occl = hq_depth(p, mask, prim_count);
                        if (to.y + 1.8 > occl) {
                            var alpha = clamp(0.5 - to.x * unit, 0.0, 1.0) * s.color.a;
                            if ((mask & ON_SKULL) != 0u) {
                                alpha *= clamp(0.5 - d_skull * unit, 0.0, 1.0);
                            } else if ((mask & ON_BODY) != 0u) {
                                alpha *= clamp(0.5 - d_body * unit, 0.0, 1.0);
                            }
                            if (extras) {
                                alpha *= 1.0 - extra_cover(p, to.y + 1.8, unit, prim_count);
                            }
                            color = mix(color, s.color.rgb, alpha);
                        }
                    }
                }
            }

            // Crisp sparse interior depth-discontinuity creases (smooth because primitives are continuous!).
            let inner_mask = smoothstep(0.9, 2.7, -d_fur);
            let ball_fade = 1.0 - smoothstep(0.45, 0.85, scene.screen.z);
            if (inner_mask > 0.02) {
                let stroke_half = 0.66;

                // Head overlap crease over neck/chest.
                if (abs(d_skull) < stroke_half + 1.0) {
                    let n = safe_norm(g_skull);
                    let mask_skull = 1u << PART_SKULL;
                    let mask_he = mask_skull | (1u << PART_EAR_L) | (1u << PART_EAR_R);
                    let z_self = hq_depth(p - n * 0.5, ~mask_skull, prim_count);
                    let z_other = hq_depth(p + n * 0.8, mask_he, prim_count);
                    let step = smoothstep(0.8, 5.0, z_self - z_other);
                    if (step > 0.05 && z_other > -1.0e4) {
                        let la = clamp(0.5 + (stroke_half - abs(d_skull)) * unit, 0.0, 1.0);
                        color = mix(color, scene.line.rgb, la * step * inner_mask * mix(0.45, 0.88, ball_fade));
                    }
                }

                // Four leg & ear overlap creases (skipped when tightly curled in a rolling ball).
                if (ball_fade > 0.02) {
                    let leg_ds = array<f32, 4>(d_fl, d_fr, d_bl, d_br);
                    let leg_gs = array<vec2f, 4>(g_fl, g_fr, g_bl, g_br);
                    let leg_pids = array<u32, 4>(PART_LEG_FL, PART_LEG_FR, PART_LEG_BL, PART_LEG_BR);
                    for (var k = 0; k < 4; k++) {
                        let dl = leg_ds[k];
                        if (abs(dl) < stroke_half + 1.0) {
                            let pid = leg_pids[k];
                            let n = safe_norm(leg_gs[k]);
                            let bit = 1u << pid;
                            let z_self = hq_depth(p - n * 0.5, ~bit, prim_count);
                            let z_other = hq_depth(p + n * 0.8, bit, prim_count);
                            let step = smoothstep(0.6, 3.6, z_self - z_other);
                            if (step > 0.05 && z_other > -1.0e4) {
                                let la = clamp(0.5 + (stroke_half - abs(dl)) * unit, 0.0, 1.0);
                                color = mix(color, scene.line.rgb, la * step * inner_mask * ball_fade * 0.84);
                            }
                        }
                    }

                    // Ear-to-ear crease (only above the skull where near ear overlaps far ear).
                    let ear_ds = array<f32, 2>(d_ear_l, d_ear_r);
                    let ear_gs = array<vec2f, 2>(g_ear_l, g_ear_r);
                    let ear_pids = array<u32, 2>(PART_EAR_L, PART_EAR_R);
                    let ear_tips = array<vec2f, 2>(scene.ears.xy, scene.ears.zw);
                    let loose = (flags & LOOSE_EARS) != 0u;
                    for (var k = 0; k < 2; k++) {
                        let de = ear_ds[k];
                        let tip_fade = smoothstep(5.0, 13.0, length(p - ear_tips[k]));
                        if (abs(de) < stroke_half + 1.0 && tip_fade > 0.02 && (loose || d_skull > -1.5)) {
                            let pid = ear_pids[k];
                            let n = safe_norm(ear_gs[k]);
                            let bit = 1u << pid;
                            let z_self = hq_depth(p - n * 0.5, ~bit, prim_count);
                            let z_other = hq_depth(p + n * 0.8, select(bit | (1u << PART_SKULL), bit, loose), prim_count);
                            let step = smoothstep(select(3.5, 0.6, loose), select(11.0, 3.6, loose), z_self - z_other);
                            if (step > 0.05 && z_other > -1.0e4) {
                                let la = clamp(0.5 + (stroke_half - abs(de)) * unit, 0.0, 1.0);
                                color = mix(color, scene.line.rgb, la * step * tip_fade * inner_mask * ball_fade * 0.80);
                            }
                        }
                    }
                }
            }

            // Eyes, pupils, catchlights, mouth, fangs, and loading spinner.
            for (var i = 0; i < marks; i++) {
                let s = scene.strokes[i];
                let mask = u32(s.more.w + 0.5);
                if (s.more.x != LEAF && mask < ON_SKULL) {
                    let to = shape(p, s);
                    if (to.x * unit < 0.6) {
                        var visible = true;
                        if (mask != 0u) {
                            let occl = hq_depth(p, mask, prim_count);
                            visible = to.y + 1.6 > occl;
                        }
                        if (visible) {
                            var alpha = clamp(0.5 - to.x * unit, 0.0, 1.0) * s.color.a;
                            if (extras) {
                                alpha *= 1.0 - extra_cover(p, to.y + 1.6, unit, prim_count);
                            }
                            color = mix(color, s.color.rgb, alpha);
                        }
                    }
                }
            }

            out = over(out, color, inside);
        }
    }

    // Screen-space effects (or standalone cursor dot).
    for (var i = marks; i < all; i++) {
        let s = scene.strokes[i];
        out = over(out, s.color.rgb, clamp(0.5 - shape(p, s).x * unit, 0.0, 1.0) * s.color.a);
    }
    return out;
}
