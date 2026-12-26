//! What the program does without showing a pet: for those who make pets, and
//! for the AI that makes them for somebody.

use crate::{pets, skill};
use cat_cursor::{
    pet::{Look, Pet},
    preview,
    render::Renderer,
};
use std::path::{self, Path, PathBuf};

pub const USAGE: &str = "\
A pet that takes the place of the mouse arrow.

  --size N                       its size in percent, from 40 to 300
  --cat PET                      the pet to show: black, orange or an installed one
  --follow                       keep the arrow, and follow it
  --demo                         follow a made-up pointer, and report on the frames
  --seconds N                    quit after so long

These show no pet, but do something and quit. PET is a folder or the name of
an installed pet:

  --pets                         list the pets there are
  --simulate PET SCENARIO        trace idle, sleep-cycle, rapid-click, drag, nest
                                 or interactions
  --check PET                    say what is wrong with it
  --preview PET OUT.png [ACTION] draw it in all its poses, its nest ('nest'), or
                                 volume feedback ('volume'), an action by trigger or number,
                                 or a sprite animation ('clip:NAME')
  --install PET                  check it, and copy it to the pets folder
  --install-skill FOLDER         put the skill for making pets with an AI there
  --skill                        print that skill, to paste it somewhere";

/// The folder `text` means: the one with the file in it, if it is one.
fn folder(text: &str) -> Result<PathBuf, String> {
    let path = path::absolute(text).map_err(|e| format!("{text}: {e}"))?;
    match path.parent() {
        Some(parent) if path.is_file() => Ok(parent.into()),
        _ if path.is_dir() => Ok(path),
        _ => Err(format!("there is no folder {}", path.display())),
    }
}

fn open(text: &str) -> Result<Pet, String> {
    if Pet::built_in(text).is_none() && Path::new(text).exists() { Pet::open(&folder(text)?) } else { pets::open(text) }
}

fn about(pet: &Pet) -> String {
    let kind = match &pet.look {
        Look::Rig(rig) => {
            let actions: Vec<&str> = pet.manner.actions.iter().map(|a| a.on.name()).collect();
            let actions = if actions.is_empty() { "none of its own".into() } else { actions.join(", ") };
            format!("skeleton, {} parts, {} marks, actions: {actions}", rig.parts.len(), rig.marks.len())
        }
        Look::Sheet(atlas) => format!("sprite sheet of {}x{}", atlas.size[0], atlas.size[1]),
    };
    format!("{} ({}): {kind}", pet.id, pet.name)
}

/// The number in its file of the action called `text`.
fn action(pet: &Pet, text: &str) -> Result<usize, String> {
    let actions = &pet.manner.actions;
    let number = text.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).filter(|&n| n < actions.len());
    number.or_else(|| actions.iter().position(|a| a.on.name() == text)).ok_or_else(|| {
        let known: Vec<&str> = actions.iter().map(|a| a.on.name()).collect();
        format!("it has no action {text}; it has: {}", if known.is_empty() { "none".into() } else { known.join(", ") })
    })
}

fn draw(pet: &str, out: &str, only: Option<&str>) -> Result<String, String> {
    let pet = open(pet)?;
    let (mut renderer, _) = Renderer::new(None).map_err(|e| e.to_string())?;
    let preview = if let Some(id) = only.and_then(|s| s.strip_prefix("clip:")) {
        preview::preview_clip(&mut renderer, &pet, id)?
    } else if only == Some("nest") {
        preview::preview_nest(&mut renderer, &pet).map_err(|e| e.to_string())?
    } else if only == Some("volume") && !pet.manner.actions.iter().any(|a| a.on.name() == "volume") {
        preview::preview_volume(&mut renderer, &pet).map_err(|e| e.to_string())?
    } else {
        let only = only.map(|text| action(&pet, text)).transpose()?;
        preview::preview(&mut renderer, &pet, only).map_err(|e| e.to_string())?
    };
    let mut lines = vec![about(&pet)];
    preview.sheet.save(Path::new(out)).map_err(|e| format!("cannot write to {out}: {e}"))?;
    lines.extend(preview.legend);
    lines.extend(preview.warnings.into_iter().map(|w| format!("warning: {w}")));
    lines.push(format!("wrote {out}"));
    Ok(lines.join("\n"))
}

fn install(text: &str) -> Result<String, String> {
    let to = pets::folder().ok_or("there is no place for pets")?;
    let (id, there) = pets::install(&folder(text)?, &to)?;
    let how = if there { "updated" } else { "installed" };
    Ok(format!(
        "{how} {id} in {}\npick it in the menu of the tray icon, or start with --cat {id}",
        to.join(&id).display()
    ))
}

fn list() -> String {
    let line = |entry: pets::Entry| match entry.name {
        Some(name) => format!("{}  {name}", entry.id),
        None => format!("{}  has something wrong with it; try --check {0}", entry.id),
    };
    let lines: Vec<String> = pets::list().into_iter().map(line).collect();
    let folder = pets::folder().map_or_else(String::new, |f| format!("\nthose people add are in {}", f.display()));
    lines.join("\n") + &folder
}

/// Does what `args` ask for, and returns what to say about it. None if they
/// ask for a pet instead.
pub fn run(args: &[&str]) -> Option<Result<String, String>> {
    Some(match args {
        ["--help" | "-h"] => Ok(USAGE.into()),
        ["--version"] => Ok(env!("CARGO_PKG_VERSION").into()),
        ["--pets"] => Ok(list()),
        ["--simulate", pet, scenario] => open(pet).and_then(|p| preview::simulate(&p, scenario)),
        ["--check", pet] => open(pet).map(|pet| {
            let mut result = format!("ok: {}", about(&pet));
            for warning in pet.manner.warnings() {
                result.push_str(&format!("\nwarning: {warning}"));
            }
            result
        }),
        ["--preview", pet, out] => draw(pet, out, None),
        ["--preview", pet, out, action] => draw(pet, out, Some(action)),
        ["--install", pet] => install(pet),
        ["--install-skill", folder] => skill::install(Path::new(folder))
            .map(|to| format!("installed the skill in {}", to.display()))
            .map_err(|e| format!("cannot write to {folder}: {e}")),
        ["--skill"] => Ok(skill::text().trim_end().into()),
        ["--simulate" | "--pets" | "--check" | "--preview" | "--install" | "--install-skill" | "--skill", ..] => {
            Err(format!("{} takes something else after it\n\n{USAGE}", args[0]))
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_its_own_options_from_those_of_the_pet() {
        assert!(run(&[]).is_none());
        assert!(run(&["--demo", "--check"]).is_none());
        assert!(run(&["--help"]).is_some_and(|r| r.is_ok()));
        for args in [&["--check"][..], &["--preview", "black"], &["--install", "a", "b"], &["--pets", "x"]] {
            assert!(run(args).is_some_and(|r| r.is_err_and(|e| e.contains("takes something else"))), "{args:?}");
        }
    }

    #[test]
    fn checks_pets() {
        assert_eq!(
            run(&["--check", "black"]),
            Some(Ok("ok: black (黑猫): skeleton, 0 parts, 0 marks, actions: none of its own".into()))
        );
        assert!(run(&["--check", "no/such/pet"]).is_some_and(|r| r.is_err()));
        let pet = Pet::built_in("black").expect("it is built in");
        assert!(action(&pet, "shake").is_err_and(|e| e.contains("none")));
    }
}
