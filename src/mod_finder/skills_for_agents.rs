//! Skills for agents in a site mod: every `skills/<name>/SKILL.md` in its folder, in the open
//! Agent Skills format (front matter with `name` and `description`, then the text). Nothing
//! declares them. Only the text is read; other files in a skill's folder are not served. See
//! plans/43-skills-and-tools-for-any-site-plan.md.

use std::{fs, path::Path};

/// The folder of a site mod that holds its skills. The copy that the web engine runs leaves it
/// out, so no page can read it.
pub const FOLDER_OF_SKILLS_FOR_AGENTS: &str = "skills";
/// What every skill's file is called.
const FILE_OF_A_SKILL: &str = "SKILL.md";
/// The longest `SKILL.md`, in characters.
const LONGEST_SKILL_FOR_AGENTS: usize = 30_000;
/// As the Agent Skills format says.
const LONGEST_NAME_OF_A_SKILL: usize = 64;
const LONGEST_DESCRIPTION_OF_A_SKILL: usize = 1024;

/// One skill, as its `SKILL.md` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillForAgents {
    /// Also the name of its folder.
    pub name: String,
    /// When to use it, for the agent.
    pub description: String,
    /// What follows the front matter.
    pub text: String,
}

/// Every skill in the mod's folder, sorted by name. Each problem names its file, and is a
/// reason why the mod can't run. No `skills` folder means no skills.
pub fn read_skills_for_agents(mod_folder: &Path) -> Result<Vec<SkillForAgents>, Vec<String>> {
    let folder = mod_folder.join(FOLDER_OF_SKILLS_FOR_AGENTS);
    let Ok(entries) = fs::read_dir(&folder) else {
        return Ok(Vec::new());
    };
    let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    let mut skills = Vec::new();
    let mut problems = Vec::new();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if !path.is_dir() {
            problems.push(format!(
                "{}: only folders go in {FOLDER_OF_SKILLS_FOR_AGENTS}/, each with a {FILE_OF_A_SKILL}, such as {FOLDER_OF_SKILLS_FOR_AGENTS}/my-skill/{FILE_OF_A_SKILL}",
                path.display()
            ));
            continue;
        }
        let file = path.join(FILE_OF_A_SKILL);
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(_) if !file.is_file() => {
                problems.push(format!("{}: there is no {FILE_OF_A_SKILL} in this skill's folder", path.display()));
                continue;
            }
            Err(error) => {
                problems.push(format!("{}: could not read it as UTF-8 text: {error}", file.display()));
                continue;
            }
        };
        match understand_skill(&name, &text) {
            Ok(skill) => skills.push(skill),
            Err(problem) => problems.push(format!("{}: {problem}", file.display())),
        }
    }
    match problems.is_empty() {
        true => Ok(skills),
        false => Err(problems),
    }
}

/// Whether the Agent Skills format allows this name: lowercase letters, digits and hyphens.
fn is_name_of_a_skill(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= LONGEST_NAME_OF_A_SKILL
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-')
}

/// `folder` is the name of the skill's folder.
fn understand_skill(folder: &str, text: &str) -> Result<SkillForAgents, String> {
    if !is_name_of_a_skill(folder) {
        return Err(format!(
            "\"{folder}\" can't be the name of a skill: use lowercase letters, digits and hyphens, at most {LONGEST_NAME_OF_A_SKILL}, such as review-pull-request"
        ));
    }
    let length = text.chars().count();
    if length > LONGEST_SKILL_FOR_AGENTS {
        return Err(format!(
            "it has {length} characters, and a skill may have at most {LONGEST_SKILL_FOR_AGENTS}"
        ));
    }
    let (front_matter, body) = split_front_matter(text).ok_or_else(|| {
        format!(
            "it must start with front matter between two lines of ---, such as:\n---\nname: {folder}\ndescription: When to use it.\n---"
        )
    })?;
    let name = read_field(front_matter, "name");
    let description = read_field(front_matter, "description");
    let Some(name) = name.filter(|name| !name.is_empty()) else {
        return Err(format!("its front matter has no name. Add: name: {folder}"));
    };
    if name != folder {
        return Err(format!(
            "its name is \"{name}\", but its folder is \"{folder}\". They must be the same"
        ));
    }
    let Some(description) = description.filter(|description| !description.is_empty()) else {
        return Err(
            "its front matter has no description. Add one or two sentences that say when the agent should use it"
                .into(),
        );
    };
    if description.chars().count() > LONGEST_DESCRIPTION_OF_A_SKILL {
        return Err(format!(
            "its description is longer than {LONGEST_DESCRIPTION_OF_A_SKILL} characters"
        ));
    }
    Ok(SkillForAgents {
        name,
        description,
        text: body.trim().to_string(),
    })
}

/// The front matter and the rest, if the text starts with `---`.
fn split_front_matter(text: &str) -> Option<(&str, &str)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n"))?;
    let mut start_of_line = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Some((&rest[..start_of_line], &rest[start_of_line + line.len()..]));
        }
        start_of_line += line.len();
    }
    None
}

/// A field of YAML front matter, as the Agent Skills format uses it: a value, quoted or not,
/// which may go on over the indented lines below, or a block after `>` or `|` on them.
fn read_field(front_matter: &str, key: &str) -> Option<String> {
    let mut lines = front_matter.lines().peekable();
    while let Some(line) = lines.next() {
        let Some(value) = line.strip_prefix(key).and_then(|rest| rest.strip_prefix(':')) else {
            continue;
        };
        let value = value.trim();
        if let Some(style) = value.chars().next().filter(|first| *first == '>' || *first == '|') {
            let mut block = Vec::new();
            while let Some(next) = lines.peek() {
                if !next.is_empty() && !next.starts_with([' ', '\t']) {
                    break;
                }
                block.push(next.trim());
                lines.next();
            }
            let separator = if style == '>' { " " } else { "\n" };
            let joined = block.join(separator);
            return Some(joined.trim().to_string());
        }
        let mut words = vec![value];
        while let Some(next) = lines.peek().filter(|next| next.starts_with([' ', '\t']) && !next.trim().is_empty()) {
            words.push(next.trim());
            lines.next();
        }
        let joined = words.into_iter().filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
        return Some(unquote(&joined));
    }
    None
}

fn unquote(value: &str) -> String {
    let is_quoted_with = |quote: char| value.len() >= 2 && value.starts_with(quote) && value.ends_with(quote);
    if is_quoted_with('"') {
        value[1..value.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\")
    } else if is_quoted_with('\'') {
        value[1..value.len() - 1].replace("''", "'")
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    const GOOD: &str = "---\nname: try-it\ndescription: \"For trying: it works.\"\nlicense: MIT\n---\n\n# Try it\n\nSay the word.\n";

    #[test]
    fn every_skill_md_in_a_folder_of_skills_is_a_skill() {
        let folder = TemporaryFolder::new();
        assert_eq!(read_skills_for_agents(folder.path()), Ok(Vec::new()));
        folder.write("skills/try-it/SKILL.md", GOOD);
        folder.write("skills/try-it/notes.txt", "not served");
        folder.write(
            "skills/a-block/SKILL.md",
            "---\nname: a-block\ndescription: >\n  Two lines\n  of description.\nmetadata:\n  x: y\n---\nText",
        );
        folder.write("skills/.hidden/whatever", "");
        folder.write(
            "skills/plain/SKILL.md",
            "---\nname: plain\ndescription:\n  On the next line,\n  and the one after.\n---\nText",
        );
        let skills = read_skills_for_agents(folder.path()).unwrap();
        assert_eq!(
            skills,
            [
                SkillForAgents {
                    name: "a-block".into(),
                    description: "Two lines of description.".into(),
                    text: "Text".into(),
                },
                SkillForAgents {
                    name: "plain".into(),
                    description: "On the next line, and the one after.".into(),
                    text: "Text".into(),
                },
                SkillForAgents {
                    name: "try-it".into(),
                    description: "For trying: it works.".into(),
                    text: "# Try it\n\nSay the word.".into(),
                },
            ]
        );
    }

    #[test]
    fn each_mistake_in_a_skill_names_its_file_and_what_to_do() {
        let cases = [
            ("skills/x/SKILL.md", "no front matter", "must start with front matter"),
            ("skills/x/SKILL.md", "---\ndescription: d\n---\n", "has no name. Add: name: x"),
            ("skills/x/SKILL.md", "---\nname: y\ndescription: d\n---\n", "its name is \"y\", but its folder is \"x\""),
            ("skills/x/SKILL.md", "---\nname: x\n---\n", "has no description"),
            ("skills/Big_Name/SKILL.md", "---\nname: Big_Name\ndescription: d\n---\n", "can't be the name of a skill"),
            ("skills/x/other.md", "", "there is no SKILL.md"),
            ("skills/loose.md", "", "only folders go in skills/"),
        ];
        for (file, text, expected) in cases {
            let folder = TemporaryFolder::new();
            folder.write(file, text);
            let problems = read_skills_for_agents(folder.path()).unwrap_err();
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(problems[0].contains(expected), "{expected:?} isn't in {problems:?}");
            assert!(problems[0].starts_with(&folder.path().display().to_string()), "{problems:?}");
        }
        let folder = TemporaryFolder::new();
        let long = format!("---\nname: x\ndescription: d\n---\n{}", "a".repeat(LONGEST_SKILL_FOR_AGENTS));
        folder.write("skills/x/SKILL.md", &long);
        let problems = read_skills_for_agents(folder.path()).unwrap_err();
        assert!(problems[0].contains("at most 30000"), "{problems:?}");
    }
}
