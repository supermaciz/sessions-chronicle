use crate::models::AiAssistant;
use anyhow::{Context, Result};
use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{Connection, OpenFlags, OptionalExtension, ToSql};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const SQLITE_BUSY_TIMEOUT_SECS: u64 = 5;
const MIN_NORMALIZED_CHARS: usize = 3;
const MAX_NORMALIZED_CHARS: usize = 256;
const MAX_TOKENS: usize = 32;
const MAX_RENDERED_NAME_CHARS: usize = 60;
const MAX_RENDERED_PROJECT_CHARS: usize = 60;
const MAX_RENDERED_PROJECT_WITH_EXCERPT_CHARS: usize = 40;
const MAX_RENDERED_SNIPPET_CHARS: usize = 40;
const MAX_EXCERPT_CONTEXT_CHARS: usize = 12;
pub const RESULT_LIMIT: usize = 20;

pub fn build_match_expression(terms: &[String]) -> Option<String> {
    let mut tokens = Vec::new();
    let mut character_count = 0;
    for term in terms {
        for token in term
            .split(|character: char| !character.is_alphanumeric())
            .filter(|token| !token.is_empty())
        {
            if tokens.len() >= MAX_TOKENS {
                return None;
            }
            let remaining_chars = MAX_NORMALIZED_CHARS - character_count;
            let token_chars = token.chars().take(remaining_chars + 1).count();
            if token_chars > remaining_chars {
                return None;
            }
            character_count += token_chars;
            tokens.push(token);
        }
    }
    if tokens.is_empty() || character_count < MIN_NORMALIZED_CHARS {
        return None;
    }
    let mut quoted = tokens
        .iter()
        .map(|token| format!("\"{token}\""))
        .collect::<Vec<_>>();
    quoted.last_mut()?.push('*');
    Some(quoted.join(" AND "))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellSearchFields {
    pub project: bool,
    pub assistant: bool,
    pub date: bool,
    pub excerpts: bool,
}

impl Default for ShellSearchFields {
    fn default() -> Self {
        Self {
            project: true,
            assistant: true,
            date: true,
            excerpts: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellSearchMetadata {
    pub id: String,
    pub first_prompt: Option<String>,
    pub assistant: AiAssistant,
    pub project_name: Option<String>,
    pub last_updated: DateTime<Utc>,
    pub matched_snippet: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedShellSearchMetadata {
    pub name: String,
    pub description: String,
}

fn collapse_and_truncate(value: &str, limit: usize) -> String {
    let mut collapsed = String::with_capacity(value.len().min(limit));
    let mut rendered_chars = 0;
    for word in value.split_whitespace() {
        if rendered_chars == limit {
            break;
        }
        if rendered_chars > 0 {
            collapsed.push(' ');
            rendered_chars += 1;
        }
        for character in word.chars() {
            if rendered_chars == limit {
                break;
            }
            collapsed.push(character);
            rendered_chars += 1;
        }
    }
    collapsed
}

fn render_excerpt(raw: &str) -> String {
    let mut chars = VecDeque::new();
    let has_match = raw.contains('\u{2}');
    let mut first_match = None;
    let mut pending_space = false;
    for ch in raw.chars() {
        match ch {
            '\u{2}' => {
                if first_match.is_none() {
                    first_match =
                        Some(chars.len() + usize::from(pending_space && !chars.is_empty()));
                }
            }
            '\u{3}' => {}
            c if c.is_whitespace() => pending_space = true,
            c => {
                if pending_space && !chars.is_empty() {
                    chars.push_back(' ');
                }
                pending_space = false;
                chars.push_back(c);
                if has_match && first_match.is_none() {
                    // Keep one extra character to check the word boundary at the cut.
                    let extra = chars.len().saturating_sub(MAX_EXCERPT_CONTEXT_CHARS + 1);
                    chars.drain(..extra);
                } else if chars.len() > first_match.unwrap_or(0) + MAX_RENDERED_SNIPPET_CHARS {
                    // A character beyond the render window is enough to detect truncation.
                    break;
                }
            }
        }
    }
    let chars = chars.make_contiguous();
    let first_match = first_match.unwrap_or(0).min(chars.len());
    let mut start = first_match.saturating_sub(MAX_EXCERPT_CONTEXT_CHARS);
    if start > 0
        && chars[start - 1] != ' '
        && let Some(offset) = chars[start..first_match].iter().position(|c| *c == ' ')
    {
        start += offset + 1;
    }
    while start < chars.len() && chars[start] == ' ' {
        start += 1;
    }
    let left_cut = start > 0;
    let left_ellipsis = left_cut && chars.get(start) != Some(&'…');
    let available = MAX_RENDERED_SNIPPET_CHARS - usize::from(left_ellipsis);
    let mut end = (start + available).min(chars.len());
    let right_cut = end < chars.len();
    if right_cut && chars[end - 1] != '…' {
        end -= 1;
    }
    while end > start && chars[end - 1] == ' ' {
        end -= 1;
    }
    let mut result = String::new();
    if left_ellipsis {
        result.push('…');
    }
    result.extend(&chars[start..end]);
    if right_cut && !result.ends_with('…') {
        result.push('…');
    }
    result
}

fn relative_time(now: DateTime<Utc>, then: DateTime<Utc>) -> String {
    let duration = now
        .signed_duration_since(then)
        .max(chrono::Duration::zero());
    if duration < chrono::Duration::minutes(1) {
        "Just now".into()
    } else if duration < chrono::Duration::hours(1) {
        let value = duration.num_minutes();
        format!("{value} minute{} ago", if value == 1 { "" } else { "s" })
    } else if duration < chrono::Duration::days(1) {
        let value = duration.num_hours();
        format!("{value} hour{} ago", if value == 1 { "" } else { "s" })
    } else {
        let value = duration.num_days();
        format!("{value} day{} ago", if value == 1 { "" } else { "s" })
    }
}

impl ShellSearchMetadata {
    pub fn render(
        &self,
        now: DateTime<Utc>,
        fields: ShellSearchFields,
    ) -> RenderedShellSearchMetadata {
        let prompt = self
            .first_prompt
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let name = prompt
            .map(|value| collapse_and_truncate(value, MAX_RENDERED_NAME_CHARS))
            .unwrap_or_else(|| {
                if fields.assistant {
                    format!("Untitled {} session", self.assistant.display_name())
                } else {
                    "Untitled session".into()
                }
            });
        let excerpt = fields
            .excerpts
            .then(|| self.matched_snippet.as_deref().map(render_excerpt))
            .flatten()
            .filter(|value| !value.is_empty());
        let mut parts = Vec::new();
        if fields.project {
            let limit = if excerpt.is_some() {
                MAX_RENDERED_PROJECT_WITH_EXCERPT_CHARS
            } else {
                MAX_RENDERED_PROJECT_CHARS
            };
            parts.push(
                self.project_name
                    .as_deref()
                    .map(|value| collapse_and_truncate(value, limit))
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "Unknown project".into()),
            );
        }
        if fields.assistant {
            parts.push(self.assistant.display_name().to_owned());
        }
        if fields.date {
            parts.push(relative_time(now, self.last_updated));
        }
        if let Some(excerpt) = excerpt {
            parts.push(excerpt);
        }
        RenderedShellSearchMetadata {
            name,
            description: parts.join(" · "),
        }
    }
}

pub struct ShellSearchConnection {
    #[allow(dead_code)]
    connection: Connection,
}

#[derive(Clone)]
pub struct ShellSearchInterrupt {
    handle: Arc<rusqlite::InterruptHandle>,
}

impl ShellSearchConnection {
    pub fn open_read_only(path: &Path) -> Result<Option<(Self, ShellSearchInterrupt)>> {
        if !path.is_file() {
            return Ok(None);
        }

        // This connection is owned by the dedicated search worker.
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = Connection::open_with_flags(path, flags)
            .with_context(|| format!("Failed to open shell search database: {}", path.display()))?;
        connection
            .busy_timeout(Duration::from_secs(SQLITE_BUSY_TIMEOUT_SECS))
            .context("Failed to set shell search SQLite busy timeout")?;
        let interrupt = ShellSearchInterrupt {
            handle: Arc::new(connection.get_interrupt_handle()),
        };

        Ok(Some((Self { connection }, interrupt)))
    }

    pub fn load_metadata(
        &self,
        ids: &[String],
        show_excerpts: bool,
        expression: Option<&str>,
    ) -> Result<Vec<Option<ShellSearchMetadata>>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut seen_ids = HashSet::new();
        let unique_ids = ids
            .iter()
            .filter(|id| seen_ids.insert((*id).clone()))
            .cloned()
            .collect::<Vec<_>>();
        let placeholders = (1..=unique_ids.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut statement = self
            .connection
            .prepare(&format!(
                "SELECT s.id, s.first_prompt, s.tool, p.name, s.last_updated
                 FROM sessions s
                 LEFT JOIN projects p ON p.id = s.project_id
                 WHERE s.is_subagent = 0 AND s.id IN ({placeholders})"
            ))
            .context("Failed to prepare shell search metadata query")?;
        let params = unique_ids
            .iter()
            .map(|id| id as &dyn ToSql)
            .collect::<Vec<_>>();
        let rows = statement
            .query_map(params.as_slice(), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })
            .context("Failed to execute shell search metadata query")?;
        let rows = rows
            .collect::<rusqlite::Result<Vec<_>>>()
            .context("Failed to read shell search metadata")?;

        let mut metadata_by_id = HashMap::with_capacity(rows.len());
        for (id, first_prompt, tool, project_name, last_updated) in rows {
            // A database not yet migrated by the app can still hold rows of a
            // removed assistant (such as Mistral Vibe); omit them instead of
            // failing the whole lookup.
            let Some(assistant) = AiAssistant::from_storage(&tool) else {
                tracing::debug!("Skipping session {id} with unknown assistant tool {tool}");
                continue;
            };
            let last_updated = Utc.timestamp_opt(last_updated, 0).single().ok_or_else(|| {
                anyhow::anyhow!("Malformed last_updated timestamp for session {id}")
            })?;
            metadata_by_id.insert(
                id.clone(),
                ShellSearchMetadata {
                    id,
                    first_prompt,
                    assistant,
                    project_name,
                    last_updated,
                    matched_snippet: None,
                },
            );
        }

        if show_excerpts && let Some(expression) = expression {
            for metadata in metadata_by_id.values_mut() {
                metadata.matched_snippet = self
                    .connection
                    .query_row(
                        "SELECT snippet(messages_fts, 0, char(2), char(3), '…', 32),
                                CASE WHEN instr(m.content, char(2)) > 0
                                     THEN snippet(messages_fts, 0, char(3), char(3), '…', 32)
                                END
                         FROM messages_fts
                         JOIN messages m ON m.id = messages_fts.rowid
                         WHERE messages_fts MATCH ?1 AND m.session_id = ?2
                         ORDER BY messages_fts.rank ASC, m.message_index ASC
                         LIMIT 1",
                        rusqlite::params![expression, &metadata.id],
                        |row| {
                            let mut snippet: String = row.get(0)?;
                            if let Some(alternate) = row.get::<_, Option<String>>(1)? {
                                // The two FTS windows differ only in their generated
                                // opening markers. Literal markers appear in both.
                                let first_match = snippet
                                    .bytes()
                                    .zip(alternate.bytes())
                                    .position(|(marked, other)| marked != other)
                                    .unwrap_or(snippet.len());
                                // The renderer strips the remaining markers.
                                let mut offset = 0;
                                snippet.retain(|ch| {
                                    let keep = ch != '\u{2}' || offset >= first_match;
                                    offset += ch.len_utf8();
                                    keep
                                });
                            }
                            Ok(snippet)
                        },
                    )
                    .optional()
                    .context("Failed to load shell search metadata snippet")?;
            }
        }

        Ok(ids
            .iter()
            .map(|id| metadata_by_id.get(id).cloned())
            .collect())
    }
}

pub fn search_session_ids(
    connection: &ShellSearchConnection,
    match_expression: &str,
) -> Result<Vec<String>> {
    // The provider never migrates the database, so it can still hold sessions
    // of removed assistants. Filter them here, before they use result slots.
    let (tool_clause, tool_strings) = super::tool_filter_sql_clause(AiAssistant::ALL, "s.");
    let mut statement = connection
        .connection
        .prepare(&format!(
            "WITH ranked_messages AS MATERIALIZED (
             SELECT s.id AS session_id,
                    s.last_updated,
                    messages_fts.rank AS message_rank
             FROM messages_fts
             JOIN messages m ON m.id = messages_fts.rowid
             JOIN sessions s ON s.id = m.session_id
             WHERE messages_fts MATCH ?
               AND s.is_subagent = 0{tool_clause}
         )
         SELECT session_id,
                MIN(message_rank) AS session_rank,
                MAX(last_updated) AS session_last_updated
         FROM ranked_messages
         GROUP BY session_id
         ORDER BY session_rank ASC, session_last_updated DESC, session_id ASC
         LIMIT ?"
        ))
        .context("Failed to prepare ranked shell search query")?;
    let result_limit = RESULT_LIMIT as i64;
    let mut params: Vec<&dyn ToSql> = vec![&match_expression];
    super::append_filter_params(&mut params, &tool_strings, &None, &[]);
    params.push(&result_limit);
    let rows = statement
        .query_map(params.as_slice(), |row| row.get(0))
        .context("Failed to execute ranked shell search query")?;
    rows.collect::<rusqlite::Result<Vec<String>>>()
        .context("Failed to read ranked shell search results")
}

impl ShellSearchInterrupt {
    pub fn interrupt(&self) {
        self.handle.interrupt();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AiAssistant;
    use chrono::{TimeZone, Utc};
    use std::fs;

    #[test]
    fn shell_terms_are_bounded_and_fts_safe() {
        let cases = [
            (vec!["ak"], None),
            (vec!["aki"], Some("\"aki\"*")),
            (
                vec!["foo-bar", "baz"],
                Some("\"foo\" AND \"bar\" AND \"baz\"*"),
            ),
            (vec!["AND"], Some("\"AND\"*")),
            (vec!["\""], None),
            (vec!["🙂"], None),
            (vec!["é中"], None),
            (vec!["é中a"], Some("\"é中a\"*")),
        ];
        for (terms, expected) in cases {
            let terms = terms.into_iter().map(str::to_string).collect::<Vec<_>>();
            assert_eq!(build_match_expression(&terms).as_deref(), expected);
        }

        let thirty_three = (0..33)
            .map(|index| format!("term{index}"))
            .collect::<Vec<_>>();
        assert_eq!(build_match_expression(&thirty_three), None);
        assert_eq!(build_match_expression(&["x".repeat(257)]), None);
        assert_eq!(build_match_expression(&["x".repeat(4096)]), None);

        let thirty_two = (0..32)
            .map(|index| format!("term{index}"))
            .collect::<Vec<_>>();
        assert!(build_match_expression(&thirty_two).is_some());
        assert!(build_match_expression(&["x".repeat(256)]).is_some());
    }

    fn render_fixture() -> ShellSearchMetadata {
        ShellSearchMetadata {
            id: "session-1".into(),
            first_prompt: Some(format!("  {}\nnext  ", "é".repeat(70))),
            assistant: AiAssistant::ClaudeCode,
            project_name: Some("sessions-chronicle".into()),
            last_updated: Utc.timestamp_opt(1_700_000_000, 0).unwrap(),
            matched_snippet: None,
        }
    }

    #[test]
    fn renders_every_field_selection() {
        let base = [
            "",
            "sessions-chronicle",
            "Claude Code",
            "sessions-chronicle · Claude Code",
            "3 days ago",
            "sessions-chronicle · 3 days ago",
            "Claude Code · 3 days ago",
            "sessions-chronicle · Claude Code · 3 days ago",
        ];
        for snippet in [None, Some(" \n "), Some("\u{2}\u{3}"), Some("aki\nsecret")] {
            let mut metadata = render_fixture();
            metadata.matched_snippet = snippet.map(str::to_owned);
            let now = metadata.last_updated + chrono::Duration::days(3);
            assert_eq!(
                metadata
                    .render(now, ShellSearchFields::default())
                    .description,
                base[7]
            );
            for mask in 0u8..16 {
                let fields = ShellSearchFields {
                    project: mask & 1 != 0,
                    assistant: mask & 2 != 0,
                    date: mask & 4 != 0,
                    excerpts: mask & 8 != 0,
                };
                let mut expected = base[usize::from(mask & 7)].to_owned();
                if mask & 8 != 0 && metadata.matched_snippet.as_deref() == Some("aki\nsecret") {
                    if !expected.is_empty() {
                        expected.push_str(" · ");
                    }
                    expected.push_str("aki secret");
                }
                assert_eq!(metadata.render(now, fields).description, expected);
            }
        }
    }

    #[test]
    fn rendered_metadata_collapses_and_bounds_user_text() {
        let mut metadata = render_fixture();
        let now = metadata.last_updated + chrono::Duration::days(3);
        let defaults = ShellSearchFields::default();
        let project_and_excerpt = ShellSearchFields {
            project: true,
            assistant: false,
            date: false,
            excerpts: true,
        };
        assert_eq!(metadata.render(now, defaults).name, "é".repeat(60));
        metadata.project_name = Some("project\nwith\tmultiple lines".into());
        assert_eq!(
            metadata.render(now, defaults).description,
            "project with multiple lines · Claude Code · 3 days ago"
        );
        for length in [60, 61] {
            metadata.project_name = Some("界".repeat(length));
            for snippet in [None, Some(" \n "), Some("\u{2}\u{3}"), Some("aki\nsecret")] {
                metadata.matched_snippet = snippet.map(str::to_owned);
                let visible = snippet == Some("aki\nsecret");
                assert_eq!(
                    metadata.render(now, project_and_excerpt).description,
                    if visible {
                        format!("{} · aki secret", "界".repeat(40))
                    } else {
                        "界".repeat(60)
                    }
                );
            }
        }
    }

    #[test]
    fn excerpt_handles_unicode_and_markers() {
        assert_eq!(render_excerpt("plain\ntext"), "plain text");
        assert_eq!(render_excerpt(" \u{2}\u{3} \n"), "");
        assert_eq!(
            render_excerpt("…before \u{2}hit\u{3} after…"),
            "…before hit after…"
        );
        assert_eq!(
            render_excerpt("…longlonglong before \u{2}hit\u{3}"),
            "…before hit"
        );
        assert_eq!(
            render_excerpt("longlonglong before \u{2}hit\u{3}"),
            "…before hit"
        );
        assert_eq!(
            render_excerpt("a\u{3} \u{2}hit\u{3} \u{2}two\u{3}"),
            "a hit two"
        );
        assert_eq!(
            render_excerpt(&format!(
                "{}\u{2}hit\u{3}{}",
                "界".repeat(20),
                "é".repeat(50)
            )),
            format!("…{}hit{}…", "界".repeat(12), "é".repeat(23))
        );
    }

    #[test]
    fn relative_time_formats_units_and_boundaries() {
        let now = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
        let cases = [
            ("future", chrono::Duration::seconds(-1), "Just now"),
            ("just now", chrono::Duration::seconds(59), "Just now"),
            ("one minute", chrono::Duration::minutes(1), "1 minute ago"),
            (
                "multiple minutes",
                chrono::Duration::minutes(59),
                "59 minutes ago",
            ),
            ("one hour", chrono::Duration::hours(1), "1 hour ago"),
            (
                "multiple hours",
                chrono::Duration::hours(23),
                "23 hours ago",
            ),
            ("one day", chrono::Duration::days(1), "1 day ago"),
            ("multiple days", chrono::Duration::days(2), "2 days ago"),
        ];

        for (label, elapsed, expected) in cases {
            assert_eq!(relative_time(now, now - elapsed), expected, "{label}");
        }
    }

    #[test]
    fn missing_prompt_has_human_readable_assistant_fallback() {
        for prompt in [None, Some("  \n ")] {
            for project in [None, Some("  \n ")] {
                let metadata = ShellSearchMetadata {
                    id: "opaque-id".into(),
                    first_prompt: prompt.map(str::to_owned),
                    assistant: AiAssistant::OpenCode,
                    project_name: project.map(str::to_owned),
                    last_updated: Utc::now(),
                    matched_snippet: None,
                };
                let now = metadata.last_updated;
                let defaults = ShellSearchFields::default();
                let without_assistant = ShellSearchFields {
                    assistant: false,
                    ..defaults
                };
                let project_only = ShellSearchFields {
                    project: true,
                    assistant: false,
                    date: false,
                    excerpts: false,
                };
                assert_eq!(
                    metadata.render(now, defaults).name,
                    "Untitled OpenCode session"
                );
                assert_eq!(
                    metadata.render(now, without_assistant).name,
                    "Untitled session"
                );
                assert_eq!(
                    metadata.render(now, project_only).description,
                    "Unknown project"
                );
            }
        }
    }

    #[test]
    fn missing_database_is_not_created() {
        let temp_dir = tempfile::tempdir().unwrap();
        let database_path = temp_dir.path().join("missing.db");

        assert!(
            ShellSearchConnection::open_read_only(&database_path)
                .unwrap()
                .is_none()
        );
        assert!(!database_path.exists());

        let directory_path = temp_dir.path().join("database-dir");
        fs::create_dir(&directory_path).unwrap();
        assert!(
            ShellSearchConnection::open_read_only(&directory_path)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn context_text_is_excluded_from_search_provider_query_path() {
        let temp_dir = tempfile::tempdir().unwrap();
        let database_path = temp_dir.path().join("sessions.db");

        // Build a real cache: one OpenCode session with a genuine user message,
        // plus context text stored only in `context_entries` (never `messages`).
        {
            let connection = Connection::open(&database_path).unwrap();
            crate::database::schema::initialize_database(&connection).unwrap();
            connection
                .execute(
                    "INSERT INTO sessions (id, tool, project_path, start_time, message_count,
                                           file_path, last_updated, first_prompt)
                     VALUES ('ses_v2', 'opencode', NULL, 1, 1, '/tmp/ses_v2.db', 2, 'real prompt')",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO messages (session_id, message_index, role, content, timestamp, model)
                     VALUES ('ses_v2', 0, 'user', 'real prompt', 1, NULL)",
                    [],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO context_entries (session_id, id, kind, name, text, timestamp, item_index)
                     VALUES ('ses_v2', 'msg_system', 'system', NULL, 'contextonlyneedle', 1, 0)",
                    [],
                )
                .unwrap();
        }

        let (connection, _interrupt) = ShellSearchConnection::open_read_only(&database_path)
            .unwrap()
            .unwrap();

        let genuine = build_match_expression(&["real prompt".to_string()]).unwrap();
        let needle = build_match_expression(&["contextonlyneedle".to_string()]).unwrap();

        // The genuine user term ranks through `messages_fts`; the context-only
        // term never reached it, so it yields no result and no snippet.
        assert_eq!(
            search_session_ids(&connection, &genuine).unwrap(),
            ["ses_v2"]
        );
        assert!(search_session_ids(&connection, &needle).unwrap().is_empty());

        let context_meta = connection
            .load_metadata(&["ses_v2".to_string()], true, Some(&needle))
            .unwrap();
        assert!(
            context_meta[0].as_ref().unwrap().matched_snippet.is_none(),
            "context-only term must produce no GNOME snippet"
        );

        let genuine_meta = connection
            .load_metadata(&["ses_v2".to_string()], true, Some(&genuine))
            .unwrap();
        assert!(
            genuine_meta[0].as_ref().unwrap().matched_snippet.is_some(),
            "genuine term must produce a GNOME snippet"
        );
    }

    #[test]
    fn late_match_survives_fts_rendering() {
        let temp_dir = tempfile::tempdir().unwrap();
        let database_path = temp_dir.path().join("sessions.db");
        {
            let connection = Connection::open(&database_path).unwrap();
            crate::database::schema::initialize_database(&connection).unwrap();
            connection.execute("INSERT INTO sessions (id, tool, project_path, start_time, message_count, file_path, last_updated, first_prompt) VALUES ('ses_v2', 'opencode', NULL, 1, 1, '/tmp/ses_v2.db', 2, 'real prompt')", []).unwrap();
            let content = format!("{}pagination {}", "word ".repeat(29), "tail ".repeat(30));
            connection.execute("INSERT INTO messages (session_id, message_index, role, content, timestamp, model) VALUES ('ses_v2', 0, 'user', ?1, 1, NULL)", [&content]).unwrap();
        }
        let (db, _) = ShellSearchConnection::open_read_only(&database_path)
            .unwrap()
            .unwrap();
        let ids = ["ses_v2".to_string()];
        let metadata = db
            .load_metadata(&ids, true, Some("pagination"))
            .unwrap()
            .remove(0)
            .unwrap();
        let raw = metadata.matched_snippet.as_ref().unwrap();
        assert!(raw.contains("\u{2}pagination\u{3}"));
        assert!(
            db.load_metadata(&ids, false, Some("pagination")).unwrap()[0]
                .as_ref()
                .unwrap()
                .matched_snippet
                .is_none()
        );
        assert!(
            db.load_metadata(&ids, true, None).unwrap()[0]
                .as_ref()
                .unwrap()
                .matched_snippet
                .is_none()
        );
        let rendered = metadata.render(
            Utc::now(),
            ShellSearchFields {
                project: false,
                assistant: false,
                date: false,
                excerpts: true,
            },
        );
        let text = rendered.description.as_str();
        assert!(text.split_once("pagination").unwrap().0.chars().count() < 15);
        assert!(text.starts_with('…') && text.ends_with('…'));
        assert!(!text.is_empty() && text.chars().count() <= 40);
        assert!(!text.contains(['\u{2}', '\u{3}']));
    }

    #[test]
    fn metadata_omits_sessions_of_removed_assistants() {
        let temp_dir = tempfile::tempdir().unwrap();
        let database_path = temp_dir.path().join("sessions.db");
        {
            let connection = Connection::open(&database_path).unwrap();
            crate::database::schema::initialize_database(&connection).unwrap();
            connection
                .execute_batch(
                    "INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated, first_prompt)
                     VALUES ('legacy', 'mistral_vibe', 1, 1, '/v/legacy', 2, 'old prompt'),
                            ('kept', 'claude_code', 1, 1, '/c/kept.jsonl', 2, 'new prompt');",
                )
                .unwrap();
        }

        let (connection, _interrupt) = ShellSearchConnection::open_read_only(&database_path)
            .unwrap()
            .unwrap();
        let metadata = connection
            .load_metadata(&["legacy".to_string(), "kept".to_string()], false, None)
            .unwrap();

        assert!(metadata[0].is_none());
        assert!(metadata[1].is_some());
    }

    #[test]
    fn search_gives_no_result_slots_to_removed_assistants() {
        let temp_dir = tempfile::tempdir().unwrap();
        let database_path = temp_dir.path().join("sessions.db");
        {
            let connection = Connection::open(&database_path).unwrap();
            crate::database::schema::initialize_database(&connection).unwrap();
            // Enough newer legacy matches to fill every result slot on their own.
            let legacy =
                (0..RESULT_LIMIT).map(|index| (format!("legacy-{index}"), "mistral_vibe", 9));
            for (id, tool, last_updated) in legacy.chain([("kept".to_string(), "claude_code", 2)]) {
                connection
                    .execute(
                        "INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated)
                         VALUES (?1, ?2, 1, 1, ?1, ?3)",
                        rusqlite::params![id, tool, last_updated],
                    )
                    .unwrap();
                connection
                    .execute(
                        "INSERT INTO messages (session_id, message_index, role, content, timestamp)
                         VALUES (?1, 0, 'user', 'needle', 1)",
                        [&id],
                    )
                    .unwrap();
            }
        }

        let (connection, _interrupt) = ShellSearchConnection::open_read_only(&database_path)
            .unwrap()
            .unwrap();
        let expression = build_match_expression(&["needle".to_string()]).unwrap();

        assert_eq!(
            search_session_ids(&connection, &expression).unwrap(),
            ["kept"]
        );
    }

    #[test]
    fn opened_database_rejects_writes() {
        let temp_dir = tempfile::tempdir().unwrap();
        let database_path = temp_dir.path().join("existing.db");
        let setup = Connection::open(&database_path).unwrap();
        setup
            .execute_batch("CREATE TABLE sessions (id INTEGER PRIMARY KEY)")
            .unwrap();
        drop(setup);

        let (connection, _interrupt) = ShellSearchConnection::open_read_only(&database_path)
            .unwrap()
            .unwrap();

        assert!(
            connection
                .connection
                .execute("INSERT INTO sessions DEFAULT VALUES", [])
                .is_err()
        );
    }
}
