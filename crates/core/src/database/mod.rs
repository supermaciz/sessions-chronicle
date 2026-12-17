pub mod analytics;
mod context;
pub mod indexer;
pub(crate) mod opencode_sources;
pub mod schema;
pub mod session_models;
pub mod shell_search;

use anyhow::{Context, Result};
use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{Connection, OptionalExtension, Row, ToSql};
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use crate::models::{
    AiAssistant, ContextKind, ContextPreview, DateCounts, DateFilter, MessagePreview,
    ProjectFilter, ProjectInfo, ReasoningAttachment, ReasoningPreview, Role, Session, SortOrder,
    Subagent, ToolCall, ToolCallStatus, TranscriptItem, TranscriptItemKind,
};

pub(crate) use context::insert_context_entry;
pub use context::load_context_full_content;
pub use indexer::{IndexingStats, SessionIndexer};
pub use session_models::{SessionModelUsage, SessionModels, load_session_models};

const SQLITE_BUSY_TIMEOUT_SECS: u64 = 5;
const SESSION_SELECT_COLUMNS: &str =
    "id, tool, project_path, project_id, start_time, message_count, file_path,
        last_updated, pinned_at, first_prompt, parent_session_id, is_subagent,
        input_tokens, output_tokens, cache_read_tokens,
        cache_write_tokens, reasoning_tokens,
        edit_count, read_count, command_count, ending_status";

pub fn open_connection(db_path: &Path) -> Result<Connection> {
    let conn = Connection::open(db_path).context("Failed to open database")?;
    conn.busy_timeout(Duration::from_secs(SQLITE_BUSY_TIMEOUT_SECS))
        .context("Failed to set SQLite busy timeout")?;
    Ok(conn)
}

/// Flat preview row returned by the transcript LEFT JOIN query.
/// The caller interprets fields based on `kind`.
#[derive(Debug, Clone)]
pub struct TranscriptItemRow {
    pub item_index: i64,
    pub kind: TranscriptItemKind,
    pub reasoning_preview: ReasoningPreview,
    // Message fields
    pub message_index: Option<i64>,
    pub role: Option<Role>,
    pub content_preview: Option<String>,
    pub content_len: Option<i64>,
    pub timestamp: Option<i64>,
    pub model: Option<String>,
    // ToolCall fields
    pub tool_call_id: Option<String>,
    pub tool_call_model: Option<String>,
    pub tool_name: Option<String>,
    pub tool_status: Option<ToolCallStatus>,
    pub tool_summary: Option<String>,
    pub tool_input_json: Option<String>,
    pub tool_output_text: Option<String>,
    pub duration_ms: Option<i64>,
    // Subagent fields
    pub subagent_id: Option<String>,
    pub subagent_source_model: Option<String>,
    pub subagent_child_session_id: Option<String>,
    pub subagent_title: Option<String>,
    #[allow(dead_code)]
    pub subagent_prompt: Option<String>,
    // Context fields (metadata only; the body loads lazily)
    pub context: Option<ContextPreview>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchPosition {
    pub item_index: i64,
}

fn session_from_row(row: &Row) -> rusqlite::Result<Session> {
    let tool_value: String = row.get("tool")?;
    // Queries filter on known assistants, so an unknown value here is a bug:
    // fail rather than show (and resume) the session as another assistant's.
    let tool = AiAssistant::from_storage(&tool_value).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            format!("unknown AI assistant {tool_value:?}").into(),
        )
    })?;
    let start_time: i64 = row.get("start_time")?;
    let last_updated: i64 = row.get("last_updated")?;
    let pinned_at: Option<i64> = row.get("pinned_at")?;
    let message_count: i64 = row.get("message_count")?;
    let is_subagent_int: i64 = row.get("is_subagent").unwrap_or(0);

    let input_tokens: Option<i64> = row.get("input_tokens").unwrap_or(None);
    let output_tokens: Option<i64> = row.get("output_tokens").unwrap_or(None);
    let token_usage = match (input_tokens, output_tokens) {
        (Some(input), Some(output)) => Some(crate::models::TokenUsage {
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: row.get("cache_read_tokens").unwrap_or(None),
            cache_write_tokens: row.get("cache_write_tokens").unwrap_or(None),
            reasoning_tokens: row.get("reasoning_tokens").unwrap_or(None),
        }),
        (Some(_), None) | (None, Some(_)) => {
            tracing::warn!(
                "Inconsistent token data for session (input xor output), treating as unavailable"
            );
            None
        }
        (None, None) => None,
    };

    Ok(Session {
        id: row.get("id")?,
        tool,
        project_path: row.get("project_path")?,
        project_id: row.get("project_id").unwrap_or(None),
        start_time: Utc
            .timestamp_opt(start_time, 0)
            .single()
            .unwrap_or_else(Utc::now),
        message_count: message_count.max(0) as usize,
        file_path: row.get("file_path")?,
        last_updated: Utc
            .timestamp_opt(last_updated, 0)
            .single()
            .unwrap_or_else(Utc::now),
        pinned_at: pinned_at.and_then(|ts| Utc.timestamp_opt(ts, 0).single()),
        first_prompt: row.get("first_prompt")?,
        parent_session_id: row.get("parent_session_id")?,
        is_subagent: is_subagent_int != 0,
        token_usage,
        edit_count: row.get::<_, i64>("edit_count").unwrap_or(0).max(0) as usize,
        read_count: row.get::<_, i64>("read_count").unwrap_or(0).max(0) as usize,
        command_count: row.get::<_, i64>("command_count").unwrap_or(0).max(0) as usize,
        ending_status: crate::models::SessionEndingStatus::from_storage(
            &row.get::<_, String>("ending_status")
                .unwrap_or_else(|_| "unknown".to_string()),
        ),
    })
}

fn sanitize_search_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .filter_map(|token| {
            let cleaned: String = token
                .chars()
                .filter(|ch| ch.is_alphanumeric() || *ch == '_')
                .collect();
            if cleaned.is_empty() {
                None
            } else {
                Some(cleaned)
            }
        })
        .collect();

    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" AND "))
    }
}

fn date_filter_sql_clause(date_filter: &DateFilter, session_prefix: &str) -> (String, Vec<i64>) {
    let Some((start, end)) = date_filter.resolve(Utc::now()) else {
        return (String::new(), Vec::new());
    };

    (
        format!(" AND {session_prefix}last_updated >= ? AND {session_prefix}last_updated < ?"),
        vec![start.timestamp(), end.timestamp()],
    )
}

/// Build the SQL fragment restricting rows to the selected AI assistants, plus
/// the storage strings to bind for its `IN (...)` placeholders. `prefix`
/// qualifies the column (for example `"s."`).
///
/// The filter applies even when every assistant is selected, because the
/// database can still hold sessions of assistants that are no longer supported.
/// In that case the unary `+` keeps SQLite from using a `tool` index, so named
/// orders still read from their own index instead of sorting every row.
fn tool_filter_sql_clause(tools: &[AiAssistant], prefix: &str) -> (String, Vec<String>) {
    let index_hint = if tools.len() == AiAssistant::ALL.len() {
        "+"
    } else {
        ""
    };
    let placeholders = vec!["?"; tools.len()].join(",");
    let tool_strings = tools.iter().map(|tool| tool.to_storage()).collect();
    (
        format!(" AND {index_hint}{prefix}tool IN ({placeholders})"),
        tool_strings,
    )
}

/// Build the SQL fragment for a project/pin filter. `prefix` qualifies the
/// columns (for example `"s."`). The `Project` variant adds a `?` placeholder
/// whose value comes from [`project_filter_id`].
fn project_filter_sql_clause(project_filter: &ProjectFilter, prefix: &str) -> String {
    match project_filter {
        ProjectFilter::AllSessions => String::new(),
        ProjectFilter::Pinned => format!(" AND {prefix}pinned_at IS NOT NULL"),
        ProjectFilter::Project(_) => format!(" AND {prefix}project_id = ?"),
        ProjectFilter::Unassigned => format!(" AND {prefix}project_id IS NULL"),
    }
}

/// The bound value for a [`ProjectFilter::Project`] placeholder, if any.
fn project_filter_id(project_filter: &ProjectFilter) -> Option<i64> {
    match project_filter {
        ProjectFilter::Project(id) => Some(*id),
        _ => None,
    }
}

/// SQL `ORDER BY` clause for an ordinary (non-FTS) session query, using
/// unqualified column names.
fn sort_sql_clause(sort: SortOrder) -> &'static str {
    match sort {
        SortOrder::RecentActivity => "ORDER BY last_updated DESC, id DESC",
        SortOrder::OldestFirst => "ORDER BY start_time ASC, id ASC",
        SortOrder::NewestFirst => "ORDER BY start_time DESC, id DESC",
        SortOrder::MostMessages => "ORDER BY message_count DESC, id DESC",
    }
}

/// SQL `ORDER BY` clause for an FTS-joined session query, where columns must
/// be qualified with `s.` because `id` is otherwise ambiguous.
fn search_sort_sql_clause(sort: SortOrder) -> &'static str {
    match sort {
        SortOrder::RecentActivity => "ORDER BY s.last_updated DESC, s.id DESC",
        SortOrder::OldestFirst => "ORDER BY s.start_time ASC, s.id ASC",
        SortOrder::NewestFirst => "ORDER BY s.start_time DESC, s.id DESC",
        SortOrder::MostMessages => "ORDER BY s.message_count DESC, s.id DESC",
    }
}

/// Append the shared filter parameters — AI assistant tool values, an optional
/// project id, then date bounds — onto `params` in placeholder order. Callers
/// push any leading placeholders (such as a session id or FTS query) first.
fn append_filter_params<'a>(
    params: &mut Vec<&'a dyn ToSql>,
    tool_strings: &'a [String],
    project_id: &'a Option<i64>,
    date_values: &'a [i64],
) {
    for tool in tool_strings {
        params.push(tool as &dyn ToSql);
    }
    if let Some(project_id) = project_id.as_ref() {
        params.push(project_id as &dyn ToSql);
    }
    for value in date_values {
        params.push(value as &dyn ToSql);
    }
}

pub fn search_sessions_for_filter(
    db_path: &Path,
    tools: &[AiAssistant],
    project_filter: &ProjectFilter,
    query: &str,
    date_filter: &DateFilter,
    sort: Option<SortOrder>,
) -> Result<Vec<Session>> {
    if !db_path.exists() {
        return Ok(Vec::new());
    }

    if tools.is_empty() {
        return Ok(Vec::new());
    }

    let query = query.trim();
    if query.is_empty() {
        return load_sessions_for_filter(
            db_path,
            tools,
            project_filter,
            date_filter,
            sort.unwrap_or_default(),
        );
    }

    let db = open_connection(db_path)?;

    match search_sessions_with_query(&db, tools, project_filter, query, date_filter, sort) {
        Ok(sessions) => Ok(sessions),
        Err(err) => {
            let sanitized = sanitize_search_query(query);
            if let Some(sanitized) = sanitized {
                tracing::warn!(
                    "Search query failed, retrying with sanitized query '{}': {}",
                    sanitized,
                    err
                );
                match search_sessions_with_query(
                    &db,
                    tools,
                    project_filter,
                    &sanitized,
                    date_filter,
                    sort,
                ) {
                    Ok(sessions) => Ok(sessions),
                    Err(retry_err) => {
                        tracing::warn!(
                            "Sanitized search query failed '{}': {}",
                            sanitized,
                            retry_err
                        );
                        Ok(Vec::new())
                    }
                }
            } else {
                tracing::warn!("Search query failed and could not be sanitized: {}", err);
                Ok(Vec::new())
            }
        }
    }
}

pub fn load_session_by_id_for_filter(
    db_path: &Path,
    tools: &[AiAssistant],
    project_filter: &ProjectFilter,
    session_id: &str,
    date_filter: &DateFilter,
) -> Result<Vec<Session>> {
    if !db_path.exists() {
        return Ok(Vec::new());
    }

    if tools.is_empty() {
        return Ok(Vec::new());
    }

    let session_id = session_id.trim();
    if session_id.is_empty() {
        return Ok(Vec::new());
    }

    let db = open_connection(db_path)?;
    let (tool_clause, tool_strings) = tool_filter_sql_clause(tools, "");
    let project_clause = project_filter_sql_clause(project_filter, "");
    let (date_clause, date_values) = date_filter_sql_clause(date_filter, "");

    let query = format!(
        "SELECT {SESSION_SELECT_COLUMNS}
                 FROM sessions
                 WHERE id = ?
                   AND is_subagent = 0{tool_clause}{project_clause}{date_clause}
                  ORDER BY last_updated DESC"
    );

    let mut stmt = db.prepare(&query)?;

    let mut params: Vec<&dyn ToSql> = Vec::with_capacity(4 + tool_strings.len());
    params.push(&session_id);
    let project_id = project_filter_id(project_filter);
    append_filter_params(&mut params, &tool_strings, &project_id, &date_values);

    let sessions = stmt
        .query_map(params.as_slice(), session_from_row)
        .context("Failed to query session by ID")?
        .collect::<Result<Vec<_>, _>>()
        .context("Failed to load session by ID")?;

    Ok(sessions)
}

pub fn find_session_match_positions(
    db: &Connection,
    session_id: &str,
    query: &str,
) -> Result<Vec<MatchPosition>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }

    let matched_messages = match find_session_matched_messages(db, session_id, query) {
        Ok(messages) => messages,
        Err(err) => {
            if let Some(sanitized) = sanitize_search_query(query) {
                tracing::warn!(
                    "Session detail search query failed, retrying with sanitized query '{}': {}",
                    sanitized,
                    err
                );
                match find_session_matched_messages(db, session_id, &sanitized) {
                    Ok(messages) => messages,
                    Err(retry_err) => {
                        tracing::warn!(
                            "Sanitized session detail search query failed '{}': {}",
                            sanitized,
                            retry_err
                        );
                        return Ok(Vec::new());
                    }
                }
            } else {
                tracing::warn!(
                    "Session detail search query failed and could not be sanitized: {}",
                    err
                );
                return Ok(Vec::new());
            }
        }
    };

    // Expand each matching message into one position per highlighted
    // occurrence, so the `X / Y` counter and Next/Previous step in lockstep
    // with the spans the user sees. Occurrences are counted with the original
    // query (never the sanitized FTS variant) to match the transcript
    // highlighter exactly; a message that matches FTS but contains no literal
    // occurrence contributes nothing, just as it shows no highlight.
    let mut positions = Vec::new();
    for message in matched_messages {
        let occurrences =
            crate::utils::text_match::count_case_insensitive_matches(&message.content, query);
        for _ in 0..occurrences {
            positions.push(MatchPosition {
                item_index: message.item_index,
            });
        }
    }

    Ok(positions)
}

/// A transcript message item whose content matched the FTS query.
struct MatchedMessage {
    item_index: i64,
    content: String,
}

fn find_session_matched_messages(
    db: &Connection,
    session_id: &str,
    fts_query: &str,
) -> Result<Vec<MatchedMessage>> {
    let mut stmt = db.prepare(
        "SELECT ti.item_index, m.content
         FROM messages_fts
         JOIN messages m ON m.id = messages_fts.rowid
         JOIN transcript_items ti
           ON ti.session_id = m.session_id
          AND ti.message_index = m.message_index
         WHERE messages_fts MATCH ?1
           AND m.session_id = ?2
           AND ti.kind = 'message'
         ORDER BY ti.item_index ASC",
    )?;

    let rows = stmt.query_map(rusqlite::params![fts_query, session_id], |row| {
        Ok(MatchedMessage {
            item_index: row.get(0)?,
            content: row.get(1)?,
        })
    })?;

    let mut messages = Vec::new();
    for row in rows {
        messages.push(row?);
    }

    Ok(messages)
}

fn search_sessions_with_query(
    db: &Connection,
    tools: &[AiAssistant],
    project_filter: &ProjectFilter,
    query: &str,
    date_filter: &DateFilter,
    sort: Option<SortOrder>,
) -> Result<Vec<Session>> {
    let (tool_clause, tool_strings) = tool_filter_sql_clause(tools, "s.");
    let project_clause = project_filter_sql_clause(project_filter, "s.");
    let (date_clause, date_values) = date_filter_sql_clause(date_filter, "s.");
    let sort_clause = sort
        .map(search_sort_sql_clause)
        .unwrap_or("ORDER BY rank ASC, s.last_updated DESC, s.id DESC");

    let query_sql = format!(
        "SELECT s.id, s.tool, s.project_path, s.project_id, s.start_time, s.message_count, s.file_path,
                        s.last_updated, s.pinned_at, s.first_prompt, s.parent_session_id, s.is_subagent,
                        s.input_tokens, s.output_tokens, s.cache_read_tokens,
                        s.cache_write_tokens, s.reasoning_tokens,
                        s.edit_count, s.read_count, s.command_count, s.ending_status,
                        bm25(messages_fts) AS rank
                 FROM messages_fts
                 JOIN messages m ON m.id = messages_fts.rowid
                 JOIN sessions s ON s.id = m.session_id
                 WHERE messages_fts MATCH ?
                   AND s.is_subagent = 0{tool_clause}{project_clause}{date_clause}
                  {sort_clause}"
    );

    let mut stmt = db.prepare(&query_sql)?;
    let mut params: Vec<&dyn ToSql> = Vec::with_capacity(4 + tool_strings.len());
    params.push(&query);
    let project_id = project_filter_id(project_filter);
    append_filter_params(&mut params, &tool_strings, &project_id, &date_values);

    let mut rows = stmt
        .query(params.as_slice())
        .context("Failed to query search results")?;
    let mut sessions = Vec::new();
    let mut seen = HashSet::new();

    while let Some(row) = rows.next()? {
        let session = session_from_row(row)?;
        if seen.insert(session.id.clone()) {
            sessions.push(session);
        }
    }

    Ok(sessions)
}

pub fn load_sessions_for_filter(
    db_path: &Path,
    tools: &[AiAssistant],
    project_filter: &ProjectFilter,
    date_filter: &DateFilter,
    sort: SortOrder,
) -> Result<Vec<Session>> {
    if !db_path.exists() {
        return Ok(Vec::new());
    }

    if tools.is_empty() {
        return Ok(Vec::new());
    }

    let db = open_connection(db_path)?;
    let (tool_clause, tool_strings) = tool_filter_sql_clause(tools, "");
    let project_clause = project_filter_sql_clause(project_filter, "");
    let (date_clause, date_values) = date_filter_sql_clause(date_filter, "");
    let sort_clause = sort_sql_clause(sort);

    let query = format!(
        "SELECT {SESSION_SELECT_COLUMNS}
                 FROM sessions
                 WHERE is_subagent = 0{tool_clause}{project_clause}{date_clause}
                 {sort_clause}"
    );

    let mut stmt = db.prepare(&query)?;

    let mut params: Vec<&dyn ToSql> = Vec::with_capacity(3 + tool_strings.len());
    let project_id = project_filter_id(project_filter);
    append_filter_params(&mut params, &tool_strings, &project_id, &date_values);

    let sessions = stmt
        .query_map(params.as_slice(), session_from_row)
        .context("Failed to query sessions")?
        .collect::<Result<Vec<_>, _>>()
        .context("Failed to load sessions")?;

    Ok(sessions)
}

pub fn count_sessions_per_date_preset(
    db_path: &Path,
    tools: &[AiAssistant],
    project_filter: &ProjectFilter,
    query: &str,
) -> Result<DateCounts> {
    if !db_path.exists() || tools.is_empty() {
        return Ok(DateCounts::default());
    }

    let db = open_connection(db_path)?;
    let now = Utc::now();
    let bounds = DatePresetBounds::resolve(now);

    let query = query.trim();
    if query.is_empty() {
        return count_all_presets_without_query(&db, tools, project_filter, &bounds);
    }

    match count_all_presets_with_query(&db, tools, project_filter, query, &bounds) {
        Ok(counts) => Ok(counts),
        Err(err) => {
            if let Some(sanitized) = sanitize_search_query(query) {
                tracing::warn!(
                    "Date preset count query failed, retrying with sanitized query '{}': {}",
                    sanitized,
                    err
                );
                match count_all_presets_with_query(&db, tools, project_filter, &sanitized, &bounds)
                {
                    Ok(counts) => Ok(counts),
                    Err(retry_err) => {
                        tracing::warn!(
                            "Sanitized date preset count query failed '{}': {}",
                            sanitized,
                            retry_err
                        );
                        Ok(DateCounts::default())
                    }
                }
            } else {
                tracing::warn!(
                    "Date preset count query failed and could not be sanitized: {}",
                    err
                );
                Ok(DateCounts::default())
            }
        }
    }
}

struct DatePresetBounds {
    today: Option<(i64, i64)>,
    yesterday: Option<(i64, i64)>,
    last_7_days: Option<(i64, i64)>,
    last_30_days: Option<(i64, i64)>,
    this_year: Option<(i64, i64)>,
}

impl DatePresetBounds {
    fn resolve(now: DateTime<Utc>) -> Self {
        let to_ts = |filter: DateFilter| {
            filter
                .resolve(now)
                .map(|(start, end)| (start.timestamp(), end.timestamp()))
        };
        Self {
            today: to_ts(DateFilter::Today),
            yesterday: to_ts(DateFilter::Yesterday),
            last_7_days: to_ts(DateFilter::Last7Days),
            last_30_days: to_ts(DateFilter::Last30Days),
            this_year: to_ts(DateFilter::ThisYear),
        }
    }

    /// Returns the five presets in the order (today, yesterday, last_7_days, last_30_days, this_year)
    /// so SQL projection columns and `params` extension stay in lockstep.
    fn ordered(&self) -> [Option<(i64, i64)>; 5] {
        [
            self.today,
            self.yesterday,
            self.last_7_days,
            self.last_30_days,
            self.this_year,
        ]
    }
}

fn preset_case_columns(prefix: &str, bounds: &DatePresetBounds) -> (String, Vec<i64>) {
    let mut columns: Vec<String> = Vec::with_capacity(5);
    let mut values: Vec<i64> = Vec::with_capacity(10);
    for window in bounds.ordered() {
        if let Some((start, end)) = window {
            columns.push(format!(
                "SUM(CASE WHEN {prefix}last_updated >= ? AND {prefix}last_updated < ? THEN 1 ELSE 0 END)"
            ));
            values.push(start);
            values.push(end);
        } else {
            columns.push("0".to_string());
        }
    }
    (columns.join(", "), values)
}

fn preset_distinct_case_columns(
    prefix: &str,
    id_expr: &str,
    bounds: &DatePresetBounds,
) -> (String, Vec<i64>) {
    let mut columns: Vec<String> = Vec::with_capacity(5);
    let mut values: Vec<i64> = Vec::with_capacity(10);
    for window in bounds.ordered() {
        if let Some((start, end)) = window {
            columns.push(format!(
                "COUNT(DISTINCT CASE WHEN {prefix}last_updated >= ? AND {prefix}last_updated < ? THEN {id_expr} END)"
            ));
            values.push(start);
            values.push(end);
        } else {
            columns.push("0".to_string());
        }
    }
    (columns.join(", "), values)
}

fn read_counts_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<DateCounts> {
    // SUM(...) returns NULL when no rows match the WHERE clause.
    //
    // Column indices must match the projection order built by
    // `preset_case_columns` / `preset_distinct_case_columns`:
    //   0 = any_time (total), 1 = today, 2 = yesterday, 3 = last_7_days,
    //   4 = last_30_days, 5 = this_year.
    // If a preset is added or reordered, update both this function
    // and `DatePresetBounds::ordered()`.
    let read = |idx: usize| -> rusqlite::Result<usize> {
        Ok(row.get::<_, Option<i64>>(idx)?.unwrap_or(0).max(0) as usize)
    };
    Ok(DateCounts {
        any_time: read(0)?,
        today: read(1)?,
        yesterday: read(2)?,
        last_7_days: read(3)?,
        last_30_days: read(4)?,
        this_year: read(5)?,
    })
}

fn count_all_presets_without_query(
    db: &Connection,
    tools: &[AiAssistant],
    project_filter: &ProjectFilter,
    bounds: &DatePresetBounds,
) -> Result<DateCounts> {
    let (tool_clause, tool_strings) = tool_filter_sql_clause(tools, "");
    let project_clause = project_filter_sql_clause(project_filter, "");
    let (preset_columns, preset_values) = preset_case_columns("", bounds);

    let query_sql = format!(
        "SELECT COUNT(*), {preset_columns}
                 FROM sessions
                 WHERE is_subagent = 0{tool_clause}{project_clause}"
    );

    let mut stmt = db.prepare(&query_sql)?;
    let mut params: Vec<&dyn ToSql> =
        Vec::with_capacity(preset_values.len() + tool_strings.len() + 1);
    // Preset window placeholders appear in the SELECT clause, which comes before WHERE.
    for value in &preset_values {
        params.push(value as &dyn ToSql);
    }
    let project_id = project_filter_id(project_filter);
    append_filter_params(&mut params, &tool_strings, &project_id, &[]);

    let counts = stmt.query_row(params.as_slice(), read_counts_row)?;
    Ok(counts)
}

fn count_all_presets_with_query(
    db: &Connection,
    tools: &[AiAssistant],
    project_filter: &ProjectFilter,
    query: &str,
    bounds: &DatePresetBounds,
) -> Result<DateCounts> {
    let (tool_clause, tool_strings) = tool_filter_sql_clause(tools, "s.");
    let project_clause = project_filter_sql_clause(project_filter, "s.");
    let (preset_columns, preset_values) = preset_distinct_case_columns("s.", "s.id", bounds);

    let query_sql = format!(
        "SELECT COUNT(DISTINCT s.id), {preset_columns}
                 FROM messages_fts
                 JOIN messages m ON m.id = messages_fts.rowid
                 JOIN sessions s ON s.id = m.session_id
                 WHERE messages_fts MATCH ?
                   AND s.is_subagent = 0{tool_clause}{project_clause}"
    );

    let mut stmt = db.prepare(&query_sql)?;
    let mut params: Vec<&dyn ToSql> =
        Vec::with_capacity(preset_values.len() + tool_strings.len() + 2);
    // Preset window placeholders appear in the SELECT clause, which comes before WHERE.
    for value in &preset_values {
        params.push(value as &dyn ToSql);
    }
    params.push(&query);
    let project_id = project_filter_id(project_filter);
    append_filter_params(&mut params, &tool_strings, &project_id, &[]);

    let counts = stmt.query_row(params.as_slice(), read_counts_row)?;
    Ok(counts)
}

pub fn load_projects(
    db_path: &Path,
    tools: &[AiAssistant],
    date_filter: &DateFilter,
) -> Result<Vec<ProjectInfo>> {
    if !db_path.exists() {
        return Ok(Vec::new());
    }

    let db = open_connection(db_path)?;

    let (date_clause, date_values) = date_filter_sql_clause(date_filter, "s.");

    let (query, tool_strings): (String, Vec<String>) = if tools.is_empty() {
        (
            "SELECT p.id, p.name, p.path, 0 AS session_count
             FROM projects p
             ORDER BY p.name COLLATE NOCASE ASC"
                .to_string(),
            vec![],
        )
    } else {
        let (tool_clause, tool_strings) = tool_filter_sql_clause(tools, "s.");
        (
            format!(
                "SELECT p.id, p.name, p.path, COUNT(s.id) AS session_count, MAX(s.last_updated) AS project_last_updated
                 FROM projects p
                 LEFT JOIN sessions s ON s.project_id = p.id
                                    AND s.is_subagent = 0{tool_clause}{date_clause}
                 GROUP BY p.id, p.name, p.path
                 ORDER BY CASE WHEN COUNT(s.id) > 0 THEN 0 ELSE 1 END,
                          project_last_updated DESC,
                           p.name COLLATE NOCASE ASC"
            ),
            tool_strings,
        )
    };

    let mut stmt = db.prepare(&query)?;
    let mut params: Vec<&dyn ToSql> = tool_strings.iter().map(|s| s as &dyn ToSql).collect();
    // Empty-tools branch returns zero counts unconditionally and has no placeholders.
    if !tools.is_empty() {
        for value in &date_values {
            params.push(value as &dyn ToSql);
        }
    }
    let mut rows = stmt.query(params.as_slice())?;

    let mut projects = Vec::new();
    while let Some(row) = rows.next()? {
        let session_count: i64 = row.get(3)?;
        projects.push(ProjectInfo {
            id: row.get(0)?,
            name: row.get(1)?,
            path: row.get(2)?,
            session_count: session_count.max(0) as usize,
        });
    }

    Ok(projects)
}

enum SessionCountScope {
    All,
    Pinned,
    Unassigned,
}

impl SessionCountScope {
    fn sql_predicate(&self) -> &'static str {
        match self {
            Self::All => "is_subagent = 0",
            Self::Pinned => "pinned_at IS NOT NULL AND is_subagent = 0",
            Self::Unassigned => "project_id IS NULL AND is_subagent = 0",
        }
    }
}

fn count_sessions(
    db_path: &Path,
    tools: &[AiAssistant],
    date_filter: &DateFilter,
    scope: SessionCountScope,
) -> Result<usize> {
    if !db_path.exists() || tools.is_empty() {
        return Ok(0);
    }

    let db = open_connection(db_path)?;
    let (tool_clause, tool_strings) = tool_filter_sql_clause(tools, "");
    let (date_clause, date_values) = date_filter_sql_clause(date_filter, "");
    let predicate = scope.sql_predicate();
    let query =
        format!("SELECT COUNT(*) FROM sessions WHERE {predicate}{tool_clause}{date_clause}");

    let mut stmt = db.prepare(&query)?;
    let mut params: Vec<&dyn ToSql> = Vec::with_capacity(tool_strings.len() + date_values.len());
    append_filter_params(&mut params, &tool_strings, &None, &date_values);
    let count: i64 = stmt.query_row(params.as_slice(), |row| row.get(0))?;

    Ok(count.max(0) as usize)
}

pub fn count_all_sessions(
    db_path: &Path,
    tools: &[AiAssistant],
    date_filter: &DateFilter,
) -> Result<usize> {
    count_sessions(db_path, tools, date_filter, SessionCountScope::All)
}

pub fn count_pinned_sessions(
    db_path: &Path,
    tools: &[AiAssistant],
    date_filter: &DateFilter,
) -> Result<usize> {
    count_sessions(db_path, tools, date_filter, SessionCountScope::Pinned)
}

pub fn count_unassigned_sessions(
    db_path: &Path,
    tools: &[AiAssistant],
    date_filter: &DateFilter,
) -> Result<usize> {
    count_sessions(db_path, tools, date_filter, SessionCountScope::Unassigned)
}

pub fn toggle_pin(db_path: &Path, session_id: &str) -> Result<bool> {
    if !db_path.exists() {
        anyhow::bail!("Database does not exist: {}", db_path.display());
    }

    let db = open_connection(db_path)?;
    let now = Utc::now().timestamp();

    let pinned: Option<bool> = db
        .query_row(
            "UPDATE sessions
             SET pinned_at = CASE WHEN pinned_at IS NULL THEN ?1 ELSE NULL END
             WHERE id = ?2
             RETURNING pinned_at IS NOT NULL",
            rusqlite::params![now, session_id],
            |row| row.get(0),
        )
        .optional()?;

    match pinned {
        Some(is_pinned) => Ok(is_pinned),
        None => anyhow::bail!("Session not found: {}", session_id),
    }
}

/// Check whether any unassigned (no project) non-subagent session exists in the database.
/// This is intentionally tool-agnostic: the "Unassigned" sidebar row stays visible even
/// when a tool filter makes its visible count zero, so users always know unassigned
/// sessions exist.
pub fn has_unassigned_sessions(db_path: &Path) -> Result<bool> {
    if !db_path.exists() {
        return Ok(false);
    }

    let db = open_connection(db_path)?;
    let mut stmt = db.prepare(
        "SELECT EXISTS(
             SELECT 1
             FROM sessions
             WHERE project_id IS NULL
               AND is_subagent = 0
         )",
    )?;
    let exists: i64 = stmt.query_row([], |row| row.get(0))?;

    Ok(exists != 0)
}

/// Load a single session by ID (may be a subagent session). Sessions of
/// assistants that are no longer supported are reported as missing.
pub fn load_session(db_path: &Path, session_id: &str) -> Result<Option<Session>> {
    let start = std::time::Instant::now();
    if !db_path.exists() {
        return Ok(None);
    }

    let db = open_connection(db_path)?;

    let (tool_clause, tool_strings) = tool_filter_sql_clause(AiAssistant::ALL, "");
    let mut stmt = db.prepare(&format!(
        "SELECT id, tool, project_path, project_id, start_time, message_count, file_path,
                last_updated, pinned_at, first_prompt, parent_session_id, is_subagent,
                input_tokens, output_tokens, cache_read_tokens,
                cache_write_tokens, reasoning_tokens,
                edit_count, read_count, command_count, ending_status
         FROM sessions
         WHERE id = ?{tool_clause}"
    ))?;
    let mut params: Vec<&dyn ToSql> = vec![&session_id];
    append_filter_params(&mut params, &tool_strings, &None, &[]);

    let mut rows = stmt
        .query(params.as_slice())
        .context("Failed to query session")?;

    let result = if let Some(row) = rows.next()? {
        Ok(Some(session_from_row(row)?))
    } else {
        Ok(None)
    };

    tracing::debug!("load_session took {:?}", start.elapsed());
    result
}

/// Load the full (untruncated) content of a single message.
pub fn load_message_full_content(
    db_path: &Path,
    session_id: &str,
    message_index: usize,
) -> Result<String> {
    let db = open_connection(db_path)?;
    let mut stmt = db.prepare(
        "SELECT content FROM messages
         WHERE session_id = ?1 AND message_index = ?2",
    )?;

    let mut rows = stmt
        .query([&session_id as &dyn ToSql, &(message_index as i64)])
        .context("Failed to query full message content")?;

    if let Some(row) = rows.next()? {
        Ok(row.get(0)?)
    } else {
        anyhow::bail!(
            "Message not found: session={} index={}",
            session_id,
            message_index
        )
    }
}

/// Load message previews for a session with pagination and truncation.
pub fn load_message_previews_for_session(
    db_path: &Path,
    session_id: &str,
    limit: usize,
    offset: usize,
    preview_len: usize,
) -> Result<Vec<MessagePreview>> {
    let start = std::time::Instant::now();
    if !db_path.exists() {
        return Ok(Vec::new());
    }

    let db = open_connection(db_path)?;
    let mut stmt = db.prepare(
        "SELECT session_id, message_index, role,
                substr(content, 1, ?2) AS content_preview,
                length(content) AS content_len,
                timestamp, model
         FROM messages
         WHERE session_id = ?1
         ORDER BY message_index ASC
         LIMIT ?3 OFFSET ?4",
    )?;

    let mut rows = stmt
        .query([
            &session_id as &dyn ToSql,
            &(preview_len as i64),
            &(limit as i64),
            &(offset as i64),
        ])
        .context("Failed to query message previews")?;

    let mut previews = Vec::new();
    while let Some(row) = rows.next()? {
        let role_str: String = row.get(2)?;
        let role = Role::from_storage(&role_str).unwrap_or(Role::User);
        let timestamp: i64 = row.get(5)?;

        previews.push(MessagePreview {
            session_id: row.get(0)?,
            message_index: row.get::<_, i64>(1)? as usize,
            role,
            content_preview: row.get(3)?,
            content_len: row.get::<_, i64>(4)? as usize,
            timestamp: Utc
                .timestamp_opt(timestamp, 0)
                .single()
                .unwrap_or_else(Utc::now),
            model: row.get(6)?,
            reasoning_preview: ReasoningPreview::default(),
        });
    }

    tracing::debug!(
        "load_message_previews_for_session took {:?} - {} previews",
        start.elapsed(),
        previews.len()
    );

    Ok(previews)
}

/// Load ordered transcript items for a session with pagination.
/// Returns preview rows combining message/tool_call/subagent fields via LEFT JOINs.
pub fn load_transcript_items(
    db_path: &Path,
    session_id: &str,
    limit: i64,
    offset: i64,
    preview_len: i64,
) -> Result<Vec<TranscriptItemRow>> {
    if !db_path.exists() {
        return Ok(Vec::new());
    }

    let db = open_connection(db_path)?;

    let sql =
        "SELECT ti.item_index, ti.kind, ti.message_index, ti.tool_call_id, ti.subagent_id,
                ti.context_id,
                COALESCE((ra.visible_text IS NOT NULL OR ra.summary_text IS NOT NULL OR ra.has_encrypted_content = 1), 0) AS has_reasoning,
                (ra.visible_text IS NOT NULL OR ra.summary_text IS NOT NULL) AS has_visible_reasoning,
                COALESCE((ra.has_encrypted_content = 1 AND ra.visible_text IS NULL AND ra.summary_text IS NULL), 0) AS encrypted_only,
                m.role, substr(m.content, 1, ?2) AS content_preview,
                length(m.content) AS content_len, m.timestamp, m.model,
                tc.tool_name, tc.status, tc.summary, tc.model AS tool_call_model,
                substr(tc.input_json, 1, 512) AS input_json,
                substr(tc.output_text, 1, 512) AS output_text,
                tc.duration_ms,
                sa.title AS subagent_title, sa.prompt AS subagent_prompt,
                sa.source_model AS subagent_source_model,
                sa.child_session_id AS subagent_child_session_id,
                ctx.kind AS context_kind, ctx.name AS context_name,
                ctx.timestamp AS context_timestamp
         FROM transcript_items ti
         LEFT JOIN reasoning_attachments ra ON ti.session_id = ra.session_id
                                        AND ti.item_index = ra.transcript_item_index
         LEFT JOIN messages m ON ti.session_id = m.session_id
                             AND ti.message_index = m.message_index
         LEFT JOIN tool_calls tc ON ti.session_id = tc.session_id
                                AND ti.tool_call_id = tc.id
         LEFT JOIN subagents sa ON ti.session_id = sa.session_id
                               AND ti.subagent_id = sa.id
         LEFT JOIN context_entries ctx ON ti.session_id = ctx.session_id
                                      AND ti.context_id = ctx.id
         WHERE ti.session_id = ?1
         ORDER BY ti.item_index
         LIMIT ?3 OFFSET ?4";
    let mut stmt = db.prepare(sql)?;

    // Resolve column names to indices once before iterating rows.
    let col_item_index = stmt.column_index("item_index")?;
    let col_kind = stmt.column_index("kind")?;
    let col_msg_index = stmt.column_index("message_index")?;
    let col_tool_call_id = stmt.column_index("tool_call_id")?;
    let col_subagent_id = stmt.column_index("subagent_id")?;
    let col_has_reasoning = stmt.column_index("has_reasoning")?;
    let col_has_visible_reasoning = stmt.column_index("has_visible_reasoning")?;
    let col_encrypted_only = stmt.column_index("encrypted_only")?;
    let col_role = stmt.column_index("role")?;
    let col_content_preview = stmt.column_index("content_preview")?;
    let col_content_len = stmt.column_index("content_len")?;
    let col_timestamp = stmt.column_index("timestamp")?;
    let col_model = stmt.column_index("model")?;
    let col_tool_call_model = stmt.column_index("tool_call_model")?;
    let col_subagent_source_model = stmt.column_index("subagent_source_model")?;
    let col_subagent_child_session_id = stmt.column_index("subagent_child_session_id")?;
    let col_tool_name = stmt.column_index("tool_name")?;
    let col_tool_status = stmt.column_index("status")?;
    let col_tool_summary = stmt.column_index("summary")?;
    let col_tool_input_json = stmt.column_index("input_json")?;
    let col_tool_output_text = stmt.column_index("output_text")?;
    let col_duration_ms = stmt.column_index("duration_ms")?;
    let col_subagent_title = stmt.column_index("subagent_title")?;
    let col_subagent_prompt = stmt.column_index("subagent_prompt")?;
    let col_context_id = stmt.column_index("context_id")?;
    let col_context_kind = stmt.column_index("context_kind")?;
    let col_context_name = stmt.column_index("context_name")?;
    let col_context_timestamp = stmt.column_index("context_timestamp")?;

    let mut rows = stmt
        .query([&session_id as &dyn ToSql, &preview_len, &limit, &offset])
        .context("Failed to query transcript items")?;

    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        let kind_str: String = row.get(col_kind)?;
        let kind = TranscriptItemKind::from_storage(&kind_str);

        let role: Option<String> = row.get(col_role)?;
        let tool_status: Option<String> = row.get(col_tool_status)?;
        let context_id: Option<String> = row.get(col_context_id)?;
        let context_kind: Option<String> = row.get(col_context_kind)?;
        let context = match (
            context_id,
            context_kind.as_deref().and_then(ContextKind::from_storage),
        ) {
            (Some(id), Some(kind)) => Some(ContextPreview {
                id,
                kind,
                name: row.get(col_context_name)?,
                timestamp: context::context_timestamp(row.get(col_context_timestamp)?),
            }),
            _ => None,
        };

        items.push(TranscriptItemRow {
            item_index: row.get(col_item_index)?,
            kind,
            reasoning_preview: ReasoningPreview {
                has_reasoning: row.get(col_has_reasoning)?,
                has_visible_reasoning: row.get(col_has_visible_reasoning)?,
                encrypted_only: row.get(col_encrypted_only)?,
            },
            message_index: row.get(col_msg_index)?,
            tool_call_id: row.get(col_tool_call_id)?,
            tool_call_model: row.get(col_tool_call_model)?,
            subagent_id: row.get(col_subagent_id)?,
            subagent_source_model: row.get(col_subagent_source_model)?,
            subagent_child_session_id: row.get(col_subagent_child_session_id)?,
            role: role.as_deref().and_then(Role::from_storage),
            content_preview: row.get(col_content_preview)?,
            content_len: row.get(col_content_len)?,
            timestamp: row.get(col_timestamp)?,
            model: row.get(col_model)?,
            tool_name: row.get(col_tool_name)?,
            tool_status: tool_status.as_deref().map(ToolCallStatus::from_storage),
            tool_summary: row.get(col_tool_summary)?,
            tool_input_json: row.get(col_tool_input_json)?,
            tool_output_text: row.get(col_tool_output_text)?,
            duration_ms: row.get(col_duration_ms)?,
            subagent_title: row.get(col_subagent_title)?,
            subagent_prompt: row.get(col_subagent_prompt)?,
            context,
        });
    }

    Ok(items)
}

/// Load all ordered transcript items for a session with preview truncation.
pub fn load_all_transcript_items(
    db_path: &Path,
    session_id: &str,
    preview_len: i64,
) -> Result<Vec<TranscriptItemRow>> {
    load_transcript_items(db_path, session_id, i64::MAX, 0, preview_len)
}

/// Insert a tool call record (upsert by session_id + id).
pub fn insert_tool_call(conn: &Connection, tc: &ToolCall, session_id: &str) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO tool_calls
         (id, session_id, subagent_id, tool_name, status, title, summary,
          input_json, output_text, error_text, started_at, ended_at, duration_ms, parser_call_id, model)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        rusqlite::params![
            tc.id,
            session_id,
            tc.subagent_id,
            tc.tool_name,
            tc.status.to_storage(),
            tc.title,
            tc.summary,
            tc.input_json,
            tc.output_text,
            tc.error_text,
            tc.started_at,
            tc.ended_at,
            tc.duration_ms,
            tc.parser_call_id,
            tc.model,
        ],
    )
    .context("Failed to insert tool call")?;
    Ok(())
}

/// Insert a subagent record (upsert by session_id + id).
pub fn insert_subagent(conn: &Connection, sa: &Subagent, session_id: &str) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO subagents
         (id, agent_id, agent_name, session_id, title, prompt, result_summary, child_session_id, parser_ref, source_model)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        rusqlite::params![
            sa.id,
            sa.agent_id,
            sa.agent_name,
            session_id,
            sa.title,
            sa.prompt,
            sa.result_summary,
            sa.child_session_id,
            sa.parser_ref,
            sa.source_model,
        ],
    )
    .context("Failed to insert subagent")?;
    Ok(())
}

/// Reject items whose references do not match their kind: exactly the one
/// reference named by the kind is set. `Unknown` carries none.
fn validate_transcript_item_reference(item: &TranscriptItem) -> Result<()> {
    let actual = (
        item.message_index.is_some(),
        item.tool_call_id.is_some(),
        item.subagent_id.is_some(),
        item.context_id.is_some(),
    );
    let expected = match item.kind {
        TranscriptItemKind::Message => (true, false, false, false),
        TranscriptItemKind::ToolCall => (false, true, false, false),
        TranscriptItemKind::Subagent => (false, false, true, false),
        TranscriptItemKind::Context => (false, false, false, true),
        TranscriptItemKind::Unknown => (false, false, false, false),
    };
    anyhow::ensure!(
        actual == expected,
        "Transcript item {} of kind {:?} has inconsistent references",
        item.item_index,
        item.kind
    );
    Ok(())
}

/// Insert a transcript item (upsert by session_id + item_index).
pub fn insert_transcript_item(
    conn: &Connection,
    item: &TranscriptItem,
    session_id: &str,
) -> Result<()> {
    validate_transcript_item_reference(item)?;
    conn.execute(
        "INSERT OR REPLACE INTO transcript_items
         (session_id, item_index, kind, message_index, tool_call_id, subagent_id, context_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            session_id,
            item.item_index,
            item.kind.to_storage(),
            item.message_index,
            item.tool_call_id,
            item.subagent_id,
            item.context_id,
        ],
    )
    .context("Failed to insert transcript item")?;
    Ok(())
}

pub fn insert_reasoning_attachment(
    conn: &Connection,
    attachment: &ReasoningAttachment,
    session_id: &str,
) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO reasoning_attachments
         (session_id, transcript_item_index, visible_text, summary_text, has_encrypted_content, source_model, source_timestamp)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            session_id,
            attachment.transcript_item_index,
            attachment.visible_text.as_deref(),
            attachment.summary_text.as_deref(),
            if attachment.has_encrypted_content { 1_i64 } else { 0_i64 },
            attachment.source_model.as_deref(),
            attachment.source_timestamp.map(|ts| ts.timestamp()),
        ],
    )
    .context("Failed to insert reasoning attachment")?;
    Ok(())
}

/// Load a single tool call by session_id and id.
pub fn load_tool_call(
    db_path: &Path,
    session_id: &str,
    tool_call_id: &str,
) -> Result<Option<ToolCall>> {
    if !db_path.exists() {
        return Ok(None);
    }
    let db = open_connection(db_path)?;
    let mut stmt = db.prepare(
        "SELECT id, session_id, subagent_id, tool_name, status, title, summary,
                input_json, output_text, error_text, started_at, ended_at,
                duration_ms, parser_call_id, model
         FROM tool_calls
         WHERE session_id = ?1 AND id = ?2",
    )?;
    let mut rows = stmt
        .query(rusqlite::params![session_id, tool_call_id])
        .context("Failed to query tool call")?;
    if let Some(row) = rows.next()? {
        let status_str: String = row.get(4)?;
        Ok(Some(ToolCall {
            model: row.get(14)?,
            id: row.get(0)?,
            session_id: row.get(1)?,
            subagent_id: row.get(2)?,
            tool_name: row.get(3)?,
            status: ToolCallStatus::from_storage(&status_str),
            title: row.get(5)?,
            summary: row.get(6)?,
            input_json: row.get(7)?,
            output_text: row.get(8)?,
            error_text: row.get(9)?,
            started_at: row.get(10)?,
            ended_at: row.get(11)?,
            duration_ms: row.get(12)?,
            parser_call_id: row.get(13)?,
        }))
    } else {
        Ok(None)
    }
}

/// Load a single subagent by session_id and id.
pub fn load_subagent(
    db_path: &Path,
    session_id: &str,
    subagent_id: &str,
) -> Result<Option<Subagent>> {
    if !db_path.exists() {
        return Ok(None);
    }
    let db = open_connection(db_path)?;
    let mut stmt = db.prepare(
        "SELECT id, agent_id, agent_name, session_id, title, prompt, result_summary, child_session_id, parser_ref, source_model
          FROM subagents
          WHERE session_id = ?1 AND id = ?2",
    )?;
    let mut rows = stmt
        .query(rusqlite::params![session_id, subagent_id])
        .context("Failed to query subagent")?;
    if let Some(row) = rows.next()? {
        Ok(Some(Subagent {
            source_model: row.get(9)?,
            id: row.get(0)?,
            agent_id: row.get(1)?,
            agent_name: row.get(2)?,
            session_id: row.get(3)?,
            title: row.get(4)?,
            prompt: row.get(5)?,
            result_summary: row.get(6)?,
            child_session_id: row.get(7)?,
            parser_ref: row.get(8)?,
        }))
    } else {
        Ok(None)
    }
}

pub fn load_reasoning_attachment(
    db_path: &Path,
    session_id: &str,
    transcript_item_index: i64,
) -> Result<Option<ReasoningAttachment>> {
    if !db_path.exists() {
        return Ok(None);
    }

    let db = open_connection(db_path)?;
    db.query_row(
        "SELECT session_id, transcript_item_index, visible_text, summary_text,
                has_encrypted_content, source_model, source_timestamp
         FROM reasoning_attachments
         WHERE session_id = ?1 AND transcript_item_index = ?2",
        rusqlite::params![session_id, transcript_item_index],
        |row| {
            Ok(ReasoningAttachment {
                session_id: row.get(0)?,
                transcript_item_index: row.get(1)?,
                visible_text: row.get(2)?,
                summary_text: row.get(3)?,
                has_encrypted_content: row.get::<_, i64>(4)? != 0,
                source_model: row.get(5)?,
                source_timestamp: row
                    .get::<_, Option<i64>>(6)?
                    .and_then(|ts| Utc.timestamp_opt(ts, 0).single()),
            })
        },
    )
    .optional()
    .context("Failed to query reasoning attachment")
}

#[cfg(test)]
mod sorting_tests {
    use super::*;

    #[test]
    fn named_orders_map_to_stable_sql() {
        assert_eq!(
            sort_sql_clause(SortOrder::RecentActivity),
            "ORDER BY last_updated DESC, id DESC"
        );
        assert_eq!(
            sort_sql_clause(SortOrder::OldestFirst),
            "ORDER BY start_time ASC, id ASC"
        );
        assert_eq!(
            sort_sql_clause(SortOrder::NewestFirst),
            "ORDER BY start_time DESC, id DESC"
        );
        assert_eq!(
            sort_sql_clause(SortOrder::MostMessages),
            "ORDER BY message_count DESC, id DESC"
        );
    }

    #[test]
    fn search_orders_use_qualified_session_columns() {
        assert_eq!(
            search_sort_sql_clause(SortOrder::RecentActivity),
            "ORDER BY s.last_updated DESC, s.id DESC"
        );
        assert_eq!(
            search_sort_sql_clause(SortOrder::OldestFirst),
            "ORDER BY s.start_time ASC, s.id ASC"
        );
        assert_eq!(
            search_sort_sql_clause(SortOrder::NewestFirst),
            "ORDER BY s.start_time DESC, s.id DESC"
        );
        assert_eq!(
            search_sort_sql_clause(SortOrder::MostMessages),
            "ORDER BY s.message_count DESC, s.id DESC"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database whose v24 purge never ran: one removed-assistant session
    /// alongside one supported session, both matching `needle`.
    fn database_with_removed_assistant() -> (tempfile::TempDir, std::path::PathBuf) {
        let temp_dir = tempfile::tempdir().unwrap();
        let db_path = temp_dir.path().join("sessions.db");
        let db = open_connection(&db_path).unwrap();
        schema::initialize_database(&db).unwrap();
        db.execute_batch(
            "INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated)
             VALUES ('legacy', 'mistral_vibe', 1, 1, '/v/legacy', 2),
                    ('kept', 'claude_code', 1, 1, '/c/kept.jsonl', 2);
             INSERT INTO messages (session_id, message_index, role, content, timestamp)
             VALUES ('legacy', 0, 'user', 'needle', 1),
                    ('kept', 0, 'user', 'needle', 1);",
        )
        .unwrap();
        (temp_dir, db_path)
    }

    #[test]
    fn session_lists_omit_removed_assistants() {
        let (_temp_dir, db_path) = database_with_removed_assistant();

        for query in ["", "needle"] {
            let sessions = search_sessions_for_filter(
                &db_path,
                AiAssistant::ALL,
                &ProjectFilter::AllSessions,
                query,
                &DateFilter::AnyTime,
                None,
            )
            .unwrap();
            let ids: Vec<_> = sessions.iter().map(|session| session.id.as_str()).collect();
            assert_eq!(ids, ["kept"], "query {query:?}");

            let counts = count_sessions_per_date_preset(
                &db_path,
                AiAssistant::ALL,
                &ProjectFilter::AllSessions,
                query,
            )
            .unwrap();
            assert_eq!(counts.any_time, 1, "query {query:?}");
        }
        assert_eq!(
            count_all_sessions(&db_path, AiAssistant::ALL, &DateFilter::AnyTime).unwrap(),
            1
        );
    }

    #[test]
    fn load_session_ignores_removed_assistants() {
        let (_temp_dir, db_path) = database_with_removed_assistant();

        assert!(load_session(&db_path, "legacy").unwrap().is_none());
        assert!(load_session(&db_path, "kept").unwrap().is_some());
    }

    #[test]
    fn all_assistants_filter_keeps_index_ordered_session_list() {
        let (_temp_dir, db_path) = database_with_removed_assistant();
        let db = open_connection(&db_path).unwrap();
        let (tool_clause, tool_strings) = tool_filter_sql_clause(AiAssistant::ALL, "");

        for sort in [
            SortOrder::RecentActivity,
            SortOrder::OldestFirst,
            SortOrder::NewestFirst,
            SortOrder::MostMessages,
        ] {
            let sort_clause = sort_sql_clause(sort);
            let details = db
                .prepare(&format!(
                    "EXPLAIN QUERY PLAN SELECT {SESSION_SELECT_COLUMNS} FROM sessions
                     WHERE is_subagent = 0{tool_clause} {sort_clause}"
                ))
                .unwrap()
                .query_map(rusqlite::params_from_iter(&tool_strings), |row| {
                    row.get::<_, String>(3)
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            assert!(
                details
                    .iter()
                    .all(|detail| !detail.contains("USE TEMP B-TREE FOR ORDER BY")),
                "{sort_clause} used a temporary sort: {details:?}"
            );
        }
    }
}
