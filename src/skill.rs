//! The skill that teaches an AI to make pets. It is one text, which works as
//! an agent skill in a folder and as a prompt to paste.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const NAME: &str = "cat-cursor-pet";
const TEXT: &str = include_str!("../skills/cat-cursor-pet/SKILL.md");
const OPENAI_YAML: &str = include_str!("../skills/cat-cursor-pet/agents/openai.yaml");
/// The line of it that says where this program is.
const PLACE: &str = "程序位置：";

/// The skill as it is on this computer.
pub fn text() -> String {
    placed(env::current_exe().ok().as_deref())
}

fn placed(program: Option<&Path>) -> String {
    let Some(program) = program else { return TEXT.into() };
    let line = |line: &str| {
        if line.starts_with(PLACE) {
            let end = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
            format!("{PLACE}`{}`。如果那里没有了，请用户告诉你程序在哪。{end}", program.display())
        } else {
            line.to_string()
        }
    };
    TEXT.split_inclusive('\n').map(line).collect()
}

/// Puts the skill into a folder of skills, and returns where it is.
pub fn install(folder: &Path) -> io::Result<PathBuf> {
    let to = folder.join(NAME);
    let agents = to.join("agents");
    fs::create_dir_all(&agents)?;
    fs::write(to.join("SKILL.md"), text())?;
    fs::write(agents.join("openai.yaml"), OPENAI_YAML)?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cat_cursor::pet::{Channel, NestBadge, NestStyle, Pet, Trigger};

    fn blocks(language: &str) -> Vec<String> {
        let text = TEXT.replace("\r\n", "\n");
        let start = format!("```{language}\n");
        text.split(start.as_str()).skip(1).filter_map(|rest| rest.split("```").next().map(str::to_string)).collect()
    }

    #[test]
    fn says_where_the_program_is() {
        assert_eq!(TEXT.lines().filter(|l| l.starts_with(PLACE)).count(), 1);
        let text = placed(Some(Path::new("/A b/cat-cursor")));
        assert!(text.contains(&format!("{PLACE}`/A b/cat-cursor`。")));
        assert_eq!(text.lines().count(), TEXT.lines().count());
    }

    #[test]
    fn is_a_skill() {
        let text = TEXT.replace("\r\n", "\n");
        let head = text.strip_prefix("---\n").and_then(|t| t.split("\n---\n").next()).expect("it starts with a head");
        assert!(head.lines().any(|l| l == format!("name: {NAME}")));
        assert!(head.lines().any(|l| l == "disable-model-invocation: true"));
        let about = head.lines().find_map(|l| l.strip_prefix("description: ")).expect("it says what it is for");
        assert!(about.chars().count() < 1024 && !about.contains(": "), "it would not be read as plain YAML");
        assert!(OPENAI_YAML.lines().any(|l| l.trim() == "allow_implicit_invocation: false"));
    }

    #[test]
    fn its_examples_work() {
        let all = blocks("toml");
        let whole: Vec<&str> = all.iter().map(String::as_str).filter(|b| b.starts_with("format = 1")).collect();
        assert!(!whole.is_empty());
        for text in whole {
            Pet::from_toml("example", text).unwrap_or_else(|e| panic!("{e}\nin\n{text}"));
        }
        // The others are pieces to add to a pet.
        let least = "format = 1\nname = \"T\"\n[colors]\nfur = \"#EE8E35\"\nline = \"#713619\"\neye = \"#371B10\"\nlid = \"#713619\"\n";
        for text in all.iter().map(String::as_str).filter(|b| b.starts_with('[')) {
            let base = if text.contains("[colors]") { "format = 1\nname = \"T\"\n" } else { least };
            Pet::from_toml("example", &format!("{base}{text}")).unwrap_or_else(|e| panic!("{e}\nin\n{text}"));
        }
    }

    #[test]
    fn sprite_examples_are_valid_json_and_extensions() {
        let sheets = blocks("json");
        assert!(!sheets.is_empty());
        for block in sheets {
            let json: serde_json::Value = serde_json::from_str(&block).unwrap();
            assert!(json["spritesheetPath"].is_string() && json["displayName"].is_string());
            if let Some(data) = json.get("catCursor") {
                let lib: cat_cursor::sprite::Library = serde_json::from_value(data.clone()).unwrap();
                lib.validate().unwrap();
            }
        }
    }

    #[test]
    fn knows_every_trigger_and_channel() {
        let names = Trigger::ALL
            .iter()
            .map(|t| t.name())
            .chain(Channel::ALL.iter().map(|c| c.name()))
            .chain(NestStyle::ALL.iter().map(|s| s.name()))
            .chain(NestBadge::ALL.iter().map(|b| b.name()));
        let missing: Vec<&str> = names.filter(|name| !TEXT.contains(&format!("`{name}`"))).collect();
        assert!(missing.is_empty(), "{missing:?}");
        for row in cat_cursor::sprite::ROWS {
            assert!(TEXT.contains(&format!("`{}`", row.0)), "{}", row.0);
        }
    }
}
