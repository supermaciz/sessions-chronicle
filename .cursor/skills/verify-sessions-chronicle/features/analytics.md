# Analytics

Analytics shows overview counts for the indexed sessions in a separate workspace from the session list.

## Sub-features

- `analytics-open` switches from Sessions to Analytics.
- `analytics-overview` shows the overview counts after indexing.
- `analytics-return` switches back to the session list.

## How to get to it (user POV)

- Choose the `Analytics` tab in the header.
- Choose the `Sessions` tab to return to the list.

## Driving it with control-sessions-chronicle

Preconditions:

- `control-sessions-chronicle doctor` prints `ok: yes`. Indexing has finished, so Analytics is not stuck on `Loading analytics`.
- The current workspace is Sessions.

- **Open Analytics.** Choose the `Analytics` tab. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "page tab" --name "Analytics"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "Total sessions"`. The overview label is visible.
- **Read the count.** Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle snapshot --path -` and read the label near `Total sessions`. Then run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle sql "SELECT COUNT(*) FROM sessions WHERE is_subagent = 0"`. The overview is showing indexed sessions, and the query is the second view of that index. Do not require the two numbers to be identical if subagent rows are excluded from one of them; record both.
- **Return to Sessions.** Choose the `Sessions` tab. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle click --role "page tab" --name "Sessions"`, then `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle wait-for --role label --name "List the crates"`. The session list is back.
- **Proof.** Open Analytics again. Run `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle snapshot --path artifacts/analytics/overview.a11y.txt` and `.cursor/skills/verify-sessions-chronicle/bin/control-sessions-chronicle screenshot --path artifacts/analytics/overview.png`. Both show `Analytics` and `Total sessions`.

## Gotchas

- Opening Analytics before `post_indexing_completion` shows `Loading analytics` or `No analytics yet`. `launch` already waits for indexing; a journey that starts from a half-ready window will not.
- The search toggle is hidden on Analytics. Search journeys start from Sessions.
- `Total sessions` is a label, not the numeric value. The number is a neighboring label. Read it from the snapshot instead of guessing a coordinate.
- The header tabs are `page tab` widgets named `Sessions` and `Analytics`. A `label` with the same text also exists. Click the `page tab`.
