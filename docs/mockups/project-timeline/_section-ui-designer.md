## Proposal A: the Sessions list, grouped by day

![Proposal A](proposal-a-hig.svg)

**Thesis:** the project timeline is the existing Sessions list with day headers and better row subtitles, not a new view.

### Behaviour

- **Entry.** Select a project in the sidebar.
- **Day headers.** "Today", "Yesterday", then "Friday 18 December" (plus the year when it differs), with a session count.
- **Day boundary.** A day runs from 06:00 to 06:00, local time. On the measured project, 1 burst of 323 crosses that line, against 70 at midnight. This is the only deviation from convention. The date filter adopts the same cut, so "Yesterday" means the same sessions in both places.
- **Bursts.** They are not drawn. The 06:00 cut keeps a late session of work in one group, and the hours show the gaps inside a day.
- **Session active on several days.** One row, on the day of its last activity.
- **Where did I leave off.** With one project selected, "Recent activity" order, and no search or date filter, the first row gains a "Last reply" line and a Resume button. Selecting another project selects its first row and scrolls to the top.

| Control | Effect on headers |
| --- | --- |
| Recent activity | Grouped by `last_updated` |
| Newest or Oldest | Grouped by `start_time` |
| Most messages, or search by relevance | No headers; rows keep the relative date |
| Search with a date order chosen | Grouped as above |
| Date filter | Fewer groups. It still filters on `last_updated`, so in Newest or Oldest a header can predate the range |
| All Sessions, Unassigned | Grouped; rows keep the project name |
| Pinned | No headers, because it is a set of bookmarks |

**Row subtitle** in a grouped project: `16:07 – 16:15 · 21 messages · 1 edit`. An end that falls on another calendar date names it: `22:38 – Fri 02:54`, or `3 Dec – 22:07` beyond a week. These are first and last activity, not working time, so no duration is shown. A zero activity count stays hidden, as today.

### Data rules

- Grouping needs no new query. `day = (local wall time - 6 h).date()`, applied to the timestamp that drives the sort. Groups are therefore always contiguous.
- `DateFilter::resolve` uses the same shift, for "today" and for both bounds. Share one helper and subtract on the naive local time, so clock changes do not move the cut.
- The last reply is one indexed query for one session: the newest non-empty `assistant` message, skipping system reminders, cut to one line. Fall back to the last `user` message ("You: …"), then to no line.
- No parser change and no migration.

### Widgets and files

- `src/ui/session_list.rs`: `gtk::ListBox::set_header_func`. Headers are not rows, so row indexes, `MoveSelection`, activation and batched reload keep working. Fill the shared day keys before the factory guard drops, then call `invalidate_headers()`. `scroll_row_into_view` must include the header height.
- `src/ui/session_row.rs`: a subtitle mode (grouped or flat, with or without project), and the optional reply line and Resume suffix. Resume reuses `ResumeRequested` and is hidden when `can_resume()` is false.
- `crates/core/src/models/date_filter.rs`: the shared day helper; update `tests/date_filter.rs`.
- `crates/core/src/database/mod.rs`: the last-reply query.
- `src/app/mod.rs`, `init.rs`, `types.rs`: `AdwWindowTitle` with the selected project and the number of sessions listed.
- CSS: one header padding rule, plus `heading`, `dim-label` and `numeric`.

Rejected for now: `gtk::ListView` with a `header_factory`. It virtualises rows but means rewriting the list.

### Analytics position

Remove it, in a separate first commit. A view switcher with one page has no purpose, and the title then says which project is open, even with the sidebar hidden. This deletes about 2,250 lines of app and core code and 1,130 lines of tests. Keep `activity_bar.rs`: the session summary uses it.

### Accessibility and keyboard

- Up, Down, Enter, Escape, Ctrl+F, Ctrl+D and F9 are unchanged. Tab reaches Resume from the first row.
- Screen readers do not tie a `ListBox` header to its rows. Each row needs an accessible description that includes the day.
- The row menu opens only on right-click today. Add Shift+F10 and the Menu key, so Resume is reachable from every row.
- Headers use text weight, not colour, so high contrast needs nothing extra.

### Scale and width

- **20 sessions:** many days hold one row, so headers take a visible share of the list.
- **900 sessions:** about 230 header widgets are added to 904 rows that are already not virtualised. Measure project switching, whose reload is not batched. The date filter is the only day jump.
- **Narrow:** the window cannot go below 710 px, so at normal text size the 400 sp breakpoint never applies. At 710 px the list keeps about 480 px.

### Costs

- "Today" goes stale if the window stays open past 06:00. Refresh the headers when the window regains focus.
- OpenCode's `last_updated` comes from its own metadata, so a row could move without a new message.
- An early riser's 05:30 session lands on the previous day. The cut rests on one person's data; keep it as a single constant, not a preference.

### Strongest self-objection

This is a better list, not a view of the project's history. It answers "where did I leave off" and "what happened this week" well. It answers "same burst" only by proximity, and it hides the earlier days of a long session.

### Complexity

**M** overall: S for headers and subtitles, S for the last reply and Resume, S for removing Analytics.
