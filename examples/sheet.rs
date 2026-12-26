//! Draws pets in many poses into one image, to look at without a window:
//! `cargo run --example sheet -- target/sheet.png [black|orange|a folder] [first row] [rows] [unit]`

use cat_cursor::{
    cat::to_screen,
    figure::{ANCHOR, Figure, HALF_SIZE},
    pet::{Manner, Nest, NestStyle, Pet},
    preview::{Actor, Sheet, is_cut_off},
    render::Renderer,
    signals::Shake,
};
use glam::vec2;
use std::{env, error::Error, f32::consts::TAU, path::Path, sync::Arc};

const COLUMNS: usize = 8;

fn pet(name: &str) -> Result<Pet, String> {
    Pet::built_in(name).map_or_else(|| Pet::open(Path::new(name)), Ok)
}

/// A tap with the buttons in `mask`, `seconds` in: down, and up again.
fn tapping(manner: &Arc<Manner>, mask: u8, seconds: f32) -> Actor {
    let mut actor = Actor::settled(manner, 2.2, 0.6);
    let held = seconds.min(0.31);
    actor = actor.after(|input| input.buttons = [mask & 1 != 0, mask & 2 != 0, mask & 4 != 0], held);
    actor.input.buttons = [false; 3];
    actor.wait((seconds - held).max(0.0));
    actor
}

fn rows(manner: &Arc<Manner>) -> Vec<Vec<Actor>> {
    let row = |make: &dyn Fn(f32) -> Actor| (0..COLUMNS).map(|i| make(i as f32)).collect::<Vec<_>>();
    let settled = |wait| Actor::settled(manner, 2.2, wait);
    let moving = |way, speed, seconds| Actor::moving(manner, way, speed, seconds);
    let mut rows = vec![
        row(&|i| moving(i * TAU / COLUMNS as f32, 55.0, 2.8)),
        // One stride of a walk, and one of a gallop.
        row(&|i| moving(0.0, 55.0, 2.4 + i * 0.075)),
        row(&|i| moving(0.0, 320.0, 2.0 + i * 0.0368)),
        row(&|i| moving(0.6, 130.0, 2.0 + i * 0.05)),
        row(&|i| settled(1.0 + i * 0.42)),
        row(&|i| settled(8.0 + i * 0.15)),
        row(&|i| settled(15.0 + i * 0.2)),
        row(&|i| settled(44.0 + i * 0.35)),
        row(&|i| {
            let mut actor = settled(0.4);
            actor.wait(6.6);
            actor.cat.begin_stretch();
            actor.wait(i * 0.38);
            actor
        }),
        row(&|i| tapping(manner, 1, 0.04 + i * 0.055)),
        row(&|i| tapping(manner, 4, 0.04 + i * 0.055)),
        row(&|i| settled(0.4).after(|input| input.shake = Some(Shake::Hard), i * 0.3)),
        row(&|i| settled(0.4).after(|input| input.shake = Some(Shake::Gentle), i * 0.32)),
        row(&|i| {
            settled(0.4).after(
                |input| input.volume = Some(cat_cursor::volume::Volume::key(cat_cursor::volume::Change::Up)),
                i * 0.15,
            )
        }),
        row(&|i| {
            let mut actor = settled(0.4);
            actor.input.scroll = 40.0;
            actor.wait(i * 0.075);
            actor
        }),
        row(&|i| {
            let mut actor = settled(0.4);
            actor.input.loading = true;
            actor.wait(i * 0.2);
            actor
        }),
        row(&|i| {
            let mut actor = Actor::settled(manner, 0.0, 0.3);
            actor.input.buttons[0] = true;
            actor.go(0.0, 125.0, 0.18 + i * 0.065);
            actor
        }),
    ];
    for (number, action) in manner.actions.iter().enumerate() {
        rows.push(row(&|i| {
            let mut actor = settled(0.5);
            actor.cat.perform(number);
            actor.wait(action.seconds * i / COLUMNS as f32);
            actor
        }));
    }
    rows
}

/// Each pet's own nest: empty on top, and with the pet curled asleep inside below.
fn nest(out: &Path, names: &[String]) -> Result<(), Box<dyn Error>> {
    let (mut renderer, _) = Renderer::new(None)?;
    const UNIT: f32 = 2.6;
    let tile = (HALF_SIZE * 2.0 * UNIT) as u32;
    let mut sheet = Sheet::grey(tile * names.len() as u32, tile * 2);
    for (slot, name) in names.iter().enumerate() {
        let pet = pet(name)?;
        renderer.set_atlas(pet.atlas());
        let bed = renderer.image(&pet.nest_figure(1.0), ANCHOR * UNIT, UNIT, tile)?;
        let actor = Actor::in_nest(&pet.manner);
        let fig = renderer.image(&pet.figure(&actor.cat, &actor.player), ANCHOR * UNIT, UNIT, tile)?;
        let x = slot as u32 * tile;
        sheet.put(x, 0, tile, &bed);
        sheet.put(x, tile, tile, &bed);
        sheet.put(x, tile, tile, &fig);
    }
    Ok(sheet.save(out)?)
}

/// All built-in nest styles side by side, with their labels.
fn nest_styles(out: &Path) -> Result<(), Box<dyn Error>> {
    let (mut renderer, _) = Renderer::new(None)?;
    const UNIT: f32 = 2.6;
    let tile = (HALF_SIZE * 2.0 * UNIT) as u32;
    let mut sheet = Sheet::grey(tile * NestStyle::ALL.len() as u32, tile);
    for (slot, style) in NestStyle::ALL.into_iter().enumerate() {
        let nest = Nest { style, ..Default::default() };
        let bed = renderer.image(&Figure::nest(&nest, 1.0), ANCHOR * UNIT, UNIT, tile)?;
        let label = renderer.image(&Figure::text(&style.name().to_uppercase()), vec2(12.0, 20.0), 2.4, tile)?;
        sheet.put(slot as u32 * tile, 0, tile, &bed);
        sheet.put(slot as u32 * tile, 0, tile, &label);
    }
    Ok(sheet.save(out)?)
}

/// The tray icons on a menu bar, next to one as large as the others there are.
fn tray(out: &Path, names: &[String]) -> Result<(), Box<dyn Error>> {
    let (mut renderer, _) = Renderer::new(None)?;
    const SIDE: u32 = 64;
    // Kept in step with `FILL` in `src/tray.rs`.
    let fill = if cfg!(target_os = "macos") { 39.8 } else { 52.0 };
    let mut sheet = Sheet::new(SIDE * (names.len() as u32 + 1), SIDE, [104, 118, 140]);
    for (slot, name) in names.iter().enumerate() {
        let pet = pet(name)?;
        renderer.set_atlas(pet.atlas());
        sheet.put(slot as u32 * SIDE, 0, SIDE, &renderer.fitted(&pet.icon(), fill, SIDE)?);
    }
    let frame = |i: u32| {
        let (x, y) = (i % SIDE, i / SIDE);
        let inside = |from, to| (from..to).contains(&x) && (from..to).contains(&y);
        if inside(13, 51) && !inside(17, 47) { [240, 240, 240, 255] } else { [0; 4] }
    };
    let neighbor: Vec<u8> = (0..SIDE * SIDE).flat_map(frame).collect();
    sheet.put(names.len() as u32 * SIDE, 0, SIDE, &neighbor);
    Ok(sheet.save(out)?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let out = |i: usize| Path::new(arg(i).unwrap_or("target/sheet.png"));
    if arg(0) == Some("--nest") {
        let defaults = ["black".into(), "orange".into(), "examples/pets/shiba".into(), "examples/pets/rabbit".into()];
        return nest(out(1), args.get(2..).filter(|names| !names.is_empty()).unwrap_or(&defaults));
    }
    if arg(0) == Some("--nest-styles") {
        return nest_styles(out(1));
    }
    if arg(0) == Some("--tray") {
        let cats = ["orange".into(), "black".into()];
        return tray(out(1), args.get(2..).filter(|names| !names.is_empty()).unwrap_or(&cats));
    }
    let pet = pet(arg(1).unwrap_or("black"))?;
    let first: usize = arg(2).map_or(Ok(0), str::parse)?;
    let count: usize = arg(3).map_or(Ok(usize::MAX), str::parse)?;
    let unit: f32 = arg(4).map_or(Ok(1.4), str::parse)?;
    let rows: Vec<_> = rows(&pet.manner).into_iter().skip(first).take(count).collect();
    let (mut renderer, _) = Renderer::new(None)?;
    renderer.set_atlas(pet.atlas());
    let tile = (HALF_SIZE * 2.0 * unit) as u32;
    let mut sheet = Sheet::grey(tile * COLUMNS as u32, tile * rows.len() as u32);
    let mut most = 0;
    for (y, row) in rows.iter().enumerate() {
        for (x, Actor { cat, player, .. }) in row.iter().enumerate() {
            let mut figure = pet.figure(cat, player);
            most = most.max(figure.strokes.len());
            // The point the mouse is at, too.
            let point = to_screen(cat.target() - cat.at, 0.0);
            for mut dot in Figure::dot().strokes {
                for end in [&mut dot.a, &mut dot.b] {
                    end[0] += point.x;
                    end[1] += point.y;
                }
                figure.strokes.push(dot);
            }
            let image = renderer.image(&figure, ANCHOR * unit, unit, tile)?;
            if is_cut_off(&image, tile) {
                println!("cut off at row {y}, column {x}");
            }
            sheet.put(x as u32 * tile, y as u32 * tile, tile, &image);
        }
    }
    sheet.save(out(0))?;
    println!("{}, at most {most} strokes, {} rows from {first}", out(0).display(), rows.len());
    Ok(())
}
