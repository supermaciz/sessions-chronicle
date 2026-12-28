# OpenCode — Session Format Reference

Format reference for OpenCode session files.
See [SESSION_FORMAT_ANALYSIS.md](../SESSION_FORMAT_ANALYSIS.md) for cross-assistant comparison tables.

> **⚠️ Breaking change (OpenCode v2, confirmed 2026-10-14):** OpenCode's primary
> session storage moved from the V1 `session` / `message` / `part` tables to
> `session_v2` / `session_message`. In early V2, assistant parts are embedded
> in `content`; newer V2 stores them in `session_part` by default. In either
> case, a tool part identifies its tool with `name` (not `tool`). V1 tables are retained on
> migrated databases as a legacy read model but are no longer written.
> Earlier breaking change (≥ 2026-02-14): the JSON file tree was replaced by
> SQLite.

---

## Storage

| Format | Path |
|--------|------|
| **Current (OpenCode V2)** | `~/.local/share/opencode/opencode.db` (`latest`, `dev`, `beta`, `next`, and `prod` channels, SQLite WAL mode); `~/.local/share/opencode/opencode-<channel>.db` for other channels. Primary tables: `session_v2`, `session_message`, `session_part`. |
| **SQLite V1 (≥ 2026-02-14, legacy read model under v2)** | Same database files. Tables: `session`, `message`, `part`. Last written by OpenCode v1; retained after the v2 migration. |
| **Legacy (pre-migration)** | `~/.local/share/opencode/storage/` (JSON files, retained post-migration) |

**Legacy JSON file naming:** `ses_*.json` — e.g. `ses_66a71b6f4ffeq796jvvOpJQ04m.json`

---

## Current Format — SQLite V2 (`session_v2` / `session_message`)

Confirmed on 2026-10-14 from upstream `dev`
(`packages/core/src/session/sql.ts`, `packages/schema/src/session-message.ts`,
`packages/schema/src/session.ts`) and from a local OpenCode v2.0.29 database.

> **Format watch 2026-10-26 (v2.1.0 → v2.1.4, `dev` `ed74ec82`):** v2.1.0
> (`acdcdb8d`, [#57260](https://github.com/anomalyco/opencode/pull/57260))
> renamed provider replay data inside `session_message.data` to `native` and
> trimmed compaction rows (see *Message types* and *Assistant `content[]`*
> below). After v2.1.4, `dev` dropped the `session_pending` table
> (`20261025154125_drop_session_pending`,
> [#59020](https://github.com/anomalyco/opencode/pull/59020)) and added the
> opt-in `blob` / `blob_ref` media tables (`20261025123711_blob`,
> [#58741](https://github.com/anomalyco/opencode/pull/58741)). None of these
> touch `session_v2` / `session_message` columns or a field the V2 reader reads.
> Rows written before v2.1 keep the old shape (upgraded on read upstream by
> `packages/schema/src/session-legacy.ts`).
>
> **Format watch 2026-11-02 (`dev` `67139d682`, still no tag past v2.1.4):**
> `dev` adds `session_part` ([#58915](https://github.com/anomalyco/opencode/pull/58915),
> migration `20261029002625_session_part`) — assistant parts can live in a
> side table and be reconstituted into `data.content` on read; inserts still
> write content inline, and `content: []` is only written when part rows
> already exist. Additive `session_v2.time_busy`
> ([#59910](https://github.com/anomalyco/opencode/pull/59910)), plus
> `schedule` / `job` tables for experimental scheduling and background jobs.
> The V2 reader still selects explicit `session_v2` / `session_message`
> columns and only projects inline `content`, so it is **not broken** yet;
> watch for a future backfill that empties inline content.
>
> **Format watch 2026-11-09 (`dev` `12a661ea4`, tags v2.2.0 → v2.2.6):** the v2
> line is tagged again ([v2.2.0](https://github.com/anomalyco/opencode/releases/tag/v2.2.0), 2026-10-27, through
> [v2.2.6](https://github.com/anomalyco/opencode/releases/tag/v2.2.6), `dc2ffcf8`, 2026-11-06; npm
> `opencode-ai` latest is still the v1 line, 1.19.5). No new migration and no
> change to `session-message.ts` or `session/sql.ts` since `67139d682`.
> [`6000b7c51`](https://github.com/anomalyco/opencode/commit/6000b7c51) (in v2.2.6) adds the opt-in
> `experimental.part_rows` config flag (default `false`): when on, each
> assistant part is written as its own `session_part` row instead of rewriting
> `session_message.data.content`, and upstream reads the message back as
> `parts + inline content`. The V2 reader only projects inline `content`, so
> sessions written with `part_rows` on would show empty or partial assistant
> messages (likely, not reproduced). [`66b25c2bf`](https://github.com/anomalyco/opencode/commit/66b25c2bf) adds a
> feature-flag registry (`packages/schema/src/config/flag.ts`: `todo`,
> `background_compaction`, `media_blob`, `schedules`, `artifacts`,
> `codemode_vm`) whose flags are **on by default in `local` / `dev` builds**
> and off in releases; `media_blob` now also moves tool-part file references
> into `blob`/`blob_ref`. `part_rows` is not in that registry yet.
>
> **Format watch 2026-11-16 (`dev` `0354362b8`, tags v2.2.7 and
> [v2.3.0](https://github.com/anomalyco/opencode/releases/tag/v2.3.0), 2026-11-13):** no new
> migration (latest still `20261030054400_job`) and no change to
> `session/sql.ts`. `session-message.ts` adds an optional assistant
> `time.firstToken` ([#63321](https://github.com/anomalyco/opencode/commit/99f2bea6d)).
> `experimental.part_rows` is still opt-in and off by default. The flag registry
> drops `codemode_vm` ([#62642](https://github.com/anomalyco/opencode/commit/72616be4d); the
> config key is kept as a deprecated no-op) and adds `console_watches` and
> `mcp_events`. npm `opencode-ai` latest is still 1.19.5. No impact on the V2
> reader.
>
> **Format watch 2026-11-23 (`dev` `331010a1e`, tags
> [v2.3.1](https://github.com/anomalyco/opencode/releases/tag/v2.3.1) and
> [v2.3.2](https://github.com/anomalyco/opencode/releases/tag/v2.3.2), 2026-11-17/18; npm
> `opencode-ai` latest 1.19.6, `dev` dist-tag `0.0.0-dev-202611170722`):**
> **`experimental.part_rows` is now on by default on `dev`**
> ([#65039](https://github.com/anomalyco/opencode/commit/c0aeddbef0), 2026-11-20,
> `packages/core/src/session/projector.ts`: `part_rows !== false`). With it,
> assistant messages are written with `data.content: []` and each part lives
> in its own `session_part` row, and an older inline assistant row is moved to
> `session_part` the next time it is written. The V2 reader only projects
> inline `session_message.data.content`, so assistant text and tool calls
> written this way will be missing. No tag or npm build contains this yet
> (v2.3.2 still defaults to `false`); it will break the V2 reader in the next
> v2 release unless the reader learns `session_part`. New migrations do not
> touch session tables: `automation.event_position`, `automation_active_idx`,
> `machine` table and `machine.key`. `session-message.ts` only gains comments.
> The flag registry adds `sqlite_fts` (an SQLite full-text index of sessions),
> `machines`, `home_memory`, `project_overlay`, `recommended_api`,
> `full_codemode` and `opencode_api`, drops `background_compaction`,
> `schedules` and `mcp_events`, and introduces opt-in-only flags (`todo`,
> `opencode_api`).
>
> **Confirmed in [v2.4.1](https://github.com/anomalyco/opencode/tree/v2.4.1):**
> assistant messages are written with `content: []` by default and their
> content is stored in `session_part`. The Sessions Chronicle V2 reader now
> restores those parts before projection.
>
> **Format watch 2026-11-30 (tags
> [v2.4.0](https://github.com/anomalyco/opencode/releases/tag/v2.4.0) to
> [v2.4.3](https://github.com/anomalyco/opencode/releases/tag/v2.4.3), 2026-11-23 to
> 2026-11-29; `dev` `f11fa553`; npm `opencode-ai` latest still 1.19.6):**
> `part_rows` defaults to on from **v2.4.0** (`projector.ts`:
> `part_rows !== false`, and on without a Config). `session/sql.ts` is
> unchanged and `session-message.ts` only gains comments. The only new
> migration is `20261123115523_space` (a non-session `space` key/value table);
> on `dev` the migrations are rewritten as plain `statements` arrays with the
> same SQL. v2.4.2 adds an experimental per-session working directory stored
> under the `$opencode_experimental_cwd` key of `session_v2.metadata`
> (`packages/core/src/session/cwd-store.ts`); the reader keeps using
> `session_v2.directory`. A forked compaction drops the `subagents` /
> `background` lists from `metadata`, written by the new `compaction_jobs` flag.
> Compared with v2.3.2, the v2.4.3 flag registry ships the flags noted on
> `dev` last week plus `compaction_jobs`, `mcp_skills`, `model_speeds`,
> `codemode_agents` and `browser_stream_tunnel`, and drops `automations`,
> `mcp_events` and `video_generate`; `dev` then removes `recommended_api`
> (now always on, #67250).
>
> **Format watch 2026-12-07 (tags
> [v2.4.4](https://github.com/anomalyco/opencode/releases/tag/v2.4.4) and
> [v2.4.5](https://github.com/anomalyco/opencode/releases/tag/v2.4.5), 2026-12-04;
> `dev` `959af890d`; npm `opencode-ai` latest still 1.19.6):** `session_v2`,
> `session_message` and `session_part` are unchanged except an index swap
> (`20261203211648_session_parent_time_updated`: `session_v2_parent_idx` →
> `session_v2_parent_time_updated_idx` on `(parent_id, time_updated)`) and a new
> `session_inbox.wake_on_restart` column (`20261201211559_inbox_wake_on_restart`);
> `session/stored.ts` is unchanged. The media store moved from the
> `blob` / `blob_ref` tables above to a catalog table `blob_v2`
> (`20261130201611_blob_catalog`, then `20261202041631_blob_hash` /
> `20261202051500_blob_hash_cleanup`: `id`, `session_id?`, `hash`, `mime`,
> `bytes`, …, content in hash-named files under `<data>/blobs/`); the legacy
> `blob` / `blob_ref` tables are still created. Sessions Chronicle reads none of
> them. `dev` only (after v2.4.5): the experimental stateful Code Mode REPL adds
> `codemode_repl_session`, `codemode_repl_blob`, `codemode_repl_blob_ref` (flag
> `codemode_repl`, opt-in) and a new durable event `session.tool.durable`
> that stores an optional `data` on a running tool state. `contextTokens` is
> removed from step events and assistant messages (#67833); the reader does not
> use it. The `$opencode_experimental_cwd` key is still in
> `session/cwd-store.ts`.
>
> **Format watch 2026-12-14 (tags v2.4.6,
> [v2.5.0](https://github.com/anomalyco/opencode/releases/tag/v2.5.0) and
> [v2.5.1](https://github.com/anomalyco/opencode/releases/tag/v2.5.1), 2026-12-09;
> `dev` `5bf2886b25`; npm `opencode-ai` latest still 1.19.6):** `session_v2`,
> `session_message` and `session_part` are unchanged. v2.5.1 ships the Code
> Mode REPL migrations (`20261206024613_codemode_repl`,
> `20261206082423_codemode_repl_metadata`; the `codemode_repl` flag still
> requires `full_codemode` but is no longer opt-in only), the artifact tables
> (`20261125001949_artifact`, `20261125002931_artifact-provider`) and
> `env_secret` (`20261209143635_add_env_secret`). `dev` only: `blob_ref_v2`
> (`session_id`, `message_id`, `blob_id` → `blob_v2.id`, `seq`;
> `20261209191917_session_media_blobs`) links message media refs to `blob_v2`,
> the old tables become `LegacyBlobTable` / `LegacyBlobRefTable`, and
> `automation.timeout` is added. Assistant messages and completed compactions
> gain an optional `credentialID`. The reader reads none of these tables or
> fields.
>
> **Format watch 2026-12-24 (tags v2.5.1 →
> [v2.6.7](https://github.com/anomalyco/opencode/releases/tag/v2.6.7);
> `dev` [`da459356`](https://github.com/anomalyco/opencode/commit/da459356658cc5b30365c74962bfa09eeb7ced4a);
> npm `@opencode/cli` latest 2.6.7, legacy `opencode-ai` latest 1.19.6):**
> v2.6.0 releases the previously `dev`-only optional `credentialID` on assistant
> messages and completed compactions, the `blob_ref_v2` media link table, the
> derived `session_asset` media index, and the non-session `automation.timeout`
> column (`20261210063519_automation_timeout`).
> For API-only V1 `/api/session` histories with no legacy `message` rows, the
> V1→V2 migration also preserves their existing
> `session_message` rows: upstream saves them in `migration_v1_api_message`,
> restores them with `ON CONFLICT DO NOTHING` (rows already in the destination win
> conflicts), and advances `event_sequence`. Sessions with legacy `message` rows
> are still rebuilt from `message` / `part`. Its tests cover fresh, resumed, and
> overlapping imports with inline V2 user/assistant payloads, a shape the local
> reader already accepts. No real migrated database was sampled locally.
>
> v2.6.5 adds `session_v2.doorbell` (`NOT NULL DEFAULT false`) and
> `session_v2_doorbell_idx` (`20261218030000_session_doorbell`). The migration
> transfers `session_inbox.wake_on_restart` state to `doorbell` and clears the old
> flags; `wake_on_restart` is now deprecated. The reader's explicit
> `session_v2` column list is unaffected. v2.6.7 clears the non-session
> `env_secret` table (`20261220221803_clear_env_secret`) while retaining it for
> downgrade compatibility.
>
> Current `dev` has no schema, migration, message/content union, or storage-path
> delta from v2.6.7. Its notable reader-adjacent behavior change is subagent
> reports: completed reports are no longer rewritten to `state="running"` and no longer
> gain a “Background work still running” appendix. The `source` / `childID` /
> `agent` / `state` metadata keys are unchanged, and Sessions Chronicle does not
> consume `metadata.state`.
>
> The same pass confirmed already-released documentation gaps: experimental
> media-URI reads expose `MediaUser` / `MediaInfo`, and assistant `time` supports
> optional `streamed` and `completed` timestamps alongside `firstToken`. By
> v2.6.7, `identifier.ts` prevents the 12-bit counter from spilling into timestamp
> bits when it fills within one millisecond. An explicit earlier timestamp is still
> encoded as that earlier timestamp, so there is no monotonicity guarantee across
> clock regression. Valid messages order by `seq`, unique per session, so no local
> ordering change is expected. `AssistantContent` remains `text` / `reasoning` /
> `tool`, tool results remain `text` / `file`, and `session_part` restoration stays
> `ordinal` rows followed by inline content. **No parser edit or reader-generation
> bump is justified by this pass.**
>
> **Format watch 2026-12-28 (latest release [v2.6.7](https://github.com/anomalyco/opencode/releases/tag/v2.6.7);
> `dev` [`fd0af88160`](https://github.com/anomalyco/opencode/commit/fd0af88160a38ac6fd87a4ebce8b752d43504b0f)):**
> `packages/schema/src/session-message.ts`, `session_v2`, `session_message`,
> and `session_part` have no schema delta since v2.6.7. `dev` adds additive
> migration `20261228052453_tool_state`
> ([`7283250405`](https://github.com/anomalyco/opencode/commit/7283250405), #76788),
> creating `tool_blob` (`hash`, `value`) and `tool_state` (`session_id`,
> `model`, `epoch_start`, `baseline`, `changes`) for mid-conversation tool
> updates in place, and enables `subagent_join`
> ([`77c8cdd0f8`](https://github.com/anomalyco/opencode/commit/77c8cdd0f8), #75744)
> and `compaction_jobs`
> ([`fc932c8cc1`](https://github.com/anomalyco/opencode/commit/fc932c8cc1), #75467)
> by default. None of these affect the tables or columns read by Sessions Chronicle.

### Schema

```sql
-- Sessions
CREATE TABLE session_v2 (
  id TEXT PRIMARY KEY,              -- "ses_" prefix
  project_id TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
  workspace_id TEXT,
  parent_id TEXT,                   -- set for child/subagent sessions
  fork_session_id TEXT,             -- session this one was forked from
  fork_boundary TEXT,               -- JSON: Session.ForkBoundary
  slug TEXT NOT NULL,
  directory TEXT NOT NULL,
  path TEXT,
  title TEXT,                       -- nullable in v2 (was NOT NULL in v1)
  version TEXT NOT NULL,
  share_url TEXT,
  summary_additions INTEGER,
  summary_deletions INTEGER,
  summary_files INTEGER,
  summary_diffs TEXT,               -- JSON: FileDiff[]
  metadata TEXT,                    -- JSON: Record<string, unknown>
  cost REAL NOT NULL DEFAULT 0,     -- session-level rollup
  tokens_input INTEGER NOT NULL DEFAULT 0,
  tokens_output INTEGER NOT NULL DEFAULT 0,
  tokens_reasoning INTEGER NOT NULL DEFAULT 0,
  tokens_cache_read INTEGER NOT NULL DEFAULT 0,
  tokens_cache_write INTEGER NOT NULL DEFAULT 0,
  revert TEXT,                      -- JSON: Session.Revert | RevertV1
  permission TEXT,                  -- JSON: Permission.Ruleset
  agent TEXT,                       -- agent name (e.g. "build", "plan")
  model TEXT,                       -- JSON: {id, providerID, variant?}
  time_created INTEGER NOT NULL,    -- Unix ms
  time_updated INTEGER NOT NULL,
  time_busy INTEGER,
  time_idle INTEGER,
  time_viewed INTEGER,
  idle_outcome TEXT,                -- "succeeded" | "failed" | "interrupted"
  time_compacting INTEGER,
  time_archived INTEGER,
  time_suspended INTEGER,           -- execution claim timestamp (historical name)
  resume_attempts INTEGER NOT NULL DEFAULT 0,
  doorbell INTEGER NOT NULL DEFAULT 0  -- durable wake flag since v2.6.5
);

-- Messages (data holds the type-specific SessionMessage payload)
CREATE TABLE session_message (
  id TEXT PRIMARY KEY,              -- "msg_" prefix
  session_id TEXT NOT NULL REFERENCES session_v2(id) ON DELETE CASCADE,
  type TEXT NOT NULL,               -- see "Message types" below
  seq INTEGER NOT NULL,             -- monotonic per session (unique with session_id)
  time_created INTEGER NOT NULL,
  time_updated INTEGER NOT NULL,
  data TEXT NOT NULL                -- JSON payload; any inline assistant content tail
);
```

V2 companion tables in the same database include `session_part`,
`session_inbox`, `instruction_state`, `instruction_blob`, `instruction_entry`,
`project`, `project_directory`, `worktree`, `permission`, `session_share`,
`todo`, `credential`, `kv`, `event`, `event_sequence`, `account`,
`account_state`, and `control_account` (`__drizzle_migrations` / `migration`
track applied schema migrations). `session_pending` existed up to v2.1.4 and
was dropped after 2026-10-25 (`20261025154125_drop_session_pending`); older
databases may still contain it.

The legacy `blob` / `blob_ref` media tables are retained for downgrade and
read fallback. The current media catalog is `blob_v2`, with content in
hash-named files under `<data>/blobs/`; `blob_ref_v2` links session/message
media refs to `blob_v2.id` (`20261209191917_session_media_blobs`, released in
v2.6.0). User `files` and tool-result `file` items can carry
`uri: "media:<sha256>"` instead of inline data. The derived `session_asset`
table indexes media appearances and their optional tool `call_id`; it is not
the authoritative transcript. Sessions Chronicle reads none of these media
tables and never fetches their attachments.

> The `session_input` and `session_context_epoch` tables documented by the
> 2026-09-06 watch pass no longer exist upstream: queued input moved to
> `session_pending` / `session_inbox`, and context epochs to `instruction_state`.

### Session Object Fields

```typescript
{
  id: string           // "ses_" prefix
  parentID?: string    // child/subagent sessions
  fork?: { sessionID: string; boundary: ForkBoundary }
  projectID: string    // git first-commit hash, or "global"
  agent?: string
  model?: { id: string; providerID: string; variant?: string }
  cost: number
  tokens: TokenUsage
  outcome?: "succeeded" | "failed" | "interrupted"   // set once a run reaches terminal
  time: { created, updated, idle?, viewed?, archived? }  // Unix ms
  title?: string       // optional in v2
  location: Location.Ref
  subpath?: string
  metadata?: object
  permissions?: PermissionRuleset   // evaluated after agent rules; last match wins
  revert?: Revert
}
```

> Note: the `Session.Info` type uses `location` / `subpath`, while the persisted
> `session_v2` table stores `directory` / `path` / `workspace_id`.

### Message types

`session_message.type` is a tagged union:

| `type` | Key `data` fields |
|--------|-------------------|
| `user` | `text`, `files` (inline data or `uri: "media:<sha256>"` refs with media storage), `agents`, `skills` |
| `assistant` | `agent`, `model`, `credentialID?`, `content[]`, `snapshot?`, `finish?`, `rawFinish?`, `native?` (v2.1+; `providerState?` before), `cost?`, `tokens?`, `error?`, `retry?` |
| `synthetic` | `text`, `description?`, `metadata?` (used for subagent completion) |
| `system` | `text`, `description?` |
| `skill` | `skill`, `name`, `text` |
| `shell` | `shellID`, `command`, `status`, `exit?`, `output?` |
| `agent-switched` | `agent`, `previous?` |
| `model-switched` | `model`, `previous?` |
| `location-switched` | `location`, `projectID?`, `subpath?`, `previous?` |
| `compaction` | `status`, `reason`, `summary`; `model?`, `credentialID?`, `native?` (provider replacement window in `native.messages`), `cost?`, `tokens?` when completed; `error` when failed. Pre-v2.1 rows also carry `recent` and `providerState` / `providerContext` (removed in v2.1.0; upstream re-exposes the kept text as `metadata.recent` on read) |
| `idle` | `outcome`, `error?` |

Every message also carries `id`, `metadata?`, and `time.created`. Assistant
`time` additionally supports optional `firstToken`, `streamed`, and `completed`
timestamps; Sessions Chronicle continues to use the row's `time_created` for
transcript timestamps. Experimental media-URI reads expose `MediaInfo`, which
replaces `User` with `MediaUser` (`files` optional); this is a read-API variant,
not a new persisted `session_message.type` value.

Locally observed types in active use: `user`, `assistant`, `system`,
`synthetic`, `compaction`.

### Assistant `content[]` (the V2 equivalent of parts)

Assistant messages can embed their parts inline or store them in
`session_part`. Its `data` column holds the same `AssistantContent` JSON item.
OpenCode reads those rows in ascending `ordinal` for each `message_id`, then
appends any inline content. `AssistantContent` has only three variants:

| Content `type` | Key fields |
|----------------|------------|
| `text` | `text`, `native?` (v2.1+; `state?` before) |
| `reasoning` | `text`, `native?` (v2.1+; `state?` before), `time?` |
| `tool` | `id` (e.g. `call_…`), `name`, `executed?`, `native?` (v2.1+, merges the former `providerState?` + `providerResultState?`), `state`, `time` (`created`, `ran?`, `completed?`) |

`native` is provider-owned replay data (`Record<string, unknown>`); Sessions
Chronicle reads none of `native` / `providerState` / `providerResultState`, so
the v2.1.0 rename has no parser impact.

The tool name is the `name` field — **not** the V1 `tool` field. The V1
`part` table's wider type set (`step-start`, `step-finish`, `snapshot`,
`patch`, `file`, `agent`, `retry`, `compaction`, `subtask`) is not represented as
V2 `content` items; step usage/snapshots are carried on the assistant message
itself (`tokens`, `cost`, `snapshot`).

### Tool Part — Lifecycle State Machine

```
streaming → running → completed
                    → error
```

| State | Fields |
|-------|--------|
| `streaming` | `input` (raw string) |
| `running` | `input`, `metadata`, optional `data` for a durable execute |
| `completed` | `input`, `content`, optional `metadata` |
| `error` | `input`, `error`, optional `content`, optional `metadata` |

V2 replaced V1's `pending` state with `streaming`, and a completed tool result is
stored in `state.content` (V1 used `state.output`). Locally observed v2 statuses
are `running`, `completed`, and `error`.

Example:

```json
{
  "type": "tool",
  "id": "call_00_h4aJzXEelUD3DiPH9wAJ3388",
  "name": "shell",
  "executed": false,
  "state": {
    "status": "completed",
    "input": { "command": "ls -la" },
    "content": [{ "type": "text", "text": "..." }],
    "metadata": {}
  },
  "time": { "created": 1776000000000, "completed": 1776000010000 }
}
```

### Task Tool — Subagent Delegation

`task` remains a concrete tool name (locally observed ~990 times under v2), but
in V2 it is an `AssistantContent` tool item with `name == "task"` rather than a
V1 `part` row.

**Primary marker (v2):**

```json
{
  "type": "tool",
  "id": "call_xxx",
  "name": "task",
  "state": {
    "status": "completed",
    "input": {
      "description": "Explore parser layout",
      "prompt": "Find all parser files",
      "subagent_type": "explore",
      "task_id": "ses_existing_child"
    },
    "metadata": { "sessionId": "ses_child123" },
    "content": [{ "type": "text", "text": "<task_result>…</task_result>" }]
  }
}
```

**Observed semantics:**

- Detect delegated subagent work inside an assistant message by scanning
  `$.content[]` for `type == "tool"` and `name == "task"`.
- `$.state.input.description` is the short task title.
- `$.state.input.prompt` is the task prompt sent to the subagent.
- `$.state.input.subagent_type` identifies the requested OpenCode agent type.
- `$.state.input.task_id` is optional and requests resuming an existing child session.
- `$.state.metadata.sessionId` is the child session ID produced or resumed by the task tool.
- The child session is also present in `session_v2` with `parent_id` pointing to
  the parent session.
- The completed result text moved from V1 `$.state.output` to `$.state.content`
  (V2 `content` array).

**Secondary marker — subagent completion message:**

Upstream also emits a `synthetic` message when a subagent finishes, carrying a
deterministic child link in its metadata:

```json
{
  "type": "synthetic",
  "text": "<subagent sessionID=\"ses_child123\" state=\"completed\" description=\"Explore parser layout\">\n…\n</subagent>",
  "metadata": {
    "source": "subagent",
    "childID": "ses_child123",
    "agent": "explore",
    "state": "completed"
  }
}
```

This `metadata.source == "subagent"` message (`packages/core/src/session/subagent-completion.ts`)
is the V2 analogue of the V1 `tool == "task"` child-session link.

Current `dev` (`da459356`) no longer rewrites a completed report to
`state="running"` or appends a “Background work still running” section when
other work remains. Released v2.6.7 retains the earlier behavior. The metadata
keys are unchanged, and Sessions Chronicle correlates on `source` / `childID`
rather than `metadata.state`; no parser change is justified without a fresh
fixture showing a linkage failure.

Do not collapse this with `part.type == "subtask"` from the V1 format. `subtask`
was a distinct V1 part schema with `prompt`, `description`, `agent`, optional
`model`, and optional `command`; it has no direct V2 `content` equivalent.

### Skill Invocation Marker

`skill` remains a concrete tool name (locally observed ~2409 times under v2); in
V2 it is an `AssistantContent` tool item with `name == "skill"`.

**Primary marker (v2):**

```json
{
  "type": "tool",
  "id": "call_yyy",
  "name": "skill",
  "state": {
    "status": "completed",
    "input": { "name": "brainstorming" },
    "metadata": {
      "name": "brainstorming",
      "dir": "/home/user/.config/opencode/skills/superpowers/brainstorming"
    }
  }
}
```

**Observed semantics:**

- Detect skill loading by scanning assistant `$.content[]` for `type == "tool"`
  and `name == "skill"`.
- Extract the skill name from `$.state.metadata.name`, falling back to
  `$.state.input.name`.
- `$.state.metadata.dir` identifies the loaded skill directory.
- The injected skill Markdown also appears as a `skills[]` entry on the `user`
  message (or inline in the skill content); treat it as payload for display, not
  as the proof that a skill was invoked.
- One assistant reply can load multiple skills, so grouping should not assume
  exactly one skill per user message.

### Useful SQLite Queries

The JSON examples below inspect only inline `session_message.data.content` and
are therefore partial for current databases. For every assistant message, read
`session_part.data` in `ordinal` order and then append any inline `data.content`:
upgraded rows can be inline-only, and one message can mix both representations.

Open the database read-only:

```bash
sqlite3 'file:~/.local/share/opencode/opencode.db?mode=ro'
```

For channels other than `latest`, `dev`, `beta`, `next`, and `prod`, replace
`opencode.db` with `opencode-<channel>.db`.

Find sessions containing at least one tool with `state.status == "error"`:

```sql
SELECT
  s.id,
  s.title,
  s.directory,
  COUNT(*) AS error_tools,
  datetime(MAX(m.time_created) / 1000, 'unixepoch') AS last_error_utc
FROM session_message m
JOIN session_v2 s ON s.id = m.session_id,
     json_each(m.data, '$.content') c
WHERE m.type = 'assistant'
  AND json_extract(c.value, '$.type') = 'tool'
  AND json_extract(c.value, '$.state.status') = 'error'
GROUP BY s.id, s.title, s.directory
ORDER BY MAX(m.time_created) DESC;
```

Find recent skill invocations:

```sql
SELECT
  m.session_id,
  m.id AS message_id,
  json_extract(c.value, '$.name') AS tool_name,
  json_extract(c.value, '$.state.metadata.name') AS skill_name,
  datetime(m.time_created / 1000, 'unixepoch') AS created_utc
FROM session_message m, json_each(m.data, '$.content') c
WHERE m.type = 'assistant'
  AND json_extract(c.value, '$.type') = 'tool'
  AND lower(json_extract(c.value, '$.name')) = 'skill'
ORDER BY m.time_created DESC
LIMIT 50;
```

Find recent task-tool subagent invocations:

```sql
SELECT
  m.session_id AS parent_session_id,
  json_extract(c.value, '$.state.metadata.sessionId') AS child_session_id,
  json_extract(c.value, '$.state.status') AS status,
  json_extract(c.value, '$.state.input.subagent_type') AS subagent_type,
  json_extract(c.value, '$.state.input.description') AS description,
  datetime(m.time_created / 1000, 'unixepoch') AS created_utc
FROM session_message m, json_each(m.data, '$.content') c
WHERE m.type = 'assistant'
  AND json_extract(c.value, '$.type') = 'tool'
  AND json_extract(c.value, '$.name') = 'task'
ORDER BY m.time_created DESC
LIMIT 50;
```

Find subagent completion markers:

```sql
SELECT
  m.session_id AS parent_session_id,
  json_extract(m.data, '$.metadata.childID') AS child_session_id,
  json_extract(m.data, '$.metadata.agent') AS agent,
  json_extract(m.data, '$.metadata.state') AS state,
  datetime(m.time_created / 1000, 'unixepoch') AS created_utc
FROM session_message m
WHERE m.type = 'synthetic'
  AND json_extract(m.data, '$.metadata.source') = 'subagent'
ORDER BY m.time_created DESC
LIMIT 50;
```

---

## Legacy Format — SQLite V1 (`session` / `message` / `part`)

This was the primary SQLite write path from ≥ 2026-02-14 until the v2 upgrade.
Under OpenCode v2 these tables are retained as a read model but are no longer
written. They are still relevant for pre-v2 sessions and for compatibility.

### Schema

```sql
-- Sessions
CREATE TABLE session (
  id TEXT PRIMARY KEY,              -- "ses_" prefix
  project_id TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
  workspace_id TEXT,
  parent_id TEXT,                   -- set for child/subagent sessions
  slug TEXT NOT NULL,
  directory TEXT NOT NULL,
  path TEXT,
  title TEXT NOT NULL,
  version TEXT NOT NULL,
  share_url TEXT,
  summary_additions INTEGER,
  summary_deletions INTEGER,
  summary_files INTEGER,
  summary_diffs TEXT,               -- JSON: FileDiff[]
  revert TEXT,                      -- JSON: {messageID, partID?, snapshot?, diff?}
  permission TEXT,                  -- JSON: PermissionNext.Ruleset
  metadata TEXT,                    -- JSON: Record<string, unknown>
  cost REAL NOT NULL DEFAULT 0,
  tokens_input INTEGER NOT NULL DEFAULT 0,
  tokens_output INTEGER NOT NULL DEFAULT 0,
  tokens_reasoning INTEGER NOT NULL DEFAULT 0,
  tokens_cache_read INTEGER NOT NULL DEFAULT 0,
  tokens_cache_write INTEGER NOT NULL DEFAULT 0,
  agent TEXT,
  model TEXT,                       -- JSON: {id, providerID, variant?}
  time_created INTEGER NOT NULL,    -- Unix ms
  time_updated INTEGER NOT NULL,
  time_compacting INTEGER,
  time_archived INTEGER
);

-- Messages (data blob holds the full MessageV2.Info minus id/sessionID)
CREATE TABLE message (
  id TEXT PRIMARY KEY,              -- "msg_" prefix
  session_id TEXT NOT NULL REFERENCES session(id) ON DELETE CASCADE,
  time_created INTEGER NOT NULL,
  time_updated INTEGER NOT NULL,
  data TEXT NOT NULL
);

-- Parts (data blob holds the full Part minus id/sessionID/messageID)
CREATE TABLE part (
  id TEXT PRIMARY KEY,              -- "prt_" prefix
  message_id TEXT NOT NULL REFERENCES message(id) ON DELETE CASCADE,
  session_id TEXT NOT NULL,
  time_created INTEGER NOT NULL,
  time_updated INTEGER NOT NULL,
  data TEXT NOT NULL                -- JSON blob (type, text/tool state/subtask/…)
);

-- Projects
CREATE TABLE project (
  id TEXT PRIMARY KEY,              -- git first-commit hash, or "global"
  worktree TEXT NOT NULL,
  vcs TEXT,                         -- "git" or null
  name TEXT,
  icon_url TEXT, icon_color TEXT,
  time_created INTEGER NOT NULL,    -- Unix ms
  time_updated INTEGER NOT NULL,
  time_initialized INTEGER,
  sandboxes TEXT NOT NULL,          -- JSON: string[]
  commands TEXT                     -- JSON: {start?: string}
);
```

### Message `data` Blob — User (V1)

```typescript
{
  role: "user"
  agent: string
  model: { providerID: string; modelID: string; variant?: string }
  format?: { type: "text" } | { type: "json_schema", schema, retryCount? }
  summary?: { title?, body?, diffs: FileDiff[] }
  system?: string
  tools?: Record<string, boolean>
}
// ⚠️ v1.4.0 SDK break: `variant` moved from top-level into `model.variant`.
```

### Message `data` Blob — Assistant (V1)

```typescript
{
  role: "assistant"
  parentID: string      // user message ID this responds to
  modelID: string
  providerID: string
  agent: string
  mode: string          // @deprecated
  path: { cwd: string; root: string }
  cost: number
  tokens: { total?, input, output, reasoning, cache: { read, write } }
  summary?: boolean     // true if compaction summary
  error?: ProviderAuthError | UnknownError | MessageOutputLengthError | …
  finish?: string
  structured?: unknown
  variant?: string
}
```

### Part Types (V1, 12 total)

`type` field in `part.data`:

| Part type | Key `data` fields |
|-----------|-------------------|
| `text` | `text`, `synthetic?`, `ignored?`, `time?`, `metadata?` |
| `reasoning` | `text`, `time`, `metadata?` |
| `file` | `mime`, `filename?`, `url`, `source?` (FileSource \| SymbolSource \| ResourceSource) |
| `tool` | `callID`, `tool`, `metadata?`, `state` (pending/running/completed/error) |
| `step-start` | `snapshot?` |
| `step-finish` | `reason`, `snapshot?`, `cost`, `tokens` |
| `snapshot` | `snapshot` (git tree hash) |
| `patch` | `hash`, `files: string[]` |
| `agent` | `name`, `source?` |
| `retry` | `attempt`, `error`, `time.created` |
| `compaction` | `auto: boolean`, `overflow?` |
| `subtask` | `prompt`, `description`, `agent`, `model?`, `command?` |

V1 tool lifecycle: `pending → running → completed | error`, with the tool name in
`data.tool` and the result in `state.output`.

### Token Usage Notes (V1)

- `tokens` is commonly present on assistant messages but is **not guaranteed**
  (provider/backends can omit it).
- The `part` stream can also include token usage on step boundaries
  (`part.type == "step-finish"` includes `tokens` and `cost`).
- If both message-level `tokens` and `step-finish.tokens` exist, avoid
  double-counting when aggregating.
- `tokens.cache.read` / `tokens.cache.write` are structurally separate, but
  whether `tokens.input` already includes cached tokens is provider-dependent.

---

## Legacy Format — JSON Files (pre-2026-02-14)

**Storage structure:**

```
~/.local/share/opencode/storage/
├── session/<projectID>/ses_xxx.json     # Session metadata
├── message/ses_xxx/                      # Message metadata files
├── part/msg_xxx/                         # Message parts (text/tool/subtask/etc.)
└── session_diff/ses_xxx.json            # File change tracking
```

**Path encoding:**

```
~/.local/share/opencode/storage/session/abc123def456/ses_xxx.json
                                        └─────────┘  └──────┘
                                        Project ID   Session ID
                                        (git root commit hash)
```

### Session Metadata File (`session/<projectID>/ses_xxx.json`)

```json
{
  "id": "ses_66a71b6f4ffeq796jvvOpJQ04m",
  "version": "1.0.0",
  "projectID": "abc123def456",
  "directory": "/home/user/project",
  "title": "Fix authentication bug",
  "time": {
    "created": 1704067200000,
    "updated": 1704153600000
  },
  "parentID": "ses_parent123"  // Optional: indicates subagent session
}
```

Key fields:

- `id`: Unique session identifier (format: `ses_<identifier>`)
- `version`: OpenCode version
- `projectID`: Git root commit hash (used for project identification)
- `directory`: Working directory path
- `title`: Session title/description
- `time.created` / `time.updated`: Unix epoch milliseconds
- `parentID`: Optional — present only for subagent sessions (spawned via task tools)

### Message File (`message/<sessionID>/msg_xxx.json`)

```json
{
  "id": "msg_user_001",
  "sessionID": "ses_abc",
  "role": "user",
  "agent": "assistant",
  "model": {
    "providerID": "anthropic",
    "modelID": "claude-sonnet-4-5"
  },
  "time": {
    "created": 1704067210000
  }
}
```

```json
{
  "id": "msg_asst_001",
  "sessionID": "ses_abc",
  "role": "assistant",
  "parentID": "msg_user_001",
  "providerID": "anthropic",
  "modelID": "claude-sonnet-4-5",
  "time": {
    "created": 1704067210500,
    "completed": 1704067211200
  }
}
```

### Tool Part (`part/<messageID>/part_xxx.json`)

```json
{
  "id": "part_002",
  "sessionID": "ses_abc",
  "messageID": "msg_001",
  "type": "tool",
  "callID": "call_01",
  "tool": "bash",
  "state": {
    "status": "completed",
    "input": { "command": "ls -la" },
    "title": "List files",
    "output": "...",
    "time": { "start": 1704067210000, "end": 1704067211200 }
  }
}
```

### Subtask Part (records delegated work in the parent session)

This is a distinct V1 part type from `tool == "task"`. Use the task tool marker
when you need the child session link (`state.metadata.sessionId`).

```json
{
  "id": "part_subtask",
  "sessionID": "ses_parent",
  "messageID": "msg_user",
  "type": "subtask",
  "prompt": "Find all parser files",
  "description": "Explore parser layout",
  "agent": "explore",
  "model": { "providerID": "anthropic", "modelID": "claude-sonnet" },
  "command": "@explore find parser files"
}
```

---

## Model Metadata

Model metadata is primarily message-scoped in both V1 and V2:

| Message role | Fields |
|--------------|--------|
| User (V1) | `model.providerID` + `model.modelID` |
| Assistant (V1) | top-level `providerID` + `modelID` |
| Assistant (V2) | `model: { id, providerID, variant? }` |
| Subtask parts (V1) | optional `model.providerID`, `model.modelID` for delegated model |

Both `session` (V1) and `session_v2` also carry optional session-level `model`
(JSON `{id, providerID, variant?}`) and `agent` (text) columns. These are
session-level rollups (the model/agent used to create the session) and do not
replace the per-message fields, which remain the source of truth for individual
turns.

---

## Subagent Sessions

- Child sessions spawned through task tools or agent mentions.
- Identified by the presence of `parent_id` (SQLite) / `parentID` (JSON).
- V2: the parent-side link is either `AssistantContent` tool `name == "task"`
  with `state.metadata.sessionId`, or a `synthetic` message with
  `metadata.source == "subagent"` and `metadata.childID`.
- V1: `part.data.state.metadata.sessionId` points to the child session created or
  resumed by `tool == "task"`.
- Form hierarchical parent-child relationships.
- Can accumulate without cleanup (known limitation).

---

## Project Identification

- Uses git root commit hash as `projectID`.
- Command: `git rev-list --max-parents=0 --all`.
- Sessions grouped by project:
  - JSON: under `session/<projectID>/`
  - SQLite: `project` table with `id` (hash), `worktree`, `vcs`, `name`, etc.;
    `project_directory` and `worktree` map projects to directories.

---

## Storage Migration Timeline

- **≥ 2026-02-14** — JSON file tree replaced by SQLite WAL-mode database in
  `~/.local/share/opencode/`. The `latest`, `dev`, `beta`, `next`, and `prod`
  channels use `opencode.db`; other channels use `opencode-<channel>.db`.
  Upstream also honors `OPENCODE_DB` and `OPENCODE_DISABLE_CHANNEL_DB=1` /
  `true`.
- On first run after upgrade, OpenCode runs a one-time `JsonMigration` that
  imports JSON files into SQLite. The `storage/` directory is **not deleted**;
  legacy files remain on disk.
- Part ID prefix changed from `part_` to `prt_` in the SQLite era.
- **OpenCode v2 (confirmed 2026-10-14)** — the primary write path moved to
  `session_v2` / `session_message`. V1 `session` / `message` / `part` tables are
  retained on migrated databases but stop being written after the v2 upgrade.
  Deduplicate by session `id` when both paths return data.
- **v2.6.0 V1 migration fix** — for API-only direct V1 `/api/session` histories
  with no legacy `message` rows, existing `session_message` rows are preserved
  during the V1→V2 upgrade instead of being rebuilt from `message` / `part`.
  Sessions with legacy `message` rows are still rebuilt from those tables. Rows
  already in the destination win `ON CONFLICT DO NOTHING` conflicts. The resulting
  inline V2 payload shape is supported by Sessions Chronicle; no real migrated
  database was sampled locally.

### V1 → V2 structural changes

- **Table rename:** `session` → `session_v2`, and `message` + `part` →
  `session_message` (parts are embedded in `content[]`).
- **New session columns:** `fork_session_id`, `fork_boundary`,
  `time_suspended`, `resume_attempts`, `time_idle`, `time_viewed`,
  `idle_outcome`; `title` became nullable.
- **New message columns:** `type`, `seq`, plus `time_created` / `time_updated`.
- **New message `type` union:** `agent-switched`, `model-switched`,
  `location-switched`, `user`, `synthetic`, `system`, `skill`, `shell`,
  `assistant`, `compaction`, `idle`.
- **Content shrinks to 3 types:** `text`, `reasoning`, `tool` (was 12 part types).
- **Tool name field:** `tool` → `name`; tool call id is the content item `id`.
- **Tool state:** `pending` → `streaming`; completed output `state.output` →
  `state.content`.
- **Subagent linkage:** V1 task-tool metadata plus a V2 `synthetic`
  `metadata.source == "subagent"` completion message.
- **Input/context tables:** `session_input` / `session_context_epoch` →
  `session_pending` / `session_inbox` / `instruction_state` (`session_pending`
  later dropped on `dev`, 2026-10-25).
- **v2.1.0 field renames (inside `session_message.data`):** `providerState` /
  `state` → `native` on assistant messages and `text` / `reasoning` items; tool
  `providerState` + `providerResultState` → `native`; compaction loses `recent`
  and `providerContext`.

---

## Parser Behavior (Sessions Chronicle)

Implemented:

- V2 reader: `crates/core/src/parsers/opencode/v2.rs` + `v2_projection.rs`
  (reads `session_v2` / `session_message` and optional `session_part`).
- V1 SQLite backend: `crates/core/src/parsers/opencode/sqlite_backend.rs`
  (reads `session` / `message` / `part`).
- JSON backend: `crates/core/src/parsers/opencode/json_backend.rs` (legacy
  `storage/` tree).
- Source-aware coordinator: `crates/core/src/database/indexer/opencode.rs`
  (generation arbitration, retained ownership, captured DB/WAL fingerprints).

### Source priority and retention

One representation is selected per session ID across every discovered source,
by generation first then configured source order: **V2 > V1 > JSON**. Within one
generation the deterministic configured-source order wins; traversal order and
modification time never influence the result, and a frozen V1 transcript is
never merged with its V2 counterpart.

Ownership is recorded in the local cache (`opencode_session_sources.generation`
plus `sessions.file_path`). A selected source that cannot be read, parsed, or
persisted keeps its previous cache and is retried on the next run; a confirmed
missing source prunes its sessions, while an inaccessible or merely undiscovered
one retains them. A source's DB/WAL fingerprint is committed only after all of
its selected sessions succeed, so a later failure re-reads the whole source. The
session IDs the source exposed are stored with that fingerprint
(`opencode_source_sessions`), so an unchanged source takes part in selection on
incremental runs without being opened; it is opened only when one of its
sessions must still be parsed (a fallback or a retried promotion). The
one-time v19 migration reindexes every OpenCode source (V2 > V1 promotion) while
preserving favorites and other user-owned state.

### Transcript projection

- Native `session_message` rows stream in `seq, id` order (never collected into
  a vector before projection) and feed the shared `ParsedSession`.
- For assistant rows, `session_part` entries are read from the same snapshot in
  `ordinal` order and prepended to any inline content. Cache reader generation 8
  triggers a one-time reindex to restore content missed by older readers.
- `user.text` becomes a user message; assistant `text` becomes an assistant
  message with per-message model; assistant `reasoning` uses the existing
  reasoning-attachment semantics (see below).
- Assistant `tool` items become tool-call records; `name == "task"` becomes a
  subagent row, and a `synthetic` subagent completion enriches the matched task
  (`metadata.childID` is authoritative).
- `system.text`, a standalone `skill`, and a completed `compaction` summary
  become typed **context** entries — visible in the transcript but neither user
  nor assistant messages.

### Context and search exclusion

Context text is stored in its own `context_entries` table, never in `messages`
or `messages_fts`. Context does not count as a user/assistant exchange, does not
contribute token usage, and is excluded from global search, in-transcript search
(match counts, next/previous navigation, highlighting), and the GNOME search
provider. Tool calls (including skill tool calls) keep their existing behavior:
they are stored in their own table and are not full-text indexed.

### Reasoning

Reasoning is already projected through the existing reasoning-attachment model
in both V1 (the `reasoning` part) and V2 (the `reasoning` assistant content
item). In V2 the reasoning text attaches to the following assistant text item.

### Token usage

Assistant `tokens` is aggregated once per session (`input`, `output`,
`reasoning`, cache read/write). Missing usage stays unknown rather than becoming
zero, and session-level rollup columns (`tokens_*`, `cost`, `model`) are ignored.

### Compatibility limits (explicit)

- Unknown `session_message` types (`idle`, switches, standalone `shell`,
  non-subagent `synthetic`) and unknown assistant content types are skipped
  with a diagnostic.
- Tool-result `file` blocks are skipped; attachments are never fetched and
  binary content is never rendered. This covers `media:<sha256>` refs into the
  legacy `blob` / `blob_ref` and current `blob_v2` / `blob_ref_v2` stores; the
  derived `session_asset` index is not read.
- Compaction `recent` history (pre-v2.1 rows; `metadata.recent` / `native.messages`
  for v2.1+) and fork ancestry are not reconstructed.
- Context has no full-text index, by design.

### Title and eligibility

Title is a nonblank explicit title, else the first genuine user text. A session
with no genuine user message is excluded by policy (`NoUserMessages`); a corrupt
user record is a failure (`IncompleteTranscript`), never an apparent no-user
exclusion that could erase a last good cache.

**Timestamps:** session dates come from `time_created` / `time_updated` (epoch
ms), native message timestamps from the row; transcript ordering is `seq, id`,
never timestamps.

**SQLite read path:** `V2Reader` and `SqliteBackend` open read-only connections
and hold a deferred read transaction (snapshot) for their lifetime, so the
source database is never modified and a consistent snapshot is parsed.

---

## Primary Sources

> **Note:** OpenCode's session/parser sources live in the `packages/core`
> (`@opencode-ai/core`) and `packages/schema` packages. The
> `packages/opencode/src/session/` paths were valid before that move. URLs below
> reflect current (`dev`) locations.

- [OpenCode GitHub Repository](https://github.com/anomalyco/opencode)
- [OpenCode SQLite Drizzle schema (`session_v2`, `session_message`, `session_part`, `session_asset`, `blob_ref_v2`)](https://github.com/anomalyco/opencode/blob/dev/packages/core/src/session/sql.ts)
- [OpenCode blob catalog schema (`blob_v2`)](https://github.com/anomalyco/opencode/blob/dev/packages/core/src/blob-store/sql.ts)
- [OpenCode V1→V2 migration (`v1-migration.bun.ts`)](https://github.com/anomalyco/opencode/blob/dev/packages/core/src/database/v1-migration.bun.ts)
- [OpenCode pre-v2.1 row upgrade (`SessionLegacy`)](https://github.com/anomalyco/opencode/blob/dev/packages/schema/src/session-legacy.ts)
- [OpenCode stored media refs (`SessionStored`)](https://github.com/anomalyco/opencode/blob/dev/packages/core/src/session/stored.ts)
- [OpenCode V2 message/part types (`SessionMessage`, `AssistantContent`, `ToolState`)](https://github.com/anomalyco/opencode/blob/dev/packages/schema/src/session-message.ts)
- [OpenCode V2 session type (`Session.Info`)](https://github.com/anomalyco/opencode/blob/dev/packages/schema/src/session.ts)
- [OpenCode V2 subagent completion marker](https://github.com/anomalyco/opencode/blob/dev/packages/core/src/session/subagent-completion.ts)
- [OpenCode V1 part/session types (`Part`, `ToolState`, `Info`, …)](https://github.com/anomalyco/opencode/blob/dev/packages/schema/src/v1/session.ts)
- [OpenCode task tool (creates child sessions with `parentID`)](https://github.com/anomalyco/opencode/blob/dev/packages/opencode/src/tool/task.ts)
- [OpenCode Sessions Issue #3026](https://github.com/anomalyco/opencode/issues/3026)
- [OpenCode Sessions Issue #5734](https://github.com/anomalyco/opencode/issues/5734)
