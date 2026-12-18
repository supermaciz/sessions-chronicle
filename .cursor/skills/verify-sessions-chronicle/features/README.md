# Sessions Chronicle verification map

This directory is the maintained source for verifying the user-facing behavior of Sessions Chronicle. Read the index before driving the app, then use the matching feature file as the recipe.

## Baseline preconditions

- Launch with `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle launch` so the window uses `tests/fixtures` and an empty data directory.
- Leave `SC_VERIFY_HOME` unset unless a second instance is required. The default home is `/tmp/sessions-chronicle-verify/current`.
- Run `control-sessions-chronicle doctor` and require `ok: yes`, an override database inside `data_home`, and `session_rows` greater than `0`.
- Never drive a window this run did not start. Do not point the helper at the user's real `sessions.db`.

## Driving conventions

- Start every recipe from the baseline state unless its preconditions say otherwise.
- Prefer AT-SPI roles and accessible names over pointer coordinates.
- Treat every command as literal. Keep quoted names and flags unchanged.
- Run window actions through `control-sessions-chronicle`.
- Run terminal actions through `control-sessions-chronicle cli --`.
- Restore the unfiltered Sessions list after a journey that changes search, filters, or the open session. Do not remove proof artifacts during cleanup.

## Proof and skip reporting

- Capture the user action and the resulting state, not only the final screen.
- UI proof includes an accessibility snapshot and a screenshot with the Sessions Chronicle window visible.
- CLI proof includes the command, stdout, stderr, and exit code.
- A search or filter proof includes a second read of the index showing session and pin counts unchanged, unless the journey is the pin journey.
- Record the feature ID and entry point used with every artifact.
- Report an unreachable path with the attempted command and the unmet precondition.
- Do not report a skipped entry point as verified through a different path.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph describing the user-visible behavior. It then uses exactly four H2 sections in this order.

1. `Sub-features` lists short IDs with one line for each behavior.
2. `How to get to it (user POV)` lists every user entry point.
3. `Driving it with control-sessions-chronicle` starts with `Preconditions:` and uses labeled bullets that pair each user action with an exact command and observable result.
4. `Gotchas` lists traps that can waste or invalidate a verification run.

Keep implementation details out of the map. Name only user paths, stable handles, required state, commands, and observable proof.

## Features

- [Search sessions](./search-sessions.md) covers opening search, a fixture match, the empty state, and clearing the query.
- [Open a session](./open-session.md) covers opening a result and returning to the list.
- [Filter sessions](./filter-sessions.md) covers assistant checkboxes, project rows, and the date popover.
- [Pin a session](./pin-session.md) covers pinning from the open session and seeing it under Pinned.
- [Analytics](./analytics.md) covers the Analytics workspace after indexing.
