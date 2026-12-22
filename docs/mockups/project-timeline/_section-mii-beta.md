## Proposal B (Mii Beta): the day is the row, the session is a file

![A project page with days in the sidebar and one day's sessions in the content area](proposal-b-mii-beta.svg)

**Thesis:** a session is a file one AI assistant wrote, not a unit of work, so index the project by day and show how each day's sessions stopped.

### What is wrong today

- **`last_updated` is not when work happened.** The date filter tests only that column (`date_filter_sql_clause`). The session that ran from 3 to 17 December is missing from a custom range covering 3 December.
- **"Timeline" promises a scale.** There is none here. The page is titled with the project name and the rows with dates, so no new noun reaches the UI.
- **"Filters pane" is the wrong name** once that pane holds history. The tooltip becomes "Show sidebar".

### Behaviour

1. Activating a project pushes its days into the existing sidebar. "All projects" goes back.
2. The newest day opens by default. This answers "where did I leave off?" with no further click.
3. The content area lists that day's sessions in the order they stopped. The last one is expanded: your last message, the assistant's last message, and Resume.
4. Opening a session lands on its first message **of that day**, not on the top of the file.
5. "Previous day" sits at the bottom, so a thin day is never a dead end.

"What happened this week?" is the "Last 7 days" group, the wording the date filter already uses.  
"Same burst?" means same day with no divider between the rows. A silence of 4 hours or more inside a day draws one: "5 hours without messages".

### Data rules

- Take every message of the project's top-level sessions, ordered by `timestamp, id`. A gap of 4 hours or more starts a new burst (`LAG`, then a running `SUM`). Group by burst and session for first time, last time, count and message index range.
- **A burst belongs to the local date it started on.** A fixed 06:00 boundary does nearly as well here (1 burst cut in 323), but it hard-codes one person's bedtime. This rule cuts none.
- There is at most one row per active day, so at most 226 here.
- Row title: the session with the most messages that day.
- Quote: the assistant's last non-empty message that day. If there is none, or the session ended in `error` or `abrupt`, quote your last message, prefixed "You:". Skip system reminders. If nothing remains, show no quote.
- Edit counts and ending icons describe a whole session. Edits show only when the whole session falls on that day; the ending icon shows only on the day holding its last message. Zero is never printed.
- AI assistant filters hide rows but never move a boundary. A banner says "Codex sessions are hidden", with "Show all".

I ran this query on a synthetic database of 904 sessions and 11,990 messages: about 30 ms, and a session resumed 14 days later landed on both days. The real index is untested. Run it in a worker, and load quotes for the selected day only.

### Widgets and files

- `src/ui/project_days.rs` (new): `gtk::ListBox` with `set_header_func` for the groups.
- `src/ui/day_page.rs` (new): `boxed-list` of `AdwActionRow`, plus the expanded last row.
- `crates/core/src/database/project_days.rs` (new): the query and grouping. No migration, no parser.
- `src/ui/sidebar.rs`: wrap in an `AdwNavigationView`. Projects must open on activation; today they react to selection, so arrow keys would push pages.
- `src/ui/session_detail.rs`: add a target message to `SetSession`, mapped through `transcript_items.message_index`. Scrolling to an item already exists.
- `src/app/`: switch the content between `SessionList` and the day page.

All Sessions, Pinned, Unassigned and search results keep the current list. The sort button is hidden on project pages. The date filter stays and filters days, but its preset counts must be hidden there because they use `last_updated`.

### Analytics: remove it

It answers none of the three questions and its user does not use it. Removing it deletes about 2,245 lines of app and core code (view, heatmap, worker, handler, queries, model) and 1,130 lines of dedicated tests. Both view switchers go too. The AppStream metadata must drop its Analytics screenshot.

Ship the removal separately, so it can be reverted alone.

### Accessibility and keyboard

- Up and Down move between days and the content follows. Enter moves focus to the day's last session.
- Enter on a session opens it. Escape returns to the same row, then to the day list, then to all projects.
- Each day row needs one spoken label: "Thursday 17 December, 21:53 to 02:54 on Friday, 8 sessions, OpenCode, Codex, Claude Code".

### Scale and width

- **20 sessions:** a handful of days. The gain over a flat list is small.
- **900 sessions:** at most 226 light rows, against 904 today.
- **Narrow:** the sidebar becomes an overlay and the newest day stays visible. The collapse breakpoint must rise from 400sp to about 700sp, which also affects All Sessions. Message counts move under the title.

### Honest costs

- Two list designs coexist: flat list and day page.
- Per-day counts add up to more than the project's session count.
- Sidebar navigation, focus return and saved selection are the risky part, not the SQL.
- 4 hours fits one maintainer's data.

### Strongest objection

You see one day at a time. Scanning a week takes several arrow presses, and the sidebar shows only one title per day. A flat list with day headers shows every title at once and costs much less. If scanning titles matters more than reading how work ended, Proposal A wins.

**Complexity: L**, in three pull requests: remove Analytics (S), query plus day page (M), sidebar navigation and landing on a message (M).
