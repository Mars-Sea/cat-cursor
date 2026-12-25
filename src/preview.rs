//! Puts pets in many poses into one image, to look at without a window.

use crate::cat::{Cat, GROUND_Y, Input, dir};
use crate::figure::{ANCHOR, Figure, HALF_SIZE};
use crate::pet::{Manner, Pet, Trigger};
use crate::render::{Error, Renderer};
use crate::signals::Shake;
use crate::sprite::Player;
use glam::{Vec2, vec2};
use std::{f32::consts::PI, fs::File, io, path::Path, sync::Arc};

const DT: f32 = 1.0 / 120.0;
/// As light as many a window is, and dark enough to see white fur on.
const PAPER: u8 = 226;

/// An opaque image to put others on.
pub struct Sheet {
    width: u32,
    pixels: Vec<u8>,
}

impl Sheet {
    pub fn new(width: u32, height: u32, [r, g, b]: [u8; 3]) -> Self {
        Sheet { width, pixels: [r, g, b, 255].repeat((width * height) as usize) }
    }

    pub fn grey(width: u32, height: u32) -> Self {
        Self::new(width, height, [PAPER; 3])
    }

    /// Puts a square image, as premultiplied RGBA, over what is at `x` and `y`.
    pub fn put(&mut self, x: u32, y: u32, side: u32, image: &[u8]) {
        for (line, from) in image.chunks(side as usize * 4).enumerate() {
            let at = ((y as usize + line) * self.width as usize + x as usize) * 4;
            let Some(to) = self.pixels.get_mut(at..) else { return };
            let room = (self.width - x) as usize;
            for (to, from) in to.as_chunks_mut::<4>().0.iter_mut().take(room).zip(from.as_chunks::<4>().0) {
                let left = u32::from(255 - from[3]);
                for c in 0..3 {
                    to[c] = (u32::from(from[c]) + u32::from(to[c]) * left / 255).min(255) as u8;
                }
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let height = self.pixels.len() as u32 / 4 / self.width;
        let mut encoder = png::Encoder::new(io::BufWriter::new(File::create(path)?), self.width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header()?.write_image_data(&self.pixels)?;
        Ok(())
    }
}

/// Whether anything in a square image runs off its edge.
pub fn is_cut_off(image: &[u8], side: u32) -> bool {
    let side = side as usize;
    let shows = |x: usize, y: usize| image[(y * side + x) * 4 + 3] > 0;
    (0..side).any(|i| shows(i, 0) || shows(i, side - 1) || shows(0, i) || shows(side - 1, i))
}

/// A pet that is told what to do instead of watching the mouse.
#[derive(Clone)]
pub struct Actor {
    pub cat: Cat,
    pub player: Player,
    pub input: Input,
}

impl Actor {
    fn new(manner: &Arc<Manner>) -> Self {
        let mut cat = Cat::new(Vec2::ZERO);
        cat.set_manner(manner.clone());
        Actor { cat, player: Player::default(), input: Input::at(Vec2::ZERO) }
    }

    fn step(&mut self) {
        self.cat.update(DT, self.input);
        self.player.step(&self.cat, DT);
        (self.input.shake, self.input.meow) = (None, false);
    }

    pub fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            self.step();
        }
    }

    /// Goes along `way` at `speed`, on the ground.
    pub fn go(&mut self, way: f32, speed: f32, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            self.input.pointer += dir(way) * vec2(1.0, GROUND_Y) * speed * DT;
            self.step();
        }
    }

    /// Has something happen for a moment, and `seconds` go by.
    pub fn after(mut self, change: impl FnOnce(&mut Input), seconds: f32) -> Self {
        change(&mut self.input);
        self.step();
        self.wait(seconds);
        self
    }

    /// One that has walked to the pointer from `way` around, and then waited.
    pub fn settled(manner: &Arc<Manner>, way: f32, wait: f32) -> Self {
        let mut actor = Self::new(manner);
        for _ in 0..40 {
            actor.input.pointer += dir(way) * vec2(1.0, GROUND_Y) * 6.0;
            actor.step();
        }
        actor.wait(wait);
        actor
    }

    /// One on its way along `way`, at `speed`, for `seconds`.
    pub fn moving(manner: &Arc<Manner>, way: f32, speed: f32, seconds: f32) -> Self {
        let mut actor = Self::new(manner);
        actor.go(way, speed, seconds);
        actor
    }

    /// One that rests the way `trigger` says.
    fn resting(manner: &Arc<Manner>, trigger: Trigger) -> Self {
        let mut actor = Self::settled(manner, 2.2, 0.4);
        actor.cat.rest(trigger);
        actor.wait(if trigger == Trigger::Sleeping { 5.0 } else { 2.5 });
        actor
    }
    /// One curled up asleep inside its corner nest.
    pub fn in_nest(manner: &Arc<Manner>) -> Self {
        let mut actor = Self::new(manner);
        actor.cat = Cat::new(vec2(-200.0, -100.0));
        actor.cat.set_manner(manner.clone());
        actor.input.pointer = vec2(-200.0, -100.0);
        actor.cat.go_to_nest(Vec2::ZERO);
        actor.wait(3.0);
        actor
    }
}

enum Content {
    Pet(Actor),
    Nest,
    PetInNest(Actor),
}

/// A picture of a pet, and what it is of.
struct Tile {
    label: String,
    content: Content,
}

fn tile(label: &str, actor: Actor) -> Tile {
    Tile { label: label.to_uppercase().replace('_', " "), content: Content::Pet(actor) }
}

fn nest_tile(label: &str, actor: Option<Actor>) -> Tile {
    Tile {
        label: label.to_uppercase().replace('_', " "),
        content: actor.map_or(Content::Nest, Content::PetInNest),
    }
}

/// The pet doing its action number `index`, in `count` moments of it.
fn moments(manner: &Arc<Manner>, index: usize, count: usize) -> Vec<Tile> {
    let action = &manner.actions[index];
    let moment = |i: usize| i as f32 / count as f32;
    let actors: Vec<Actor> = match action.on {
        Trigger::Walk => {
            let rate = 1.0 / Actor::moving(manner, 0.0, 55.0, 2.4).cat.stride_rate();
            (0..count).map(|i| Actor::moving(manner, 0.0, 55.0, 2.4 + moment(i) * rate)).collect()
        }
        Trigger::Run => {
            let rate = 1.0 / Actor::moving(manner, 0.0, 320.0, 2.0).cat.stride_rate();
            (0..count).map(|i| Actor::moving(manner, 0.0, 320.0, 2.0 + moment(i) * rate)).collect()
        }
        on => {
            let mut actor =
                if on.rests() { Actor::resting(manner, on) } else { Actor::settled(manner, 2.2, 0.5) };
            actor.cat.perform(index);
            (0..count)
                .map(|_| {
                    // Between the edges of the action, where there is something to see.
                    actor.wait(action.seconds / (count + 1) as f32);
                    actor.clone()
                })
                .collect()
        }
    };
    let name = action.on.name();
    actors.into_iter().enumerate().map(|(i, a)| tile(if i == 0 { name } else { "" }, a)).collect()
}

/// What to look at to know a pet: large ones, what it does of itself, and then
/// each of its own actions.
fn overview(manner: &Arc<Manner>) -> (Vec<Tile>, Vec<Vec<Tile>>) {
    let settled = || Actor::settled(manner, 2.2, 0.5);
    let rests = |trigger| Actor::resting(manner, trigger);
    let mut front = settled();
    front.cat = Cat::facing_viewer(manner.clone());
    let large = vec![
        tile("front", front),
        tile("standing", Actor::settled(manner, 2.2, 0.9)),
        tile("side", Actor::moving(manner, 0.0, 55.0, 2.4)),
        tile("back", Actor::moving(manner, -PI / 2.2, 55.0, 2.4)),
    ];
    let mut rows = vec![
        (0..4)
            .map(|i| (if i == 0 { "walk" } else { "" }, Actor::moving(manner, 0.0, 55.0, 2.4 + i as f32 * 0.16)))
            .chain((0..4).map(|i| {
                (if i == 0 { "run" } else { "" }, Actor::moving(manner, 0.0, 320.0, 2.0 + i as f32 * 0.06))
            }))
            .map(|(label, actor)| tile(label, actor))
            .collect(),
        vec![
            tile("sit", rests(Trigger::Sitting)),
            tile("lie", rests(Trigger::Lying)),
            tile("sleep", rests(Trigger::Sleeping)),
            tile("left click", settled().after(|input| input.buttons[0] = true, 0.13)),
            tile("right click", settled().after(|input| input.buttons[1] = true, 0.13)),
            tile("middle click", settled().after(|input| input.buttons[2] = true, 0.13)),
            tile("scroll", settled().after(|input| input.scroll = 40.0, 0.4)),
            tile("volume", settled().after(|input| input.meow = true, 0.35)),
        ],
        vec![
            tile("shake", settled().after(|input| input.shake = Some(Shake::Gentle), 1.0)),
            tile("hard shake", settled().after(|input| input.shake = Some(Shake::Hard), 1.4)),
            tile("loading", settled().after(|input| input.loading = true, 1.5)),
            tile("drag", {
                let mut actor = settled();
                actor.input.buttons[0] = true;
                actor.go(0.0, 125.0, 0.5);
                actor
            }),
            nest_tile("nest", None),
            nest_tile("in nest", Some(Actor::in_nest(manner))),
        ],
    ];
    rows.extend((0..manner.actions.len()).map(|i| moments(manner, i, 8)));
    (large, rows)
}

/// An image of a pet, what is in it, and what is wrong with that.
pub struct Preview {
    pub sheet: Sheet,
    pub legend: Vec<String>,
    pub warnings: Vec<String>,
}

const WIDTH: u32 = 1568;

fn draw(renderer: &mut Renderer, pet: &Pet, rows: Vec<Vec<Tile>>, columns: &[u32]) -> Result<Preview, Error> {
    renderer.set_atlas(pet.atlas());
    let height = columns.iter().map(|c| WIDTH / c).sum();
    let mut sheet = Sheet::grey(WIDTH, height);
    let (mut legend, mut warnings) = (vec![], vec![]);
    let mut y = 0;
    for (n, (row, columns)) in rows.iter().zip(columns).enumerate() {
        let side = WIDTH / columns;
        let unit = side as f32 / (HALF_SIZE * 2.0);
        let mut last = "";
        for (x, Tile { label, content }) in row.iter().enumerate() {
            if !label.is_empty() {
                last = label;
            }
            let cut_off = match content {
                Content::Pet(actor) => {
                    let image = renderer.image(&pet.figure(&actor.cat, &actor.player), ANCHOR * unit, unit, side)?;
                    let cut = is_cut_off(&image, side);
                    sheet.put(x as u32 * side, y, side, &image);
                    cut
                }
                Content::Nest => {
                    let bed = renderer.image(&pet.nest_figure(1.0), ANCHOR * unit, unit, side)?;
                    let cut = is_cut_off(&bed, side);
                    sheet.put(x as u32 * side, y, side, &bed);
                    cut
                }
                Content::PetInNest(actor) => {
                    let bed = renderer.image(&pet.nest_figure(1.0), ANCHOR * unit, unit, side)?;
                    let image = renderer.image(&pet.figure(&actor.cat, &actor.player), ANCHOR * unit, unit, side)?;
                    let cut = is_cut_off(&bed, side) || is_cut_off(&image, side);
                    sheet.put(x as u32 * side, y, side, &bed);
                    sheet.put(x as u32 * side, y, side, &image);
                    cut
                }
            };
            if !label.is_empty() {
                let text = renderer.image(&Figure::text(label), vec2(8.0, 12.0), 1.7, side)?;
                sheet.put(x as u32 * side, y, side, &text);
            }
            if cut_off {
                warnings.push(format!("row {}, picture {} ({last}) is cut off at its edge", n + 1, x + 1));
            }
        }
        let names: Vec<&str> = row.iter().map(|t| t.label.as_str()).filter(|l| !l.is_empty()).collect();
        legend.push(format!("row {}: {}", n + 1, names.join(", ").to_lowercase()));
        y += side;
    }
    renderer.set_atlas(None);
    Ok(Preview { sheet, legend, warnings })
}

/// Everything about `pet`, or only its action number `action`, closer up.
pub fn preview(renderer: &mut Renderer, pet: &Pet, action: Option<usize>) -> Result<Preview, Error> {
    if let Some(action) = action {
        let mut tiles = moments(&pet.manner, action, 15);
        let rows = (0..3).map(|_| tiles.drain(..5).collect()).collect();
        return draw(renderer, pet, rows, &[5; 3]);
    }
    let (large, small) = overview(&pet.manner);
    let columns: Vec<u32> = std::iter::once(4).chain(small.iter().map(|_| 8)).collect();
    draw(renderer, pet, std::iter::once(large).chain(small).collect(), &columns)
}

/// Close-up of `pet`'s nest, empty and with the pet curled asleep inside it.
pub fn preview_nest(renderer: &mut Renderer, pet: &Pet) -> Result<Preview, Error> {
    let row = vec![nest_tile("nest", None), nest_tile("in nest", Some(Actor::in_nest(&pet.manner)))];
    draw(renderer, pet, vec![row], &[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_images_over_each_other() {
        let mut sheet = Sheet::new(4, 2, [100, 0, 0]);
        let half = [0, 64, 0, 128].repeat(4);
        sheet.put(1, 0, 2, &half);
        sheet.put(3, 1, 2, &half);
        let red = |x: usize, y: usize| (sheet.pixels[(y * 4 + x) * 4], sheet.pixels[(y * 4 + x) * 4 + 1]);
        assert_eq!([red(0, 0), red(1, 0), red(2, 1), red(3, 0), red(3, 1)], [
            (100, 0),
            (49, 64),
            (49, 64),
            (100, 0),
            (49, 64)
        ]);
    }

    #[test]
    fn sees_what_runs_off_the_edge() {
        let mut image = vec![0; 5 * 5 * 4];
        image[(2 * 5 + 2) * 4 + 3] = 255;
        assert!(!is_cut_off(&image, 5));
        image[(2 * 5 + 4) * 4 + 3] = 1;
        assert!(is_cut_off(&image, 5));
    }
}
