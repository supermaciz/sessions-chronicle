---
name: verify-sessions-chronicle
description: Drive the Sessions Chronicle GTK desktop app the way a user does, against tests/fixtures in an isolated display and data directory. Use when proving session search, filters, session detail, pinning, or the Analytics workspace.
---

# Verify Sessions Chronicle

Sessions Chronicle is a GTK 4 / libadwaita desktop app. This skill drives one window through AT-SPI, with fixture sessions and an empty data directory. The helper is `bin/control-sessions-chronicle`. Run it by that path from the repo root.

The primary surface is the desktop window. `--print-db-path`, `--list-skills`, and `--print-skill` are short CLI commands and do not open a window. The GNOME Shell search provider is a separate process. A `--sessions-dir` instance owns no application bus name, and this skill does not prove Shell search.

This proof runs on the host binary under Xvfb, not inside Flatpak. The stand-in uses the host GTK and libadwaita, the gresource path baked into `$HOME/.local/bin/sessions-chronicle`, and an AT-SPI registry started by the helper because the private session has no systemd user instance. It does not exercise the Flatpak sandbox, portal dialogs, or GNOME Shell. Those steps stay unverified until a Flatpak run covers them. Xvfb has no window manager, so maximize and tile are not representative.

## Launch

From the repo root:

```bash
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle launch
```

`launch` refuses to start when that home already has a live instance. A second instance is safe only with a different `SC_VERIFY_HOME` (`/tmp/sessions-chronicle-verify/<name>`). Each home gets its own D-Bus session, X display, and `XDG_DATA_HOME`. The default home is `/tmp/sessions-chronicle-verify/current`.

The binary is `SESSIONS_CHRONICLE_BIN`, otherwise `$HOME/.local/bin/sessions-chronicle`, otherwise `builddir/src/sessions-chronicle`. Fixtures are `SESSIONS_CHRONICLE_FIXTURES`, otherwise `tests/fixtures`. The app is started as:

```bash
sessions-chronicle --sessions-dir tests/fixtures
```

with `GDK_BACKEND=x11`, `GSK_RENDERER=cairo`, `GTK_A11Y=atspi`, `GSETTINGS_BACKEND=keyfile`, and empty `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, and `XDG_STATE_HOME` under the verify home. `--sessions-dir` selects `sessions-override.db` and does not read the user's real assistant directories or `sessions.db`.

The app creates the index itself. Ready means the log contains `post_indexing_completion`, the database file exists under the verify home, and the accessibility tree has the `Sessions` page tab and the `All Sessions` project row. `launch` waits up to 30 seconds for that. A process that merely answers is not ready.

Window controls follow the desktop locale. On this machine they are `Réduire`, `Maximiser`, and `Fermer`. App strings used below were exposed in English.

## Doctor

```bash
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle doctor
```

Run this first whenever the window looks wrong. Exit code `0` requires all of:

- the app pid from this run is alive
- `db_path` ends in `sessions-override.db` and sits inside `data_home`
- `session_rows` is greater than `0`
- the accessibility application is `sessions-chronicle`
- the `Sessions` page tab is present

`doctor` also prints `pinned_rows`, `binary`, `app_id` (the directory name of `db_path`), `display`, and `locale`.

## Drive

Prefer accessible roles and names from the commands below. Do not click by coordinates. The helper fails when a role and name match more than one widget.

Session titles are the inner `list item` and `label` whose name is the first prompt, for example `List the crates`. The outer list row around that item has an empty name. The search field is the only `entry`; its accessible name is empty, and it exists only while search is open. Assistant filters are `check box` widgets named `Claude Code`, `OpenCode`, `Codex`, and `Kimi Code`. Project filters are `list item` widgets named `All Sessions`, `Pinned`, `tmp`, `home`, `alpha`, `beta`, and `Unassigned` when that row is shown.

```bash
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "toggle button" --name "Search sessions"
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle fill --role entry --value "refactor this code"
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "Help me refactor this code"
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --absent --role label --name "List the crates"
```

Search updates after a short debounce. Wait for the label, not a fixed sleep. Clearing the entry, or clicking `Search sessions` again, restores the unfiltered list.

Read the feature map in `features/README.md` before a journey. A proof that uses one entry point does not cover the others listed there.

## Evidence

Write proof under this skill directory, never under the verify home. Relative paths resolve from `.cursor/skills/verify-sessions-chronicle/`.

```bash
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle snapshot --path artifacts/search/results.a11y.txt
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle screenshot --path artifacts/search/results.png
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle sql "SELECT COUNT(*) FROM sessions" "SELECT COUNT(pinned_at) FROM sessions"
```

A UI proof needs both the accessibility snapshot and a screenshot of the app window. The snapshot header records the run id, binary, app id, database path, and locale. The body must show the action's resulting state: for search, the entry text `refactor this code`, the label `Help me refactor this code`, and not the label `List the crates`.

Check side effects with `sql` before and after. Search must leave both counts unchanged. `sql` opens the isolated index read-only. Do not point it at the user's `sessions.db`.

CLI proof for the database path:

```bash
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle cli -- --sessions-dir tests/fixtures --print-db-path
```

Exit code `0`, and stdout is the same `db_path` `doctor` printed. `--sessions-dir` is what selects `sessions-override.db`. Without it, `--print-db-path` prints `sessions.db` in the same data home, which is not the window's index. When `SESSIONS_CHRONICLE_FIXTURES` is set, pass that path instead of `tests/fixtures`. `--list-skills` and `--print-skill query-sessions` also run through `cli --` and do not open a window.

Exercise the real window. Do not mark a journey verified because a unit test or an internal setter passed. Capture the action and the resulting state. Mocks are not used; fixture files are the real session parsers' input.

## Cleanup

```bash
.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle cleanup
```

Cleanup sends `SIGTERM`, then `SIGKILL` if needed, to the process group and the app, AT-SPI launcher, and registry pids recorded for this run. A pid is signaled only when its `/proc` start time still matches the value recorded at launch, so a recycled pid is left alone. The home is deleted only when it resolves to a directory inside `/tmp/sessions-chronicle-verify/`. Cleanup does not kill by process name and does not remove `artifacts/`.

Run cleanup after a failed launch too, so a broken attempt does not leave an X display or a private bus behind.

## Helpers

`bin/control-sessions-chronicle` is the only helper. Invoke it as shown above.

- `launch` starts Xvfb, a private session bus, the AT-SPI registry, and the window, then waits until indexing finished.
- `doctor` is the read-only health check.
- `click --role ROLE --name NAME` activates one accessible. Omit `--name` only when exactly one widget has that role. A widget with an AT-SPI action is activated that way. A session row has no action, so `click` scrolls that widget into view and sends a pointer click to the center of its window rectangle. `click` and `fill` wait up to 5 seconds for the widget to appear.
- `fill --role entry --value TEXT` replaces the entry text. The search entry's name is empty, so omit `--name`.
- `wait-for --role ROLE --name NAME` polls for up to 10 seconds. `--absent` waits until that accessible is gone. More than one match fails the wait; a duplicate is not treated as absent. `--timeout SECONDS` overrides the wait.
- `snapshot --path PATH` writes the named tree. `--path -` prints it.
- `screenshot --path PATH` captures the largest X window owned by this run's pid.
- `cli -- ARGS...` runs the same binary with the isolated environment. Args after `--` are the app's own arguments.
- `sql "QUERY"` runs one or more read-only queries against the isolated index.
- `cleanup` stops this run and deletes its scratch directory.
