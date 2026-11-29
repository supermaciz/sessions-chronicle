//! Registry of the agent skills bundled with Sessions Chronicle.
//!
//! Only the skills listed in [`SKILLS`] ship with the application. Each
//! skill's `text` is embedded at compile time from the repository `skills/`
//! directory, so the binary needs no runtime assets.

/// An agent skill bundled with Sessions Chronicle.
pub struct Skill {
    /// Kebab-case identifier, unique across [`SKILLS`].
    pub name: &'static str,
    /// One-line description shown in skill listings.
    pub summary: &'static str,
    /// Full skill document, embedded at compile time.
    pub text: &'static str,
}

/// The skills bundled with Sessions Chronicle.
pub const SKILLS: &[Skill] = &[Skill {
    name: "query-sessions",
    summary: "Search indexed sessions, transcripts, and tool calls",
    text: include_str!("../../../skills/query-sessions/SKILL.md"),
}];

/// Looks up a skill by exact, case-sensitive name.
pub fn find(name: &str) -> Option<&'static Skill> {
    SKILLS.iter().find(|skill| skill.name == name)
}

/// Formats `skills` as aligned name/summary lines.
pub fn format_listing(skills: &[Skill]) -> String {
    let width = skills
        .iter()
        .map(|skill| skill.name.chars().count())
        .max()
        .unwrap_or(0);
    skills
        .iter()
        .map(|skill| format!("{:<width$}    {}\n", skill.name, skill.summary))
        .collect()
}

/// Lists the names of all bundled skills, comma-separated, in registry order.
pub fn available_names() -> String {
    SKILLS
        .iter()
        .map(|skill| skill.name)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_listing_aligns_summaries_after_longest_name() {
        let skills = [
            Skill {
                name: "ab",
                summary: "Short name",
                text: "",
            },
            Skill {
                name: "abcdef",
                summary: "Long name",
                text: "",
            },
        ];
        assert_eq!(
            format_listing(&skills),
            "ab        Short name\nabcdef    Long name\n"
        );
    }

    #[test]
    fn format_listing_of_registry_matches_spec_line() {
        assert_eq!(
            format_listing(SKILLS),
            "query-sessions    Search indexed sessions, transcripts, and tool calls\n"
        );
    }

    #[test]
    fn registry_entries_are_valid() {
        let mut seen = std::collections::HashSet::new();
        for skill in SKILLS {
            assert!(!skill.name.is_empty(), "skill name must not be empty");
            assert!(
                skill
                    .name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "skill name {:?} must contain only [a-z0-9-]",
                skill.name
            );
            assert!(
                !skill.name.starts_with('-') && !skill.name.ends_with('-'),
                "skill name {:?} must not start or end with '-'",
                skill.name
            );
            assert!(
                skill.name.split('-').all(|segment| !segment.is_empty()),
                "skill name {:?} must not contain empty segments",
                skill.name
            );
            assert!(
                seen.insert(skill.name),
                "skill name {:?} is registered twice",
                skill.name
            );
            assert!(!skill.summary.is_empty(), "skill summary must not be empty");
            assert!(
                !skill.summary.contains('\n'),
                "skill summary must be one line"
            );
            assert_eq!(
                skill.summary,
                skill.summary.trim(),
                "skill summary must be trimmed"
            );

            assert!(
                skill.text.starts_with("---\n"),
                "skill {:?} text must start with YAML frontmatter",
                skill.name
            );
            let lines: Vec<&str> = skill.text.lines().collect();
            let closing = lines
                .iter()
                .enumerate()
                .skip(1)
                .find_map(|(index, line)| (*line == "---").then_some(index))
                .unwrap_or_else(|| {
                    panic!(
                        "skill {:?} frontmatter has no closing `---` delimiter line",
                        skill.name
                    )
                });
            let frontmatter = &lines[1..closing];
            let expected = format!("name: {}", skill.name);
            assert!(
                frontmatter.contains(&expected.as_str()),
                "skill {:?} frontmatter must contain the line `{expected}`",
                skill.name
            );
        }
    }

    #[test]
    fn find_matches_exact_name_only() {
        assert_eq!(
            find("query-sessions").map(|s| s.name),
            Some("query-sessions")
        );
        assert!(find("Query-Sessions").is_none());
        assert!(find("nope").is_none());
        assert!(find("").is_none());
    }

    #[test]
    fn available_names_lists_registry_in_order() {
        assert_eq!(available_names(), "query-sessions");
    }
}
