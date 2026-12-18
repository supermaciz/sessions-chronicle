# Open a session

Open a session shows that session's transcript in the same window and lets the user return to the list.

## Sub-features

- `open-row` opens the session whose first prompt is the row title.
- `open-back` returns from that session to the list.

## How to get to it (user POV)

- Choose a session row in the list. The row title is the first prompt, such as `Help me refactor this code`.
- Choose `Go back` in the header to return to the list.

## Driving it with control-sessions-chronicle

Preconditions:

- `control-sessions-chronicle doctor` prints `ok: yes`.
- Search is closed and the label `Help me refactor this code` is present.
- The `Go back` button is not visible on the list.

- **Open the row.** Choose the session titled `Help me refactor this code`. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "list item" --name "Help me refactor this code"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role button --name "Go back"`. The header shows `Go back` and the prompt label remains.
- **Return to the list.** Choose `Go back`. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role button --name "Go back"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --absent --role button --name "Go back"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "List the crates"`. The list is visible again.
- **Proof.** Open the same row again. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle snapshot --path artifacts/open-session/detail.a11y.txt` and `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle screenshot --path artifacts/open-session/detail.png`. Both show `Go back` and `Help me refactor this code`.

## Gotchas

- Click the `list item` named with the prompt, not the outer row. The outer row's accessible name is empty, and a click without `--name` matches more than one list item.
- `Go back` exists only while a session is open. Waiting for it on the list times out.
- Opening a session hides the search toggle. Close the session before a search journey.
- The fixture prompt is also the row title, so the label can be visible both in the list and in the transcript. `Go back` is the sign that the detail view is open.
