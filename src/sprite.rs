//! Pets drawn frame by frame: the sprite sheets Codex uses for its pets, and
//! which of their frames shows what the cat is doing.

mod clips;
use crate::cat::{Cat, to_screen};
pub use clips::Library;
use glam::Vec2;
use std::{f32::consts::TAU, io::Cursor};

pub const COLUMNS: u32 = 8;
pub const CELL: [u32; 2] = [192, 208];
/// How many halvings of the sheet there are for drawing it small. The empty
/// edges of the cells are wide enough that neighbors do not bleed in by then.
pub const LEVELS: u32 = 4;

/// The rows of a sheet, in its order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(usize)]
pub enum Row {
    #[default]
    Idle,
    RunRight,
    RunLeft,
    Wave,
    Jump,
    Fail,
    Wait,
    Work,
    Review,
    /// Sixteen poses over two rows that look around clockwise, from straight up.
    Look,
}

/// What each row is called, and how many milliseconds each of its frames takes.
pub const ROWS: [(&str, &[u16]); 9] = [
    ("idle", &[280, 110, 110, 140, 140, 320]),
    ("running-right", &[120, 120, 120, 120, 120, 120, 120, 220]),
    ("running-left", &[120, 120, 120, 120, 120, 120, 120, 220]),
    ("waving", &[140, 140, 140, 280]),
    ("jumping", &[140, 140, 140, 140, 280]),
    ("failed", &[140, 140, 140, 140, 140, 140, 140, 240]),
    ("waiting", &[150, 150, 150, 150, 150, 260]),
    ("running", &[120, 120, 120, 120, 120, 220]),
    ("review", &[150, 150, 150, 150, 150, 280]),
];
const LOOKS: usize = 16;

pub struct Atlas {
    /// Premultiplied RGBA: the sheet, and then each of its halvings.
    pub levels: Vec<Vec<u8>>,
    pub size: [u32; 2],
    /// What the image is called in the folder of the pet.
    pub file: String,
    /// Whether it has the two rows that look around.
    looks: bool,
    fallback: Option<(usize, Option<[f32; 2]>)>,
    anchor: Option<[f32; 2]>,
    /// The top and the bottom of the idle pet in its cell, in pixels.
    top: f32,
    ground: f32,
    scale: f32,
}

fn decode(image: &[u8], lib: Option<&Library>) -> Result<([u32; 2], Vec<u8>), String> {
    let check = |width: u32, height: u32| {
        let rows = height / CELL[1];
        if width != COLUMNS * CELL[0]
            || !height.is_multiple_of(CELL[1])
            || !lib.map_or(rows == 9 || rows == 11, |l| (1..=32).contains(&rows) && rows >= u32::from(l.base_rows))
        {
            if lib.is_some() {
                return Err("extended sheet needs 1536px width, 1..32 rows of 208px, including baseRows".into());
            }
            return Err(format!("the image is {width}x{height}, but it has to be 1536x1872 or 1536x2288"));
        }
        Ok([width, height])
    };
    if image.starts_with(b"RIFF") {
        let mut decoder = image_webp::WebPDecoder::new(Cursor::new(image)).map_err(|e| e.to_string())?;
        let (width, height) = decoder.dimensions();
        let size = check(width, height)?;
        if !decoder.has_alpha() {
            return Err("the background has to be transparent".into());
        }
        let mut pixels = vec![0; decoder.output_buffer_size().ok_or("the image is too large")?];
        decoder.read_image(&mut pixels).map_err(|e| e.to_string())?;
        return Ok((size, pixels));
    }
    let mut decoder = png::Decoder::new(Cursor::new(image));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|_| "this is neither a WebP nor a PNG image")?;
    let size = check(reader.info().width, reader.info().height)?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("the image is too large")?];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    match info.color_type {
        png::ColorType::Rgba => Ok((size, pixels)),
        png::ColorType::GrayscaleAlpha => {
            Ok((size, pixels.as_chunks::<2>().0.iter().flat_map(|&[g, a]| [g, g, g, a]).collect()))
        }
        _ => Err("the image has to be RGBA".into()),
    }
}

fn halve(pixels: &[u8], [width, height]: [u32; 2]) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    let at = |x: usize, y: usize, c: usize| u32::from(pixels[(y * width + x) * 4 + c]);
    let mut half = Vec::with_capacity(pixels.len() / 4);
    for y in (0..height).step_by(2) {
        for x in (0..width).step_by(2) {
            for c in 0..4 {
                half.push(((at(x, y, c) + at(x + 1, y, c) + at(x, y + 1, c) + at(x + 1, y + 1, c) + 2) / 4) as u8);
            }
        }
    }
    half
}

impl Atlas {
    /// `scale` is how large the pet is next to the usual size.
    pub fn decode(image: &[u8], file: &str, scale: f32) -> Result<Self, String> {
        Self::load(image, file, scale, None)
    }
    pub(crate) fn load(image: &[u8], file: &str, scale: f32, lib: Option<&Library>) -> Result<Self, String> {
        let (size, mut pixels) = decode(image, lib)?;
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let alpha = u32::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
        // The rows of a cell that show anything.
        let lines = |row: usize, column: usize| {
            let (left, top) = (column * CELL[0] as usize, row * CELL[1] as usize);
            let line = move |y: usize| {
                let from = ((top + y) * size[0] as usize + left) * 4;
                from..from + CELL[0] as usize * 4
            };
            let shows = |y: &usize| pixels[line(*y)].iter().skip(3).step_by(4).any(|&alpha| alpha > 24);
            let mut shown = (0..CELL[1] as usize).filter(shows);
            let first = shown.next()?;
            Some((first, shown.next_back().unwrap_or(first) + 1))
        };
        let base = lib.map_or(size[1] / CELL[1], |l| u32::from(l.base_rows));
        let looks = base == 11;
        let mut cells = std::collections::BTreeSet::new();
        if let Some(lib) = lib {
            for (id, clip) in &lib.animations {
                if clip.cells().end > 8 * (size[1] / CELL[1]) as usize {
                    return Err(format!("{id} outside sheet"));
                }
                cells.extend(clip.cells());
            }
        }
        let used = ROWS
            .iter()
            .take(base as usize)
            .enumerate()
            .flat_map(|(row, (_, times))| (0..times.len()).map(move |c| (row, c)));
        let empty: Vec<String> = used
            .chain(cells.into_iter().map(|i| (i / 8, i % 8)))
            .chain((0..if looks { LOOKS } else { 0 }).map(|i| (ROWS.len() + i / 8, i % 8)))
            .filter(|&(row, column)| lines(row, column).is_none())
            .map(|(row, column)| format!("row {row} column {column}"))
            .collect();
        if !empty.is_empty() {
            return Err(format!("these frames are empty: {}", empty.join(", ")));
        }
        let idle = lib.and_then(Library::idle_cells).unwrap_or(0..ROWS[0].1.len()).filter_map(|i| lines(i / 8, i % 8));
        let (top, ground) = idle.fold((CELL[1] as usize, 0), |(t, g), (top, ground)| (t.min(top), g.max(ground)));

        let mut levels = vec![pixels];
        for level in 0..LEVELS - 1 {
            levels.push(halve(&levels[level as usize], size.map(|s| s >> level)));
        }
        let fallback = lib.filter(|l| l.base_rows == 0).and_then(Library::idle_frame);
        Ok(Atlas {
            fallback,
            anchor: lib.and_then(|l| l.anchor),
            levels,
            size,
            file: file.into(),
            looks,
            top: top as f32,
            ground: ground as f32,
            scale,
        })
    }

    /// The units one pixel of a cell takes: the idle pet is as tall as the cat.
    fn unit(&self) -> f32 {
        82.0 * self.scale / (self.ground - self.top).max(40.0)
    }

    /// A shared grip lives in the same coordinates as the global ground
    /// anchor so a throw starts where the held prop was drawn.
    pub(crate) fn point(&self, pt: [f32; 2]) -> Vec2 {
        (Vec2::from(pt) - Vec2::from(self.anchor.unwrap_or([CELL[0] as f32 / 2., self.ground]))) * self.unit()
    }

    /// Where on the sheet the frame is, and where it goes with its feet at the
    /// origin, both as left, top, right and bottom.
    pub fn frame(&self, player: &Player) -> ([f32; 4], [f32; 4]) {
        let frame = player.clips.cell.or(self.fallback);
        let (row, column) = frame.map_or_else(|| player.cell(self.looks), |(n, _)| (n / 8, n % 8));
        let [width, height] = CELL.map(|c| c as f32);
        let (left, top) = (column as f32 * width, row as f32 * height);
        let unit = self.unit();
        let [x, y] = frame.and_then(|(_, pt)| pt).or(self.anchor).unwrap_or([width / 2., self.ground]);
        let (half, up) = (x * unit, -y * unit);
        ([left, top, left + width, top + height], [-half, up, (width - x) * unit, up + height * unit])
    }

    /// The middle of the head, near enough, for what floats around it.
    pub fn head(&self) -> Vec2 {
        Vec2::new(0.0, -(self.ground - self.top) * self.unit() * 0.72)
    }
}

/// Plays the rows of a sheet as the cat goes about its day.
#[derive(Clone, Debug, Default)]
pub struct Player {
    clips: clips::PlaybackState,
    row: Row,
    /// Milliseconds into the row.
    time: f32,
    look: usize,
    leftward: bool,
}

impl Player {
    /// A player that holds still at a frame.
    pub fn at(row: Row, milliseconds: f32) -> Self {
        Player { row, time: milliseconds, ..Default::default() }
    }

    fn wanted(&self, cat: &Cat) -> Row {
        let tapped = |i: usize| {
            cat.since_hit[i] < 0.1
                && cat.native(if cat.since_hit.iter().all(|t| *t < 0.1) {
                    crate::pet::Trigger::MiddleClick
                } else if i == 0 {
                    crate::pet::Trigger::LeftClick
                } else {
                    crate::pet::Trigger::RightClick
                })
        };
        if cat.fall > 0.0 || cat.dizzy > 0.02 {
            Row::Fail
        } else if cat.speed > 14.0 && !cat.is_repositioning() && cat.ball < 0.1 {
            if self.leftward { Row::RunLeft } else { Row::RunRight }
        } else if cat.purr > 0.1 || (tapped(0) && tapped(1)) {
            Row::Jump
        } else if tapped(0) || tapped(1) || cat.meow.is_some() {
            Row::Wave
        } else if cat.ball > 0.1 {
            Row::Work
        } else if cat.loading > 0.3 {
            Row::Review
        } else if cat.sit > 0.5 {
            Row::Wait
        } else if cat.is_watching() {
            Row::Look
        } else {
            Row::Idle
        }
    }

    pub fn step(&mut self, cat: &Cat, dt: f32) {
        let way = cat.velocity().x;
        if way.abs() > 12.0 && !cat.is_repositioning() {
            self.leftward = way < 0.0;
        }
        let wanted = self.wanted(cat);
        // A gesture goes on to its end unless something larger happens.
        let gesture = matches!(self.row, Row::Wave | Row::Jump) && self.time < self.length();
        let larger = matches!(wanted, Row::RunRight | Row::RunLeft | Row::Fail | Row::Wave | Row::Jump);
        if wanted != self.row && (!gesture || larger) {
            // The two ways to run are in step with each other.
            let turned =
                matches!(self.row, Row::RunRight | Row::RunLeft) && matches!(wanted, Row::RunRight | Row::RunLeft);
            if !turned {
                self.time = 0.0;
            }
            self.row = wanted;
        }
        let rate = match self.row {
            Row::RunRight | Row::RunLeft => (cat.speed / 160.0).sqrt().clamp(0.8, 2.4),
            _ if cat.sleep > 0.5 => 0.4,
            _ => 1.0,
        };
        self.time += dt * 1000.0 * rate;
        self.play_clips(cat, dt);
        let to = to_screen(cat.target() - cat.at, 0.0) + Vec2::new(0.0, 48.0);
        let turn = to.x.atan2(-to.y).rem_euclid(TAU) / TAU;
        self.look = (turn * LOOKS as f32).round() as usize % LOOKS;
    }

    fn length(&self) -> f32 {
        ROWS.get(self.row as usize).map_or(0.0, |(_, times)| times.iter().map(|&t| f32::from(t)).sum())
    }

    /// The row and the column to show.
    fn cell(&self, looks: bool) -> (usize, usize) {
        let row = match self.row {
            Row::Look if looks => return (ROWS.len() + self.look / 8, self.look % 8),
            Row::Look => Row::Idle as usize,
            row => row as usize,
        };
        let times = ROWS[row].1;
        let mut left = self.time % times.iter().map(|&t| f32::from(t)).sum::<f32>();
        let column = times.iter().position(|&time| {
            left -= f32::from(time);
            left < 0.0
        });
        (row, column.unwrap_or(0))
    }
}

/// A sheet with a plain block for a pet in every cell it has to fill.
#[cfg(test)]
pub(crate) fn blocks(rows: u32, skip: Option<(u32, u32)>) -> Vec<u8> {
    let (width, height) = (COLUMNS * CELL[0], rows * CELL[1]);
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for row in 0..rows {
        let count = ROWS.get(row as usize).map_or(COLUMNS, |(_, times)| times.len() as u32);
        for column in (0..count).filter(|&column| skip != Some((row, column))) {
            for y in 40..200 {
                for x in 60..130 {
                    let at = (((row * CELL[1] + y) * width + column * CELL[0] + x) * 4) as usize;
                    pixels[at..at + 4].copy_from_slice(&[row as u8 * 20, column as u8 * 30, 200, 255]);
                }
            }
        }
    }
    let mut image = vec![];
    let mut encoder = png::Encoder::new(&mut image, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().and_then(|mut writer| writer.write_image_data(&pixels)).expect("it fits in memory");
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cat::Input;
    use glam::vec2;

    #[test]
    fn reads_both_versions_of_a_sheet() {
        for rows in [9, 11] {
            let atlas = Atlas::decode(&blocks(rows, None), "s.png", 1.0).expect("a good sheet");
            assert_eq!((atlas.top, atlas.ground, atlas.looks), (40.0, 200.0, rows == 11));
            let bytes: Vec<usize> = atlas.levels.iter().map(Vec::len).collect();
            let full = (1536 * rows * 208 * 4) as usize;
            assert_eq!(bytes, [full, full / 4, full / 16, full / 64]);
            let (_, [left, top, right, bottom]) = atlas.frame(&Player::default());
            assert!((left + right).abs() < 1e-3 && top < -82.0 && bottom > 0.0, "{left} {top} {right} {bottom}");
        }
    }

    #[test]
    fn says_what_is_wrong_with_a_sheet() {
        let wrong = |image: &[u8]| Atlas::decode(image, "s.png", 1.0).err().unwrap_or_default();
        assert!(wrong(&blocks(8, None)).contains("1536x1664"));
        assert!(wrong(&blocks(9, Some((3, 2)))).contains("row 3 column 2"));
        assert!(wrong(b"RIFF????WEBP").len() > 3);
        assert!(wrong(b"hello").contains("neither"));
    }

    #[test]
    fn plays_the_row_that_fits() {
        let mut cat = Cat::new(Vec2::ZERO);
        let mut player = Player::default();
        let mut run = |input: Input, seconds: f32, speed: f32| {
            let mut input = input;
            let mut seen = vec![];
            for _ in 0..(seconds * 60.0) as usize {
                input.pointer.x += speed / 60.0;
                cat.update(1.0 / 60.0, input);
                player.step(&cat, 1.0 / 60.0);
                (input.volume, input.shake) = (None, None);
                if seen.last() != Some(&player.row) {
                    seen.push(player.row);
                }
            }
            (seen, input.pointer)
        };
        let (seen, at) = run(Input::at(Vec2::ZERO), 1.0, 300.0);
        assert_eq!(seen.last(), Some(&Row::RunRight));
        let (seen, at) = run(Input::at(at), 1.5, -300.0);
        assert_eq!(seen.last(), Some(&Row::RunLeft));
        let (seen, at) = run(Input::at(at), 4.0, 0.0);
        assert_eq!(seen, [Row::RunLeft, Row::Look, Row::Idle], "it looks at the pointer before it idles");
        run(Input { buttons: [true, false, false], ..Input::at(at) }, 0.05, 0.0);
        let (seen, _) = run(Input::at(at), 1.5, 0.0);
        assert_eq!(seen, [Row::Wave, Row::Idle]);
        let (seen, _) = run(Input::at(at), 6.0, 0.0);
        assert_eq!(seen.last(), Some(&Row::Wait));
    }

    #[test]
    fn looks_at_the_pointer_clockwise_from_the_top() {
        let look = |pointer: Vec2| {
            let mut cat = Cat::new(Vec2::ZERO);
            cat.at = Vec2::ZERO;
            cat.update(1e-4, Input::at(pointer));
            let mut player = Player { row: Row::Look, ..Default::default() };
            player.step(&cat, 0.0);
            player.look
        };
        assert_eq!(look(vec2(0.0, -500.0)), 0);
        assert_eq!(look(vec2(500.0, -48.0)), 4);
        assert_eq!(look(vec2(0.0, 500.0)), 8);
        assert_eq!(look(vec2(-500.0, -48.0)), 12);
    }

    #[test]
    fn frames_last_as_long_as_they_should() {
        let column = |milliseconds| Player::at(Row::Wave, milliseconds).cell(false);
        assert_eq!([0.0, 139.0, 141.0, 421.0, 699.0, 701.0].map(column).map(|c| c.1), [0, 0, 1, 3, 3, 0]);
    }
}

#[cfg(test)]
mod extended_tests {
    use super::*;
    use crate::{cat::Input, pet::Pet};
    #[test]
    fn independent_gestures_and_bounded_atlas() {
        let folder = std::env::temp_dir().join(format!("mail-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let json = r#"{"displayName":"Mail","spritesheetPath":"mail.png","catCursor":{"version":2,"baseRows":9,"animations":{"bow":{"row":9,"frames":4,"durations":[90,120,320,160]},"letter":{"row":9,"column":4,"frames":4,"fps":8}},"events":{"left_click":"bow","right_click":"letter"}}}"#;
        std::fs::write(folder.join("mail.png"), blocks(10, None)).unwrap();
        let open = |text: &str| {
            std::fs::write(folder.join("pet.json"), text).unwrap();
            Pet::open(&folder)
        };
        assert!(open(&json.replace("letter", "other").replacen("other", "letter", 1)).is_err());
        assert!(open(&json.replace("90,120", "90")).is_err());
        assert!(open(&json.replace("row\":9", "row\":10")).is_err());
        let p = open(json).unwrap();
        for button in 0..2 {
            let mut c = Cat::new(Vec2::ZERO);
            c.set_manner(p.manner.clone());
            let mut player = Player::default();
            let mut input = Input::at(Vec2::new(30., 0.));
            input.buttons[button] = true;
            c.update(0.02, input);
            player.step(&c, 0.02);
            let (uv, _) = p.atlas().unwrap().frame(&player);
            assert_eq!([uv[0], uv[1]], [button as f32 * 768., 1872.]);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
