# GNOME Activities search — choosing what a result shows — Exploration

**Date**: 2026-12-10  
**Status**: **Proposed**. The recommendation is in [Recommendation](#recommendation) and waits for sign-off. One decision is left to the maintainer (see [Decision needed](#decision-needed)).  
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
  - Results must stay distinguishable from one another.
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
- **Three new keys:** `search-provider-show-assistant`, `-show-project` and `-show-date`, all `b` and default `true`. Output for a user who never touches them is byte-identical to today.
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

- **No Date switch.** It fails the knob test: no one deliberately chooses to lose it, and turning it off breaks a settled guarantee. First prompts repeat ("continue", "/init", "fix the tests"), and two such rows with no date are identical. The date is always shown, so the all-off case becomes `3 days ago` rather than an empty description.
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
- *Show assistant name*: default **off**. It exists only for Orca, which skips the icon.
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
| Results always distinguishable | no (date off + repeated prompts) | **yes** | **yes** |
| Default output vs today | identical | identical | **changes** |
| Project survives ellipsis | usually (it comes before the excerpt) | usually | **always** (title) |
| Excerpt budget | ≤100, 12-token window | ≤40, anchored on the match | ≤100, anchored, most width |
| Orca at the default | today's string | today's string | **loses the assistant name** |
| Follows GNOME convention | yes | yes | no (context in the title) |
| Packaging change | none | phase 2: 5 icons | phase 1: 5 icons |
| Complexity | Small | Small | Small–Medium |

---

## Recommendation

**Adopt Mii Beta's proposal, with the UI Designer's implementation details. Keep the creative layout as the fallback if measurements call for it.**

1. **Excerpts append instead of replacing.** All three proposals agree, and this alone fixes the reported problem for users who enable excerpts. The shipped key stays untouched.
2. **Two new switches: *Show assistant name* and *Show project*.** Both are `b` keys defaulting to `true`, so the default output is byte-identical to today. This delivers exactly what was asked: the project can be shown, and the assistant is optional.
3. **The date stays, without a switch.** This is where the recommendation departs from your slight preference for one switch per element. The UI Designer keeps the switch for symmetry. Mii Beta's argument is stronger: turning the date off produces identical rows for repeated prompts, which breaks a guarantee the August exploration settled. The group description states the fixed parts (*"Each result shows the session's first prompt and when it was last active"*), so the missing switch does not look like an oversight. **This is the one decision left to you** (see [Decision needed](#decision-needed)).
4. **Anchor the excerpt on the match.** Use Mii Beta's marker-based `snippet()` anchoring, and cap the excerpt at about 40 chars. It is the only way the bolded term reliably survives Shell's end-ellipsis, and a smaller snippet window also makes `snippet()` cheaper.
5. **Guard each key individually** with `has_key`, falling back per field (UI Designer). Read the keys on every `GetResultMetas` call so changes apply live.
6. **The per-assistant icon is a follow-up, not part of this change.** It needs packaging work and a Flatpak export check, and it is worth doing on its own merits. Once it ships, revisit the creative layout only if the screenshot checks below fail.

**Complexity: Small.** The change touches `shell_search.rs` (a `ResultFields` struct replaces the `show_excerpts: bool`, plus tests), `db_worker.rs`, `interface.rs`, the GSettings schema (2 keys, 1 description) and `preferences.rs` (2 rows, the group description and the excerpt subtitle). No CSS, no new component, no migration.

## Decision needed

**Should *Last activity* get its own switch?**

- **Yes (UI Designer):** every element is symmetric and under user control, as you first sketched it. The cost is an all-off state in which repeated prompts become indistinguishable.
- **No (Mii Beta, recommended):** one switch less, and results can never become identical. The cost is that the date is the one element you cannot hide.

## Open questions

- **Project cap in the description: 24 or 40 chars?** Settle it with the screenshot check below rather than in advance.
- **Fallback if the excerpt is routinely invisible at 1366 px:** shorten the title to about 48 chars when excerpts are on (both agents), or move to the creative layout? The creative layout keeps the title intact. It is the better fix, but it costs more.
- **Wording of the excerpt row.** Keep *Show matching text in results* (Mii Beta), or switch to the noun-only *Matching text* (UI Designer)? The choice follows from the date decision: noun-only titles read well only if every row is noun-only.

## Verification (once implemented)

- **Unit tests for `render`** across every switch combination × {snippet, no snippet} × {project present, absent, oversized}. Check:
  - no leading, trailing or doubled ` · `;
  - no `\n`;
  - the date is always present (if adopted);
  - the default reproduces `Claude Code · sessions-chronicle · 3 days ago` exactly.
- **Anchoring test:** a term at token 30 of a long message must appear within the first ~15 chars of the excerpt.
- **Schema skew:** a schema containing only `search-provider-show-excerpts` must still answer, with defaults for the new fields and no abort.
- **D-Bus:** toggle each key with `gsettings set` and diff the `GetResultMetas` output.
- **Overview screenshots** at 1920 px and 1366 px, at 100% and 200% scale, with a 60-char title and excerpts on. This is the measurement that decides the open questions above.
