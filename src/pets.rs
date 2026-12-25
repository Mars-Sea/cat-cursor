//! The pets there are to choose from: the built-in ones, and what people put
//! into the pets folder next to the settings.

use crate::settings;
use cat_cursor::pet::{self, BUILT_IN, Look, Pet, RIG_FILE, SHEET_FILE};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

const CHECK: Duration = Duration::from_secs(1);

pub fn folder() -> Option<PathBuf> {
    Some(settings::folder()?.join("pets"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    /// None if something is wrong with it.
    pub name: Option<String>,
}

type Files = Vec<(OsString, Option<SystemTime>, u64)>;

/// Every pet in `folder`, with what tells whether its files have changed.
fn files(folder: &Path) -> BTreeMap<String, Files> {
    let list = |path: &Path| fs::read_dir(path).into_iter().flatten().flatten();
    let pets = list(folder).filter_map(|entry| {
        let path = entry.path();
        if !path.is_dir() {
            return None;
        }
        let id = pet::id_of(&path).ok()?;
        let file = |file: fs::DirEntry| {
            let about = fs::metadata(file.path()).ok()?;
            Some((file.file_name(), about.modified().ok(), about.len()))
        };
        let mut files: Files = list(&path).filter_map(file).collect();
        files.sort();
        Some((id, files))
    });
    pets.collect()
}

fn entries(folder: &Path, files: &BTreeMap<String, Files>) -> Vec<Entry> {
    let built_in = BUILT_IN.iter().filter_map(|(id, _)| Pet::built_in(id)).map(|p| Entry { id: p.id, name: Some(p.name) });
    let installed = files.keys().map(|id| Entry { id: id.clone(), name: pet::name_of(&folder.join(id)).ok() });
    built_in.chain(installed).collect()
}

/// Everything there is now.
pub fn list() -> Vec<Entry> {
    folder().map_or_else(|| entries(Path::new(""), &BTreeMap::new()), |folder| entries(&folder, &files(&folder)))
}

/// Opens the built-in or installed pet called `id`.
pub fn open(id: &str) -> Result<Pet, String> {
    if let Some(pet) = Pet::built_in(id) {
        return Ok(pet);
    }
    // It comes from a text file or the command line, and must not lead elsewhere.
    let mut parts = Path::new(id).components();
    let plain = matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None));
    let path = folder().filter(|_| plain).map(|folder| folder.join(id)).filter(|path| path.is_dir());
    match path {
        Some(path) => Pet::open(&path),
        None => {
            let known: Vec<String> = list().into_iter().map(|entry| entry.id).collect();
            Err(format!("there is no pet called {id}; there are {}", known.join(", ")))
        }
    }
}

/// Copies the pet in `from` into `folder`, over an earlier version of it.
/// Only what the app reads is copied. Returns its id and whether it was there.
pub fn install(from: &Path, folder: &Path) -> Result<(String, bool), String> {
    let pet = Pet::open(from)?;
    let to = folder.join(&pet.id);
    let there = to.is_dir();
    if there && fs::canonicalize(&to).ok() == fs::canonicalize(from).ok() {
        return Ok((pet.id, true));
    }
    let copy = || -> io::Result<()> {
        fs::create_dir_all(&to)?;
        // A pet that is on screen reads its files at any moment, so each of
        // them appears whole, and the one that names the others comes last.
        let place = |name: &str| {
            let half = to.join(".installing");
            fs::copy(from.join(name), &half)?;
            fs::rename(&half, to.join(name))
        };
        match &pet.look {
            Look::Rig(_) => place(RIG_FILE),
            Look::Sheet(atlas) => {
                place(&atlas.file)?;
                place(SHEET_FILE)?;
                // It would go before the sheet.
                fs::remove_file(to.join(RIG_FILE)).or_else(|e| match e.kind() {
                    io::ErrorKind::NotFound => Ok(()),
                    _ => Err(e),
                })
            }
        }
    };
    copy().map_err(|e| format!("cannot write to {}: {e}", to.display()))?;
    Ok((pet.id, there))
}

/// Notices when somebody adds, changes or removes a pet.
pub struct Watch {
    folder: Option<PathBuf>,
    files: BTreeMap<String, Files>,
    checked: Instant,
}

pub struct Change {
    pub entries: Vec<Entry>,
    /// The ones that are new or different.
    pub changed: Vec<String>,
}

impl Watch {
    pub fn new(folder: Option<PathBuf>) -> Self {
        let files = folder.as_deref().map(files).unwrap_or_default();
        Watch { folder, files, checked: Instant::now() }
    }

    pub fn entries(&self) -> Vec<Entry> {
        entries(self.folder.as_deref().unwrap_or(Path::new("")), &self.files)
    }

    pub fn look(&mut self, now: Instant) -> Option<Change> {
        if now.saturating_duration_since(self.checked) < CHECK {
            return None;
        }
        self.checked = now;
        let files = files(self.folder.as_deref()?);
        if files == self.files {
            return None;
        }
        let changed = files.iter().filter(|(id, files)| self.files.get(*id) != Some(files));
        let changed = changed.map(|(id, _)| id.clone()).collect();
        self.files = files;
        Some(Change { entries: self.entries(), changed })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, process};

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = env::temp_dir().join(format!("cat-cursor-{name}-{}", process::id()));
            fs::create_dir_all(&path).expect("there is a temporary folder");
            Folder(path)
        }

        fn write(&self, pet: &str, name: &str) -> PathBuf {
            let folder = self.0.join(pet);
            let text = BUILT_IN[0].1.replace("黑猫", name);
            fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join(RIG_FILE), text)).expect("it can be written to");
            folder
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn entry(id: &str, name: Option<&str>) -> Entry {
        Entry { id: id.into(), name: name.map(Into::into) }
    }

    #[test]
    fn lists_what_is_in_the_folder() {
        let folder = Folder::new("list");
        folder.write("tiger", "Tiger");
        folder.write("broken", "a name that is much longer than a name may be");
        folder.write(".hidden", "Hidden");
        folder.write("black", "Impostor");
        fs::write(folder.0.join("notes.txt"), "").expect("it can be written to");
        let list = Watch::new(Some(folder.0.clone())).entries();
        assert_eq!(list, [
            entry("black", Some("黑猫")),
            entry("orange", Some("橘猫")),
            entry("broken", None),
            entry("tiger", Some("Tiger")),
        ]);
        assert_eq!(Watch::new(None).entries().len(), 2);
    }

    #[test]
    fn notices_what_changes() {
        let folder = Folder::new("watch");
        folder.write("tiger", "Tiger");
        let mut watch = Watch::new(Some(folder.0.clone()));
        let mut later = Instant::now();
        let mut look = || {
            later += CHECK * 2;
            watch.look(later)
        };
        assert!(look().is_none());
        folder.write("fox", "Fox");
        assert_eq!(look().map(|c| (c.changed, c.entries.len())), Some((vec!["fox".into()], 4)));
        folder.write("tiger", "Old Tiger");
        assert_eq!(look().map(|c| c.changed), Some(vec!["tiger".into()]));
        fs::remove_dir_all(folder.0.join("fox")).expect("it was there");
        assert_eq!(look().map(|c| (c.changed, c.entries.len())), Some((vec![], 3)));
        assert!(look().is_none());
    }

    #[test]
    fn installs_a_pet_and_then_a_newer_one() {
        let (work, pets) = (Folder::new("work"), Folder::new("installed"));
        let source = work.write("tiger", "Tiger");
        fs::write(source.join("sketch.txt"), "").expect("it can be written to");
        assert_eq!(install(&source, &pets.0), Ok(("tiger".into(), false)));
        work.write("tiger", "Old Tiger");
        assert_eq!(install(&source, &pets.0), Ok(("tiger".into(), true)));
        let there = pets.0.join("tiger");
        assert_eq!(pet::name_of(&there), Ok("Old Tiger".into()));
        let files: Vec<_> = fs::read_dir(&there).expect("it is there").flatten().map(|f| f.file_name()).collect();
        assert_eq!(files, [RIG_FILE]);
        assert_eq!(install(&there, &pets.0), Ok(("tiger".into(), true)), "it is installed already");
        assert!(there.join(RIG_FILE).is_file());

        work.write("tiger", "a name that is much longer than a name may be");
        assert!(install(&source, &pets.0).is_err());
        assert_eq!(pet::name_of(&there), Ok("Old Tiger".into()), "a broken one does not replace it");
        assert!(install(&work.write("orange", "Impostor"), &pets.0).is_err_and(|e| e.contains("built-in")));
    }

    #[test]
    fn opens_nothing_outside_the_folder() {
        for id in ["", ".", "..", "../pets/x", "/etc", "a/b"] {
            assert!(open(id).is_err_and(|e| e.contains("no pet called")), "{id}");
        }
        assert!(open("orange").is_ok());
    }
}
