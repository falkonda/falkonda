//! What an AI has to know to use this program: `ecad skill`. The same file is what an AI finds that opens the repository.
use ecad_cli::skill::{BOARDS, Skill, skill};

/// How to use all of it. How to make boards is a skill of its own, from the board app.
pub const WHOLE: Skill = Skill { name: "falkonda", text: include_str!("../../../.agents/skills/falkonda/SKILL.md") };

pub fn command(words: &[&str]) -> Result<(), String> {
    let home = std::env::home_dir().filter(|h| h.is_absolute()).ok_or("this computer has no home folder for you".to_string());
    skill(words, &[WHOLE, BOARDS], home.as_deref().map_err(Clone::clone)).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_is_as_the_format_wants_it() {
        let head = WHOLE.text.strip_prefix("---\nname: falkonda\ndescription: ").unwrap().split("\n---\n").next().unwrap();
        assert!(head.len() < 1024 && !head.contains('\n') && !head.contains(": "), "{head}");
    }
}
