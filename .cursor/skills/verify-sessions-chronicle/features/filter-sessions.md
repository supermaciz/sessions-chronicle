# Filter sessions

Filters narrow the list by AI assistant, project, or date without changing the index.

## Sub-features

- `filter-assistant` hides sessions from one assistant.
- `filter-project` shows only the sessions for one project row.
- `filter-date-open` opens the date popover on its preset list.
- `filter-reset` returns to every assistant, All Sessions, and Any time.

## How to get to it (user POV)

- Use the checkboxes under `AI Assistants`: `Claude Code`, `OpenCode`, `Codex`, and `Kimi Code`. They start checked.
- Choose a row under `Projects`: `All Sessions`, `Pinned`, a project name such as `alpha`, or `Unassigned` when that row is shown.
- Choose the date button named `Filter by date (Ctrl+Shift+D)`.

## Driving it with control-sessions-chronicle

Preconditions:

- `control-sessions-chronicle doctor` prints `ok: yes`.
- Search is closed.
- The labels `Help me refactor this code` and `List the crates` are both present.
- Record `session_rows` and `pinned_rows` from `doctor`.

- **Hide one assistant.** Clear the `Claude Code` checkbox. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "check box" --name "Claude Code"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --absent --role label --name "Help me refactor this code"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "List the crates"`. The Claude Code prompt is gone and the Codex prompt remains.
- **Show one project.** Choose `alpha`. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "list item" --name "alpha"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --absent --role label --name "List the crates"`. The Codex row leaves the list. `doctor`'s `session_rows` stays the same because the index did not change.
- **Open the date popover.** Choose the date button. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "toggle button" --name "Filter by date (Ctrl+Shift+D)"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "Any time"`. The presets `Any time` and `Today` are visible.
- **Reset.** Check `Claude Code` again, choose `All Sessions`, and leave the date on Any time. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "check box" --name "Claude Code"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "list item" --name "All Sessions"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "List the crates"`. Both fixture prompts are listed again.
- **Confirm the index is unchanged.** Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle sql "SELECT COUNT(*) FROM sessions" "SELECT COUNT(pinned_at) FROM sessions"`. Both numbers match the counts recorded from `doctor`.

## Gotchas

- Assistant checkboxes start checked. The first click turns one off.
- `alpha` is a project with one fixture session. `List the crates` belongs to another project, so it disappears under `alpha` even when Codex stays checked.
- `Today` is a poor success check for these fixtures. Their timestamps are not the current day, so Today can legitimately show `No sessions match filters`. Open the popover and stop at `Any time` unless the journey's goal is that empty state.
- The date control is both a `button` and a nested `toggle button` with the same name. Click the `toggle button`.
- Project rows include an outer list item with an empty name. Click the `list item` whose name is the project, such as `alpha`.
- Filters do not delete sessions. A change in the sql counts means the journey did more than filter.
