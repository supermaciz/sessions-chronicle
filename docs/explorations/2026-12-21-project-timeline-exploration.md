# Project timeline — Exploration

**Date**: 2026-12-21  
**Status**: **Exploration complete** (2026-12-22). F is recommended, not yet approved for implementation.  
**Issues**: [#92](https://github.com/supermaciz/sessions-chronicle/issues/92), also covering [#68](https://github.com/supermaciz/sessions-chronicle/issues/68) and [#247](https://github.com/supermaciz/sessions-chronicle/issues/247)  
**Builds on**: [competitor analysis, 2026-10-23](2026-10-23-competitor-analysis-project-timeline-exploration.md) · [project views, 2026-03-14](2026-03-14-project-views-exploration.md) · [product assessment, 2026-12-20](../product-assessments/2026-12-20-product-assessment.md)  
**Mockups**: [`docs/mockups/project-timeline/`](../mockups/project-timeline/)

---

## Summary

**Recommendation: keep one project selector and add Timeline beside Sessions** ([Proposal F](#proposal-f-one-project-two-views)). Reuse E's day view without requiring users to find the same project in a second list.

The first round produced four ways to show a project's history (A to D). The maintainer's feedback was that they mostly rework the main view, and that #68 and #247 should be considered too. Proposal E answers that, and reuses the best parts of the first four:

| | Idea | What E takes from it |
|---|---|---|
| [**A. Grouped list**](#proposal-a-the-sessions-list-grouped-by-day) (UI Designer) | the Sessions list with day headers | days, hours, Resume on the first row |
| [**B. Day pages**](#proposal-b-the-day-is-the-row) (Mii Beta) | a day, then how each session stopped | one row per day of use, last reply |
| [**C. Landed**](#proposal-c-landed) (creative) | sessions with the commits they made | nothing yet; a possible addition |
| [**D. What you asked**](#proposal-d-what-you-asked) (creative) | the project told by your prompts | prompts under each session, links to a message |

---

## Problem

Selecting a project today filters a flat list. The view does not answer the three questions of the issue:

1. Where did I leave off on this project?
2. What happened this week on this repository?
3. Which sessions were part of the same burst of work?

The December assessment adds a test: someone can answer question 2 and open the right session without using search. It also asks for no new parser and no schema migration.

Two other open issues concern the same place in the app: #68 asks for project-level statistics, and #247 for the history of a file across sessions. Neither fits in a filtered list.

## What the real data says

These figures come from the maintainer's own index (schema v24), for this repository's project. They describe one person, so they are evidence rather than rules.

- **Size.** 904 top-level sessions. Median 3 per active day, maximum 19.
- **Activity spans assistants.** Of the bursts defined below, 121 of 323 mix assistants. In 454 sessions no edits were detected. Some may be reviews, discussions or plans; incomplete tool call classification may hide edits in others. Neither a shared task nor the absence of edits can be inferred from these counts alone.
- **A session's dates are not its working time.** 22 sessions span more than 12 hours, and one runs from 3 to 17 December. The median session lasts 11 minutes.
- **Bursts exist.** Gaps between consecutive messages are rare between 3 and 8 hours. A 4-hour threshold gives 323 bursts.
- **Midnight is the wrong place to cut a day.** It splits 70 of the 323 bursts. Cutting at 06:00 splits 1.
- **`ending_status` says little.** 795 clean, 89 unknown, 20 error. It describes the last tool call, not the result of the work.

### Existing problems found on the way

These affect any timeline and deserve their own fixes:

- **Activity counts are too low.** `classify_tool_name` (`crates/core/src/models/tool_call.rs:100`) does not know Codex's `exec` or OpenCode's `patch`. Across the whole index, 102 of 402 Codex sessions show no activity although they made tool calls. A timeline must never print "0 edits".
- **The date filter only looks at `last_updated`** (`crates/core/src/database/mod.rs:170`). A session used on 3 and 17 December is missing from a range that covers only the 3rd.

## Where the proposals agree

- **The view belongs to one project.** A to D and F open it from the sidebar, E from its own tab.
- **A night of work stays on the day it began**, by a 06:00 cut or by the 4-hour rule.
- **"Where did I leave off?" is answered with content**: the last reply, next to a Resume button.
- **No charts, no AI-generated summary, no duration** presented as working time.

### Analytics: remove it

Both designers reached the same conclusion, and I agree. The tab answers none of the three questions, and its only known user hardly opens it.

- Removal deletes about 2,250 lines of app and core code and 1,130 lines of tests.
- With E, Projects takes its place. With A to D or F, the header shows the selected project instead of a global view switcher.
- Keep `src/ui/activity_bar.rs`, which the session summary uses.
- Update the AppStream metadata and screenshot, the website and the docs.
- Ship it as a separate pull request, so it can be reverted alone.

---

## Proposal E: a page for each project

*Second round. Sessions finds a session, Projects explains a project.*

The tab opens on the projects, ordered by last activity:

![Proposal E, projects list](../mockups/project-timeline/proposal-e-projects.svg)

A project opens on its days (#92):

![Proposal E, days](../mockups/project-timeline/proposal-e-days.svg)

- **The newest session is open**, with the last exchange and Resume.
- **Any session unfolds** into that day's prompts and the assistant's last reply. A prompt opens the transcript at that message.
- **A session has a row on each day it was used.**
- **One line of facts covers the useful part of #68**: sessions, active days, assistants. "Total time" would be false, and charts would rebuild the tab we are removing.

A second release adds the history of a file (#247), using the same list with tool calls as lines:

![Proposal E, files](../mockups/project-timeline/proposal-e-files.svg)

- **It needs no migration.** On this project, 19,381 read and edit calls load and parse in about 0.2 s, and over 99% contain a path.
- **It shows what git cannot**: the conversation behind a change, including changes that were never committed.
- **One known gap:** Codex reads files through shell commands, so its reads are missing. Its edits are there.

**Review.** Both designers reviewed a first draft and prefer E to their own proposal. Their main corrections are applied: no separate "Where you left off" card, last replies shown, rows ordered by last message, one line per tool call, and no second view switcher in the header.

**Costs:** projects appear both here and in the Sessions sidebar. Returning from a transcript to the project page is the riskiest part, because the transcript page belongs to Sessions today.

**Strongest objection:** if the page is not where the user naturally goes, it becomes the next Analytics.

→ full detail: [`_section-project-page.md`](../mockups/project-timeline/_section-project-page.md) · Complexity: **L**, then **M** for Files

---

## Proposal A: the Sessions list, grouped by day

*UI Designer. The timeline is the existing list with day headers and better subtitles.*

![Proposal A](../mockups/project-timeline/proposal-a-hig.svg)

- **Headers** use `ListBox::set_header_func`. They are not rows, so keyboard movement and batched loading keep working.
- **The sort order decides the day.** "Most messages", search by relevance and Pinned show no headers.
- **Subtitles lead with hours**: `16:07 – 16:15 · 21 messages · 1 edit`. The project name and relative date go, since both are now redundant.
- **The first row shows the last reply and Resume** when a project is open in "Recent activity" order.
- **The date filter adopts the 06:00 cut**, so "Yesterday" means the same thing everywhere.

**Costs:** a session used on several days has one row, on its last day. That hides earlier days for 25 of the 904 sessions. The list is still not virtualized, and it gains about 230 header widgets.

**Strongest objection:** it is a better list, not a view of the project's history. It answers "same burst" only by proximity.

→ full detail: [`_section-ui-designer.md`](../mockups/project-timeline/_section-ui-designer.md) · Complexity: **M**

---

## Proposal B: the day is the row

*Mii Beta. A session is a file one assistant wrote, not a unit of work.*

![Proposal B](../mockups/project-timeline/proposal-b-mii-beta.svg)

- **Opening a project pushes its days into the existing sidebar.** "All projects" goes back. The newest day opens by default.
- **Sessions are listed in the order they stopped**, each with its last message quoted. The final one is expanded, with Resume.
- **A session appears on every day it was used**, and opens at that day's first message.
- **A burst belongs to the date it started on**, so no burst is ever split.

I ran its grouping query on the real index: 30 ms, giving 220 day rows instead of 904 session rows.

**Costs:** two list designs coexist. Sidebar navigation, focus return and saved selection are the risky part. Projects must open on activation, whereas today they react to selection.

**Strongest objection:** you see one day at a time, so scanning a week takes several steps. That is question 2, the one the assessment tests.

→ full detail: [`_section-mii-beta.md`](../mockups/project-timeline/_section-mii-beta.md) · Complexity: **L**

---

## Proposal C: Landed

*Creative. A commit subject is a summary that already exists.*

![Proposal C](../mockups/project-timeline/proposal-c-landed.svg)

- **Git prints `[branch hash] subject` after a commit**, and the index already stores that output. The repository is never opened.
- **Bursts are titled by branch**, and each commit sits under the session that made it.
- On this project, that recovers 812 commits from 343 sessions. 605 of those hashes no longer exist in the repository, mostly after squashes and rebases, so the index is the only place that still links them to a session.

**Costs:** coverage depends on the assistant. It finds a hash for 11 of 11 commit calls in Kimi Code, 635 of 870 in OpenCode, 158 of 230 in Codex, and **0 of 67 in Claude Code**, which nearly always commits with `-q`.

**Strongest objection:** someone who works only in Claude Code would see "No commit found" everywhere. Commits are a good annotation and a poor backbone.

→ full detail: [`_section-creative-commits.md`](../mockups/project-timeline/_section-creative-commits.md) · Complexity: **M**

---

## Proposal D: What you asked

*Creative. The project told by your own prompts, in order, across assistants.*

![Proposal D](../mockups/project-timeline/proposal-d-prompts.svg)

- **One line per message you typed**, grouped by day. The session title appears only where the conversation changes.
- **Activating a line opens the transcript at that message.** The transcript can already scroll to an item; `SetSession` needs an optional landing item. The assessment's next priority, search results as moments, needs the same work.
- **It stays readable at scale:** median 12 prompts per active day and 37 characters per prompt. The query takes 11 ms.
- **It shows order that sessions hide**, such as leaving Claude Code to ask Codex something and then coming back.

There is some research behind it. Parnin and DeLine ([CHI 2010](https://doi.org/10.1145/1753326.1753342)) found that developers resuming a task strongly preferred a chronological cue with concrete content over an aggregated one, although both performed similarly. They tested code snippets, not prompts.

**Costs:** it needs a virtualized list, and a filter for text the user did not type. That filter depends on each assistant's format.

**Strongest objection:** "yes" at 02:49 means nothing without the reply before it. Prompts written by another agent can also slip in.

→ full detail: [`_section-creative-prompts.md`](../mockups/project-timeline/_section-creative-prompts.md) · Complexity: **M**

---

## Proposal F: one project, two views

*Keep the sidebar selection. Change what the main pane shows.*

![Proposal F: the selected project with Timeline active beside Sessions](../mockups/project-timeline/proposal-f-context.svg)

Selecting a project opens the existing filtered **Sessions** list. Only a selected project offers **Timeline**. All Sessions and Pinned keep their current behavior.

- Timeline shows E's days, including one row per active day for a multi-day session. Expand a row to see that day's prompts and last reply. Resume is on the latest session.
- Search, sort and date controls belong to Sessions. Switching to Timeline shows the full project history; returning to Sessions restores the query, filters and position.
- Opening a prompt lands on that message. Back restores the project, day, expanded row, scroll position and keyboard focus.
- Files could become a third view later. The timeline must be useful without it.

**Strongest objection:** a contextual switch is easy to miss. Users may also expect a filtered list and its timeline to cover the same dates. Test whether they notice the scope change before adding more views.

**Complexity: L.** One selector avoids a second project list, not the work of preserving two views' state.

## Comparison

| Criterion | A. Grouped list | B. Day pages | C. Landed | D. What you asked | **E. Project page** |
|---|---|---|---|---|---|
| 1. Where did I leave off? | ● | ● | ◐ | ● | ● |
| 2. What happened this week? | ● | ◐ one day at a time | ● where commits are visible | ● | ● |
| 3. Same burst? | ◐ | ● | ● | ◐ | ◐ |
| Session used on several days | last day only | every day | every burst | every day | every day |
| Room for #68 and #247 | no | no | no | no | **yes** |
| Works for all four assistants | yes | yes | **no** | with a text filter | with a text filter |
| New navigation to learn | none | sidebar with two levels | none | none | a tab and a page |
| Main risk | speed of a long `ListBox` | focus and navigation | missing commits | injected text | return navigation, two project lists |
| Schema migration | none | none | none | none | none |
| Complexity | M | L | M | M | L, then M |

● answers it · ◐ answers it partly

## Ruled out: one 24-hour strip per day

A strip per day, with a bar for each run of messages, looked promising: bursts would be visible without any threshold. Drawing it with real activity settled the question. An 11-minute session covers under 1% of the strip, so most days are empty track with a few specks.

![Ruled out: day strips](../mockups/project-timeline/ruled-out-day-strips.svg)

---

### E vs F: where does review start?

| Task | E — Projects tab | F — Selected project |
|---|---|---|
| Review the project already selected in Sessions | Switch tabs and locate the project | Switch to Timeline |
| Decide which project to revisit | Dedicated overview ordered by last activity | Existing sidebar only |
| Return from a transcript | Restore the originating tab and project page | Restore the originating project and mode |
| Review a week or resume work | Same day view as F | Same day view as E |
| Identify a burst | Partial: proximity within a day | Same limitation as E |
| Assistant coverage and storage | Prompt filtering needed; no migration | Same as E |

**Adoption hypotheses, not observed behavior.** These estimates assume users already select projects in the sidebar. The index records assistant activity, not how people navigate Sessions Chronicle.

| Criterion | A | B | C | D | E | F |
|---|---|---|---|---|---|---|
| Fits existing navigation habits | High | Medium | High | High | Low | High |
| Risk of going unused | Low | Medium | Medium | Medium | High | Medium |

## Recommendation

**Prefer F for the first release.** The three questions start with a known project. E's distinct advantage is helping someone choose *which* project to revisit. Reconsider E if that becomes a recurring need or people cannot find F's switch.

| Step | Content | Issue | Size |
|---|---|---|---|
| 1 | Remove Analytics, in its own pull request | | S |
| 2 | Open a transcript at a given message or tool call | | S–M |
| 3 | Contextual Timeline with days and one line of facts | #92, partial #68 | L |
| 4 | Validate recurring use before expanding scope | | Two weeks of normal use |

- **Why F over A:** A hides earlier activity for multi-day sessions. F preserves that history without changing the existing list.
- Keep project filtering in Sessions. Evaluate project-scoped search only after observing real usage; do not schedule filter removal.
- **Step 1 can ship with step 3**, while remaining independently revertible.
- **Commits from C** can come later as lines under a session, where a missing one misleads nobody.

Fix the two [existing problems](#existing-problems-found-on-the-way) separately. Use message dates for Timeline, not `last_updated`. Keep unreliable edit counts out of the facts line.

## Validation after release

Ask someone unfamiliar with the view to explain what happened this week in a known project and open the relevant session without search or directions. Note whether they find Timeline and can return from the transcript without losing their place.

For two weeks, record concrete examples during normal use, without telemetry:

- Did the maintainer spontaneously choose Timeline over Sessions?
- Did it help reconstruct work across multiple AI assistants?
- Did it help resume interrupted work without opening several transcripts?

Treat unprompted use on at least two separate days with a concrete example of either benefit as an initial signal, not proof of broad demand. If it is absent, distinguish lack of opportunity from difficulty discovering the view. Defer Files (#247) and additional analytics until recurring value is clear.

## Decisions

Settled with the maintainer:

- **Analytics** is removed, in a separate pull request.
- **A day starts at 06:00**, as a constant. A preference would be excessive.

Recommended, pending maintainer approval:

1. Choose F over E for #92.
2. Limit #68 to the facts line and explicitly agree on the reduced scope before closing it.
3. Keep the existing project filter in Sessions.

## Limits of this exploration

- Nothing was prototyped in GTK. Queries were timed against the real index, but widget performance was not measured.
- All usage figures come from one person.
- Quoted replies and some prompts in the mockups are invented or paraphrased. In E and F, so are all project names but one.
