# Agent skills in Preferences — Design

**Date**: 2026-11-30  
**Status**: Implemented [#237](https://github.com/supermaciz/sessions-chronicle/pull/237) (merged 2026-12-03)  
**Issue**: [#232 — feat: agent skill to query the sessions SQLite database](https://github.com/supermaciz/sessions-chronicle/issues/232)  
**Exploration**: [Agent skill access from the GUI](../../explorations/2026-11-28-agent-skill-access-exploration.md) (proposal B)  
**Builds on**: [Agent skill CLI](2026-11-29-agent-skill-cli-design.md) (shipped in #233)

## Intent

The CLI (`--list-skills`, `--print-skill`) shipped in #233. This design adds the GUI half of #232: a Preferences group from which the user copies a bundled skill, with the exact command that prints the same skill always visible. The app copies text only. It never writes, exports, or installs a file, and it never names a destination.

## Goals

- One row per registry skill in a new **Agent Skills** group.
- **Copy SKILL.md** copies exactly the bytes `--print-skill <name>` prints.
- The row shows the command that works for this build (native, Flatpak, Flatpak Devel).
- The registry carries the schema number shown on the row, and a CI test keeps that number true.

## Non-goals

- `--list-skills` in the UI (it stays in `--help` and the README).
- A preview or Source view of the skill (deferred by the exploration).
- Drag-as-text, a dialog, a primary-menu entry, any file export.
- Wording that names a destination (an assistant, a folder, a file path).

## Approaches

- **A — HIG row in Preferences**: the same structure, with a prettified title, a `$ ` prompt, and no absolute-path fallback.
- **B — Mii Beta row in Preferences** (picked): A plus the edge cases: the raw skill name as title, **Copy SKILL.md**, absolute-path fallback, override-mode line, and per-skill accessible labels.
- **C — dialog with rendered preview**: a new component for an occasional action, and its rendered preview does not show the bytes that get copied.

The exploration's recommendation picked B. It was confirmed on 2026-11-30.

## Design

### Registry (`crates/core/src/skills.rs`)

- Add `schema: i64` to `Skill`. `query-sessions` gets `23`.
- A test asserts that every registry skill's `schema` equals the current database version. Expose `CURRENT_DB_VERSION` from the core crate if needed.
- The schema consistency test also checks the version claims in the embedded skill text against `Skill.schema`, including the prose and the Python helper's version comparison and diagnostic message in `query-sessions`. Updating the registry alone must not let a stale version claim pass CI, even when the SQL remains compatible.
- A test extracts every fenced `sql` block from each skill's `text` and runs it against a freshly migrated, empty database. It binds placeholders with neutral values. A block passes if it prepares and runs without error. Zero rows are fine.

### CLI-independent command builder

A pure function returns the display command for a skill name, based on the build context:

- **Flatpak** (`is_flatpak()` true): `flatpak run <config::APP_ID> --print-skill <name>`. Devel gets the Devel app ID.
- **Native**, when `sessions-chronicle` found on `PATH` resolves (canonicalized) to `std::env::current_exe()`: `sessions-chronicle --print-skill <name>`.
- **Native otherwise** (builddir, `cargo run`): `<absolute current_exe path> --print-skill <name>`, shell-quoted if the path needs it.
- No `$ ` prefix.

The decision logic takes its inputs (flatpak flag, app ID, resolved PATH binary, current exe) as parameters so it is unit-testable. `is_flatpak()` moves out of `src/utils/terminal.rs`'s private scope, or is shared.

### Preferences group (`src/ui/modals/preferences.rs`)

- New `AdwPreferencesGroup` titled **Agent Skills**, placed directly above *Advanced*.
- Description: *"Instructions an AI assistant can follow to read your sessions. Copy one here, or print it with the command shown on its row."*
- One `AdwActionRow` per `SKILLS` entry, not activatable:
  - Title: the raw `name` (`query-sessions`).
  - Subtitle: `gettext(summary) · schema N`, then the command in `<tt>` (markup-escaped), with `subtitle_lines(0)` so it wraps.
  - In override mode, an extra subtitle line: *"Not tied to this window's database. Prefers the stable index by default."*
- This note describes the bundled `query-sessions` discovery policy: copying from a Devel build does not select its index. An explicitly supplied database path or `--sessions-dir` context can select another index, and the skill falls back to Devel when no stable index exists. The copied text remains unchanged.
- Suffixes, in order:
  1. Icon-only flat button `utilities-terminal-symbolic`. Tooltip *Copy command*, accessible label *"Copy command for <name>"*. Toast *"Command copied"*.
  2. Text button **Copy SKILL.md**. Accessible label *"Copy SKILL.md for <name>"*. Copies `skill.text` unchanged. Toast *"Skill "<name>" copied"*.
- Toasts reuse the *Database Location* pattern (2 s timeout on the dialog).

### Wiring

- `PreferencesDialog`'s `Init` becomes a small struct, or a tuple, carrying `db_path` and an `is_override: bool` derived from `--sessions-dir` at startup.

### Docs

- The README section on skills mentions the Preferences group.
- Add a screenshot of the group to the PR.

## Left to the builder

- How to resolve `sessions-chronicle` on `PATH` (manual `PATH` walk vs. an existing helper).
- How to extract SQL blocks and pick bind values for the CI test.
- Exact placement of the shared `is_flatpak()`.

## Verification

- Unit tests for the command builder (Flatpak stable, Flatpak Devel, native on PATH, native off PATH, and PATH resolving to a different installation). Cover executable paths containing spaces, an apostrophe, and shell metacharacters such as `$` and `;`; verify that quoting preserves the exact executable path as one argument without shell expansion or interpretation.
- Registry tests for agreement between the current database version, registry metadata, and embedded skill version claims, plus execution of the SQL blocks.
- Manual check: native run from `builddir`, installed native, and Flatpak Devel. Copy, paste, and run the shown command, then diff its output against the clipboard.
- Manual check of the empty-clipboard-after-quit behaviour on stock GNOME (noted only, no UI).
