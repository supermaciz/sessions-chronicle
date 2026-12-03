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
    /// Database schema version the skill's queries target.
    pub schema: i64,
    /// Full skill document, embedded at compile time.
    pub text: &'static str,
}

/// The skills bundled with Sessions Chronicle.
pub const SKILLS: &[Skill] = &[Skill {
    name: "query-sessions",
    summary: "Search indexed sessions, transcripts, and tool calls",
    schema: 23,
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
    use crate::database::schema::{CURRENT_DB_VERSION, initialize_database};

    const VERSION_CLAIM_PREFIXES: [&str; 3] = ["schema **", "version == ", "for schema "];

    /// Returns each numeric schema claim in `text`, keyed by its prefix.
    fn version_claims(text: &str) -> Vec<(&'static str, i64)> {
        let mut claims = Vec::new();
        for prefix in VERSION_CLAIM_PREFIXES {
            for (index, _) in text.match_indices(prefix) {
                let rest = &text[index + prefix.len()..];
                let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if digits.is_empty() {
                    continue;
                }
                let value = digits.parse::<i64>().unwrap_or_else(|_| {
                    panic!("schema claim `{prefix}{digits}` does not fit in i64")
                });
                claims.push((prefix, value));
            }
        }
        claims
    }

    /// Returns the contents of every fenced ```sql block in `text`.
    fn sql_blocks(text: &str) -> Vec<String> {
        let mut blocks = Vec::new();
        let mut current: Option<String> = None;
        for line in text.lines() {
            if current.is_none() {
                if line == "```sql" {
                    current = Some(String::new());
                }
            } else if line == "```" {
                if let Some(block) = current.take() {
                    blocks.push(block);
                }
            } else if let Some(block) = current.as_mut() {
                block.push_str(line);
                block.push('\n');
            }
        }
        blocks
    }

    #[test]
    fn format_listing_aligns_summaries_after_longest_name() {
        let skills = [
            Skill {
                name: "ab",
                summary: "Short name",
                schema: 0,
                text: "",
            },
            Skill {
                name: "abcdef",
                summary: "Long name",
                schema: 0,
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

    #[test]
    fn registry_schema_matches_current_db_version() {
        for skill in SKILLS {
            assert_eq!(skill.schema, CURRENT_DB_VERSION, "skill {:?}", skill.name);
        }
    }

    #[test]
    fn skill_text_version_claims_match_registry_schema() {
        for skill in SKILLS {
            for (prefix, value) in version_claims(skill.text) {
                assert_eq!(
                    value, skill.schema,
                    "skill {:?}: claim `{prefix}{value}`",
                    skill.name
                );
            }
        }
        // Guard against rewording that would make the check vacuous.
        let claims = version_claims(find("query-sessions").unwrap().text);
        for prefix in VERSION_CLAIM_PREFIXES {
            assert!(
                claims.iter().any(|(p, _)| *p == prefix),
                "missing claim {prefix:?}"
            );
        }
    }

    #[test]
    fn version_claims_reads_digits_after_each_prefix() {
        let text = "target schema **23** and version == 22 then documented for schema 7";
        assert_eq!(
            version_claims(text),
            vec![("schema **", 23), ("version == ", 22), ("for schema ", 7)]
        );
    }

    #[test]
    #[should_panic(expected = "schema claim `schema **99999999999999999999` does not fit in i64")]
    fn version_claims_panics_on_overflowing_claim() {
        version_claims("schema **99999999999999999999**");
    }

    #[test]
    fn skill_sql_blocks_run_on_fresh_database() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        for skill in SKILLS {
            for (index, sql) in sql_blocks(skill.text).iter().enumerate() {
                let mut stmt = conn.prepare(sql).unwrap_or_else(|e| {
                    panic!("skill {:?} sql block {index}: {e}\n{sql}", skill.name)
                });
                let params = vec!["0"; stmt.parameter_count()];
                let mut rows = stmt.query(rusqlite::params_from_iter(params)).unwrap();
                while rows
                    .next()
                    .unwrap_or_else(|e| panic!("skill {:?} block {index}: {e}", skill.name))
                    .is_some()
                {}
            }
        }
        assert_eq!(sql_blocks(find("query-sessions").unwrap().text).len(), 8);
    }

    #[test]
    fn sql_blocks_extracts_only_sql_fences() {
        let text = "```sh\necho\n```\n```sql\nSELECT 1;\n```\n```sql\nSELECT\n  2;\n```\n";
        assert_eq!(sql_blocks(text), vec!["SELECT 1;\n", "SELECT\n  2;\n"]);
    }
}
