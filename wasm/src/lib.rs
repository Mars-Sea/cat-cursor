//! WebAssembly bindings exposing the exact OS-independent Cat Cursor engine
//! (`cat`, `figure`, `pet`, `pose`, `signals`, `sprite`, `volume`) to the browser.
//!
//! Uses a compact `extern "C"` ABI with zero-copy `Scene` uniform buffers
//! (16,224 bytes each, matching `src/figure.wgsl` and WebGL2 `std140` byte-for-byte).

use bytemuck::Zeroable;
use cat_cursor::{
    cat::{Activity, Cat, Input},
    figure::{Figure, GROUPS, MAX_PRIMS, MAX_STROKES, Prim, Stroke},
    pet::{Cue, Effect, Gait, Look, NestBadge, NestStyle, Pet, Trigger, validate_id},
    signals::{Shake, ShakeDetector},
    sprite::{Atlas, Player},
    volume::{Change, Volume},
};
use glam::{DVec2, Vec2, vec2};
use serde::Serialize;
use std::f32::consts::PI;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Scene {
    pub view: [f32; 4],
    pub place: [f32; 4],
    pub shadow: [f32; 4],
    pub fur: [f32; 4],
    pub line: [f32; 4],
    pub ears: [f32; 4],
    pub bounds: [f32; 4],
    pub screen: [f32; 4],
    pub sprite_from: [f32; 4],
    pub sprite_to: [f32; 4],
    pub tints: [[f32; 4]; GROUPS],
    pub pads: [[f32; 4]; 4],
    pub prims: [Prim; MAX_PRIMS],
    pub strokes: [Stroke; MAX_STROKES],
}

const _: () = assert!(size_of::<Scene>() == 16224);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FrameState {
    pub cat_x: f32,
    pub cat_y: f32,
    pub nest_open: f32,
    pub draw_nest: u32,
    pub draw_dot: u32,
    pub sound_cue: u32,
    pub sound_stop: u32,
    pub is_resting: u32,
    pub is_settled_in_nest: u32,
    pub activity: u32,
    pub posture: u32,
    pub atlas_version: u32,
    pub atlas_w: u32,
    pub atlas_h: u32,
    pub atlas_levels: u32,
    pub pad: u32,
}

#[derive(Default)]
struct SoundEvents {
    contact: bool,
    brushing: bool,
    fallen: bool,
    purring: bool,
    sleeping: bool,
    voice_wait: f32,
    current: Option<Cue>,
}

impl SoundEvents {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn step(&mut self, cat: &Cat, dt: f32, volume_changed: bool, enabled: bool) -> (u32, u32) {
        if !enabled
            || cat.feedback().silent
            || cat
                .volume
                .is_some_and(|v| matches!(v.change, Change::Muted | Change::ToggleMute) || v.level == Some(0.0))
        {
            let stopped = self.current.take().is_some();
            return (0, u32::from(stopped));
        }

        let cue = self.detect(cat, dt, volume_changed);
        let mut stop = false;
        if (self.current == Some(Cue::Purr) && !self.purring)
            || (self.current == Some(Cue::Sleep) && !self.sleeping)
        {
            self.current = None;
            stop = true;
        }
        if let Some(next) = cue {
            self.current = Some(next);
            return (cue_code(next), 1);
        }
        (0, u32::from(stop))
    }

    fn detect(&mut self, cat: &Cat, dt: f32, volume_changed: bool) -> Option<Cue> {
        let base = self.original(cat, dt, volume_changed);
        let f = cat.feedback();
        if f.silent {
            return None;
        }
        if let Some(&sound) = f.event_sounds.iter().rev().find_map(|(t, c)| cat.fired(*t).then_some(c)) {
            return (sound != Cue::Off).then_some(sound);
        }
        base.map(|c| f.sounds.get(&c).copied().unwrap_or(c)).filter(|c| *c != Cue::Off)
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

fn cue_code(cue: Cue) -> u32 {
    match cue {
        Cue::Off => 0,
        Cue::Meow => 1,
        Cue::Mew => 2,
        Cue::Pat => 3,
        Cue::Brush => 4,
        Cue::Fall => 5,
        Cue::Purr => 6,
        Cue::Sleep => 7,
    }
}

fn pack_scene(figure: &Figure, origin: Vec2, unit: f32, width_px: f32, height_px: f32) -> Scene {
    let mut scene = Scene::zeroed();
    let prim_count = figure.prims.len().min(MAX_PRIMS);
    let stroke_count = figure.strokes.len().min(MAX_STROKES);
    let shadow_on = f32::from(figure.shadow_radius > 0.0);
    scene.view = [unit, prim_count as f32, figure.marks as f32, stroke_count as f32];
    scene.place = [
        origin.x,
        origin.y,
        figure.shadow_radii.x * shadow_on,
        figure.shadow_radii.y * shadow_on,
    ];
    scene.shadow = [
        figure.shadow_center.x,
        figure.shadow_center.y,
        figure.shadow_alpha * shadow_on,
        figure.crouch_g,
    ];
    scene.fur = [figure.fur[0], figure.fur[1], figure.fur[2], figure.outline_w];
    scene.line = [figure.line[0], figure.line[1], figure.line[2], figure.pads.len().min(4) as f32];
    scene.ears = [figure.ear_tips[0].x, figure.ear_tips[0].y, figure.ear_tips[1].x, figure.ear_tips[1].y];
    scene.bounds = figure.bounds();
    let flags = [figure.tinted, figure.extras, figure.loose_ears, figure.sprite.is_some()];
    let flags: u32 = flags.iter().enumerate().map(|(i, &on)| u32::from(on) << i).sum();
    scene.screen = [1.0 / width_px.max(1.0), 1.0 / height_px.max(1.0), figure.ball, flags as f32];
    let sprite = figure.sprite.unwrap_or_default();
    (scene.sprite_from, scene.sprite_to) = (sprite.from, sprite.to);
    scene.tints = figure.tints.map(|[r, g, b]| [r, g, b, 1.0]);
    for (to_pad, from_pad) in scene.pads.iter_mut().zip(&figure.pads) {
        *to_pad = *from_pad;
    }
    scene.prims[..prim_count].copy_from_slice(&figure.prims[..prim_count]);
    scene.strokes[..stroke_count].copy_from_slice(&figure.strokes[..stroke_count]);
    scene
}

fn fitted_transform(bounds: [f32; 4], size_px: f32, fill: f32) -> (Vec2, f32) {
    let w = (bounds[2] - bounds[0]).max(1.0);
    let h = (bounds[3] - bounds[1]).max(1.0);
    let unit = (size_px * fill) / w.max(h);
    let mid = vec2((bounds[0] + bounds[2]) * 0.5, (bounds[1] + bounds[3]) * 0.5);
    let origin = vec2(size_px * 0.5, size_px * 0.5) - mid * unit;
    (origin, unit)
}

fn union_bounds(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

#[derive(Serialize)]
struct ActionMeta {
    on: String,
    seconds: f32,
    say: String,
    effect: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ValidationResult {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nest_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nest_badge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gait: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parts_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    marks_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sheet_size: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    actions: Vec<ActionMeta>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<String>,
}

fn effect_name(effect: Effect) -> &'static str {
    match effect {
        Effect::Spark => "spark",
        Effect::Ripple => "ripple",
        Effect::Notes => "notes",
        Effect::Leaves => "leaves",
        Effect::Hearts => "hearts",
        Effect::Stars => "stars",
        Effect::Burst => "burst",
    }
}

fn gait_name(gait: Gait) -> &'static str {
    match gait {
        Gait::Step => "step",
        Gait::Hop => "hop",
        Gait::Float => "float",
        Gait::Glide => "glide",
    }
}

fn nest_style_name(style: NestStyle) -> &'static str {
    match style {
        NestStyle::Cushion => "cushion",
        NestStyle::Box => "box",
        NestStyle::Basket => "basket",
        NestStyle::Grass => "grass",
        NestStyle::Cloud => "cloud",
        NestStyle::Pad => "pad",
    }
}

fn nest_badge_name(badge: NestBadge) -> &'static str {
    match badge {
        NestBadge::Paw => "paw",
        NestBadge::Star => "star",
        NestBadge::Heart => "heart",
        NestBadge::Flower => "flower",
        NestBadge::Bone => "bone",
        NestBadge::Bolt => "bolt",
        NestBadge::None => "none",
    }
}

fn meta_from_pet(pet: &Pet) -> ValidationResult {
    let (kind, parts_count, marks_count, sheet_size) = match &pet.look {
        Look::Rig(rig) => ("rig", Some(rig.parts.len()), Some(rig.marks.len()), None),
        Look::Sheet(atlas) => ("sheet", None, None, Some(atlas.size)),
    };
    let actions = pet
        .manner
        .actions
        .iter()
        .map(|a| ActionMeta {
            on: a.on.name().into(),
            seconds: a.seconds,
            say: a.say.clone(),
            effect: a.effect.map(|e| effect_name(e).into()),
        })
        .collect();
    ValidationResult {
        ok: true,
        error: None,
        id: Some(pet.id.clone()),
        name: Some(pet.name.clone()),
        author: Some(pet.author.clone()),
        description: Some(pet.description.clone()),
        voice: Some(pet.manner.voice.clone()),
        kind: Some(kind.into()),
        nest_style: Some(nest_style_name(pet.nest.style).into()),
        nest_badge: pet.nest.badge.map(|b| nest_badge_name(b).into()),
        gait: Some(gait_name(pet.manner.habits.gait).into()),
        parts_count,
        marks_count,
        sheet_size,
        actions,
        warnings: pet.manner.warnings(),
    }
}

fn err_result(msg: String) -> ValidationResult {
    ValidationResult {
        ok: false,
        error: Some(msg),
        id: None,
        name: None,
        author: None,
        description: None,
        voice: None,
        kind: None,
        nest_style: None,
        nest_badge: None,
        gait: None,
        parts_count: None,
        marks_count: None,
        sheet_size: None,
        actions: vec![],
        warnings: vec![],
    }
}

pub struct Engine {
    pet: Pet,
    cat: Cat,
    player: Player,
    shakes: ShakeDetector,
    sounds: SoundEvents,
    unit: f32,
    yarn_enabled: bool,
    swipe_to_nest: bool,
    sound_enabled: bool,
    loading: bool,
    nest_screen: Vec2,
    nest_open: f32,
    pending_volume: Option<Volume>,
    pending_shake: Option<Shake>,
    atlas_version: u32,
    pet_scene: Scene,
    nest_scene: Scene,
    dot_scene: Scene,
    frame: FrameState,
    preview_scene: Scene,
    preview_nest_scene: Scene,
    preview_atlas: Option<Atlas>,
    preview_has_nest: u32,
    last_json: Vec<u8>,
}

impl Engine {
    fn new() -> Self {
        let pet = Pet::built_in("orange").expect("built-in orange cat");
        let mut cat = Cat::new(vec2(320.0, 260.0));
        cat.set_manner(pet.manner.clone());
        Self {
            pet,
            cat,
            player: Player::default(),
            shakes: ShakeDetector::default(),
            sounds: SoundEvents::default(),
            unit: 0.9,
            yarn_enabled: true,
            swipe_to_nest: true,
            sound_enabled: false,
            loading: false,
            nest_screen: vec2(860.0, 520.0),
            nest_open: 0.0,
            pending_volume: None,
            pending_shake: None,
            atlas_version: 1,
            pet_scene: Scene::zeroed(),
            nest_scene: Scene::zeroed(),
            dot_scene: Scene::zeroed(),
            frame: FrameState::default(),
            preview_scene: Scene::zeroed(),
            preview_nest_scene: Scene::zeroed(),
            preview_atlas: None,
            preview_has_nest: 0,
            last_json: Vec::new(),
        }
    }

    fn set_json(&mut self, value: &impl Serialize) -> u32 {
        self.last_json = serde_json::to_vec(value).unwrap_or_default();
        self.last_json.len() as u32
    }

    fn install_pet(&mut self, pet: Pet) {
        self.cat.set_manner(pet.manner.clone());
        self.player = Player::default();
        self.sounds.reset();
        self.pet = pet;
        self.atlas_version = self.atlas_version.wrapping_add(1).max(1);
    }

    fn pack_preview(&mut self, pet: &Pet, mode: u32, size_px: f32) {
        self.preview_has_nest = 0;
        self.preview_nest_scene = Scene::zeroed();
        self.preview_atlas = None;

        match mode {
            // 0 = crisp head/sprite icon badge
            0 => {
                let fig = pet.icon();
                let (origin, unit) = fitted_transform(fig.bounds(), size_px, 0.80);
                self.preview_scene = pack_scene(&fig, origin, unit, size_px, size_px);
            }
            // 2 = nest + curled sleeping pet
            2 => {
                let mut cat = Cat::new(Vec2::ZERO);
                cat.set_manner(pet.manner.clone());
                cat.go_to_nest(Vec2::ZERO);
                for _ in 0..240 {
                    cat.update(1.0 / 60.0, Input::at(Vec2::ZERO));
                }
                let mut player = Player::default();
                player.step(&cat, 0.1);
                let nest_fig = pet.nest_figure(1.0);
                let pet_fig = pet.figure(&cat, &player);
                let bounds = union_bounds(nest_fig.bounds(), pet_fig.bounds());
                let (origin, unit) = fitted_transform(bounds, size_px, 0.84);
                self.preview_nest_scene = pack_scene(&nest_fig, origin, unit, size_px, size_px);
                self.preview_scene = pack_scene(&pet_fig, origin, unit, size_px, size_px);
                self.preview_has_nest = 1;
            }
            // 1 = facing viewer full body, 3 = relaxed 3/4 standing pose
            _ => {
                let mut cat = if mode == 1 {
                    Cat::facing_viewer(pet.manner.clone())
                } else {
                    let mut c = Cat::new(Vec2::ZERO);
                    c.set_manner(pet.manner.clone());
                    for _ in 0..45 {
                        c.update(1.0 / 60.0, Input::at(vec2(34.0, 12.0)));
                    }
                    c
                };
                if mode == 1 {
                    cat.update(1.0 / 60.0, Input::at(vec2(0.0, 40.0)));
                }
                let player = Player::default();
                let fig = pet.figure(&cat, &player);
                let (origin, unit) = fitted_transform(fig.bounds(), size_px, 0.80);
                self.preview_scene = pack_scene(&fig, origin, unit, size_px, size_px);
            }
        }
    }
}

fn bytes_to_str<'a>(ptr: *const u8, len: usize) -> Result<&'a str, String> {
    if len == 0 {
        return Ok("");
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(slice).map_err(|_| "invalid UTF-8 text".to_string())
}

fn bytes_slice<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        return &[];
    }
    unsafe { std::slice::from_raw_parts(ptr, len) }
}

// --- Memory management ---

#[unsafe(no_mangle)]
pub extern "C" fn wasm_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[unsafe(no_mangle)]
pub extern "C" fn wasm_dealloc(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        unsafe {
            let _ = Vec::from_raw_parts(ptr, 0, len.max(1));
        }
    }
}

// --- Engine lifecycle ---

#[unsafe(no_mangle)]
pub extern "C" fn engine_new() -> *mut Engine {
    Box::into_raw(Box::new(Engine::new()))
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_free(ptr: *mut Engine) {
    if !ptr.is_null() {
        unsafe {
            let _ = Box::from_raw(ptr);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_json_ptr(engine: *const Engine) -> *const u8 {
    unsafe { (*engine).last_json.as_ptr() }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_json_len(engine: *const Engine) -> u32 {
    unsafe { (*engine).last_json.len() as u32 }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_scene_size() -> u32 {
    size_of::<Scene>() as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_pet_scene_ptr(engine: *const Engine) -> *const u8 {
    unsafe { bytemuck::bytes_of(&(*engine).pet_scene).as_ptr() }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_nest_scene_ptr(engine: *const Engine) -> *const u8 {
    unsafe { bytemuck::bytes_of(&(*engine).nest_scene).as_ptr() }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_dot_scene_ptr(engine: *const Engine) -> *const u8 {
    unsafe { bytemuck::bytes_of(&(*engine).dot_scene).as_ptr() }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_frame_state_ptr(engine: *const Engine) -> *const FrameState {
    unsafe { &(*engine).frame as *const FrameState }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_atlas_level_ptr(engine: *const Engine, level: u32) -> *const u8 {
    unsafe {
        (*engine)
            .pet
            .atlas()
            .and_then(|a| a.levels.get(level as usize))
            .map_or(std::ptr::null(), |v| v.as_ptr())
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_atlas_level_len(engine: *const Engine, level: u32) -> u32 {
    unsafe {
        (*engine)
            .pet
            .atlas()
            .and_then(|a| a.levels.get(level as usize))
            .map_or(0, |v| v.len() as u32)
    }
}

// --- Pet loading & validation ---

#[unsafe(no_mangle)]
pub extern "C" fn engine_load_toml(
    engine: *mut Engine,
    id_ptr: *const u8,
    id_len: usize,
    text_ptr: *const u8,
    text_len: usize,
) -> u32 {
    let engine = unsafe { &mut *engine };
    let res = (|| -> Result<ValidationResult, String> {
        let id = bytes_to_str(id_ptr, id_len)?;
        let text = bytes_to_str(text_ptr, text_len)?;
        let pet = Pet::from_toml(id, text)?;
        let meta = meta_from_pet(&pet);
        engine.install_pet(pet);
        Ok(meta)
    })();
    match res {
        Ok(meta) => engine.set_json(&meta),
        Err(err) => engine.set_json(&err_result(err)),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_load_sheet(
    engine: *mut Engine,
    id_ptr: *const u8,
    id_len: usize,
    json_ptr: *const u8,
    json_len: usize,
    img_ptr: *const u8,
    img_len: usize,
) -> u32 {
    let engine = unsafe { &mut *engine };
    let res = (|| -> Result<ValidationResult, String> {
        let id = bytes_to_str(id_ptr, id_len)?;
        let json = bytes_to_str(json_ptr, json_len)?;
        let img = bytes_slice(img_ptr, img_len);
        let pet = Pet::from_sheet(id, json, img)?;
        let meta = meta_from_pet(&pet);
        engine.install_pet(pet);
        Ok(meta)
    })();
    match res {
        Ok(meta) => engine.set_json(&meta),
        Err(err) => engine.set_json(&err_result(err)),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_validate_toml(
    engine: *mut Engine,
    id_ptr: *const u8,
    id_len: usize,
    text_ptr: *const u8,
    text_len: usize,
    check_id: u32,
) -> u32 {
    let engine = unsafe { &mut *engine };
    let res = (|| -> Result<ValidationResult, String> {
        let id = bytes_to_str(id_ptr, id_len)?;
        if check_id != 0 {
            validate_id(id)?;
        }
        let text = bytes_to_str(text_ptr, text_len)?;
        let pet = Pet::from_toml(id, text)?;
        Ok(meta_from_pet(&pet))
    })();
    match res {
        Ok(meta) => engine.set_json(&meta),
        Err(err) => engine.set_json(&err_result(err)),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_validate_sheet(
    engine: *mut Engine,
    id_ptr: *const u8,
    id_len: usize,
    json_ptr: *const u8,
    json_len: usize,
    img_ptr: *const u8,
    img_len: usize,
    check_id: u32,
) -> u32 {
    let engine = unsafe { &mut *engine };
    let res = (|| -> Result<ValidationResult, String> {
        let id = bytes_to_str(id_ptr, id_len)?;
        if check_id != 0 {
            validate_id(id)?;
        }
        let json = bytes_to_str(json_ptr, json_len)?;
        let img = bytes_slice(img_ptr, img_len);
        let pet = Pet::from_sheet(id, json, img)?;
        Ok(meta_from_pet(&pet))
    })();
    match res {
        Ok(meta) => engine.set_json(&meta),
        Err(err) => engine.set_json(&err_result(err)),
    }
}

// --- Offscreen thumbnail & pose preview packing ---

#[unsafe(no_mangle)]
pub extern "C" fn engine_preview_toml(
    engine: *mut Engine,
    text_ptr: *const u8,
    text_len: usize,
    mode: u32,
    size_px: f32,
) -> u32 {
    let engine = unsafe { &mut *engine };
    let Ok(text) = bytes_to_str(text_ptr, text_len) else {
        return 0;
    };
    let Ok(pet) = Pet::from_toml("preview", text) else {
        return 0;
    };
    engine.pack_preview(&pet, mode, size_px);
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_preview_sheet(
    engine: *mut Engine,
    json_ptr: *const u8,
    json_len: usize,
    img_ptr: *const u8,
    img_len: usize,
    mode: u32,
    size_px: f32,
) -> u32 {
    let engine = unsafe { &mut *engine };
    let Ok(json) = bytes_to_str(json_ptr, json_len) else {
        return 0;
    };
    let img = bytes_slice(img_ptr, img_len);
    let Ok(pet) = Pet::from_sheet("preview", json, img) else {
        return 0;
    };
    engine.pack_preview(&pet, mode, size_px);
    if let Look::Sheet(atlas) = pet.look {
        engine.preview_atlas = Some(*atlas);
    }
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_preview_scene_ptr(engine: *const Engine) -> *const u8 {
    unsafe { bytemuck::bytes_of(&(*engine).preview_scene).as_ptr() }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_preview_nest_scene_ptr(engine: *const Engine) -> *const u8 {
    unsafe { bytemuck::bytes_of(&(*engine).preview_nest_scene).as_ptr() }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_preview_has_nest(engine: *const Engine) -> u32 {
    unsafe { (*engine).preview_has_nest }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_preview_atlas_w(engine: *const Engine) -> u32 {
    unsafe { (*engine).preview_atlas.as_ref().map_or(0, |a| a.size[0]) }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_preview_atlas_h(engine: *const Engine) -> u32 {
    unsafe { (*engine).preview_atlas.as_ref().map_or(0, |a| a.size[1]) }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_preview_atlas_levels(engine: *const Engine) -> u32 {
    unsafe { (*engine).preview_atlas.as_ref().map_or(0, |a| a.levels.len() as u32) }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_preview_atlas_level_ptr(engine: *const Engine, level: u32) -> *const u8 {
    unsafe {
        (*engine)
            .preview_atlas
            .as_ref()
            .and_then(|a| a.levels.get(level as usize))
            .map_or(std::ptr::null(), |v| v.as_ptr())
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_preview_atlas_level_len(engine: *const Engine, level: u32) -> u32 {
    unsafe {
        (*engine)
            .preview_atlas
            .as_ref()
            .and_then(|a| a.levels.get(level as usize))
            .map_or(0, |v| v.len() as u32)
    }
}

// --- Interactive controls & simulation commands ---

#[unsafe(no_mangle)]
pub extern "C" fn engine_set_options(
    engine: *mut Engine,
    yarn: u32,
    swipe_to_nest: u32,
    sound: u32,
) {
    let engine = unsafe { &mut *engine };
    engine.yarn_enabled = yarn != 0;
    engine.swipe_to_nest = swipe_to_nest != 0;
    engine.sound_enabled = sound != 0;
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_set_nest_pos(engine: *mut Engine, x: f32, y: f32) {
    let engine = unsafe { &mut *engine };
    engine.nest_screen = vec2(x, y);
    if engine.cat.is_resting_in_nest() {
        engine.cat.set_nest_screen(engine.nest_screen / engine.unit);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_go_to_nest(engine: *mut Engine, x: f32, y: f32) {
    let engine = unsafe { &mut *engine };
    engine.nest_screen = vec2(x, y);
    engine.cat.go_to_nest(engine.nest_screen / engine.unit);
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_wake_from_nest(engine: *mut Engine) {
    let engine = unsafe { &mut *engine };
    engine.cat.wake_from_nest();
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_set_loading(engine: *mut Engine, loading: u32) {
    let engine = unsafe { &mut *engine };
    engine.loading = loading != 0;
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_trigger_volume(engine: *mut Engine, change: u32, level: f32) {
    let engine = unsafe { &mut *engine };
    let kind = match change {
        0 => Change::Up,
        1 => Change::Down,
        2 => Change::Muted,
        3 => Change::Unmuted,
        _ => Change::ToggleMute,
    };
    let lvl = if level >= 0.0 { Some(level.clamp(0.0, 1.0)) } else { None };
    engine.pending_volume = Some(Volume { change: kind, level: lvl });
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_trigger_shake(engine: *mut Engine, hard: u32) {
    let engine = unsafe { &mut *engine };
    engine.pending_shake = Some(if hard != 0 { Shake::Hard } else { Shake::Gentle });
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_trigger_posture(engine: *mut Engine, posture: u32) {
    let engine = unsafe { &mut *engine };
    if engine.cat.is_resting_in_nest() {
        engine.cat.wake_from_nest();
    }
    match posture {
        1 => engine.cat.rest(Trigger::Sitting),
        2 => engine.cat.rest(Trigger::Lying),
        3 => engine.cat.rest(Trigger::Sleeping),
        4 => engine.cat.begin_stretch(),
        _ => engine.cat.rest(Trigger::Standing),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_perform_action(engine: *mut Engine, index: u32) {
    let engine = unsafe { &mut *engine };
    if (index as usize) < engine.pet.manner.actions.len() {
        if engine.cat.is_resting_in_nest() {
            engine.cat.wake_from_nest();
        }
        engine.cat.perform(index as usize);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_reset_pos(engine: *mut Engine, x: f32, y: f32) {
    let engine = unsafe { &mut *engine };
    let manner = engine.pet.manner.clone();
    engine.cat = Cat::new(vec2(x, y) / engine.unit);
    engine.cat.set_manner(manner);
    engine.nest_open = 0.0;
    engine.shakes = ShakeDetector::default();
}

// --- Per-frame update ---

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn engine_tick(
    engine: *mut Engine,
    dt: f32,
    now_sec: f64,
    ptr_x: f32,
    ptr_y: f32,
    btn_mask: u32,
    scroll: f32,
    size_percent: f32,
    view_w: f32,
    view_h: f32,
    dpr: f32,
    replace_cursor: u32,
) {
    let engine = unsafe { &mut *engine };
    let dt = dt.clamp(1.0 / 240.0, 0.08);
    let dpr = dpr.clamp(1.0, 4.0);
    let next_unit = (0.9 * size_percent.clamp(40.0, 300.0) / 100.0).max(0.2);

    if (next_unit - engine.unit).abs() > 1e-4 {
        engine.cat.rescale(engine.unit / next_unit);
        engine.unit = next_unit;
        if engine.cat.is_resting_in_nest() {
            engine.cat.set_nest_screen(engine.nest_screen / engine.unit);
        }
    }

    let buttons = [(btn_mask & 1) != 0, (btn_mask & 2) != 0, (btn_mask & 4) != 0];

    let detected_shake = if buttons.contains(&true) {
        engine.shakes = ShakeDetector::default();
        None
    } else {
        engine.shakes.detect(DVec2::new(f64::from(ptr_x), f64::from(ptr_y)), now_sec, engine.swipe_to_nest)
    };

    if detected_shake == Some(Shake::Nest) {
        if engine.cat.is_resting_in_nest() {
            engine.cat.wake_from_nest();
        } else {
            engine.cat.go_to_nest(engine.nest_screen / engine.unit);
        }
    }

    let shake = engine
        .pending_shake
        .take()
        .or_else(|| detected_shake.filter(|&s| s != Shake::Nest));
    let volume = engine.pending_volume.take();

    let input = Input {
        pointer: vec2(ptr_x, ptr_y) / engine.unit,
        buttons,
        scroll,
        loading: engine.loading,
        volume,
        shake,
    };

    engine.cat.yarn_enabled = engine.yarn_enabled;
    engine.cat.update(dt, input);
    engine.player.step(&engine.cat, dt);

    let (sound_cue, sound_stop) = engine.sounds.step(&engine.cat, dt, volume.is_some(), engine.sound_enabled);

    let nest_goal = f32::from(engine.cat.is_resting_in_nest());
    engine.nest_open = nest_goal + (engine.nest_open - nest_goal) * (-11.0 * dt).exp();
    if (engine.nest_open - nest_goal).abs() < 0.005 {
        engine.nest_open = nest_goal;
    }

    let width_px = (view_w * dpr).max(1.0);
    let height_px = (view_h * dpr).max(1.0);
    let render_unit = engine.unit * dpr;

    let draw_nest = engine.nest_open > 0.005;
    if draw_nest {
        let pop = engine.nest_open * (1.0 + 0.10 * (engine.nest_open * PI).sin());
        let bed = engine.pet.nest_figure(pop);
        engine.nest_scene = pack_scene(&bed, engine.nest_screen * dpr, render_unit, width_px, height_px);
    }

    let figure = engine.pet.figure(&engine.cat, &engine.player);
    let cat_css = engine.cat.screen() * engine.unit;
    engine.pet_scene = pack_scene(&figure, cat_css * dpr, render_unit, width_px, height_px);

    let draw_dot = replace_cursor != 0 && !engine.cat.is_resting_in_nest();
    if draw_dot {
        let dot = Figure::dot();
        engine.dot_scene = pack_scene(&dot, vec2(ptr_x, ptr_y) * dpr, dpr, width_px, height_px);
    }

    let posture = if engine.cat.is_resting_in_nest() {
        4
    } else if engine.cat.fall > 0.3 {
        7
    } else if engine.cat.ball > 0.3 {
        6
    } else if engine.cat.speed > 12.0 {
        5
    } else if engine.cat.sleep > 0.5 {
        3
    } else if engine.cat.lie > 0.5 {
        2
    } else if engine.cat.sit > 0.5 {
        1
    } else {
        0
    };

    let activity = match engine.cat.activity() {
        Activity::Asleep => 0,
        Activity::Idle => 1,
        Activity::Settling => 2,
        Activity::Moving => 3,
    };

    let (atlas_w, atlas_h, atlas_levels) = engine
        .pet
        .atlas()
        .map_or((0, 0, 0), |a| (a.size[0], a.size[1], a.levels.len() as u32));

    engine.frame = FrameState {
        cat_x: cat_css.x,
        cat_y: cat_css.y,
        nest_open: engine.nest_open,
        draw_nest: u32::from(draw_nest),
        draw_dot: u32::from(draw_dot),
        sound_cue,
        sound_stop,
        is_resting: u32::from(engine.cat.is_resting_in_nest()),
        is_settled_in_nest: u32::from(engine.cat.is_settled_in_nest()),
        activity,
        posture,
        atlas_version: engine.atlas_version,
        atlas_w,
        atlas_h,
        atlas_levels,
        pad: 0,
    };
}
