# Pin a session

Pin keeps a session in the Pinned project row and shows the pinned state on the open session. Unpin removes it again.

## Sub-features

- `pin-open` pins the session that is currently open.
- `pin-listed` shows that session under Pinned.
- `pin-undo` unpins it and leaves Pinned empty.

## How to get to it (user POV)

- Open a session, then choose the header pin toggle. Its accessible name is `Pin session (Ctrl+D)` before pinning and `Unpin session (Ctrl+D)` after.
- Choose `Pinned` in the project list to see pinned sessions. The count starts at `0` for a fresh verify home.

## Driving it with control-sessions-chronicle

Preconditions:

- `control-sessions-chronicle doctor` prints `ok: yes` and `pinned_rows: 0`.
- Search is closed and no session is open.
- The label `Help me refactor this code` is present.

- **Open the session.** Choose that row. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "list item" --name "Help me refactor this code"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role button --name "Go back"`.
- **Pin it.** Choose the pin toggle. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "toggle button" --name "Pin session (Ctrl+D)"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role "toggle button" --name "Unpin session (Ctrl+D)"`. The toggle now offers unpin.
- **See it under Pinned.** Return to the list and choose `Pinned`. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role button --name "Go back"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --absent --role button --name "Go back"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "list item" --name "Pinned"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "Help me refactor this code"`. The pinned prompt is listed and the Pinned count label is `1`.
- **Confirm persistence.** Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle sql "SELECT COUNT(pinned_at) FROM sessions"`. The result is `1`.
- **Unpin.** Open the session again and choose the unpin toggle. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "list item" --name "Help me refactor this code"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role "toggle button" --name "Unpin session (Ctrl+D)"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "toggle button" --name "Unpin session (Ctrl+D)"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role "toggle button" --name "Pin session (Ctrl+D)"`. The sql pin count returns to `0`.
- **Proof.** After the pin step and before unpin, capture the Pinned list. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle snapshot --path artifacts/pin-session/pinned.a11y.txt` and `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle screenshot --path artifacts/pin-session/pinned.png`. Both show `Pinned` and `Help me refactor this code`.

## Gotchas

- The pin toggle is absent on the session list. Open a session first. Waiting for `Pin session (Ctrl+D)` on the list times out.
- A fresh verify home has no pins. Reusing a dirty `SC_VERIFY_HOME` can start with `pinned_rows` already above `0`.
- Pin writes `pinned_at` in the isolated index only. `sql` must use the helper so it cannot touch the user's database.
- After unpin, choose `All Sessions` if the Pinned row is still selected, or the list stays empty for a reason other than a failed unpin.
- The right-click row menu also contains `Pin`. The header toggle is the path this recipe drives.
