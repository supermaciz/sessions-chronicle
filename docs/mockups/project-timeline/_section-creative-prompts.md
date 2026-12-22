# Proposal D: What you asked

**Mockup:** [`proposal-d-prompts.svg`](proposal-d-prompts.svg)

The shortest honest account of a project is what you typed, in the order you typed it, whichever AI assistant you typed it to.

## Behaviour

- Selecting a project shows one line per prompt, grouped by day. Days are newest first. Inside a day, prompts read forwards, because a conversation does.
- A day runs from 06:00 to 06:00.
- The assistant icon and session title appear only where the conversation changes. A rail joins consecutive prompts of the same session.
- The latest day ends with the assistant's last reply, cut to one line, and a Resume button. This answers "where did I leave off?".
- Activating a line opens the transcript **at that message**.

## Data rules

- Select messages with `role = 'user'` from top-level sessions of the project, ordered by `timestamp`. This takes about 11 ms for the whole project.
- Drop text the user did not type: command output, system reminders, task notifications, skill bodies. That removes 202 of 4,043 messages here.
- Keep short answers. "commit" and "push and create the PR" are the milestones of an evening.
- Cut each prompt to its first line. The full text is one activation away.

| Measured on this project | |
|---|---|
| Prompts kept | 3,841 |
| Prompts per active day | median 12, 90th percentile 37, max 81 |
| Prompt length | median 37 characters |
| Prompts of 20 characters or fewer | 36% |

## Why prompts

Parnin and DeLine ([CHI 2010](https://doi.org/10.1145/1753326.1753342)) compared two automated cues for resuming a programming task. Both performed similarly, but developers strongly preferred the one that presented activity chronologically, as concrete content. The study used code snippets, so applying it to prompts is an extrapolation.

The view also shows something a list of sessions cannot: leaving Claude Code to ask Codex a question, then coming back.

## Cost and limits

- **Widgets:** a `gtk::ListView` with section headers and one recycled row type. A `ListBox` with 3,841 rows would be too heavy.
- **Opening at a message:** `SessionDetailMsg::JumpToModelFirstUse` already scrolls to a transcript item. `SetSession` needs an optional landing item. The same work serves the "search results as moments" item of the December assessment.
- **Accessibility:** every row's label includes the time, assistant, prompt and session title, even where the title is hidden.
- **Keyboard:** arrows move by prompt, Enter opens, and the session actions stay in the context menu.
- **20 sessions:** works well; about 60 lines at the median of 3 prompts per session.
- **900 sessions:** works with a virtualized list.
- **Narrow width:** the session title moves under the first prompt of its run.
- **Analytics:** no dependency either way.
- **Complexity:** M.

## Strongest objection

Prompts are not all written for a reader. "yes" at 02:49 means nothing without the reply before it, and some prompts are a pasted page. Some sessions are also started by another agent, so "what you asked" is not always true: at least 16 prompts here look scripted. The filter for injected text depends on each assistant's format and will need upkeep.
