# GNOME Activities search — choosing what a result shows — Exploration

**Date**: 2026-12-10  
**Status**: **Decided** on 2026-12-17. See the [decision](#decision) for the chosen field order. The mockups illustrate the original proposals.

**Issue**: none yet  
**Builds on**: [`2026-08-01-gnome-search-configurability-exploration.md`](2026-08-01-gnome-search-configurability-exploration.md) · [`2026-08-03-gnome-search-provider-design.md`](../superpowers/specs/2026-08-03-gnome-search-provider-design.md)  
**Mockups**: [`docs/mockups/shell-result-fields/`](../mockups/shell-result-fields/)

---

## Problem

Today, a Sessions Chronicle result in the GNOME Activities overview shows:

- **`name`**: the session's first prompt, at most 60 chars.
- **`description`**: `Claude Code · sessions-chronicle · 3 days ago`, built by `ShellSearchMetadata::render` (`crates/core/src/database/shell_search.rs:106-139`).

When **Show matching text in results** (`search-provider-show-excerpts`) is on, the FTS snippet **replaces** the whole description. The assistant, the project and the date all disappear. A user who turns on excerpts therefore loses the origin of every result:

> *"I don't see the project name; it isn't clear where sessions come from."*

The maintainer wants the overview content to be configurable. In particular, the project should stay visible, and showing or hiding the assistant should be an option. The number of information slots per result should not grow.

## Ground facts

- **A result is one line, not two.** gnome-shell 51.1 (`js/ui/search.js`, `ListSearchResult`, extracted from `libshell-51.so`) lays out `[icon 24 px][name]` and then `[description]` in **one horizontal `St.BoxLayout`**. The description gets the leftover width and is ellipsized at the end. The August exploration drew two stacked lines, which was wrong.
- **Shell highlights search terms in the description only**, never in the title. Only the first `\n`-separated line of the description is used.
- **Orca** reads the title as the accessible name and the **full, un-ellipsized** description through `DESCRIBED_BY`. It does not announce the icon.
- **At most 5 results per provider** are shown (`MAX_LIST_SEARCH_RESULTS_ROWS`).
- **The per-row icon is the app icon**, the same icon the provider column already shows. It carries no information.
- **The assistant symbolic icons are already installed** in hicolor (`data/icons/meson.build`). Flatpak exports only icons whose name starts with the App ID, so the Shell process cannot resolve them from a Flatpak install without prefixed copies.
- **Settled in August, not reopened here:**
  - Excerpts are a privacy opt-in, default `false`.
  - Settings change rendering only, never matching.
  - We truncate on our side.
  - Give users enough context to recognize a session. The [August exploration](2026-08-01-gnome-search-configurability-exploration.md) already noted that repeated prompts can look identical within a project and day.
- **Reading a missing GSettings key aborts the provider process.** `crates/search-provider/tests/private_bus.rs` installs a schema that contains only the excerpts key. Every new key must be guarded with `has_key` individually.

## Where the three proposals agree

- **Excerpts append instead of replacing.** This is the root-cause fix. The shipped `search-provider-show-excerpts` key keeps its name, type and default. Only its rendering changes, so no key is renamed and nothing migrates.
- **The title stays the first prompt** in the two switch-based proposals. In the creative proposal it becomes `project — first prompt`.
- **Fixed order, no reordering UI.** Drag-to-reorder would let users push the project past the ellipsis, which recreates the original complaint by choice.
- **Independent `AdwSwitchRow`s** in the existing *System Search* group (`src/ui/modals/preferences.rs:217-245`). No new surface and no live preview. The August doc noted that a preview "can lie", and at a width only Shell knows, it would.
- **The excerpt must be anchored on the match.** Today's 32-token snippet window can put the bolded term past the ellipsis, so the one highlighted thing on screen is what Shell cuts.

They diverge on **whether the date is a switch**, **how tight the budgets are**, and **which slot carries the origin**.

---

## Proposal — UI Designer

*Your preferred variant, kept as stated: four switches with a fixed order*

![Proposal — UI Designer](../mockups/shell-result-fields/proposal-ui-designer.svg)

- **Switches:** Assistant · Project · Last activity · Matching text.
- **Description:** `join(" · ", enabled fields)` in that order, with the excerpt last.
- **Three new keys:** `search-provider-show-assistant`, `-show-project` and `-show-date`, all `b` and default `true`. The current field order stays the same.
- **Everything off:** the description is empty and Shell shows only the title. This is a valid native state, so there is no "keep at least one on" guard.
- **Row order mirrors output order.** The settings list itself explains the composition rule, so no preview is needed.
- **The excerpt row is retitled *Matching text*** to match its noun-only siblings, with a privacy subtitle.
- **Budgets:** project capped at 40 chars in the description, FTS snippet window cut from 32 to 12 tokens.
- **Strongest self-objection:** with a long prompt and every detail on, the excerpt may show as just `…`, which makes its switch look broken.

→ full detail: [`_section-ui-designer.md`](../mockups/shell-result-fields/_section-ui-designer.md)  
GSettings: 3 new `b` keys (+ 1 shipped). Complexity: **Small**.

---

## Proposal — Mii Beta

*Three switches; the date is not negotiable*

![Proposal — Mii Beta](../mockups/shell-result-fields/proposal-mii-beta.svg)

The shape is the same as the UI Designer's, with three changes:

- **No Date switch.** Keeping the date helps distinguish repeated prompts from different days. With all switches off, the description still reads e.g. `3 days ago`.
- **Tighter budgets, anchored excerpt.**
  - The project is capped at 24 chars.
  - The excerpt is capped at 40 chars and starts no more than about 12 chars before the first match. `snippet()` is called with private markers to find the match, and the markers are stripped afterwards because Shell does its own bolding.
  - Cut order: excerpt right context first, then the matched term, then the project, and the date never. *The least important field is also the most sensitive, so width pressure and privacy point the same way.*
- **The assistant's icon in the icon slot, as phase 2 and not as a setting.** It replaces an icon that carries nothing. The text switch *Show assistant name* stays and defaults on, because Orca does not announce the icon.

→ full detail: [`_section-mii-beta.md`](../mockups/shell-result-fields/_section-mii-beta.md)  
GSettings: 2 new `b` keys (+ 1 shipped). Complexity: **Small** (phase 2 adds 5 icon copies).

---

## Proposal — Creative

*Origin on the left, match on the right*

![Proposal — Creative](../mockups/shell-result-fields/proposal-creative.svg)

Both proposals above keep every new field in the description, the slot Shell cuts first, and then spend most of their effort on character budgets. This proposal moves what must always be visible to the slots that are cut last:

- **Icon → assistant.** The per-assistant icon ships in phase 1.
- **Title → `project — first prompt`.** The project is capped at 20 chars and the title stays at 60.
- **Description → date + optional excerpt.** The excerpt gets 30–40 more characters.

Settings:

- *Show project before the title*: default on.
- *Show assistant name*: default **off**. Orca users need to enable it to hear the assistant name.
- *Show matching text*: the shipped key.

Honest costs:

- It breaks GNOME convention: Files and Settings put location in the description.
- `sessions-chronicle —` repeated on five rows is noisy.
- The default output changes for everyone.
- Packaging work lands in phase 1.
- Screen-reader users lose the assistant name at the default.

Its value is as the **structural fallback**: if screenshots show the excerpt is routinely invisible, this layout beats shortening the title.

→ full detail: [`_section-creative.md`](../mockups/shell-result-fields/_section-creative.md)  
GSettings: 2 new `b` keys (+ 1 shipped). Complexity: **Small–Medium**.

---

## Comparison

| Criterion | UI Designer | Mii Beta | Creative |
|---|---|---|---|
| Title | first prompt | first prompt | `project — first prompt` |
| Description | `[Asst ·][Project ·][date ·][excerpt]` | `[Asst ·][Project ·]date[ · excerpt]` | `[Asst ·]date[ · excerpt]` |
| Where the assistant lives | text | text (+ icon, phase 2) | **icon** (+ optional text) |
| Switches (new + shipped) | 3 + 1 | 2 + 1 | 2 + 1 |
| Date switch | **yes** | no, always shown | no, always shown |
| All-off result | title only | title + date | title + date |
| Repeated prompts | Can lose all context | Date helps across days | Date helps across days |
| Default output vs today | Project capped at 40 instead of 60 | Project capped at 24 instead of 60 | Project moves to title, assistant name hidden |
| Project position | After assistant in description | After assistant in description | First in title |
| Excerpt budget | ≤100, 12-token window | ≤40, anchored on the match | ≤100, anchored, most width |
| Orca at the default | today's string | today's string | **loses the assistant name** |
| Follows GNOME convention | yes | yes | no (context in the title) |
| Packaging change | none | phase 2: 5 icons | phase 1: 5 icons |
| Complexity | Small | Small | Small–Medium |

---

## Decision

**Use four independent switches and put the project first.** Keep the first prompt as the title. In *System Search*, list the switches in the same order as the fields in the description.

| Switch | Default | GSettings key |
|---|---|---|
| Project | On | `search-provider-show-project` |
| Assistant name | On | `search-provider-show-assistant` |
| Last activity | On | `search-provider-show-date` |
| Matching text | Off | `search-provider-show-excerpts` (existing) |

Use the subtitle *May reveal private session content* for *Matching text*. With all four switches enabled, a result could read like this.

```text
Continue    sessions-chronicle · Claude Code · 3 days ago · …pagination…
```

The project comes first because identifying the source of a session is the main problem. When several sessions use the same AI assistant, the project can help distinguish them. This deliberately changes the default order while keeping the same fields visible.

**Last activity is optional.** Two sessions with the same prompt, project and AI assistant can both say `3 days ago`. Relative dates help distinguish some results but cannot guarantee uniqueness. Hiding the date gives the excerpt more room. Users who turn off every field accept that repeated titles may look identical.

### Rendering and compatibility

- Join enabled, nonempty fields with ` · `. Append matching text only when available. If no fields remain, show the title alone.
- Keep the 60-character title limit. For a missing or blank prompt, use `Untitled Claude Code session` (substituting the AI assistant's name) or `Untitled session` when *Assistant name* is off.
- Keep `Unknown project` for missing or blank projects when *Project* is on. Keep the current 60-character project limit when there is no excerpt to display.
- When displaying an excerpt, try Mii Beta's approach. Use temporary markers in `snippet()` to locate the first match, retain up to 12 characters before it, and strip the markers before returning the result. Start with a 40-character excerpt. This puts the match near the beginning of the excerpt, though Shell may still cut off the entire field.
- Read each key independently on every `GetResultMetas` call. Check `has_key` and use the defaults above for missing keys. Keep the existing excerpts key and its privacy default. Settings affect rendering only.
- Defer per-assistant icons to a separate change with Flatpak export checks. Keep the assistant name enabled by default for screen readers.

### Verification before finalizing character limits

Compare real GNOME Shell screenshots at 1920 and 1366 px, at 100% and 200% scale where supported. Use the same 60-character prompt, a long project name and a match late in the message. Compare project limits of 24 and 40 characters for each configuration.

| Enabled fields | What to check |
|---|---|
| All four | Can users recognize the project and see the matched term? |
| Project, Last activity, Matching text | How much space does hiding the assistant name recover? |
| Project, Matching text | Does hiding the date bring the match into view? |

Choose the longest project limit that keeps the project recognizable and the match visible. If neither works, test a 48-character title with excerpts and compare it with the Creative layout before changing the title.

### Regression tests

- Exercise all 16 switch combinations with and without a snippet, including missing, blank and oversized projects and prompts. Check field order, single-line output and separator placement.
- Expect `sessions-chronicle · Claude Code · 3 days ago` by default. Check that a 60-character project survives when excerpts are off.
- Check the title-only result with all switches off and with only *Matching text* enabled when no snippet exists. Verify both untitled fallbacks.
- Put a match at token 30 of a long message. Check that it starts within the first 15 characters of the excerpt and that no temporary markers remain.
- On the private D-Bus, test a schema with only the existing excerpts key and one with a subset of the new keys. Toggle each available key and verify that metadata updates without a restart and result IDs stay unchanged.
