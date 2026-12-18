# Search sessions

Search lets a user narrow the session list to prompts that match typed text, see a full empty state when nothing matches, and return to the full list.

## Sub-features

- `search-open` reveals the search field from the header toggle.
- `search-match` keeps a fixture prompt that contains the query and drops an unrelated prompt.
- `search-empty` shows a complete empty state for a query with no matches.
- `search-clear` removes the query and restores the unfiltered list.

## How to get to it (user POV)

- Choose the search toggle in the header. Its accessible name is `Search sessions`.
- With search closed and focus outside the search field, type. The first character opens the same field.

## Driving it with control-sessions-chronicle

Preconditions:

- `control-sessions-chronicle doctor` prints `ok: yes`.
- The unfiltered list contains the labels `Help me refactor this code` and `List the crates`.
- Record `session_rows` and `pinned_rows` from `doctor` before changing the query.

- **Open search.** Choose the header search toggle. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "toggle button" --name "Search sessions"`. An `entry` is present. Its accessible name is empty.
- **Match a prompt.** Type `refactor this code`. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle fill --role entry --value "refactor this code"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "Help me refactor this code"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --absent --role label --name "List the crates"`. The matching label remains and the unrelated label is gone.
- **Confirm the index is unchanged.** Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle sql "SELECT COUNT(*) FROM sessions" "SELECT COUNT(pinned_at) FROM sessions"`. Both numbers match the counts recorded from `doctor`.
- **Empty state.** Replace the query with `zzznomatch-verify`. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle fill --role entry --value "zzznomatch-verify"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "No sessions match search"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --absent --role label --name "Help me refactor this code"`. The empty title is visible and the previous match is gone.
- **Clear the query.** Empty the field. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle fill --role entry --value ""`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "List the crates"`. The unfiltered list is back.
- **Proof.** Repeat the match query, then capture the filtered state. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle fill --role entry --value "refactor this code"`, `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --absent --role label --name "List the crates"`, `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle snapshot --path artifacts/search/results.a11y.txt`, and `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle screenshot --path artifacts/search/results.png`. The snapshot contains the entry text `refactor this code` and the label `Help me refactor this code`, and it does not contain `List the crates`.

## Gotchas

- The search entry does not exist until search is open. `fill` fails before the toggle click.
- The entry's accessible name is empty. Match it by role `entry` only. `fill` fails if more than one entry is present.
- Results update after a short debounce. Use `wait-for`. A fixed sleep can read the previous list.
- `Help me refactor this code` is also in the unfiltered list. Absence of `List the crates` is what shows the filter took effect.
- Typing while the entry already has focus inserts text. The header toggle is the reliable open path.
- Search does not rewrite the index. A change in `session_rows` or `pinned_rows` means the journey touched something else.
