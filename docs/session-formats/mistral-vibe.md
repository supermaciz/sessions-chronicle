# Mistral Vibe — Session Format Reference

Format reference for Mistral Vibe session files.
See [SESSION_FORMAT_ANALYSIS.md](../SESSION_FORMAT_ANALYSIS.md) for cross-assistant comparison tables.

---

## Format Generations

Mistral Vibe has **two** on-disk session formats, which coexist on a single
machine (pre-3.x directories are never rewritten or migrated):

| Generation | Introduced | Path | Written by |
|------------|-----------|------|------------|
| **Legacy** | ≤ 2.x (documented through v2.24.1) | `<save_dir>/session_YYYYMMDD_HHMMSS_<shortid>/` | Vibe ≤ 2.x only |
| **Unified** | 3.0.0 (2026-10-15) | `<save_dir>/unified/<session-uuid>/` | Vibe 3.x (the "Unified Harness" backend) |

The default save dir is `~/.vibe/logs/session/` (overridable via `VIBE_HOME`
or `session_logging.save_dir` in `config.toml`), so unified sessions live under
`~/.vibe/logs/session/unified/`. Both generations are documented below:
[Unified Session Store (Vibe 3.x)](#unified-session-store-vibe-3x) first, then
the legacy format that the rest of this document describes.

Upstream store identity: `mistral.vibe.unified-session-store/v1` with a
`store_format_minor` revision counter. Sessions Chronicle accepts minors
**9 and 10** and rejects every other minor. Minor 9 is Vibe 3.0.0–3.0.2.
Minor 10 is what Vibe ≥ 3.0.3 writes
([v3.0.3](https://github.com/mistralai/mistral-vibe/releases/tag/v3.0.3),
2026-10-26; PyPI 3.0.4). That bump only omits configuration baselines from
a generation's first `core_input` when the generation already records them
(`checkpoint_capabilities`, `checkpoint_settings`, `checkpoint_plugins`,
`checkpoint_system_instructions`). Conversion reads
`runtime.session_metadata.active_model` and the public projection, not
those fields, so the same reader handles both minors. Minor 8 and minor
11+ stay `UnifiedError::Unsupported`. Legacy `session_*` directories are
unaffected.

---

## Unified Session Store (Vibe 3.x)

Confirmed from upstream source (`harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_storage.py`,
`_session_catalog.py`, `_subagents/_operations.py`) at commit `63d0e8f`
(v3.0.2) and from local v3.0.2 samples under `~/.vibe/logs/session/unified/`.
**Format watch 2026-11-02:** `main` / tag
[v3.0.4](https://github.com/mistralai/mistral-vibe/releases/tag/v3.0.4)
(`338ad4bf`), PyPI `mistral-vibe` 3.0.4, and
[`STORE_FORMAT_MINOR = 10`](https://github.com/mistralai/mistral-vibe/blob/v3.0.3/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_storage.py)
since v3.0.3 (comment: a generation's first Core input omits each configuration
baseline the generation already records). Upstream readers accept lower minors
and reject higher ones. Sessions Chronicle accepts the exact set {9, 10} in
`crates/core/src/parsers/mistral_vibe_unified/store.rs` and rejects 8 and 11+.
The minor-10 regression store is
`tests/fixtures/vibe_unified_variants/minor-10/`.

**Format watch 2026-11-09:** `main` / tag
[v3.1.0](https://github.com/mistralai/mistral-vibe/releases/tag/v3.1.0)
(`c96a6dbb`, 2026-11-03), PyPI `mistral-vibe` 3.1.0; `STORE_FORMAT_MINOR` is
still **10**. **Child session identity changed (pinned fact J is stale):**
[`child_session_id`](https://github.com/mistralai/mistral-vibe/blob/v3.1.0/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_subagents/_operations.py)
now hashes `parent_session_id \0 action_id \0 admission_sequence` (still
`child-` + the first 24 hex digits of the SHA-256), because a provider can
reuse a call ID in a later turn. The child's `session_metadata.subagent_spawn_key`
is still the spawn `action_id`
([`_controller.py`](https://github.com/mistralai/mistral-vibe/blob/v3.1.0/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_subagents/_controller.py)), and the
admission sequence is not stored in the child's own metadata. The reader
therefore no longer re-derives a child's ID: it accepts a subagent child after
validating its store identity and parent metadata, and keeps its
`subagent_spawn_key` (stored as `sessions.agent_path`). The indexer links a
parent spawn effect to a child only when the effect's `childSessionId` names
it, the child declares that parent, **and** the child's spawn key equals the
effect's spawn `action_id` (`subagents.parser_ref`). Legacy effects without
`childSessionId` keep the pre-3.1.0 derived-ID fallback. A child directory that
no spawn effect claims is still indexed as a subagent of its declared parent,
but stays unlinked. The 3.1.0 regression store is
`tests/fixtures/vibe_unified_variants/vibe-310/`.
Other 3.1.0 store changes: the depth-one ownership check was dropped from
`SubagentSessionIdentity` (`ChildSessionRecord.depth` is still `Literal[1]`);
`ChildSessionRecord` / `SpawnInput` gain an optional `instructions`; canonical
JSON now writes integers of any magnitude exactly
([`_storage.py`](https://github.com/mistralai/mistral-vibe/blob/v3.1.0/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_storage.py)) — the reader only
re-canonicalizes `CURRENT` and the manifest, and digest-checks every other
document over its raw bytes; settled runtime Actions (now including `process`)
are released whole instead of having their bodies pruned — the reader does not
read `actions`.

**Format watch 2026-11-16:** `main` / tag
[v3.1.2](https://github.com/mistralai/mistral-vibe/releases/tag/v3.1.2) (`b20313e0`, 2026-11-10;
v3.1.1 on 2026-11-09), PyPI `mistral-vibe` 3.1.2. `STORE_FORMAT_MINOR` is still
**10** and `_subagents/_operations.py` is unchanged, so the 3.1.0 child-ID
derivation handled by #225 still applies. Projection entry types, checkpoint
kinds and effect `detail.kind` values written by `_projection.py` are
unchanged. New in v3.1.1: `pre_agent` hooks can rewrite or skip a user
message. The projection stores the user's original text (hook-added blocks are
dropped), and a user message whose turn a hook skipped is settled with
`outcome: {"type": "discarded", "cause": "skipped"}`
([`_projection.py`](https://github.com/mistralai/mistral-vibe/blob/v3.1.2/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_projection.py)).
User messages previously carried no `outcome`. The reader only checks
`outcome` on assistant and reasoning entries, so this does not break parsing,
but a skipped prompt is shown as a normal user message (likely, not
reproduced). *Resolved (reader version 6): a user message settled as
`discarded` / `skipped` is hidden.* The legacy `SessionMetadata` gains an optional `worktrees` list.

**Format watch 2026-11-23 — new checkpoint kind breaks the reader:** `main` /
tag [v3.1.4](https://github.com/mistralai/mistral-vibe/releases/tag/v3.1.4) (`e76235b2`,
2026-11-20; v3.1.3 on 2026-11-17), PyPI `mistral-vibe` 3.1.4.
`STORE_FORMAT_MINOR` is still **10**, journal record types and
`_subagents/_operations.py` are unchanged. **v3.1.4 adds the projection
checkpoint kind `resumed`**: when a restarted process carries on a turn that a
quit or crash cut (`_runtime.py::_mark_resumed_turn`), `_projection.py`
appends `{"type": "checkpoint", "kind": "resumed", "id":
"checkpoint-resumed-<n>", "message": "Resumed after a restart", "details": {}}`
([`_projection.py`](https://github.com/mistralai/mistral-vibe/blob/v3.1.4/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_projection.py)).
The 3.1.4 changelog makes this a common path: quitting with Ctrl+D or `/exit`
while the agent replies no longer ends the turn, and resuming carries it on.
The reader treats checkpoint `kind` as a closed variant
(`model_change`, `agent_change`, `compaction`, `recovered`), so such a session
fails with `UnifiedError::Unsupported("checkpoint kind \"resumed\"")` and is
not indexed (confirmed against the reader on `main` with an entry built from
the upstream shape). *Resolved (reader version 6): `resumed` is accepted and
leaves the transcript unchanged.* Other 3.1.3/3.1.4 changes are additive for the reader:
effect entries gain `toolCallId`; a turn whose model call a `pre_llm_call`
hook skipped keeps its user message; model inputs are no longer stored in
journalled transitions or completion intents; the store gains Session API
facts in a compact form (`SparseHistoryPositionsV1`), which the reader does
not read. v3.1.4 also makes the Session API engine the default for local
sessions (`experimental_local_runtime_session_api = false` reverts). The legacy
`SessionMetadata` gains optional `runtime`, `owed_replies` and `skill_pins`.

**Format watch 2026-11-30:** `main` = tag
[v3.1.5](https://github.com/mistralai/mistral-vibe/releases/tag/v3.1.5) (`fb7511a7`,
2026-11-24), PyPI `mistral-vibe` 3.1.5. `STORE_FORMAT_MINOR` is still **10**,
`_RUNTIME_STATE_VERSION` is still 3, and the projection checkpoint kinds are
unchanged (`model_change`, `agent_change`, `compaction`, `recovered`,
`resumed`). New in `_storage.py`
([v3.1.5](https://github.com/mistralai/mistral-vibe/blob/v3.1.5/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_storage.py)):
`READABLE_STORE_FORMAT_MINOR = 11` — a pooled chunk may be stored
gzip-compressed as `chunks/<sha256>.json.gz` (the digest is still that of the
uncompressed bytes), and a writer stamps `CURRENT` with minor **11** only while
its generation names such a chunk. v3.1.5 reads `.json.gz` chunks but still
writes plain `.json` chunks (it writes 11 only when it reuses an existing
compressed chunk), so stores written by v3.1.5 stay at minor 10. A later
release that writes compressed chunks will produce minor-11 stores, which the
reader rejects as unsupported (accepted minors 9 and 10). Other changes are
additive for the reader: closed subagents leave the root's working state for
an append-only `subagents-closed.jsonl` at the session root (`ChildSessionRecord`
per line, `_subagents/_closed_log.py`), error entries gain `retryable`, `/cd`
moves a session to another folder (legacy `SessionMetadata` drops
`repository_root` / `checkout_root` and gains `pending_context_notes`), and the
projectless id `"none"` is now written for sessions run in a scratch folder.

**Format watch 2026-12-07:** tags
[v3.2.0](https://github.com/mistralai/mistral-vibe/releases/tag/v3.2.0) (2026-12-01) and
[v3.2.1](https://github.com/mistralai/mistral-vibe/releases/tag/v3.2.1)
(2026-12-03, `0634fdb8`, `main`), PyPI 3.2.1. `STORE_FORMAT_MINOR` is still
**10** (writes 11 only when a generation reuses a gzip chunk) and
`_RUNTIME_STATE_VERSION` is still 3; the stored checkpoint kinds are unchanged.
New in `_storage.py`
([v3.2.1](https://github.com/mistralai/mistral-vibe/blob/v3.2.1/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_storage.py)):
`READABLE_STORE_FORMAT_MINOR = 12` (`_LOG_LAYOUT_MINOR`): a session may be an
append-only log, announced by a `CURRENT` pointer `{"store_format",
"store_format_minor" >= 12, "session_id", "layout": "log"}` (`LogPointerV1`,
`LogParentV1` with `kind` `fork` / `continuation`). The source comment says
this build reads such a session and never writes one, so no store written by
v3.2.x is at minor 12; a later release that writes log sessions would be
rejected by the reader (accepted minors 9 and 10). Other additive changes: a
`history-index/<digest>.json` skeleton document per sealed history chunk (older
builds neither read nor collect it), `idle_starts` and `child_stops` in
`RuntimeStateV3` (both omitted while empty/default), a live-only `retrying`
field dropped on load, and `generate_fork_session_id` (a fork keeps the source
id's 12-hex suffix). The Session API's experimental `relocation` checkpoint
kind (`session_api/app_server/session/models/history.py`) is an API model, not a
stored projection checkpoint kind.

**Format watch 2026-12-14 — new checkpoint kind breaks the reader:** tags
[v3.2.2](https://github.com/mistralai/mistral-vibe/tree/v3.2.2) (`56f94359`, changelog
2026-12-08, PyPI 2026-12-09) and
[v3.2.3](https://github.com/mistralai/mistral-vibe/tree/v3.2.3) (`35af0100` = `main`,
changelog 2026-12-10, PyPI 2026-12-11). `STORE_FORMAT_MINOR` is still **10**
(11 only while a generation names a gzip chunk), `READABLE_STORE_FORMAT_MINOR`
still **12** and the source comment still says this build reads a log session
and never writes one; `_RUNTIME_STATE_VERSION` is still 3. **v3.2.2 adds the
projection checkpoint kind `summary`** ("Summarize from here" / "Summarize up to
here" in the rewind panel): `_host.py`
replaces one side of a user message with
`{"type": "checkpoint", "kind": "summary", "id":
"checkpoint-summary-<entryId>-<cutAt>", "message": "Conversation summarized",
"details": {"entryId", "summary", "scope": "from_here" | "up_to_here"}}`
([`_summary_checkpoint.py`](https://github.com/mistralai/mistral-vibe/blob/v3.2.2/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_summary_checkpoint.py),
[`_host.py::_summary_checkpoint_entry`](https://github.com/mistralai/mistral-vibe/blob/v3.2.2/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_host.py)). The new public history is
written to the store through `_runtime.py::replace_quiescent_context` →
`write_generation` (`projection_state.snapshot.history.entries`), which is what
the reader converts. The rewind path through the same call has written a
**`rewind` checkpoint since at least v3.0.3** (`{"kind": "rewind", "id": "checkpoint-rewind-<entryId>", "message":
"Conversation rewound", "details": {"entryId", "restoreFiles", "inplace"}}`),
which earlier passes missed. The reader treats checkpoint `kind` as a closed
variant (`model_change`, `agent_change`, `compaction`, `resumed`, `recovered`),
so a rewound or summarized session fails with
`UnifiedError::Unsupported("checkpoint kind \"summary\"")` (or `"rewind"`)
and is not indexed (a new session) or keeps its previous indexed snapshot
(confirmed by converting entries built from the upstream shapes with the
reader on `main` `5076bc1`). Other 3.2.2/3.2.3 changes are additive or
outside the store contract: optional `recommended` / `context` on
`ask_user_question` choices, approval decisions on tool entries, a `pre_agent`
hook `hide_message`, `vibe --session-id UUID`, lazy loading of the newest
~256 KiB of history, and saved model/token usage in target-runtime session
listings.

### Storage & File Naming

| Field   | Value |
|---------|-------|
| **Path** | `~/.vibe/logs/session/unified/<session-uuid>/` |
| **Pattern** | `<session-uuid>/` (directory named by session id only) |
| **Example** | `unified/8a968d96-6a64-d6e1-57d5-a2ed990c3559/` |
| **Format** | Event-sourced recovery store: journal + generation snapshots + content-addressed chunks |

Directory names **no longer embed timestamps**; session times come from
`meta.json`. Subagent children are sibling directories named `child-<hex>`
under the same `unified/` root (no `agents/` nesting, and observed child
directories carry no `meta.json`). A shared `unified/scratchpad/` directory
holds cross-session scratch files and is not session data.

### Session Directory Structure

```
unified/<session-uuid>/
├── CURRENT                  # JSON pointer: active generation, manifest hash, store format
├── meta.json                # Slim session-level metadata (see below)
├── journal/
│   └── 0000000000000001.jsonl   # Hash-chained recovery journal (16-digit segments)
├── generations/
│   └── 0000000000000001/
│       ├── manifest.json    # Generation manifest (points at all files below)
│       ├── checkpoint.json
│       ├── runtime-state.json
│       └── projection-state.json
├── chunks/
│   └── <sha256>.json        # Content-addressed payload chunks (~64 KB sealed target)
├── tool-results/
│   └── <name>.json          # Large tool outputs offloaded from the journal
└── scheduled-loops.json     # Present only when the session has cron/loop schedules
```

A sibling `.session-index.json` catalog (maintained by
`UnifiedSessionCatalog`, `_session_catalog.py`) caches one key per session:
`CURRENT` hash, journal path (`journal/[0-9]{16}\.jsonl`), size, and mtime.

### `CURRENT` Pointer

```json
{
  "generation": "0000000000000001",
  "manifest_sha256": "<sha256>",
  "session_id": "<uuid>",
  "snapshot_sequence": 0,
  "store_format": "mistral.vibe.unified-session-store/v1",
  "store_format_minor": 9
}
```

`store_format_minor` is `9` on Vibe 3.0.0–3.0.2 stores and `10` on Vibe ≥
3.0.3 stores. Both values are accepted. Upstream type: `CurrentPointerV1`
in `_storage.py`.

### `meta.json` Format (Unified)

Slimmer than the legacy dump — no `stats`, `tools_available`,
`total_messages`, `system_prompt`, or `last_message_fingerprint`. Observed
fields (v3.0.2):

| Field | Description |
|-------|-------------|
| `session_id` | UUID |
| `parent_session_id` | Optional lineage field (forks/resets), as in legacy |
| `start_time` / `end_time` | ISO-8601 strings |
| `environment.working_directory` | Working directory |
| `origin_directory` | Where the session started, when it differs from the current working directory |
| `username` | Username of the session owner |
| `title`, `title_source` | Title (`auto`/`manual`); observed `null` while a session is untitled |
| `child_sessions` | Optional child-session links, as in legacy |
| `loops` | Optional loop metadata |
| `experiments` | Optional experiment flags |
| `config` | `{ "active_model", "model_name" }` — changelog v3.0.1: "Session meta.json records the active model and provider model name for Unified Harness sessions" |
| `bumped_at`, `pinned_at`, `archived_at`, `unseen_at`, `seen_at` | Session-list bookkeeping timestamps |
| `import_provenance` | Optional metadata for sessions imported from another AI assistant |
| `created_worktree` | Optional worktree association |

Store-internal metadata lives in the generation's `runtime-state.json`
(`RuntimeStateV3.session_metadata` → `SessionMetadataV1`: `cwd`, `origin_cwd`,
`active_model`, ...), not in `meta.json`.

### Recovery Journal (`journal/*.jsonl`)

One JSON object per line; each record carries `sequence`,
`record_sha256`, `previous_record_sha256` (a hash chain), and
`recovery_journal_record_version: 1`. There is **no plain `messages.jsonl`** —
the transcript is embedded in journal records.

Observed record types (payload `type` field):

| Record type | Payload keys | Role |
|-------------|--------------|------|
| `command_reserved` | `method` (e.g. `turn/start`), `params`, `params_sha256`, `client_command_id`, `abandon_on_restart` | Reserved client command (turn start) |
| `core_input` | `input` (command with content blocks), `checkpoint_*`, `transition_*` | Input handed to the core (user message content) |
| `action_intent` | `kind` (`completion`, `tool`, `filesystem`, `hook`), `action_id`, `lease_id`, `request`, `request_sha256`, `recovery_mode` | Outbound action: LLM call or tool call |
| `action_result` | `action_id`, `result`, `state` (e.g. `succeeded`) | Result of the matching `action_intent` (assistant content, tool output) |
| `projection_delta` | `delta`, `watermark` | Public session-state projection update |
| `callback_registered` / `callback_resolved` | `callback_id`, `kind` (e.g. `approval`), `routing` / `result`, `state` | Approval and question round-trips |

Message content inside these records uses OpenAI-style roles
(`user`/`assistant`/`tool`/`system`) with content-block arrays
(`{ "type": "text", "text": ... }`, plus `_meta` and `annotations`).

### Interop History (Transcript Schema)

`_storage.py` defines a stable interop history schema used by
`committed_history()` / `CommittedHistoryV1`:

- `InteropUserMessageV1` — `role: "user"`, `content[]` blocks
- `InteropAssistantMessageV1` — `role: "assistant"`, `parts[]` where each part is
  `content` (a block), a reasoning part, or a model tool-call part
- `InteropToolMessageV1` — `role: "tool"`, `tool_call_id`, `name`,
  `outcome: "success" | "failure"`, `content[]` blocks
- `InteropSystemMessageV1` — `role: "system"`

Generations written before store minor 3 could carry a standalone
`interop_export` document in their manifest; from minor 3 the interop history is
re-derived from checkpoints and payloads live in the shared chunk pool
(`manifest.interop_export` is `null` in current generations).

### Generation Snapshots & Chunks

Each `generations/<16-digit>/manifest.json` (`GenerationManifestV1`) references
its `checkpoint.json`, `runtime-state.json`, `projection-state.json` (format
`harness.public-session-state/v1`), and the journal segment it supersedes, with
SHA-256 integrity hashes and optional chunk references per file. Payloads
larger than the ~64 KB chunk target are sealed into `chunks/<sha256>.json` and
referenced from the manifests; large tool outputs also spill to
`tool-results/<name>.json`. A parser must therefore expect **indirect content**
resolved via manifest chunk references, not inline records only.

### Store Minor Version History (from source comments)

- 2: projection deltas; 3: checkpoint-derived interop exports; 4: chunked
  transcripts; 5: checkpoint capability baselines; 6: self-describing
  reservations and abandoned receipts; 7: checkpoint configuration baselines
  and recorded transition shapes; 8: pruned request/result bodies on settled
  actions and pooled capability catalogs; 9: atomic session relocation and
  system-instruction baselines

### Sessions Chronicle Unified Reader

The read-only reader in `crates/core/src/parsers/mistral_vibe_unified/` follows
the `CURRENT` pointer to its manifest, validates and loads the projection and
referenced history chunks, then streams and replays the journal suffix. It
checks canonical pointer/manifest bytes, digests, sequence/hash chaining, and
projection operations; a stability check guards the read against publication
while Vibe is writing. The reader does not acquire Vibe leases or locks and
never writes to the source store.

An unstable read is retried on a later indexing pass: the first pass of a
consecutive unstable sequence is deferred quietly, and an indexing diagnostic
is reported from the second consecutive unstable pass onward. Only strictly
consecutive unstable outcomes accumulate. Any other observed outcome for the
session path — a successful index, a current-signature skip, a same-ID
collision, a corruption/unsupported/missing-`CURRENT` diagnostic, or a
confirmed deletion — breaks the sequence, so the next unstable pass is deferred
again as a new first occurrence. These transient counters live in an explicit
in-memory indexing context tied to one database (retained by the indexing
worker across indexer recreations, cleared only by a committed full clear, and
reset by an application restart); they are never persisted and never shared
across independently created indexer contexts.

The byte-level integrity rules are pinned in plan facts **C** and **E**. For
the projection/runtime documents and pooled chunk documents, the reader hashes
the raw stored bytes after removing exactly one required final LF; it does not
re-serialize or re-canonicalize those document bodies. `CURRENT` and the
manifest, in contrast, are checked for canonical JSON encoding (and the
manifest digest is checked against its canonical body).

Each journal record must be a canonical JSON record terminated by LF. To
calculate `record_sha256`, omit the entire last
`,"record_sha256":"<64-hex-digest>"` field—including its leading comma, key,
digest value and closing quote—from the record bytes, then SHA-256 the remaining
bytes. The omitted value must be 64 hexadecimal characters and match the
record's `record_sha256`. The reader also validates consecutive sequence
numbers and `previous_record_sha256` chaining. A final journal fragment without
LF is ignored, not parsed or replayed.

The implementation follows pinned upstream facts **E–K** in
`docs/superpowers/plans/2026-10-23-mistral-vibe-unified.md`: E, journal record
validation and chaining; F, projection replay operations and watermarks; G,
snapshot envelope; H, entry shapes; I, skill invocation display; J,
deterministic child identity (`sha256(parent \0 action_id)` through v3.0.4;
v3.1.0 adds `\0 admission_sequence`, supported through explicit child IDs — see the 2026-11-09
format-watch note above); K, offloaded large tool-result resolution.
`checkpoint.json` is not read. Neither are `scheduled-loops.json`, the sibling
`.session-index.json` catalog, or `scratchpad/`.

Only first-level Unified subagent sessions are supported. A verified child whose
parent is itself a known Unified subagent is rejected, regardless of discovery
order; an already indexed orphan is removed (including contents, signature and
incoming links) when its parent is later revealed to be a subagent. An absent
parent cannot establish invalid ancestry: the orphan must remain indexable until
that evidence exists. Ancestry/cleanup is scoped to verified candidates and
owned Unified rows in the same source root; legacy nested-child behavior is
unchanged. Unknown minor-9 state variants (including `pending` effect states)
are unsupported rather than presented as successful activity.

Projection history entries are `message`, `reasoning`, `effect`, `checkpoint`,
`notice`, and `callback`; any other type is unsupported. `notice` and
`callback` entries are skipped. A `callback` entry is a settled question that
Vibe keeps in history (`detail.kind` `user_input`, `state.status` `answered`).
Its question and answer already reach the transcript through the related
`ask_user_question` tool call effect.

#### Reader Semantic Version and Incremental Invalidation

`UNIFIED_READER_VERSION` in
`crates/core/src/parsers/mistral_vibe_unified/signature.rs` is a monotonically
increasing revision of **Sessions Chronicle's reader semantics**, not a Vibe
storage revision or an application release number. Its value is stored in
`UnifiedSignature.reader_version` in the `vibe_unified_signatures` table.

Increment it when a parsing, journal-replay, conversion, validation, or
freshness change requires **already indexed stores to be reprocessed even when
their source files have not changed**. For example, corrected transcript
mapping or stricter validation of previously accepted content must not leave
an old successful signature silently skipping the affected store. Do not bump
it for behavior-preserving refactors, optimizations, documentation, or test-only
changes. Add or update a regression proving that an old reader-version
signature is no longer current. Version **2** invalidates signatures predating
the journal-digest, state-union, and identity-validation fixes. Version
**6** re-reads stores rejected for the 3.1.4 `resumed` checkpoint and hides
user messages a hook skipped.

A stored version unequal to the current constant makes `is_current()` return
`false`. The next incremental pass retries those Unified stores through the
normal reader; no global database clear is required and other AI assistants
are not forced to reindex. Successful publication atomically updates session
contents and the signature while preserving favorites. A failed or deferred
read keeps the previous indexed snapshot and signature, so a later pass can
retry. Source stores remain read-only.

Keep these version domains separate:

| Version | Purpose |
|---|---|
| Vibe `store_format` / `store_format_minor` (reader accepts 9 and 10; 8 and 11+ rejected) | Which upstream on-disk format the reader accepts. |
| `UNIFIED_READER_VERSION` (currently 6) | Whether a prior successful Unified read may still be skipped. |
| SQLite schema version | Structure of Sessions Chronicle's index database; changing reader semantics alone does not require a schema migration. |

---

## Storage & File Naming (Legacy, ≤ 2.x)

| Field   | Value |
|---------|-------|
| **Path** | `~/.vibe/logs/session/session_YYYYMMDD_HHMMSS_<shortid>/` |
| **Pattern** | `session_YYYYMMDD_HHMMSS_<shortid>/` (directory) |
| **Example** | `session_20260123_174305_64883c86/` |
| **Format** | Directory-based: `meta.json` + `messages.jsonl` |

The default path can be overridden via:
- `VIBE_HOME` environment variable
- `session_logging.save_dir` in `config.toml`

**Path encoding:**

```
~/.vibe/logs/session/session_20260123_174305_64883c86/
                    └──────────────┬──────────────┘
                       timestamp + session id prefix
```

---

## Session Directory Structure (Legacy, ≤ 2.x)

```
session_YYYYMMDD_HHMMSS_<shortid>/
├── meta.json        # Session-level metadata, timestamps, config snapshot
├── messages.jsonl   # OpenAI-style chat transcript (one message per line)
└── agents/          # Present only when the session spawned sub-agents
    └── <agent>_YYYYMMDD_HHMMSS_<shortid>/
        ├── meta.json
        └── messages.jsonl
```

Each spawned sub-agent (via the `task` tool) is logged as its **own**
self-contained session directory under the parent's `agents/` folder, named
with the agent profile as prefix (for example `comique_20260609_121044_57ffdbcd/`).
The parent/child relationship is encoded by this directory layout, **not** by a
metadata field. See [Threading](#threading).

---

## `meta.json` Format (Legacy, ≤ 2.x)

Session-level metadata:

| Field | Description |
|-------|-------------|
| `session_id` | UUID |
| `parent_session_id` | Optional generic session-lineage field used by Vibe for flows such as forks/resets. Sub-agent children created by the `task` tool do **not** set it; their parent linkage is directory-based instead — see [Threading](#threading) |
| `start_time` | ISO-8601 string |
| `end_time` | ISO-8601 string |
| `environment.working_directory` | Working directory |
| `git_commit` | Optional git commit hash |
| `git_branch` | Optional git branch name |
| `username` | Username of the session owner |
| `title` | First ~50 chars of the first user message |
| `title_source` | How the title was set: `auto` or `manual` |
| `total_messages` | Count of all non-system messages |
| `stats` | Token usage, tool call counters, other session metrics |
| `tools_available` | Set of tools available to the agent for the session |
| `config` | Optional config snapshot: `active_model`, `providers`, `models` arrays |
| `agent_profile` | Optional selected profile/override metadata. On sub-agent child sessions, `agent_profile.name` holds the agent name (e.g. `"comique"`) used to pair the child with the parent's `task` call — see [Threading](#threading) |
| `child_sessions` | Optional list of `ChildSessionLink` objects (`session_id`, `tool_call_id`, `agent`, `relative_path`) providing deterministic parent→child subagent linkage — see [Threading](#threading). Added conditionally by `persist_child_sessions()` |
| `last_message_fingerprint` | SHA-256 of the last persisted non-system message; used internally for incremental append detection. Not parser-relevant |
| `system_prompt` | System message object (`{"role": "system", "content": "..."}`) — moved here from `messages.jsonl` |
| `loops` | Optional; agent loop metadata (added conditionally) |
| `experiments` | Optional; experiment flags (added conditionally) |

Upstream type: `SessionMetadata` in `vibe/core/types.py`. `child_sessions` uses the `ChildSessionLink` type (same module). The metadata dump in `_save_interaction_sync` (`session_logger.py`) merges the `SessionMetadata` model fields with runtime-only fields (`stats`, `tools_available`, `config`, `agent_profile`, `system_prompt`, `total_messages`, `last_message_fingerprint`).

**Model metadata** is session-level via `meta.json.config` snapshot when present
(`config.active_model`, plus `config.providers`/`config.models`).
Requires session logging metadata output — minimal/older logs may omit full config snapshot.

### Token Usage / Stats (Optional)

`meta.json.stats` is optional and can be `null` in minimal/older logs or when configured without stats.
When present, it provides **session-level token totals** plus **last-turn metrics**.

Upstream type: `AgentStats` in `vibe/core/types.py`.

Token totals:

- `session_prompt_tokens`, `session_completion_tokens`
- `session_cached_tokens` (provider cache-hit tokens, added v2.23.2)
- `session_total_llm_tokens` (computed)
- `context_tokens`, `last_turn_prompt_tokens`, `last_turn_completion_tokens`, `last_turn_cached_tokens`, `last_turn_total_tokens` (computed)

Tool-call counters (per session):

- `tool_calls_agreed`, `tool_calls_rejected`, `tool_calls_hook_denied` (added with hooks graduation), `tool_calls_failed`, `tool_calls_succeeded`

Performance metrics:

- `steps`, `tokens_per_second`, `last_turn_duration`

Pricing:

- `input_price_per_million`, `output_price_per_million`
- `cached_input_price_per_million` (optional, added v2.23.2)
- `session_cost` (computed)

Example (abridged):

```json
{
  "stats": {
    "session_prompt_tokens": 115968,
    "session_completion_tokens": 262,
    "session_total_llm_tokens": 116230,
    "last_turn_prompt_tokens": 10222,
    "last_turn_completion_tokens": 41
  }
}
```

Current observed limitation:

- Cache-token counters (`session_cached_tokens`, `last_turn_cached_tokens`, `cached_input_price_per_million`) were added in v2.23.2; older logs will not have them. The parser does not currently read them.
- No separate reasoning-token counter exists in `stats`; current logs expose aggregate prompt/completion (and now cached) totals only.
- Reasoning content itself is available per-message via `reasoning_content` on assistant messages (see above), but is not reflected as a separate token counter in `stats`.
- Cost is exposed as aggregate `session_cost` plus per-million unit pricing (`input_price_per_million`, `output_price_per_million`, `cached_input_price_per_million`); there is no per-turn cost breakdown.

---

## `messages.jsonl` Format (Legacy, ≤ 2.x)

OpenAI-style chat transcript. One JSON object per line.

Messages do not include a normalized model identifier field.

### User / Assistant Messages

```json
{ "role": "user", "content": "Help me refactor this function" }
{ "role": "assistant", "content": "Sure, here's how we can refactor it..." }
```

**System messages are not written to `messages.jsonl`.** They are filtered out by the session logger and stored in `meta.json` under the `system_prompt` key.

**Optional message fields** (nullable, excluded from serialization when absent):

| Field | Present on | Notes |
|-------|-----------|-------|
| `message_id` | `user`, `assistant` | Auto-generated UUID per message; absent on `tool` role |
| `images` | `user`, `assistant` | Attached image content, when present |
| `injected` | any | Marks a message injected by the runtime (e.g. compaction summaries) rather than typed by the user |
| `reasoning_content` | `assistant` | Thinking/reasoning block content (reasoning-capable models) |
| `reasoning_payloads` | `assistant` | Structured reasoning block payloads (`list[dict]`); supplements `reasoning_content` |
| `reasoning_message_id` | `assistant` | Auto-generated UUID for the reasoning block when reasoning is present |
| `tool_result` | `tool` | Optional `PersistedToolResult` object (`output` dict, `duration`, `cancelled`, `presentation`) providing structured tool output alongside the plain `content` string |
| `context_boundary` | any | Set to `"compaction"` on messages that mark a context-compaction boundary; absent on normal messages |
| `user_display_content` | `user` | Optional display-form content for the user message |
| `input_text` | `user` | Optional raw input text |
| `resources` | `user` | Optional list of `UserResource` attachments |
| `manual_shell` | any | Optional `ManualShellContext` for manual shell operations |

Upstream type: `LLMMessage` in `vibe/core/types.py` (Pydantic model, `extra="ignore"`).

> **Note:** Earlier versions of this document listed `reasoning_signature` and
> `reasoning_state` as optional `assistant` fields. These do not exist in the
> upstream `LLMMessage` type as of v2.24.1 (commit `4530b9ce`); they may have been
> inferred from a now-stale sample. The confirmed reasoning fields are
> `reasoning_content`, `reasoning_payloads`, and `reasoning_message_id`.

### Assistant Message with Tool Calls

```json
{
  "role": "assistant",
  "tool_calls": [
    {
      "id": "abc123",
      "index": 0,
      "type": "function",
      "function": {
        "name": "bash",
        "arguments": "{\"command\":\"ls -la\"}"
      }
    }
  ]
}
```

### Tool Result Message

```json
{
  "role": "tool",
  "name": "bash",
  "tool_call_id": "abc123",
  "content": "stdout: ...\n\nstderr: ...\nreturncode: 0"
}
```

Tool call correlation: `tool_calls[*].id` → `tool_call_id`.
Arguments are stored as JSON-encoded strings (`tool_calls[*].function.arguments`).

> **Note (Vibe ≥ 2.14.0):** the changelog reports a new tool-call format for the
> `read` tool and the file `edit` tool, and `write_file` is now create-only. This
> affects the JSON shape inside `tool_calls[*].function.arguments`. The Sessions
> Chronicle parser stores arguments as an opaque string, so indexing is
> unaffected; the concrete argument schema has not yet been captured from a real
> session.

---

## Threading (Legacy, ≤ 2.x)

Linear message list in `messages.jsonl`.
Tool calls are embedded in assistant messages and resolved by subsequent `tool` role messages.

### Sub-agents

A session delegates work to a sub-agent through the **`task` tool call**, whose
JSON arguments carry the agent name and the delegated prompt:

```json
{
  "role": "assistant",
  "tool_calls": [
    {
      "id": "YuV7lzFC6",
      "type": "function",
      "function": {
        "name": "task",
        "arguments": "{\"task\": \"Review the README\", \"agent\": \"comique\"}"
      }
    }
  ]
}
```

The `agent` argument is optional in upstream `TaskArgs`; when omitted, Vibe uses
the built-in `explore` subagent.

The sub-agent's final response comes back as the matching `tool` result
(`tool_call_id == "YuV7lzFC6"`), while its **full transcript** is logged as a
separate child session directory under `<parent>/agents/<agent>_*/`.
The persisted tool-result content is Vibe's plain-text rendering of `TaskResult`
(`response`, `turns_used`, and `completed`); Sessions Chronicle stores that full
content as the subagent result summary.

For sub-agents created by `task`, linkage is **directory- and name-based**;
`meta.json.parent_session_id` is not set on the child and carries no sub-agent
linkage:

- The child knows its parent because it lives under `<parent>/agents/`.
- A parent `task` call is paired to a child by matching the call's `agent`
  argument against the child's `agent_profile.name`.

Since v2.0.0, `meta.json.child_sessions` provides an optional **deterministic**
linkage: each `ChildSessionLink` entry carries the child's `session_id`, the
parent's `tool_call_id`, the `agent` name, and an optional `relative_path`.
When present, this allows exact pairing of `task` calls to children — including
parallel same-profile calls — without relying on chronological ordering.
Sessions Chronicle's parser does not currently read `child_sessions` and falls
back to the directory- and name-based heuristic described below.

Vibe does not persist the parent tool-call id in the child metadata. Sessions
Chronicle therefore pairs repeated calls to the same agent profile with child
directories in chronological order. This is deterministic for sequential calls,
but remains a best-effort heuristic when same-profile `task` calls execute in
parallel.

No inline sub-agent transcript model exists within a single `messages.jsonl`;
the child transcript is always a distinct session file.

The generic `parent_session_id` field has a separate meaning in upstream Vibe:
it can identify lineage for forked or reset sessions. Sessions Chronicle does
not treat that field alone as proof that a session is a sub-agent.

---

## Skills / Slash Commands

Mistral Vibe skills are discovered from skill directories and surfaced to the
AI assistant through the system prompt. In sampled logs, skill loading does
**not** use a dedicated native skill event, but two distinct persisted patterns
were observed.

### Upstream Behavior

Primary source findings:

- `vibe/core/system_prompt.py` injects an `<available_skills>` section with
  skill `name`, `description`, and `path`, plus the instruction to read the
  full `SKILL.md` when a task matches a skill.
- `vibe/cli/textual_ui/app.py` exposes `/<skill-name>` completions for
  `user_invocable` skills.
- That same handler only matches the **exact** skill name after the slash:
  - `/<skill-name>` is intercepted client-side and replaced with the full
    `SKILL.md` body as the outgoing user message
  - if the user types additional arguments (for example `/learn-rust path B`),
    the input falls through as a normal user message instead of being
    intercepted as a dedicated slash command action
- `vibe/core/session/session_logger.py` persists only generic `LLMMessage`
  entries and ordinary `tool_calls`.

### Observed Local Session Pattern

Observed on session `5ef4776f-7545-4e13-a25d-0ce2eb58a0ac`
(`session_20260311_113459_5ef4776f/`) for the exact slash-command path:

```json
{"role":"user","content":"---\nname: learn-rust\ndescription: ..."}
{"role":"assistant","tool_calls":[
  {"function":{"name":"read_file","arguments":"{\"path\": \"skills/learn-rust/PATHS.md\"}"}}
]}
```

Observed on session `b6999d83-6ddd-48ec-9766-fb12395b1158`
(`session_20260304_125746_b6999d83/`) for the slash-with-arguments path:

```json
{"role":"user","content":"/learn-rust path B (en français)"}
{"role":"assistant","tool_calls":[
  {"function":{"name":"read_file","arguments":"{\"path\": \"skills/learn-rust/SKILL.md\"}"}}
]}
{"role":"tool","name":"read_file","content":"path: .../skills/learn-rust/SKILL.md\ncontent: ---\nname: learn-rust\n..."}
{"role":"assistant","tool_calls":[
  {"function":{"name":"read_file","arguments":"{\"path\": \"skills/learn-rust/PATHS.md\"}"}}
]}
```

### Recommended Detection Heuristic

Best current markers of a **loaded** Mistral Vibe skill:

- Exact `/<skill-name>` path:
  - persisted `role == "user"` message is the full `SKILL.md` body
  - the session title is often derived from that injected content
- Free-form / slash-with-arguments path:
  - assistant `tool_calls[*].function.name == "read_file"`
  - and `tool_calls[*].function.arguments` points to `skills/<skill-name>/SKILL.md`

Useful secondary evidence:

- subsequent reads from the same skill directory (for example `PATHS.md`)
- nearby user message starting with `/<skill-name>`
- `role == "tool"` result containing the resolved `SKILL.md` path and body

What not to rely on:

- the leading slash command alone, unless it resolves to the injected
  `SKILL.md` body in the persisted `role == "user"` message
- `meta.json.tools_available`
- any dedicated native skill `tool call` marker, because none was observed in
  sampled local logs or in the upstream session schema

---

## Input History (Not a Session Log)

`~/.vibe/vibehistory` stores a JSONL list of user inputs for prompt recall.
It does **not** contain the full assistant/tool transcript.

---

## Parser Behavior (Sessions Chronicle)

Current implementation: `crates/core/src/parsers/mistral_vibe.rs` (legacy
format only; discovery in `crates/core/src/database/indexer.rs`)

- Indexes `role == user|assistant` text
- Uses `role == tool` records to complete matching tool calls or subagent results,
  but does not render them as standalone messages
- Indexes assistant `tool_calls` even when assistant text is empty

**Unified store (Vibe 3.x) impact:** discovery (`next_vibe_session_path` in
`crates/core/src/database/indexer.rs`) requires both `meta.json` and
`messages.jsonl` in a directory. Unified session directories have `meta.json`
but no `messages.jsonl`, so **all Vibe 3.x sessions are silently skipped** —
pre-3.x sessions keep indexing unchanged, and nothing is misindexed, but no
session created since Vibe 3.0.0 (2026-10-15) is visible. Supporting the unified
store requires a new reader (journal + generation snapshots + chunk
references); see [Unified Session Store (Vibe 3.x)](#unified-session-store-vibe-3x).

**Title extraction:** First `messages.jsonl` entry where `role == "user"` and `content` is non-empty.

**Timestamp parsing:**

- `start_time`: from `meta.json.start_time`
- `last_updated`: from `meta.json.end_time` (fallback to `start_time`)

**Content extraction:**

```rust
fn extract_vibe_content(event: &Value) -> Option<String> {
    event.get("content")?
        .as_str()
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
}
```

**Tool call handling:**

- Tool calls appear on assistant messages under `tool_calls[]`
- Tool outputs are separate messages with `role == "tool"` and `tool_call_id` matching the call id
  (`name` may be present depending on producer)
- Arguments are stored as JSON-encoded strings (`tool_calls[*].function.arguments`)
- Current parser behavior: indexes assistant `tool_calls[]` entries and correlates
  `role == "tool"` outputs by `tool_call_id`; uncorrelated outputs are skipped

**Sub-agent handling:**

- A child session is detected when its directory's parent is named `agents/`;
  `parent_session_id` is then derived from the grandparent `meta.json` and the
  session is marked `is_subagent`.
- The indexer descends into `<session>/agents/` so each child is indexed as its
  own (hidden) session.
- A `task` tool call is surfaced as a navigable **subagent** transcript item
  (not a plain tool call). Its `child_session_id` is resolved at parse time by
  pairing the call's `agent` argument with a child under `agents/`
  (by `agent_profile.name`, chronological best-effort pairing for repeats); the
  `tool` result is captured as the subagent's `result_summary`.
- A missing `task.agent` argument is normalized to upstream's default
  subagent, `explore`. (Note: the v2.24.1 "Default agent renamed to `ask`"
  changelog entry refers to the main-session default agent, not the `task`
  tool's subagent default — `TaskArgs.agent` still defaults to `"explore"`.)
- `meta.json.child_sessions` (`ChildSessionLink[]`) can provide deterministic
  `tool_call_id` → `child_session_id` pairing, but the parser does not
  currently read it; it falls back to the directory-based heuristic above.
- Generic `meta.json.parent_session_id` lineage is not interpreted as subagent
  linkage.

**Fields not currently read by the parser:**

- `meta.json.child_sessions` — deterministic subagent linkage (see above)
- `meta.json.stats.session_cached_tokens` / `last_turn_cached_tokens` — cache
  token counters (added v2.23.2)
- `messages.jsonl` `tool_result` — structured `PersistedToolResult` with
  `output`, `duration`, `cancelled`
- `messages.jsonl` `context_boundary` — compaction boundary marker
  (`"compaction"`)

**Streaming:** Use `BufReader` line-by-line iteration on `messages.jsonl` —
do not load entire JSONL into memory.

---

## Primary Sources

- [Mistral Vibe Repository](https://github.com/mistralai/mistral-vibe)
- [Mistral Vibe session logger (`meta.json` + `messages.jsonl` + config dump)](https://github.com/mistralai/mistral-vibe/blob/main/vibe/core/session/session_logger.py)
- [Mistral Vibe `task` tool (subagent trace location and agent-prefixed directory naming)](https://github.com/mistralai/mistral-vibe/blob/main/vibe/core/tools/builtins/task.py)
- [Mistral Vibe `TaskArgs` / `TaskResult` types (default agent = `"explore"`)](https://github.com/mistralai/mistral-vibe/blob/main/vibe/core/subagents.py)
- [Mistral Vibe builtin agent profiles (`BuiltinAgentName`, `AgentProfile`)](https://github.com/mistralai/mistral-vibe/blob/main/vibe/core/agents/models.py)
- [Mistral Vibe session loader (filename constants `METADATA_FILENAME` = `meta.json`, `MESSAGES_FILENAME` = `messages.jsonl`)](https://github.com/mistralai/mistral-vibe/blob/main/vibe/core/session/session_loader.py)
- [Mistral Vibe message/session models (`SessionMetadata`, `LLMMessage`, `AgentStats`)](https://github.com/mistralai/mistral-vibe/blob/main/vibe/core/types.py)
- [Mistral Vibe CHANGELOG (verified through 3.0.4, 2026-11-02)](https://github.com/mistralai/mistral-vibe/blob/main/CHANGELOG.md)
- [Vibe v3.0.3 `STORE_FORMAT_MINOR = 10`](https://github.com/mistralai/mistral-vibe/blob/v3.0.3/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_storage.py)
- [Mistral Vibe unified session store (`STORE_FORMAT`, `CurrentPointerV1`, `GenerationManifestV1`, `RuntimeStateV3`, interop history)](https://github.com/mistralai/mistral-vibe/blob/main/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_storage.py)
- [Mistral Vibe unified session catalog (`.session-index.json`, journal path pattern)](https://github.com/mistralai/mistral-vibe/blob/main/harness/runtimes/python/python/mistralai_vibe_local_harness/vibe/_session_catalog.py)
- [Mistral Vibe Configuration Docs](https://docs.mistral.ai/mistral-vibe/introduction/configuration)
- [Mistral Vibe system prompt skill section (`<available_skills>`)](https://github.com/mistralai/mistral-vibe/blob/main/vibe/core/system_prompt.py)
- [Mistral Vibe CLI skill slash-command handler](https://github.com/mistralai/mistral-vibe/blob/main/vibe/cli/textual_ui/app.py)
