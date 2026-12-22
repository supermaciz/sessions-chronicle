# Proposal E: a page for each project

**Mockups:** [`proposal-e-projects.svg`](proposal-e-projects.svg) · [`proposal-e-days.svg`](proposal-e-days.svg) · [`proposal-e-files.svg`](proposal-e-files.svg)

**Sessions** finds a session. **Projects** explains a project. The new tab replaces Analytics.

This version includes the review by both designers. Each preferred it to their own proposal, provided the points below were fixed.

## Behaviour

- **Projects tab.** Projects ordered by last activity, in two groups: the last 30 days, and earlier. Each row shows the title of the last session.
- **Project page.** Pushed from the list. The header shows the project name instead of the view switcher, so two switchers are never visible together.
- **Days.** Sessions grouped by day, ordered by their last message that day, newest first. A session has one row for each day it was used.
- **Newest session.** Open by default, with the last exchange and Resume. An earlier draft had a separate "Where you left off" card, which repeated the first row.
- **Unfolding a session** shows that day's prompts, then the assistant's last reply. Each prompt opens the transcript at that message.
- **Files** (second release). Choosing a file shows the same day list, limited to sessions that touched it. The lines are tool calls, and each opens its own call.

## Data rules

### Days

- Group top-level messages by session and by day, with a 06:00 cut. The equivalent query for Proposal B takes 30 ms on the real index.
- Load the last 30 days, then "Show older". Create prompt lines only when a row is unfolded.
- Leave out text the user did not type (see [Proposal D](_section-creative-prompts.md)).
- The reply is the last non-empty assistant message of that day. If there is none, show no reply.
- Edit counts and the error icon describe a whole session. On a session used on several days, show them only on its last day.

### Files

- Read the path from the stored input of each read or edit call. A patch can name several files.
- On this project, 19,381 calls load and parse in about 0.2 s, with no schema change. Over 99% contain a path. They cover 1,290 files, of which 777 were edited.
- Resolve relative paths from the project root, and treat a path inside a git worktree as the same file. About 12% of the calls come from worktrees, so skipping this would split histories.
- Most OpenCode calls have no time. Use the message just before the call: this dated 399 of 400 sampled calls.
- Show the subagent's task beside its edits. Such a line opens the subagent's own transcript, with "Back to Parent".
- Codex reads files through shell commands, so its reads are missing. The page says so next to "Show reads".

## Issue #68

Keep one line of facts: sessions, active days, and sessions per assistant. Drop "total time", which the data cannot support, and leave charts out.

## Navigation and code

- `Workspace::Analytics` becomes `Workspace::Projects`. The projects list and the project page live in their own `AdwNavigationView`.
- The transcript page is a single widget owned by the Sessions `NavigationView`. Opening a transcript from Projects switches to Sessions and records where to return. Both back handlers in `src/app/handlers/navigation.rs` must use that record and restore scroll and focus.
- `SetSession` needs an optional landing item. Scrolling to an item already exists.
- Rows are `AdwActionRow`: activating one opens the transcript, and a flat button unfolds it. `AdwExpanderRow` does not fit, because activating it unfolds.
- Files needs `AdwInlineViewSwitcher` over an `AdwViewStack`, and `AdwNavigationSplitView` for narrow windows.

## Accessibility and keyboard

- The unfold button has a label with the session title, and exposes its state.
- Prompt and tool-call lines are focusable rows. Each spoken label includes the day, time and assistant.
- Escape goes from transcript to project page, then to the list, on the same row each time.

## Costs

- **Projects appear in two places**, because Sessions keeps its project filter. Mii Beta would remove that filter at once. I would wait until the project page has its own search, otherwise searching within a project becomes impossible.
- **Return navigation is the riskiest part.**
- **Interleaving is less visible than in Proposal D**, because prompts are grouped by session.
- **Complexity:** L for the first release, M for Files.

## Strongest objection

If the project page is not where the user naturally goes, it becomes the next Analytics. Two things reduce that risk: an "Open project" action on every transcript, and Resume on the first row.
