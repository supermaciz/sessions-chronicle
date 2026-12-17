use anyhow::Result;
use rusqlite::Connection;

pub const CURRENT_DB_VERSION: i64 = 24;

fn column_exists(conn: &Connection, table_name: &str, column_name: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
        [table_name, column_name],
        |row| row.get::<_, i64>(0),
    )? > 0)
}

fn table_exists(conn: &Connection, name: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
        [name],
        |row| row.get::<_, i64>(0),
    )? > 0)
}

/// Initialize (or migrate) the database to the current schema version.
///
/// Versioning uses `PRAGMA user_version`:
///   0 – unversioned (pre-phase-1) or brand-new database
///   1 – phase-1 schema: sessions gains parent_session_id + is_subagent;
///       transcript_items, tool_calls, subagents tables added
///   2 – messages FTS5 table gains `model UNINDEXED` column
///   3 – sessions gains token usage columns (input_tokens, output_tokens,
///       cache_read_tokens, cache_write_tokens, reasoning_tokens)
///   4 – file_fingerprints table for incremental indexing
///   5 – clear file_fingerprints to force re-index after parser changes
///       (strip_command_tags in normalize_prompt)
///   6 – add projects table + sessions.project_id and clear file_fingerprints
///       to backfill canonical project IDs during re-index
///   7 – sessions gains activity counts (edit_count, read_count, command_count)
///       and ending_status; clear file_fingerprints to backfill during re-index
///   8 – sessions gains nullable pinned_at metadata (no fingerprint clear)
///   9 – reasoning_attachments side table and clear file_fingerprints
///   10 – clear file_fingerprints to rebuild transcripts after parser changes
///   11 – subagents gains nullable agent_id and clear file_fingerprints
///   12 – add session-list ordering indexes for faster startup/filter reloads
///   13 – replace FTS5-virtual `messages` with a b-tree source table backed
///        by an FTS5 external-content `messages_fts` index; clear
///        file_fingerprints to force reindexing from JSONL
///   14 – clear file_fingerprints to re-index after Mistral Vibe subagent
///        support: parents must be re-parsed to emit subagent rows linking the
///        child sessions now indexed from `<session>/agents/`; add an index on
///        sessions.file_path for efficient Vibe subtree pruning
///   15 – replace the top-level activity index with three deterministic sort
///        indexes (last_updated, start_time, message_count) to enable
///        deterministic session-list reading without temporary sort tables
///   16 – subagents gains a nullable agent_name for Claude Code teammate
///        linkage (v2.1.216+ dropped the `agentId:` token); clears
///        file_fingerprints so parents are re-parsed and the column is
///        populated
///   17 – clear file_fingerprints so Claude Code sessions whose only assistant
///        events are synthetic API errors are re-parsed and pruned
///   18 – sessions gains a nullable agent_path (full Codex task path) and
///        subagents.agent_name now carries Codex spawn task names; clears
///        file_fingerprints so existing Codex sessions are re-parsed
///   19 – typed transcript context: context_entries table and nullable
///        transcript_items.context_id; OpenCode source-generation tables
///        (opencode_session_sources, opencode_source_fingerprints). Existing
///        OpenCode owners are tagged `v1`/`json` and only OpenCode-owned
///        file_fingerprints rows are removed so OpenCode sources are re-read
///   20 – opencode_source_sessions records the session IDs each OpenCode
///        SQLite source exposed at its last committed fingerprint, so an
///        unchanged source is no longer opened on incremental runs, with
///        per-representation proven ineligibility and retry state
///   21 – vibe_unified_signatures stores Unified Mistral Vibe freshness inputs
///   22 – clear Kimi Code bundle fingerprints so subagents, swarms and usage are re-parsed
///   23 – tool_calls.model and subagents.source_model (assistant attribution); clears file_fingerprints so all file-tracked sessions are re-parsed
///   24 – Mistral Vibe support removed: purges every `mistral_vibe` session
///        and its dependent rows, its file fingerprints and projects left
///        without sessions, and drops `vibe_unified_signatures`
pub fn initialize_database(conn: &Connection) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;

    if version < 1 {
        apply_v1_migration(conn)?;
    }
    if version < 2 {
        apply_v2_migration(conn)?;
    }
    if version < 3 {
        apply_v3_migration(conn)?;
    }
    if version < 4 {
        apply_v4_migration(conn)?;
    }
    if version < 5 {
        apply_v5_migration(conn)?;
    }
    if version < 6 {
        apply_v6_migration(conn)?;
    }
    if version < 7 {
        apply_v7_migration(conn)?;
    }
    if version < 8 {
        apply_v8_migration(conn)?;
    }
    if version < 9 {
        apply_v9_migration(conn)?;
    }
    if version < 10 {
        apply_v10_migration(conn)?;
    }
    if version < 11 {
        apply_v11_migration(conn)?;
    }
    if version < 12 {
        apply_v12_migration(conn)?;
    }
    if version < 13 {
        apply_v13_migration(conn)?;
    }
    if version < 14 {
        apply_v14_migration(conn)?;
    }
    if version < 15 {
        apply_v15_migration(conn)?;
    }
    if version < 16 {
        apply_v16_migration(conn)?;
    }
    if version < 17 {
        apply_v17_migration(conn)?;
    }
    if version < 18 {
        apply_v18_migration(conn)?;
    }
    if version < 19 {
        apply_v19_migration(conn)?;
    }
    if version < 20 {
        apply_v20_migration(conn)?;
    }
    if version < 21 {
        conn.execute_batch("CREATE TABLE IF NOT EXISTS vibe_unified_signatures (session_dir TEXT PRIMARY KEY, signature TEXT NOT NULL); PRAGMA user_version = 21;")?;
    }
    if version < 22 {
        apply_v22_migration(conn)?;
    }
    if version < 23 {
        apply_v23_migration(conn)?;
    }
    if version < 24 {
        apply_v24_migration(conn)?;
    }

    Ok(())
}

/// Migrate from unversioned (v0) to v1.
///
/// Handles two cases:
/// - Fresh database (no `sessions` table yet): creates all tables outright.
/// - Pre-v1 database (existing `sessions` table missing the two new columns):
///   uses ALTER TABLE to add only missing columns, so the function is safe to
///   call even if a partial migration was interrupted.
fn apply_v1_migration(conn: &Connection) -> Result<()> {
    let sessions_exists: bool = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='sessions'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0)
        > 0;

    if sessions_exists {
        // Pre-v1 DB: add only the missing columns to the existing sessions table.
        for (column_name, column_def) in &[
            ("parent_session_id", "TEXT"),
            ("is_subagent", "INTEGER NOT NULL DEFAULT 0"),
        ] {
            if !column_exists(conn, "sessions", column_name)? {
                conn.execute(
                    &format!("ALTER TABLE sessions ADD COLUMN {column_name} {column_def}"),
                    [],
                )?;
            }
        }
    } else {
        // Fresh DB: create the sessions table with the full v1 schema.
        conn.execute(
            "CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                tool TEXT NOT NULL,
                project_path TEXT,
                start_time INTEGER NOT NULL,
                message_count INTEGER NOT NULL,
                file_path TEXT NOT NULL,
                last_updated INTEGER NOT NULL,
                first_prompt TEXT,
                parent_session_id TEXT,
                is_subagent INTEGER NOT NULL DEFAULT 0,
                agent_path TEXT
            )",
            [],
        )?;
    }

    // Indexes on sessions (safe to create whether the table is new or migrated)
    conn.execute("CREATE INDEX IF NOT EXISTS idx_tool ON sessions(tool)", [])?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_project ON sessions(project_path)",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_time ON sessions(start_time DESC)",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_parent_session ON sessions(parent_session_id)",
        [],
    )?;
    // FTS5 messages table (unchanged from v0; IF NOT EXISTS is safe)
    conn.execute(
        "CREATE VIRTUAL TABLE IF NOT EXISTS messages USING fts5(
            session_id UNINDEXED,
            message_index UNINDEXED,
            role UNINDEXED,
            content,
            timestamp UNINDEXED
        )",
        [],
    )?;

    // New tables added in v1
    conn.execute(
        "CREATE TABLE IF NOT EXISTS transcript_items (
            session_id TEXT NOT NULL,
            item_index INTEGER NOT NULL,
            kind TEXT NOT NULL,
            message_index INTEGER,
            tool_call_id TEXT,
            subagent_id TEXT,
            PRIMARY KEY (session_id, item_index)
        )",
        [],
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS tool_calls (
            id TEXT NOT NULL,
            session_id TEXT NOT NULL,
            subagent_id TEXT,
            tool_name TEXT NOT NULL,
            status TEXT NOT NULL,
            title TEXT,
            summary TEXT,
            input_json TEXT,
            output_text TEXT,
            error_text TEXT,
            started_at INTEGER,
            ended_at INTEGER,
            duration_ms INTEGER,
            parser_call_id TEXT,
            PRIMARY KEY (session_id, id)
        )",
        [],
    )?;

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_tool_calls_subagent ON tool_calls(session_id, subagent_id)",
        [],
    )?;

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_tool_calls_parser_id ON tool_calls(session_id, parser_call_id)",
        [],
    )?;

    conn.execute(
        "CREATE TABLE IF NOT EXISTS subagents (
            id TEXT NOT NULL,
            session_id TEXT NOT NULL,
            title TEXT NOT NULL,
            prompt TEXT,
            result_summary TEXT,
            child_session_id TEXT,
            parser_ref TEXT,
            PRIMARY KEY (session_id, id)
        )",
        [],
    )?;

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_subagents_session ON subagents(session_id)",
        [],
    )?;

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_subagents_child ON subagents(session_id, child_session_id)",
        [],
    )?;

    // Stamp the version so future startups skip this migration.
    conn.execute_batch("PRAGMA user_version = 1")?;

    Ok(())
}

/// Migrate from v1 to v2: recreate the messages FTS5 table with a `model` column.
///
/// FTS5 virtual tables do not support ALTER TABLE ADD COLUMN, so the table is
/// dropped and recreated. Existing indexed messages are lost by design and will
/// be rebuilt by normal startup re-indexing when parsers run again.
///
/// PRAGMA user_version is set AFTER the transaction commits because it is not
/// transactional in SQLite.
fn apply_v2_migration(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "BEGIN IMMEDIATE;
         DROP TABLE IF EXISTS messages;
         CREATE VIRTUAL TABLE messages USING fts5(
             session_id UNINDEXED,
             message_index UNINDEXED,
             role UNINDEXED,
             content,
             timestamp UNINDEXED,
             model UNINDEXED
         );
         COMMIT;",
    )?;
    conn.execute_batch("PRAGMA user_version = 2")?;
    Ok(())
}

/// Migrate from v2 to v3: add token usage columns to the sessions table.
///
/// Uses individual ALTER TABLE statements for columns that are not already
/// present, so the migration stays idempotent after partial runs.
fn apply_v3_migration(conn: &Connection) -> Result<()> {
    for (column_name, column_def) in &[
        ("input_tokens", "INTEGER"),
        ("output_tokens", "INTEGER"),
        ("cache_read_tokens", "INTEGER"),
        ("cache_write_tokens", "INTEGER"),
        ("reasoning_tokens", "INTEGER"),
    ] {
        if !column_exists(conn, "sessions", column_name)? {
            conn.execute(
                &format!("ALTER TABLE sessions ADD COLUMN {column_name} {column_def}"),
                [],
            )?;
        }
    }
    conn.execute_batch("PRAGMA user_version = 3")?;
    Ok(())
}

/// Migrate from v3 to v4: add file fingerprint storage for incremental indexing.
fn apply_v4_migration(conn: &Connection) -> Result<()> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS file_fingerprints (
            file_path TEXT PRIMARY KEY,
            mtime_ns INTEGER NOT NULL,
            size INTEGER NOT NULL
        )",
        [],
    )?;

    conn.execute_batch("PRAGMA user_version = 4")?;
    Ok(())
}

/// Migrate from v4 to v5.
///
/// Clears `file_fingerprints` so the next incremental index becomes a full
/// re-index.  This is needed because `normalize_prompt` now calls
/// `strip_command_tags`, and previously cached `first_prompt` values may
/// contain raw command-tag markup.
fn apply_v5_migration(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM file_fingerprints", [])?;
    conn.execute_batch("PRAGMA user_version = 5")?;
    Ok(())
}

/// Migrate from v5 to v6.
///
/// Adds canonical project storage and links sessions to projects via
/// `sessions.project_id`. Clears `file_fingerprints` to force re-index so
/// existing sessions can be backfilled with canonical project IDs.
fn apply_v6_migration(conn: &Connection) -> Result<()> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS projects (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            path TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL
        )",
        [],
    )?;

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_projects_name ON projects(name)",
        [],
    )?;

    if !column_exists(conn, "sessions", "project_id")? {
        conn.execute(
            "ALTER TABLE sessions ADD COLUMN project_id INTEGER REFERENCES projects(id)",
            [],
        )?;
    }

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_sessions_project_id ON sessions(project_id)",
        [],
    )?;

    conn.execute("DELETE FROM file_fingerprints", [])?;
    conn.execute_batch("PRAGMA user_version = 6")?;
    Ok(())
}

/// Migrate from v6 to v7.
///
/// Adds denormalized activity counts and ending status to sessions.
/// Clears `file_fingerprints` to force re-index so existing sessions are
/// backfilled with activity data.
fn apply_v7_migration(conn: &Connection) -> Result<()> {
    for (col_name, col_def) in &[
        ("edit_count", "INTEGER DEFAULT 0"),
        ("read_count", "INTEGER DEFAULT 0"),
        ("command_count", "INTEGER DEFAULT 0"),
        ("ending_status", "TEXT DEFAULT 'unknown'"),
    ] {
        if !column_exists(conn, "sessions", col_name)? {
            conn.execute(
                &format!("ALTER TABLE sessions ADD COLUMN {col_name} {col_def}"),
                [],
            )?;
        }
    }

    conn.execute("DELETE FROM file_fingerprints", [])?;
    conn.execute_batch("PRAGMA user_version = 7")?;
    Ok(())
}

/// Migrate from v7 to v8.
///
/// Adds nullable `pinned_at` session metadata used for user-controlled pinning.
/// Does not clear fingerprints because this column is user state, not parser-derived.
fn apply_v8_migration(conn: &Connection) -> Result<()> {
    if !column_exists(conn, "sessions", "pinned_at")? {
        conn.execute(
            "ALTER TABLE sessions ADD COLUMN pinned_at INTEGER DEFAULT NULL",
            [],
        )?;
    }

    conn.execute_batch("PRAGMA user_version = 8")?;
    Ok(())
}

/// Migrate from v8 to v9.
///
/// Adds transcript-item-level reasoning attachments and clears fingerprints so
/// sessions are reindexed with reasoning extraction enabled.
fn apply_v9_migration(conn: &Connection) -> Result<()> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS reasoning_attachments (
            session_id TEXT NOT NULL,
            transcript_item_index INTEGER NOT NULL,
            visible_text TEXT,
            summary_text TEXT,
            has_encrypted_content INTEGER NOT NULL DEFAULT 0,
            source_model TEXT,
            source_timestamp INTEGER,
            PRIMARY KEY (session_id, transcript_item_index)
        )",
        [],
    )?;

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_reasoning_attachments_session
         ON reasoning_attachments(session_id)",
        [],
    )?;

    conn.execute("DELETE FROM file_fingerprints", [])?;
    conn.execute_batch("PRAGMA user_version = 9")?;
    Ok(())
}

/// Migrate from v9 to v10.
///
/// Clears `file_fingerprints` so the next incremental index rebuilds session
/// transcript rows and counts after parser/output-shape changes.
fn apply_v10_migration(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM file_fingerprints", [])?;
    conn.execute_batch("PRAGMA user_version = 10")?;
    Ok(())
}

/// Migrate from v10 to v11.
///
/// Adds nullable durable `agent_id` to subagents and an index on
/// `(session_id, agent_id)` for fast lookups. Clears `file_fingerprints` to
/// force re-index so agent IDs are backfilled into persisted subagent rows.
fn apply_v11_migration(conn: &Connection) -> Result<()> {
    let subagents_exists: bool = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='subagents'",
        [],
        |row| row.get::<_, i64>(0),
    )? > 0;

    if subagents_exists {
        if !column_exists(conn, "subagents", "agent_id")? {
            conn.execute("ALTER TABLE subagents ADD COLUMN agent_id TEXT", [])?;
        }

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_subagents_agent ON subagents(session_id, agent_id)",
            [],
        )?;
    }

    let file_fingerprints_exists: bool = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='file_fingerprints'",
        [],
        |row| row.get::<_, i64>(0),
    )? > 0;

    if file_fingerprints_exists {
        conn.execute("DELETE FROM file_fingerprints", [])?;
    }

    conn.execute_batch("PRAGMA user_version = 11")?;
    Ok(())
}

/// Migrate from v11 to v12.
///
/// Adds ordering indexes used by the session list queries. These avoid scanning
/// all sessions and building temporary sort tables on every reload.
fn apply_v12_migration(conn: &Connection) -> Result<()> {
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_sessions_top_level_last_updated
         ON sessions(is_subagent, last_updated DESC)",
        [],
    )?;

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_sessions_project_last_updated
         ON sessions(is_subagent, project_id, last_updated DESC)",
        [],
    )?;

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_sessions_tool_last_updated
         ON sessions(is_subagent, tool, last_updated DESC)",
        [],
    )?;

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_sessions_pinned_last_updated
         ON sessions(is_subagent, pinned_at, last_updated DESC)",
        [],
    )?;

    conn.execute_batch("PRAGMA user_version = 12")?;
    Ok(())
}

/// Migrate from v12 to v13.
///
/// Replace the FTS5-virtual `messages` table inherited from v0 with a
/// b-tree source-of-truth `messages` table backed by an FTS5
/// external-content `messages_fts` index. The transcript read path no
/// longer needs runtime table routing or CAST(message_index AS INTEGER).
///
/// Existing message data is intentionally not preserved: clearing
/// `file_fingerprints` causes the indexer to repopulate from JSONL on the
/// next run. JSONL files are the authoritative source.
///
/// Dependent transcript tables (`transcript_items`, `tool_calls`,
/// `reasoning_attachments`, `subagents`) are wiped in the same step so the
/// transcript LEFT JOINs don't render empty rows during the reindex window.
/// `sessions` is preserved to keep user state (pinned_at, etc.).
fn apply_v13_migration(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "BEGIN IMMEDIATE;
         DROP TRIGGER IF EXISTS messages_ai;
         DROP TRIGGER IF EXISTS messages_ad;
         DROP TRIGGER IF EXISTS messages_au;
         DROP TABLE IF EXISTS messages_fts;
         DROP TABLE IF EXISTS messages;",
    )?;

    for table in [
        "transcript_items",
        "tool_calls",
        "reasoning_attachments",
        "subagents",
    ] {
        if table_exists(conn, table)? {
            conn.execute(&format!("DELETE FROM {table}"), [])?;
        }
    }

    conn.execute_batch(
        "CREATE TABLE messages (
             id            INTEGER PRIMARY KEY AUTOINCREMENT,
             session_id    TEXT NOT NULL,
             message_index INTEGER NOT NULL,
             role          TEXT NOT NULL,
             content       TEXT NOT NULL,
             timestamp     INTEGER NOT NULL,
             model         TEXT,
             UNIQUE(session_id, message_index)
         );

         CREATE VIRTUAL TABLE messages_fts USING fts5(
             content,
             content='messages',
             content_rowid='id'
         );

         CREATE TRIGGER messages_ai AFTER INSERT ON messages BEGIN
             INSERT INTO messages_fts(rowid, content) VALUES (new.id, new.content);
         END;
         CREATE TRIGGER messages_ad AFTER DELETE ON messages BEGIN
             INSERT INTO messages_fts(messages_fts, rowid, content)
                 VALUES('delete', old.id, old.content);
         END;
         CREATE TRIGGER messages_au AFTER UPDATE ON messages BEGIN
             INSERT INTO messages_fts(messages_fts, rowid, content)
                 VALUES('delete', old.id, old.content);
             INSERT INTO messages_fts(rowid, content) VALUES (new.id, new.content);
         END;

         DELETE FROM file_fingerprints;
         PRAGMA user_version = 13;
         COMMIT;",
    )?;

    Ok(())
}

/// Migrate from v13 to v14.
///
/// Clears `file_fingerprints` so the next incremental index re-parses every
/// session. This is required for Mistral Vibe subagent support: previously
/// unchanged parent sessions are skipped by the incremental indexer, so without
/// a fingerprint clear they would never emit the subagent rows that link the
/// child sessions now discovered under `<session>/agents/`. Adds an index on
/// `sessions.file_path` to serve prefix-range lookups used when pruning deleted
/// Mistral Vibe subagent subtrees.
fn apply_v14_migration(conn: &Connection) -> Result<()> {
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_sessions_file_path ON sessions(file_path)",
        [],
    )?;
    conn.execute("DELETE FROM file_fingerprints", [])?;
    conn.execute_batch("PRAGMA user_version = 14")?;
    Ok(())
}

/// Migrate from v14 to v15.
///
/// Replace the top-level activity index and add indexes for deterministic
/// session-list reading orders. Filter-specific activity indexes remain intact.
fn apply_v15_migration(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "DROP INDEX IF EXISTS idx_sessions_top_level_last_updated;
         CREATE INDEX IF NOT EXISTS idx_sessions_top_level_last_updated_id
             ON sessions(is_subagent, last_updated DESC, id DESC);
         CREATE INDEX IF NOT EXISTS idx_sessions_top_level_start_time_id
             ON sessions(is_subagent, start_time DESC, id DESC);
         CREATE INDEX IF NOT EXISTS idx_sessions_top_level_message_count_id
             ON sessions(is_subagent, message_count DESC, id DESC);
         PRAGMA user_version = 15;",
    )?;
    Ok(())
}

/// Migrate from v15 to v16.
///
/// Adds a nullable `agent_name` to `subagents`. Claude Code v2.1.216+ spawns
/// subagents as background teammates and no longer emits the `agentId:` token
/// the linkage relied on; the teammate `name` is the only value shared by the
/// parent transcript and the nested child file.
///
/// Clears `file_fingerprints`: teammate sessions already indexed hold
/// `subagents` rows with a null `agent_id`, and adding a column does not
/// repair them — the parents must be re-parsed.
fn apply_v16_migration(conn: &Connection) -> Result<()> {
    if table_exists(conn, "subagents")? {
        if !column_exists(conn, "subagents", "agent_name")? {
            conn.execute("ALTER TABLE subagents ADD COLUMN agent_name TEXT", [])?;
        }

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_subagents_agent_name
             ON subagents(session_id, agent_name)",
            [],
        )?;
    }

    if table_exists(conn, "file_fingerprints")? {
        conn.execute("DELETE FROM file_fingerprints", [])?;
    }

    conn.execute_batch("PRAGMA user_version = 16")?;
    Ok(())
}

/// Migrate from v16 to v17.
///
/// Clears `file_fingerprints` so Claude Code transcripts whose only assistant
/// events are synthetic (spend limit, API error) are re-parsed and pruned.
/// Those sessions are never resumed, so their files never change and an
/// incremental run would otherwise skip them and keep the stale rows forever.
fn apply_v17_migration(conn: &Connection) -> Result<()> {
    if table_exists(conn, "file_fingerprints")? {
        conn.execute("DELETE FROM file_fingerprints", [])?;
    }

    conn.execute_batch("PRAGMA user_version = 17")?;
    Ok(())
}

/// Migrate from v17 to v18.
///
/// Adds a nullable `sessions.agent_path` holding the full Codex task path of a
/// child session, used to link task-name spawns. Clears `file_fingerprints`
/// because already indexed Codex sessions must be re-parsed to populate it
/// (and the matching `subagents.agent_name`).
fn apply_v18_migration(conn: &Connection) -> Result<()> {
    if table_exists(conn, "sessions")? && !column_exists(conn, "sessions", "agent_path")? {
        conn.execute("ALTER TABLE sessions ADD COLUMN agent_path TEXT", [])?;
    }

    if table_exists(conn, "file_fingerprints")? {
        conn.execute("DELETE FROM file_fingerprints", [])?;
    }

    conn.execute_batch("PRAGMA user_version = 18")?;
    Ok(())
}

/// Migrate from v18 to v19.
///
/// Adds typed transcript context (`context_entries`, `transcript_items.context_id`)
/// and the OpenCode source bookkeeping tables. Existing OpenCode owners are
/// tagged with the generation that produced them before V2 existed (`v1` for
/// SQLite owners, `json` for JSON owners) so cached sessions stay in place.
/// Only OpenCode-owned `file_fingerprints` rows (owner files and their `-wal`
/// companions) are removed; with the new fingerprint table starting empty,
/// every OpenCode source is re-read while other AI assistants and
/// user-owned data such as `pinned_at` are untouched.
fn apply_v19_migration(conn: &Connection) -> Result<()> {
    conn.execute_batch("BEGIN IMMEDIATE")?;
    match apply_v19_migration_inner(conn) {
        Ok(()) => {
            conn.execute_batch("COMMIT")?;
            Ok(())
        }
        Err(err) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(err)
        }
    }
}

fn apply_v19_migration_inner(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS context_entries (
             session_id TEXT NOT NULL,
             id TEXT NOT NULL,
             kind TEXT NOT NULL,
             name TEXT,
             text TEXT NOT NULL,
             timestamp INTEGER NOT NULL,
             item_index INTEGER NOT NULL,
             PRIMARY KEY (session_id, id)
         );

         CREATE TABLE IF NOT EXISTS opencode_session_sources (
             session_id TEXT PRIMARY KEY,
             generation TEXT NOT NULL
         );

         CREATE TABLE IF NOT EXISTS opencode_source_fingerprints (
             db_path TEXT PRIMARY KEY,
             db_mtime_ns INTEGER NOT NULL,
             db_size INTEGER NOT NULL,
             wal_mtime_ns INTEGER,
             wal_size INTEGER,
             reader_generation INTEGER NOT NULL
         );",
    )?;

    if table_exists(conn, "transcript_items")?
        && !column_exists(conn, "transcript_items", "context_id")?
    {
        conn.execute(
            "ALTER TABLE transcript_items ADD COLUMN context_id TEXT",
            [],
        )?;
    }

    if table_exists(conn, "sessions")? {
        conn.execute(
            "INSERT OR IGNORE INTO opencode_session_sources (session_id, generation)
             SELECT id, CASE WHEN lower(file_path) LIKE '%.json' THEN 'json' ELSE 'v1' END
             FROM sessions WHERE tool = 'opencode'",
            [],
        )?;

        if table_exists(conn, "file_fingerprints")? {
            conn.execute(
                "DELETE FROM file_fingerprints
                 WHERE file_path IN (SELECT file_path FROM sessions WHERE tool = 'opencode')
                    OR file_path IN (
                        SELECT file_path || '-wal' FROM sessions
                        WHERE tool = 'opencode' AND lower(file_path) NOT LIKE '%.json'
                    )",
                [],
            )?;
        }
    }

    conn.execute_batch("PRAGMA user_version = 19")?;
    Ok(())
}

/// Migrate from v19 to v20.
///
/// Adds `opencode_source_sessions`, written in the same transaction as each
/// `opencode_source_fingerprints` row. `ineligible` records only proven policy
/// exclusions, never inferred from absent owners; `retry_required` marks
/// failures so they retain cached data and retry without reparsing successful
/// siblings. Existing fingerprint rows predate it and carry an older reader
/// generation, so their sources are re-read once and the table fills in then;
/// no data is cleared here.
fn apply_v20_migration(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS opencode_source_sessions (
             db_path TEXT NOT NULL,
             session_id TEXT NOT NULL,
             generation TEXT NOT NULL,
             ineligible INTEGER NOT NULL DEFAULT 0,
             retry_required INTEGER NOT NULL DEFAULT 0,
             PRIMARY KEY (db_path, generation, session_id)
         );
         PRAGMA user_version = 20;",
    )?;
    Ok(())
}

/// Migrate from v21 to v22.
///
/// Clears fingerprints for Kimi bundle files so existing sessions are
/// re-parsed with the refreshed subagent, swarm, and usage handling. Other
/// assistants and sibling path prefixes retain their fingerprints.
fn apply_v22_migration(conn: &Connection) -> Result<()> {
    if table_exists(conn, "sessions")? && table_exists(conn, "file_fingerprints")? {
        conn.execute(
            "DELETE FROM file_fingerprints
             WHERE EXISTS (
                 SELECT 1 FROM sessions s
                 WHERE s.tool = 'kimi_code' AND s.is_subagent = 0
                   AND file_fingerprints.file_path >= s.file_path || '/'
                   AND file_fingerprints.file_path < s.file_path || '0'
             )",
            [],
        )?;
    }

    conn.execute_batch("PRAGMA user_version = 22")?;
    Ok(())
}

fn apply_v23_migration(conn: &Connection) -> Result<()> {
    for (table, column) in [("tool_calls", "model"), ("subagents", "source_model")] {
        if table_exists(conn, table)? && !column_exists(conn, table, column)? {
            conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {column} TEXT"), [])?;
        }
    }
    if table_exists(conn, "file_fingerprints")? {
        conn.execute("DELETE FROM file_fingerprints", [])?;
    }
    conn.execute_batch("PRAGMA user_version = 23")?;
    Ok(())
}

/// Migrate from v23 to v24: Mistral Vibe support was removed.
///
/// Purges every session stored with tool `mistral_vibe` (legacy and Unified
/// roots, forks and subagent children) together with all rows that hang off
/// it: messages (the delete trigger keeps `messages_fts` in sync),
/// transcript items, reasoning attachments, context entries, tool calls,
/// subagent rows, the file fingerprints recorded at or under a Vibe session
/// path, and projects that no longer have any session. Drops the
/// `vibe_unified_signatures` freshness table. Runs in one transaction so a
/// failure leaves the database at v23.
fn apply_v24_migration(conn: &Connection) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    if table_exists(&tx, "sessions")? {
        tx.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS v24_vibe_sessions (
                 id TEXT PRIMARY KEY,
                 file_path TEXT NOT NULL,
                 project_id INTEGER
             );
             DELETE FROM temp.v24_vibe_sessions;",
        )?;
        let project_column = if column_exists(&tx, "sessions", "project_id")? {
            "project_id"
        } else {
            "NULL"
        };
        tx.execute(
            &format!(
                "INSERT INTO temp.v24_vibe_sessions (id, file_path, project_id)
                 SELECT id, file_path, {project_column} FROM sessions
                 WHERE tool = 'mistral_vibe'"
            ),
            [],
        )?;
        for table in [
            "messages",
            "transcript_items",
            "reasoning_attachments",
            "context_entries",
            "tool_calls",
            "subagents",
            "opencode_session_sources",
        ] {
            if table_exists(&tx, table)? {
                tx.execute(
                    &format!(
                        "DELETE FROM {table}
                         WHERE session_id IN (SELECT id FROM temp.v24_vibe_sessions)"
                    ),
                    [],
                )?;
            }
        }
        if table_exists(&tx, "subagents")? {
            tx.execute(
                "UPDATE subagents SET child_session_id = NULL
                 WHERE child_session_id IN (SELECT id FROM temp.v24_vibe_sessions)",
                [],
            )?;
        }
        if table_exists(&tx, "file_fingerprints")? {
            // CROSS JOIN keeps Vibe paths in the outer loop so each descendant
            // lookup uses the file_path index. '0' immediately follows '/'.
            tx.execute(
                "DELETE FROM file_fingerprints
                 WHERE file_path IN (
                     SELECT file_path FROM temp.v24_vibe_sessions
                     UNION ALL
                     SELECT f.file_path FROM temp.v24_vibe_sessions v
                     CROSS JOIN file_fingerprints f
                     WHERE f.file_path >= v.file_path || '/'
                       AND f.file_path < v.file_path || '0'
                 )",
                [],
            )?;
        }
        tx.execute("DELETE FROM sessions WHERE tool = 'mistral_vibe'", [])?;
        if table_exists(&tx, "projects")? {
            tx.execute(
                "DELETE FROM projects
                 WHERE id IN (
                     SELECT project_id FROM temp.v24_vibe_sessions
                     WHERE project_id IS NOT NULL
                 )
                   AND NOT EXISTS (
                     SELECT 1 FROM sessions s WHERE s.project_id = projects.id
                 )",
                [],
            )?;
        }
        tx.execute_batch("DROP TABLE temp.v24_vibe_sessions;")?;
    }
    tx.execute_batch(
        "DROP TABLE IF EXISTS vibe_unified_signatures;
         PRAGMA user_version = 24;",
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn fresh_database_has_model_columns() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        assert!(super::column_exists(&conn, "tool_calls", "model").unwrap());
        assert!(super::column_exists(&conn, "subagents", "source_model").unwrap());
        assert_eq!(
            conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            CURRENT_DB_VERSION
        );
    }

    #[test]
    fn migration_v23_adds_model_columns_and_clears_fingerprints() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        conn.execute_batch("ALTER TABLE tool_calls DROP COLUMN model; ALTER TABLE subagents DROP COLUMN source_model; PRAGMA user_version = 22;
            INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated, pinned_at) VALUES ('keep', 'claude_code', 1, 1, '/claude', 2, 777);
            INSERT INTO tool_calls (id, session_id, tool_name, status) VALUES ('t', 'keep', 'Read', 'completed');
            INSERT INTO subagents (id, session_id, title) VALUES ('a', 'keep', 'agent');
            INSERT INTO file_fingerprints (file_path, size, mtime_ns) VALUES ('/claude', 1, 2), ('/kimi', 1, 2);
            INSERT INTO opencode_source_fingerprints VALUES ('db', 1, 2, 3, 4, 5);
            INSERT INTO opencode_source_sessions VALUES ('db', 's', 'sqlite', 1, 1);").unwrap();
        initialize_database(&conn).unwrap();
        assert_eq!(
            conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            CURRENT_DB_VERSION
        );
        assert!(super::column_exists(&conn, "tool_calls", "model").unwrap());
        assert!(super::column_exists(&conn, "subagents", "source_model").unwrap());
        assert_eq!(
            conn.query_row("SELECT model FROM tool_calls WHERE id='t'", [], |r| r
                .get::<_, Option<String>>(0))
                .unwrap(),
            None
        );
        assert_eq!(
            conn.query_row("SELECT source_model FROM subagents WHERE id='a'", [], |r| r
                .get::<_, Option<String>>(0))
                .unwrap(),
            None
        );
        assert_eq!(
            conn.query_row("SELECT pinned_at FROM sessions WHERE id='keep'", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap(),
            777
        );
        assert_eq!(
            conn.query_row("SELECT count(*) FROM file_fingerprints", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(conn.query_row("SELECT db_mtime_ns || ',' || db_size || ',' || wal_mtime_ns || ',' || wal_size || ',' || reader_generation FROM opencode_source_fingerprints WHERE db_path='db'", [], |r| r.get::<_, String>(0)).unwrap(), "1,2,3,4,5");
        assert_eq!(conn.query_row("SELECT generation || ',' || ineligible || ',' || retry_required FROM opencode_source_sessions WHERE db_path='db' AND session_id='s'", [], |r| r.get::<_, String>(0)).unwrap(), "sqlite,1,1");
        conn.execute("INSERT INTO file_fingerprints VALUES ('new', 1, 2)", [])
            .unwrap();
        initialize_database(&conn).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM file_fingerprints", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn migration_v21_creates_vibe_unified_signatures() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        conn.execute_batch("DROP TABLE IF EXISTS vibe_unified_signatures; PRAGMA user_version=20; INSERT INTO file_fingerprints(file_path, size, mtime_ns) VALUES ('preserved', 1, 2);").unwrap();
        conn.execute_batch("INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated, pinned_at) VALUES ('preserved', 'claude_code', 1, 1, 'legacy/session', 2, 1234); INSERT INTO messages(session_id, message_index, role, content, timestamp) VALUES ('preserved', 0, 'user', 'preserved prompt', 1);").unwrap();
        // Stop at the v23 clear so the preceding migrations' preservation is observable.
        conn.execute_batch("CREATE TRIGGER guard_fingerprint BEFORE DELETE ON file_fingerprints BEGIN SELECT RAISE(ABORT, 'fingerprint clear'); END;").unwrap();
        let error = initialize_database(&conn).unwrap_err();
        assert!(error.to_string().contains("fingerprint clear"));
        assert!(table_exists(&conn, "vibe_unified_signatures"));
        assert_eq!(
            conn.query_row(
                "SELECT count(*) FROM file_fingerprints WHERE file_path = 'preserved'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        conn.execute_batch("DROP TRIGGER guard_fingerprint;")
            .unwrap();
        initialize_database(&conn).unwrap();
        assert_eq!(CURRENT_DB_VERSION, 24);
        assert_eq!(
            conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            CURRENT_DB_VERSION
        );
        // v24 drops the table again once Mistral Vibe support is removed.
        assert!(!table_exists(&conn, "vibe_unified_signatures"));
        assert_eq!(
            conn.query_row(
                "SELECT pinned_at FROM sessions WHERE id='preserved'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1234
        );
        assert_eq!(
            conn.query_row(
                "SELECT content FROM messages WHERE session_id='preserved'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "preserved prompt"
        );
        assert_eq!(
            conn.query_row("SELECT count(*) FROM file_fingerprints", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0 // v23 clears all fingerprints
        );
    }

    #[test]
    fn migration_v24_purges_mistral_vibe_sessions_and_dependents() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        // Rebuild a v23 database that still holds indexed Mistral Vibe data.
        conn.execute_batch(
            "CREATE TABLE vibe_unified_signatures (session_dir TEXT PRIMARY KEY, signature TEXT NOT NULL);
             PRAGMA user_version = 23;
             INSERT INTO projects (id, path, name) VALUES (1, '/p/vibe-only', 'vibe-only'), (2, '/p/shared', 'shared'), (3, '/p/empty', 'empty');
             INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated, project_id, pinned_at, parent_session_id, is_subagent) VALUES
                 ('vibe-root', 'mistral_vibe', 1, 2, '/v/unified/vibe-root', 2, 1, 5, NULL, 0),
                 ('vibe-child', 'mistral_vibe', 1, 1, '/v/unified/child-1', 2, 2, NULL, 'vibe-root', 1),
                 ('vibe-legacy', 'mistral_vibe', 1, 1, '/v/session_20261020_100000_bbbbbbbb', 2, 2, NULL, NULL, 0),
                 ('claude', 'claude_code', 1, 1, '/c/claude.jsonl', 2, 2, 9, NULL, 0),
                 ('kimi', 'kimi_code', 1, 1, '/k/session', 2, NULL, NULL, NULL, 0);
             INSERT INTO messages (session_id, message_index, role, content, timestamp) VALUES
                 ('vibe-root', 0, 'user', 'vibeword root', 1),
                 ('vibe-root', 1, 'assistant', 'vibeword answer', 1),
                 ('vibe-child', 0, 'user', 'vibeword child', 1),
                 ('vibe-legacy', 0, 'user', 'vibeword legacy', 1),
                 ('claude', 0, 'user', 'claudeword', 1),
                 ('kimi', 0, 'user', 'kimiword', 1);
             INSERT INTO transcript_items (session_id, item_index, kind, message_index) VALUES
                 ('vibe-root', 0, 'message', 0), ('vibe-child', 0, 'message', 0), ('claude', 0, 'message', 0);
             INSERT INTO tool_calls (id, session_id, tool_name, status) VALUES
                 ('t1', 'vibe-root', 'agents.spawn', 'completed'), ('t2', 'claude', 'Read', 'completed');
             INSERT INTO subagents (id, session_id, title, child_session_id) VALUES
                 ('a1', 'vibe-root', 'child', 'vibe-child'), ('a2', 'claude', 'helper', NULL);
             INSERT INTO reasoning_attachments (session_id, transcript_item_index, visible_text) VALUES
                 ('vibe-root', 0, 'thinking'), ('claude', 0, 'thinking');
             INSERT INTO context_entries (session_id, id, kind, text, timestamp, item_index) VALUES
                 ('vibe-root', 'c1', 'system', 'ctx', 1, 0), ('claude', 'c2', 'system', 'ctx', 1, 0);
             INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES
                 ('/v/unified/vibe-root', 1, 1),
                 ('/v/unified/vibe-root/subdir/messages.jsonl', 1, 1),
                 ('/v/unified/vibe-root.jsonl', 1, 1),
                 ('/v/session_20261020_100000_bbbbbbbb/messages.jsonl', 1, 1),
                 ('/v/session_20261020_100000_bbbbbbbb0', 1, 1),
                 ('/c/claude.jsonl', 1, 1),
                 ('/k/session/wire.jsonl', 1, 1);
             INSERT INTO vibe_unified_signatures VALUES ('/v/unified/vibe-root', 'sig');",
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        assert_eq!(count(&conn, "PRAGMA user_version"), CURRENT_DB_VERSION);
        assert_eq!(CURRENT_DB_VERSION, 24);
        assert!(!table_exists(&conn, "vibe_unified_signatures"));
        assert_eq!(
            string_rows(&conn, "SELECT id FROM sessions ORDER BY id"),
            ["claude", "kimi"]
        );
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM sessions WHERE tool = 'mistral_vibe'"
            ),
            0
        );
        assert_eq!(
            string_rows(&conn, "SELECT session_id FROM messages ORDER BY session_id"),
            ["claude", "kimi"]
        );
        // The external-content FTS index no longer matches purged content.
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM messages_fts WHERE messages_fts MATCH 'vibeword'"
            ),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM messages_fts WHERE messages_fts MATCH 'claudeword'"
            ),
            1
        );
        for table in [
            "transcript_items",
            "tool_calls",
            "subagents",
            "reasoning_attachments",
            "context_entries",
        ] {
            assert_eq!(
                string_rows(&conn, &format!("SELECT DISTINCT session_id FROM {table}")),
                ["claude"],
                "{table}"
            );
        }
        assert_eq!(
            string_rows(
                &conn,
                "SELECT file_path FROM file_fingerprints ORDER BY file_path"
            ),
            [
                "/c/claude.jsonl",
                "/k/session/wire.jsonl",
                "/v/session_20261020_100000_bbbbbbbb0",
                "/v/unified/vibe-root.jsonl"
            ]
        );
        // Only the project left without any session is dropped.
        assert_eq!(
            string_rows(&conn, "SELECT name FROM projects ORDER BY id"),
            ["shared", "empty"]
        );
        assert_eq!(
            count(&conn, "SELECT pinned_at FROM sessions WHERE id = 'claude'"),
            9
        );

        // Reopening a v24 database is a no-op.
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('/new', 1, 1)",
            [],
        )
        .unwrap();
        initialize_database(&conn).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM file_fingerprints"), 5);
    }

    #[test]
    fn migration_v24_rolls_back_on_failure() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        conn.execute_batch(
            "CREATE TABLE vibe_unified_signatures (session_dir TEXT PRIMARY KEY, signature TEXT NOT NULL);
             PRAGMA user_version = 23;
             INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated) VALUES
                 ('vibe', 'mistral_vibe', 1, 1, '/v/unified/vibe', 2);
             INSERT INTO messages (session_id, message_index, role, content, timestamp) VALUES
                 ('vibe', 0, 'user', 'hello', 1);
             CREATE TRIGGER guard_sessions BEFORE DELETE ON sessions BEGIN SELECT RAISE(ABORT, 'session delete'); END;",
        )
        .unwrap();

        let error = initialize_database(&conn).unwrap_err();
        assert!(error.to_string().contains("session delete"));
        assert_eq!(count(&conn, "PRAGMA user_version"), 23);
        assert_eq!(count(&conn, "SELECT count(*) FROM messages"), 1);
        assert!(table_exists(&conn, "vibe_unified_signatures"));

        conn.execute_batch("DROP TRIGGER guard_sessions;").unwrap();
        initialize_database(&conn).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM sessions"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM messages"), 0);
    }

    #[test]
    fn migration_v22_clears_only_kimi_fingerprints() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated, is_subagent)
             VALUES ('kimi-main', 'kimi_code', 1, 1, '/h/sessions/wd_x/session_a', 2, 0);
             INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES
                 ('/h/sessions/wd_x/session_a/state.json', 1, 1),
                 ('/h/sessions/wd_x/session_a/agents/main/wire.jsonl', 1, 1),
                 ('/h/sessions/wd_x/session_ab/state.json', 1, 1),
                 ('/data/claude/one.jsonl', 1, 1);
             PRAGMA user_version = 21;",
        )
        .unwrap();

        apply_v22_migration(&conn).unwrap();

        let version = conn
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap();
        assert_eq!(version, 22);

        let mut statement = conn
            .prepare("SELECT file_path FROM file_fingerprints ORDER BY file_path")
            .unwrap();
        let remaining = statement
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(
            remaining,
            vec![
                "/data/claude/one.jsonl",
                "/h/sessions/wd_x/session_ab/state.json"
            ]
        );
    }

    fn index_exists(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name = ?1",
            [name],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
            > 0
    }

    fn table_exists(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name = ?1",
            [name],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
            > 0
    }

    fn trigger_exists(conn: &Connection, name: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='trigger' AND name = ?1",
            [name],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
            > 0
    }

    fn table_sql(conn: &Connection, name: &str) -> String {
        conn.query_row(
            "SELECT sql FROM sqlite_master WHERE type='table' AND name = ?1",
            [name],
            |row| row.get::<_, String>(0),
        )
        .unwrap()
    }

    fn index_columns(conn: &Connection, name: &str) -> Vec<String> {
        let mut stmt = conn.prepare(&format!("PRAGMA index_info({name})")).unwrap();
        stmt.query_map([], |row| row.get::<_, String>(2))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    #[test]
    fn fresh_db_initializes_to_latest() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let pinned_column_exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('sessions') WHERE name='pinned_at'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pinned_column_exists, 1);

        let file_fingerprints_table_exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='file_fingerprints'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(file_fingerprints_table_exists, 1);

        let reasoning_table_exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='reasoning_attachments'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(reasoning_table_exists, 1);

        let has_encrypted_content_column: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('reasoning_attachments') WHERE name='has_encrypted_content'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(has_encrypted_content_column, 1);

        let encrypted_content_column: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('reasoning_attachments') WHERE name='encrypted_content'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(encrypted_content_column, 0);

        assert!(table_exists(&conn, "messages"));
        assert!(table_exists(&conn, "messages_fts"));
        assert!(!table_exists(&conn, "message_cache"));
        assert!(trigger_exists(&conn, "messages_ai"));
        assert!(trigger_exists(&conn, "messages_ad"));
        assert!(trigger_exists(&conn, "messages_au"));
    }

    #[test]
    fn migration_creates_session_list_ordering_indexes() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        assert!(!index_exists(&conn, "idx_sessions_top_level_last_updated"));
        for (name, columns) in [
            (
                "idx_sessions_top_level_last_updated_id",
                vec!["is_subagent", "last_updated", "id"],
            ),
            (
                "idx_sessions_top_level_start_time_id",
                vec!["is_subagent", "start_time", "id"],
            ),
            (
                "idx_sessions_top_level_message_count_id",
                vec!["is_subagent", "message_count", "id"],
            ),
        ] {
            assert!(index_exists(&conn, name));
            assert_eq!(index_columns(&conn, name), columns);
        }
        assert!(index_exists(&conn, "idx_sessions_project_last_updated"));
        assert!(index_exists(&conn, "idx_sessions_tool_last_updated"));
        assert!(index_exists(&conn, "idx_sessions_pinned_last_updated"));
    }

    #[test]
    fn v11_to_v13_migration_preserves_sessions_clears_fingerprints() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        conn.execute_batch(
            "DROP INDEX idx_sessions_top_level_last_updated_id;
             DROP INDEX idx_sessions_top_level_start_time_id;
             DROP INDEX idx_sessions_top_level_message_count_id;
             DROP INDEX idx_sessions_project_last_updated;
             DROP INDEX idx_sessions_tool_last_updated;
             DROP INDEX idx_sessions_pinned_last_updated;
             PRAGMA user_version = 11;",
        )
        .unwrap();

        conn.execute(
            "INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated)
             VALUES ('kept', 'opencode', 1, 2, '/tmp/kept.jsonl', 3)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size)
             VALUES ('/tmp/kept.jsonl', 4, 5)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let session_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sessions WHERE id = 'kept'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(session_count, 1);

        let fingerprint_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM file_fingerprints WHERE file_path = '/tmp/kept.jsonl'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(fingerprint_count, 0);
    }

    #[test]
    fn v13_migration_creates_messages_and_fts_index() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        assert!(table_exists(&conn, "messages"));
        assert!(table_exists(&conn, "messages_fts"));
        assert!(!table_exists(&conn, "message_cache"));

        let id_type: String = conn
            .query_row(
                "SELECT type FROM pragma_table_info('messages') WHERE name = 'id'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let id_pk: i64 = conn
            .query_row(
                "SELECT pk FROM pragma_table_info('messages') WHERE name = 'id'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let message_index_type: String = conn
            .query_row(
                "SELECT type FROM pragma_table_info('messages') WHERE name = 'message_index'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let timestamp_type: String = conn
            .query_row(
                "SELECT type FROM pragma_table_info('messages') WHERE name = 'timestamp'",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(id_type.to_uppercase(), "INTEGER");
        assert_eq!(id_pk, 1);
        assert_eq!(message_index_type.to_uppercase(), "INTEGER");
        assert_eq!(timestamp_type.to_uppercase(), "INTEGER");

        let unique_index_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_index_list('messages') WHERE origin = 'u'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(unique_index_count, 1);

        let fts_sql = table_sql(&conn, "messages_fts");
        assert!(fts_sql.contains("USING fts5"));
        assert!(fts_sql.contains("content='messages'"));
        assert!(fts_sql.contains("content_rowid='id'"));

        assert!(trigger_exists(&conn, "messages_ai"));
        assert!(trigger_exists(&conn, "messages_ad"));
        assert!(trigger_exists(&conn, "messages_au"));
    }

    #[test]
    fn v11_to_v13_clears_fingerprints_and_drops_old_messages() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        conn.execute_batch(
            "DROP TRIGGER IF EXISTS messages_ai;
             DROP TRIGGER IF EXISTS messages_ad;
             DROP TRIGGER IF EXISTS messages_au;
             DROP TABLE IF EXISTS messages_fts;
             DROP TABLE IF EXISTS messages;
             DROP TABLE IF EXISTS message_cache;
             CREATE VIRTUAL TABLE messages USING fts5(
                 session_id UNINDEXED,
                 message_index UNINDEXED,
                 role UNINDEXED,
                 content,
                 timestamp UNINDEXED,
                 model UNINDEXED
             );
             PRAGMA user_version = 11;",
        )
        .unwrap();

        conn.execute(
            "INSERT INTO messages
             (session_id, message_index, role, content, timestamp, model)
             VALUES ('s1', '42', 'assistant', 'old body', '1234', 'gpt-fixture')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size)
             VALUES ('/tmp/old.jsonl', 10, 20)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);
        assert!(table_exists(&conn, "messages"));
        assert!(table_exists(&conn, "messages_fts"));
        assert!(!table_exists(&conn, "message_cache"));

        let message_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM messages", [], |row| row.get(0))
            .unwrap();
        let fingerprint_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM file_fingerprints", [], |row| {
                row.get(0)
            })
            .unwrap();

        assert_eq!(message_count, 0);
        assert_eq!(fingerprint_count, 0);
    }

    #[test]
    fn v13_to_v14_migration_clears_fingerprints_and_indexes_file_path() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        conn.execute_batch(
            "DROP INDEX idx_sessions_file_path;
             PRAGMA user_version = 13;",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size)
             VALUES ('/tmp/old.jsonl', 10, 20)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let fingerprint_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM file_fingerprints", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(fingerprint_count, 0);
        assert!(index_exists(&conn, "idx_sessions_file_path"));
        assert_eq!(
            index_columns(&conn, "idx_sessions_file_path"),
            vec!["file_path"]
        );
    }

    #[test]
    fn messages_fts_stays_in_sync_via_triggers() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        conn.execute(
            "INSERT INTO messages (session_id, message_index, role, content, timestamp, model)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                "s1",
                0_i64,
                "user",
                "old searchable token",
                100_i64,
                Option::<String>::None
            ],
        )
        .unwrap();

        let old_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages_fts WHERE messages_fts MATCH 'old'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(old_count, 1);

        conn.execute(
            "UPDATE messages SET content = 'new searchable token' WHERE session_id = 's1' AND message_index = 0",
            [],
        )
        .unwrap();

        let old_count_after_update: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages_fts WHERE messages_fts MATCH 'old'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let new_count_after_update: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages_fts WHERE messages_fts MATCH 'new'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(old_count_after_update, 0);
        assert_eq!(new_count_after_update, 1);

        conn.execute("DELETE FROM messages WHERE session_id = 's1'", [])
            .unwrap();

        let new_count_after_delete: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages_fts WHERE messages_fts MATCH 'new'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(new_count_after_delete, 0);
    }

    #[test]
    fn v8_to_v9_migration_creates_reasoning_attachments_and_clears_fingerprints() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        conn.execute_batch("PRAGMA user_version = 8").unwrap();

        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('fixture.jsonl', 1, 1)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let reasoning_table_exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='reasoning_attachments'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(reasoning_table_exists, 1);

        let fingerprint_count: i64 = conn
            .query_row("SELECT count(*) FROM file_fingerprints", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fingerprint_count, 0);
    }

    #[test]
    fn v1_to_v2_migration_recreates_messages_with_model() {
        let conn = Connection::open_in_memory().unwrap();

        // Manually create a v1 schema
        conn.execute_batch(
            "
            CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                tool TEXT NOT NULL,
                project_path TEXT,
                start_time INTEGER NOT NULL,
                message_count INTEGER NOT NULL,
                file_path TEXT NOT NULL,
                last_updated INTEGER NOT NULL,
                first_prompt TEXT,
                parent_session_id TEXT,
                is_subagent INTEGER NOT NULL DEFAULT 0
            );
            CREATE VIRTUAL TABLE messages USING fts5(
                session_id UNINDEXED,
                message_index UNINDEXED,
                role UNINDEXED,
                content,
                timestamp UNINDEXED
            );
            CREATE TABLE IF NOT EXISTS transcript_items (
                session_id TEXT NOT NULL,
                item_index INTEGER NOT NULL,
                kind TEXT NOT NULL,
                message_index INTEGER,
                tool_call_id TEXT,
                subagent_id TEXT,
                PRIMARY KEY (session_id, item_index)
            );
            CREATE TABLE IF NOT EXISTS tool_calls (
                id TEXT NOT NULL,
                session_id TEXT NOT NULL,
                subagent_id TEXT,
                tool_name TEXT NOT NULL,
                status TEXT NOT NULL,
                title TEXT,
                summary TEXT,
                input_json TEXT,
                output_text TEXT,
                error_text TEXT,
                started_at INTEGER,
                ended_at INTEGER,
                duration_ms INTEGER,
                parser_call_id TEXT,
                PRIMARY KEY (session_id, id)
            );
            CREATE TABLE IF NOT EXISTS subagents (
                id TEXT NOT NULL,
                session_id TEXT NOT NULL,
                title TEXT NOT NULL,
                prompt TEXT,
                result_summary TEXT,
                child_session_id TEXT,
                parser_ref TEXT,
                PRIMARY KEY (session_id, id)
            );
            PRAGMA user_version = 1;
        ",
        )
        .unwrap();

        // Insert a message in v1 schema
        conn.execute(
            "INSERT INTO messages (session_id, message_index, role, content, timestamp) VALUES (?1,?2,?3,?4,?5)",
            rusqlite::params!["s1", 0, "user", "hello", 100],
        )
        .unwrap();

        // Run migration
        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        // Old messages are gone (by design — will be re-indexed)
        let count: i64 = conn
            .query_row("SELECT count(*) FROM messages", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);

        // New schema accepts model column
        conn.execute(
            "INSERT INTO messages (session_id, message_index, role, content, timestamp, model) VALUES (?1,?2,?3,?4,?5,?6)",
            rusqlite::params!["s1", 0, "assistant", "hi", 200, "claude-opus-4-6"],
        )
        .unwrap();

        let model: Option<String> = conn
            .query_row(
                "SELECT model FROM messages WHERE session_id = 's1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(model.as_deref(), Some("claude-opus-4-6"));
    }

    #[test]
    fn v2_to_v3_migration_adds_token_columns() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA user_version = 2").unwrap();
        conn.execute(
            "CREATE TABLE sessions (
                id TEXT PRIMARY KEY, tool TEXT NOT NULL, project_path TEXT,
                start_time INTEGER NOT NULL, message_count INTEGER NOT NULL,
                file_path TEXT NOT NULL, last_updated INTEGER NOT NULL,
                first_prompt TEXT, parent_session_id TEXT,
                is_subagent INTEGER NOT NULL DEFAULT 0
            )",
            [],
        )
        .unwrap();
        conn.execute_batch(
            "CREATE VIRTUAL TABLE messages USING fts5(
                session_id UNINDEXED, message_index UNINDEXED, role UNINDEXED,
                content, timestamp UNINDEXED, model UNINDEXED
            )",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated)
             VALUES ('s1', 'claude_code', 100, 5, '/tmp/s.jsonl', 200)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        conn.execute(
            "UPDATE sessions SET input_tokens = 1000, output_tokens = 500 WHERE id = 's1'",
            [],
        )
        .unwrap();
        let (input, output): (Option<i64>, Option<i64>) = conn
            .query_row(
                "SELECT input_tokens, output_tokens FROM sessions WHERE id = 's1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(input, Some(1000));
        assert_eq!(output, Some(500));
    }

    #[test]
    fn v4_migration_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        initialize_database(&conn).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);
    }

    #[test]
    fn v3_to_v4_migration_creates_file_fingerprints_table() {
        let conn = Connection::open_in_memory().unwrap();

        conn.execute_batch(
            "
            CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                tool TEXT NOT NULL,
                project_path TEXT,
                start_time INTEGER NOT NULL,
                message_count INTEGER NOT NULL,
                file_path TEXT NOT NULL,
                last_updated INTEGER NOT NULL,
                first_prompt TEXT,
                parent_session_id TEXT,
                is_subagent INTEGER NOT NULL DEFAULT 0,
                input_tokens INTEGER,
                output_tokens INTEGER,
                cache_read_tokens INTEGER,
                cache_write_tokens INTEGER,
                reasoning_tokens INTEGER
            );
            PRAGMA user_version = 3;
            ",
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let table_exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='file_fingerprints'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(table_exists, 1);
    }

    #[test]
    fn v4_to_v5_migration_clears_file_fingerprints() {
        let conn = Connection::open_in_memory().unwrap();

        // Set up a v4 database with a fingerprint row.
        initialize_database(&conn).unwrap();
        conn.execute_batch("PRAGMA user_version = 4").unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('a.jsonl', 1, 100)",
            [],
        )
        .unwrap();
        let count: i64 = conn
            .query_row("SELECT count(*) FROM file_fingerprints", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        // Re-run migrations — v5 should clear the table.
        initialize_database(&conn).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);
        let count: i64 = conn
            .query_row("SELECT count(*) FROM file_fingerprints", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn v5_to_v6_migration_uses_authentic_fixture_and_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();

        // Build an authentic v5 schema fixture.
        conn.execute_batch(
            "
            CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                tool TEXT NOT NULL,
                project_path TEXT,
                start_time INTEGER NOT NULL,
                message_count INTEGER NOT NULL,
                file_path TEXT NOT NULL,
                last_updated INTEGER NOT NULL,
                first_prompt TEXT,
                parent_session_id TEXT,
                is_subagent INTEGER NOT NULL DEFAULT 0,
                input_tokens INTEGER,
                output_tokens INTEGER,
                cache_read_tokens INTEGER,
                cache_write_tokens INTEGER,
                reasoning_tokens INTEGER
            );
            CREATE VIRTUAL TABLE messages USING fts5(
                session_id UNINDEXED,
                message_index UNINDEXED,
                role UNINDEXED,
                content,
                timestamp UNINDEXED,
                model UNINDEXED
            );
            CREATE TABLE transcript_items (
                session_id TEXT NOT NULL,
                item_index INTEGER NOT NULL,
                kind TEXT NOT NULL,
                message_index INTEGER,
                tool_call_id TEXT,
                subagent_id TEXT,
                PRIMARY KEY (session_id, item_index)
            );
            CREATE TABLE tool_calls (
                id TEXT NOT NULL,
                session_id TEXT NOT NULL,
                subagent_id TEXT,
                tool_name TEXT NOT NULL,
                status TEXT NOT NULL,
                title TEXT,
                summary TEXT,
                input_json TEXT,
                output_text TEXT,
                error_text TEXT,
                started_at INTEGER,
                ended_at INTEGER,
                duration_ms INTEGER,
                parser_call_id TEXT,
                PRIMARY KEY (session_id, id)
            );
            CREATE TABLE subagents (
                id TEXT NOT NULL,
                session_id TEXT NOT NULL,
                title TEXT NOT NULL,
                prompt TEXT,
                result_summary TEXT,
                child_session_id TEXT,
                parser_ref TEXT,
                PRIMARY KEY (session_id, id)
            );
            CREATE TABLE file_fingerprints (
                file_path TEXT PRIMARY KEY,
                mtime_ns INTEGER NOT NULL,
                size INTEGER NOT NULL
            );
            PRAGMA user_version = 5;
            ",
        )
        .unwrap();

        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('x.jsonl', 1, 1)",
            [],
        )
        .unwrap();

        let projects_exists_before: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='projects'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(projects_exists_before, 0);

        let project_id_columns_before: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('sessions') WHERE name = 'project_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(project_id_columns_before, 0);

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let projects_exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='projects'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(projects_exists, 1);

        let sessions_columns: Vec<String> = {
            let mut stmt = conn.prepare("PRAGMA table_info(sessions)").unwrap();
            stmt.query_map([], |row| row.get(1))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert!(sessions_columns.iter().any(|name| name == "project_id"));

        let project_id_columns_after: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('sessions') WHERE name = 'project_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(project_id_columns_after, 1);

        let fingerprint_count: i64 = conn
            .query_row("SELECT count(*) FROM file_fingerprints", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fingerprint_count, 0);

        // Re-running initialize_database should keep schema stable at the latest version.
        initialize_database(&conn).unwrap();

        let version_after_second_run: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version_after_second_run, CURRENT_DB_VERSION);

        let pinned_column_count: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('sessions') WHERE name='pinned_at'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pinned_column_count, 1);

        let projects_exists_after_second_run: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='projects'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(projects_exists_after_second_run, 1);

        let project_id_columns_after_second_run: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('sessions') WHERE name = 'project_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(project_id_columns_after_second_run, 1);

        let fingerprint_count_after_second_run: i64 = conn
            .query_row("SELECT count(*) FROM file_fingerprints", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fingerprint_count_after_second_run, 0);
    }

    #[test]
    fn message_insert_roundtrip_preserves_null_model() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        conn.execute(
            "INSERT INTO messages (session_id, message_index, role, content, timestamp, model) VALUES (?1,?2,?3,?4,?5,?6)",
            rusqlite::params!["s1", 0, "user", "hello", 100, Option::<String>::None],
        )
        .unwrap();

        let model: Option<String> = conn
            .query_row(
                "SELECT model FROM messages WHERE session_id = 's1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(model.is_none());
    }

    #[test]
    fn v7_migration_adds_activity_and_ending_columns() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        conn.execute(
            "INSERT INTO sessions (id, tool, start_time, message_count, file_path, last_updated,
             is_subagent, edit_count, read_count, command_count, ending_status)
             VALUES ('test', 'claude_code', 0, 0, '/tmp/f', 0, 0, 5, 3, 2, 'clean')",
            [],
        )
        .unwrap();

        let (edit, read, cmd, ending): (i64, i64, i64, String) = conn
            .query_row(
                "SELECT edit_count, read_count, command_count, ending_status FROM sessions WHERE id = 'test'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();

        assert_eq!(edit, 5);
        assert_eq!(read, 3);
        assert_eq!(cmd, 2);
        assert_eq!(ending, "clean");
    }

    #[test]
    fn v9_migration_is_idempotent_and_clears_file_fingerprints() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        conn.execute_batch("PRAGMA user_version = 7").unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('fixture.jsonl', 1, 1)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();
        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let fingerprint_count: i64 = conn
            .query_row("SELECT count(*) FROM file_fingerprints", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(fingerprint_count, 0);
    }

    #[test]
    fn v9_to_v10_migration_clears_file_fingerprints() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        conn.execute_batch("PRAGMA user_version = 9").unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('fixture.jsonl', 1, 1)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let fingerprint_count: i64 = conn
            .query_row("SELECT count(*) FROM file_fingerprints", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(fingerprint_count, 0);
    }

    #[test]
    fn v10_to_v11_migration_adds_subagent_agent_id_column() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        conn.execute_batch("PRAGMA user_version = 10").unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('fixture.jsonl', 1, 1)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let agent_id_column_count: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('subagents') WHERE name='agent_id'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(agent_id_column_count, 1);

        let agent_index_count: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='index' AND name='idx_subagents_agent'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(agent_index_count, 1);

        let fingerprint_count: i64 = conn
            .query_row("SELECT count(*) FROM file_fingerprints", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(fingerprint_count, 0);
    }

    #[test]
    fn v14_to_v15_replaces_top_level_sort_indexes() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        conn.execute_batch(
            "DROP INDEX idx_sessions_top_level_last_updated_id;
             DROP INDEX idx_sessions_top_level_start_time_id;
             DROP INDEX idx_sessions_top_level_message_count_id;
             CREATE INDEX idx_sessions_top_level_last_updated
                 ON sessions(is_subagent, last_updated DESC);
             PRAGMA user_version = 14;",
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);
        assert!(!index_exists(&conn, "idx_sessions_top_level_last_updated"));
        assert!(index_exists(
            &conn,
            "idx_sessions_top_level_last_updated_id"
        ));
        assert!(index_exists(&conn, "idx_sessions_top_level_start_time_id"));
        assert!(index_exists(
            &conn,
            "idx_sessions_top_level_message_count_id"
        ));
    }

    #[test]
    fn v15_to_v16_adds_subagent_agent_name_and_clears_fingerprints() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        conn.execute_batch("PRAGMA user_version = 15").unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('fixture.jsonl', 1, 1)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let agent_name_column_count: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('subagents') WHERE name='agent_name'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(agent_name_column_count, 1);

        assert!(index_exists(&conn, "idx_subagents_agent_name"));

        let fingerprint_count: i64 = conn
            .query_row("SELECT count(*) FROM file_fingerprints", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(fingerprint_count, 0);
    }

    #[test]
    fn v16_to_v17_clears_fingerprints() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        conn.execute_batch("PRAGMA user_version = 16").unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('fixture.jsonl', 1, 1)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);

        let fingerprint_count: i64 = conn
            .query_row("SELECT count(*) FROM file_fingerprints", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(fingerprint_count, 0);
    }

    #[test]
    fn unfiltered_named_orders_do_not_build_temporary_sort_tables() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();

        for order_by in [
            "last_updated DESC, id DESC",
            "start_time ASC, id ASC",
            "start_time DESC, id DESC",
            "message_count DESC, id DESC",
        ] {
            let sql = format!(
                "EXPLAIN QUERY PLAN SELECT id FROM sessions
                 WHERE is_subagent = 0 ORDER BY {order_by}"
            );
            let mut stmt = conn.prepare(&sql).unwrap();
            let details = stmt
                .query_map([], |row| row.get::<_, String>(3))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert!(
                details
                    .iter()
                    .all(|detail| !detail.contains("USE TEMP B-TREE FOR ORDER BY")),
                "{order_by} used a temporary sort: {details:?}"
            );
        }
    }

    fn migrate_to_v17(conn: &Connection) {
        apply_v1_migration(conn).unwrap();
        apply_v2_migration(conn).unwrap();
        apply_v3_migration(conn).unwrap();
        apply_v4_migration(conn).unwrap();
        apply_v5_migration(conn).unwrap();
        apply_v6_migration(conn).unwrap();
        apply_v7_migration(conn).unwrap();
        apply_v8_migration(conn).unwrap();
        apply_v9_migration(conn).unwrap();
        apply_v10_migration(conn).unwrap();
        apply_v11_migration(conn).unwrap();
        apply_v12_migration(conn).unwrap();
        apply_v13_migration(conn).unwrap();
        apply_v14_migration(conn).unwrap();
        apply_v15_migration(conn).unwrap();
        apply_v16_migration(conn).unwrap();
        apply_v17_migration(conn).unwrap();
    }

    fn seed_v17_rows(conn: &Connection) {
        conn.execute(
            "INSERT INTO sessions
                 (id, tool, start_time, message_count, file_path, last_updated, pinned_at)
             VALUES ('s1', 'codex', 1, 1, '/tmp/s1.jsonl', 1, 42)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO messages (session_id, message_index, role, content, timestamp)
             VALUES ('s1', 0, 'user', 'hello', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('fixture.jsonl', 1, 1)",
            [],
        )
        .unwrap();
    }

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    #[test]
    fn fresh_db_has_nullable_agent_path_column() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        assert!(column_exists(&conn, "sessions", "agent_path").unwrap());
        let notnull = count(
            &conn,
            "SELECT \"notnull\" FROM pragma_table_info('sessions') WHERE name = 'agent_path'",
        );
        assert_eq!(notnull, 0);
    }

    #[test]
    fn v17_to_v18_adds_agent_path_and_clears_fingerprints() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to_v17(&conn);
        // The fresh schema already carries the column; an authentic v17
        // database does not.
        conn.execute("ALTER TABLE sessions DROP COLUMN agent_path", [])
            .unwrap();
        assert!(!column_exists(&conn, "sessions", "agent_path").unwrap());
        seed_v17_rows(&conn);

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);
        assert!(column_exists(&conn, "sessions", "agent_path").unwrap());
        assert_eq!(count(&conn, "SELECT count(*) FROM file_fingerprints"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM sessions"), 1);
        assert_eq!(count(&conn, "SELECT count(*) FROM messages"), 1);
        assert_eq!(
            count(&conn, "SELECT pinned_at FROM sessions WHERE id = 's1'"),
            42
        );
    }

    #[test]
    fn v18_migration_tolerates_existing_column() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to_v17(&conn);
        assert!(column_exists(&conn, "sessions", "agent_path").unwrap());
        seed_v17_rows(&conn);
        conn.execute(
            "UPDATE sessions SET agent_path = '/root/analyze' WHERE id = 's1'",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_DB_VERSION);
        let path: String = conn
            .query_row("SELECT agent_path FROM sessions WHERE id = 's1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(path, "/root/analyze");
        assert_eq!(count(&conn, "SELECT count(*) FROM file_fingerprints"), 0);
    }

    #[test]
    fn v18_initialization_preserves_fingerprints_on_second_open() {
        let conn = Connection::open_in_memory().unwrap();
        initialize_database(&conn).unwrap();
        conn.execute(
            "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES ('fixture.jsonl', 1, 1)",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        assert_eq!(count(&conn, "SELECT count(*) FROM file_fingerprints"), 1);
    }

    fn migrate_to_v18(conn: &Connection) {
        migrate_to_v17(conn);
        apply_v18_migration(conn).unwrap();
    }

    fn seed_v18_cache(conn: &Connection) {
        for (id, tool, file_path, pinned_at) in [
            ("oc_sqlite", "opencode", "/data/opencode.db", 42),
            (
                "oc_json",
                "opencode",
                "/data/storage/session/proj/oc_json.json",
                77,
            ),
            ("cl_one", "claude_code", "/data/claude/cl_one.jsonl", 99),
        ] {
            conn.execute(
                "INSERT INTO sessions
                     (id, tool, start_time, message_count, file_path, last_updated, pinned_at)
                 VALUES (?1, ?2, 1, 1, ?3, 1, ?4)",
                rusqlite::params![id, tool, file_path, pinned_at],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO messages (session_id, message_index, role, content, timestamp)
                 VALUES (?1, 0, 'user', 'hello', 1)",
                [id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO transcript_items (session_id, item_index, kind, message_index)
                 VALUES (?1, 0, 'message', 0)",
                [id],
            )
            .unwrap();
        }
        for (path, mtime) in [
            ("/data/opencode.db", 1),
            ("/data/opencode.db-wal", 2),
            ("/data/storage/session/proj/oc_json.json", 3),
            ("/data/claude/cl_one.jsonl", 4),
            ("/data/unrelated.jsonl", 5),
        ] {
            conn.execute(
                "INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES (?1, ?2, 10)",
                rusqlite::params![path, mtime],
            )
            .unwrap();
        }
    }

    fn string_rows(conn: &Connection, sql: &str) -> Vec<String> {
        let mut stmt = conn.prepare(sql).unwrap();
        stmt.query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn context_v19_migration_preserves_pins() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to_v18(&conn);
        seed_v18_cache(&conn);
        assert!(!table_exists(&conn, "context_entries"));
        assert!(!column_exists(&conn, "transcript_items", "context_id").unwrap());

        apply_v19_migration(&conn).unwrap();

        assert_eq!(count(&conn, "PRAGMA user_version"), 19);
        assert!(column_exists(&conn, "transcript_items", "context_id").unwrap());
        for table in [
            "context_entries",
            "opencode_session_sources",
            "opencode_source_fingerprints",
        ] {
            assert!(table_exists(&conn, table), "{table} missing");
        }
        assert_eq!(
            string_rows(
                &conn,
                "SELECT name FROM pragma_table_info('context_entries') ORDER BY cid"
            ),
            [
                "session_id",
                "id",
                "kind",
                "name",
                "text",
                "timestamp",
                "item_index"
            ]
        );
        assert_eq!(
            string_rows(
                &conn,
                "SELECT name FROM pragma_table_info('context_entries') WHERE pk > 0 ORDER BY pk"
            ),
            ["session_id", "id"]
        );
        assert_eq!(
            string_rows(
                &conn,
                "SELECT name FROM pragma_table_info('opencode_source_fingerprints') \
                 WHERE \"notnull\" = 0 AND pk = 0 ORDER BY cid"
            ),
            ["wal_mtime_ns", "wal_size"]
        );

        // User-owned pins and every cached session survive.
        assert_eq!(count(&conn, "SELECT count(*) FROM sessions"), 3);
        assert_eq!(count(&conn, "SELECT count(*) FROM messages"), 3);
        assert_eq!(count(&conn, "SELECT count(*) FROM transcript_items"), 3);
        assert_eq!(
            string_rows(
                &conn,
                "SELECT id || '=' || pinned_at FROM sessions ORDER BY id"
            ),
            ["cl_one=99", "oc_json=77", "oc_sqlite=42"]
        );
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM transcript_items WHERE context_id IS NOT NULL"
            ),
            0
        );

        // Owner generations follow the pre-V2 cache contract.
        assert_eq!(
            string_rows(
                &conn,
                "SELECT session_id || '=' || generation FROM opencode_session_sources \
                 ORDER BY session_id"
            ),
            ["oc_json=json", "oc_sqlite=v1"]
        );

        // Only OpenCode-owned fingerprints (and their WAL) are dropped; the
        // empty new fingerprint table forces every source to be re-read.
        assert_eq!(
            string_rows(
                &conn,
                "SELECT file_path || '@' || mtime_ns FROM file_fingerprints ORDER BY file_path"
            ),
            ["/data/claude/cl_one.jsonl@4", "/data/unrelated.jsonl@5"]
        );
        assert_eq!(
            count(&conn, "SELECT count(*) FROM opencode_source_fingerprints"),
            0
        );
    }

    #[test]
    fn reopening_current_database_preserves_reseeded_caches() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to_v18(&conn);
        seed_v18_cache(&conn);
        initialize_database(&conn).unwrap();
        assert_eq!(count(&conn, "PRAGMA user_version"), CURRENT_DB_VERSION);

        // Restore entries after all migrations, including v23's invalidation.
        conn.execute_batch("INSERT INTO file_fingerprints (file_path, mtime_ns, size) VALUES
            ('/data/opencode.db', 1, 10), ('/data/claude/cl_one.jsonl', 4, 10), ('/data/unrelated.jsonl', 5, 10);").unwrap();
        conn.execute(
            "INSERT INTO opencode_source_fingerprints
             (db_path, db_mtime_ns, db_size, wal_mtime_ns, wal_size, reader_generation)
             VALUES ('/data/opencode.db', 1, 2, NULL, NULL, 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE opencode_session_sources SET generation = 'v2' WHERE session_id = 'oc_sqlite'",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO opencode_source_sessions (db_path, session_id, generation, ineligible, retry_required) VALUES ('/data/opencode.db', 'oc_sqlite', 'v2', 1, 1)", []).unwrap();

        initialize_database(&conn).unwrap();
        assert_eq!(count(&conn, "PRAGMA user_version"), CURRENT_DB_VERSION);
        assert_eq!(
            count(&conn, "SELECT count(*) FROM opencode_source_fingerprints"),
            1
        );
        assert_eq!(
            string_rows(
                &conn,
                "SELECT generation FROM opencode_session_sources WHERE session_id = 'oc_sqlite'"
            ),
            ["v2"]
        );
        assert_eq!(
            string_rows(
                &conn,
                "SELECT file_path || '@' || mtime_ns FROM file_fingerprints ORDER BY file_path"
            ),
            [
                "/data/claude/cl_one.jsonl@4",
                "/data/opencode.db@1",
                "/data/unrelated.jsonl@5"
            ]
        );
        assert_eq!(
            string_rows(
                &conn,
                "SELECT generation || ':' || ineligible || ':' || retry_required FROM opencode_source_sessions WHERE session_id = 'oc_sqlite'"
            ),
            ["v2:1:1"]
        );
        assert_eq!(count(&conn, "SELECT count(*) FROM sessions"), 3);
        assert_eq!(count(&conn, "SELECT count(*) FROM messages"), 3);
        assert_eq!(
            string_rows(
                &conn,
                "SELECT id || '=' || pinned_at FROM sessions ORDER BY id"
            ),
            ["cl_one=99", "oc_json=77", "oc_sqlite=42"]
        );
    }

    #[test]
    fn context_v19_migration_tolerates_existing_column() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to_v18(&conn);
        conn.execute(
            "ALTER TABLE transcript_items ADD COLUMN context_id TEXT",
            [],
        )
        .unwrap();

        initialize_database(&conn).unwrap();

        assert_eq!(count(&conn, "PRAGMA user_version"), CURRENT_DB_VERSION);
        assert!(column_exists(&conn, "transcript_items", "context_id").unwrap());
    }

    #[test]
    fn opencode_source_sessions_v20_migration_keeps_v19_cache() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to_v18(&conn);
        seed_v18_cache(&conn);
        apply_v19_migration(&conn).unwrap();
        conn.execute(
            "INSERT INTO opencode_source_fingerprints
             (db_path, db_mtime_ns, db_size, wal_mtime_ns, wal_size, reader_generation)
             VALUES ('/data/opencode.db', 1, 2, 3, 4, 3)",
            [],
        )
        .unwrap();
        assert!(!table_exists(&conn, "opencode_source_sessions"));
        let sessions = string_rows(
            &conn,
            "SELECT id || ':' || tool || ':' || pinned_at FROM sessions ORDER BY id",
        );
        let messages = string_rows(
            &conn,
            "SELECT session_id || ':' || content FROM messages ORDER BY session_id",
        );
        let fingerprints = string_rows(
            &conn,
            "SELECT file_path FROM file_fingerprints ORDER BY file_path",
        );

        apply_v20_migration(&conn).unwrap();

        assert_eq!(count(&conn, "PRAGMA user_version"), 20);
        assert_eq!(
            string_rows(
                &conn,
                "SELECT name FROM pragma_table_info('opencode_source_sessions') \
                 WHERE pk > 0 ORDER BY pk"
            ),
            ["db_path", "generation", "session_id"]
        );
        // Inventory rows default to neither proven ineligible nor retrying.
        conn.execute(
            "INSERT INTO opencode_source_sessions (db_path, session_id, generation)
             VALUES ('/data/opencode.db', 'oc_sqlite', 'v1')",
            [],
        )
        .unwrap();
        assert_eq!(
            string_rows(
                &conn,
                "SELECT ineligible || ':' || retry_required FROM opencode_source_sessions"
            ),
            ["0:0"]
        );
        // Existing fingerprints stay; their stale reader generation forces the
        // one re-read that fills the new table.
        assert_eq!(
            string_rows(
                &conn,
                "SELECT db_mtime_ns || ':' || db_size || ':' || wal_mtime_ns || ':' || wal_size || ':' || reader_generation FROM opencode_source_fingerprints"
            ),
            ["1:2:3:4:3"]
        );
        assert_eq!(
            string_rows(
                &conn,
                "SELECT id || ':' || tool || ':' || pinned_at FROM sessions ORDER BY id"
            ),
            sessions
        );
        assert_eq!(
            string_rows(
                &conn,
                "SELECT session_id || ':' || content FROM messages ORDER BY session_id"
            ),
            messages
        );
        assert_eq!(
            string_rows(
                &conn,
                "SELECT file_path FROM file_fingerprints ORDER BY file_path"
            ),
            fingerprints
        );
    }
}
