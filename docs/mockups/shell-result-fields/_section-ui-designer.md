## Proposal — UI Designer (one switch per element, with a fixed order)

**Stance:** I endorse the maintainer's preferred variant, with four changes. Each one comes from how GNOME Shell 51 actually lays out a list result:

1. **Keep `search-provider-show-excerpts` unchanged.** Add three boolean keys whose defaults reproduce today's output exactly. No key is renamed and nothing needs migrating.
2. **Excerpt on no longer replaces the metadata.** It is appended after it. This fixes "I don't see the project" at the root.
3. **Narrow the FTS snippet window** so the highlighted match sits at the start of the excerpt. The excerpt is the part Shell cuts first.
4. **No "at least one" guard.** With everything off, the description is empty and Shell shows only the title. That is a valid, native state.

Mockup: [`proposal-ui-designer.svg`](proposal-ui-designer.svg)

### Summary

| | |
|---|---|
| New GSettings keys | **3**: `search-provider-show-assistant`, `-show-project`, `-show-date` (all `b`, default `true`) |
| Renamed / migrated keys | **none**. `search-provider-show-excerpts` keeps its name, type and default (`false`) |
| New preference rows | **3** `AdwSwitchRow`s in the existing *System Search* group |
| Output for a user who never touches the setting | **byte-identical** to today |
| Recall / matching | unchanged. All four keys affect rendering only, as settled in the 2026-08-01 exploration |
| Complexity | **Small** |

---

### 1. Current-state assessment

**Rendering.** `ShellSearchMetadata::render(now, show_excerpts)` (`crates/core/src/database/shell_search.rs:106-139`):

- `name` is the first prompt, collapsed and capped at 60 chars. The fallback is `Untitled <Assistant> session`.
- `description` is `"<Assistant> · <project> · <relative time>"`.
- With excerpts on, the snippet **replaces** that whole line. It falls back to the metadata line only when there is no snippet. This is why turning on excerpts hides the project, and it is the root cause of the complaint.

**How Shell renders a result (verified against GNOME Shell 51.1, `js/ui/search.js`, extracted from `libshell-51.so`):**

- `ListSearchResult` builds **one horizontal `St.BoxLayout`**: `[icon 24px][title]` and then `[description]` **on the same line**. It is not a two-line row. The description gets whatever width the title leaves, and the theme's `.search-display` caps that at `max-width: 1044px`. Labels ellipsize at the end.
- Only `description.split('\n')[0]` is shown. Our whitespace collapsing already guarantees a single line.
- `highlightTerms()` bolds the search terms **in the description only**, never in the title. So the excerpt is the only place where a match is visibly confirmed.
- If `description` is empty, no description label is created (`if (this.metaInfo['description'])`).
- Accessibility: the title is the `label_actor`, and the description is linked with `Atk.RelationType.DESCRIBED_BY`. Orca reads the full, un-ellipsized string.
- `MAX_LIST_SEARCH_RESULTS_ROWS = 5`, so at most five sessions are visible per query.
- The overview is always dark (`.search-section-content { background-color: #38383b }`, description `#afafb1`), even under the light stylesheet.

**What this means:** the description is not "line 2". It is the right-hand tail of a single line whose left part is up to 60 chars of prompt. On a 1080p screen at 100% scale, a long title leaves roughly 40–50 visible description characters. That is about the length of today's metadata line (`Claude Code · sessions-chronicle · 3 days ago` is 45 chars). These are estimates and must be confirmed with a screenshot (see Verification).

**HIG conformance today:** passes. One `AdwSwitchRow` plus a non-interactive signpost row in a *System Search* `AdwPreferencesGroup` is the standard pattern. The friction is in the rendered output, not in the widget.

### 2. Recommendation

**Pattern applied:** `AdwPreferencesGroup` with independent `AdwSwitchRow`s, one per boolean. This is libadwaita's canonical control for independent booleans, the same reasoning that settled switch vs. combo in the 2026-08-01 exploration (point 4).

**Why not the other C variants:**

- *Per-line combo rows with presets.* In Shell there is effectively one line, so a "line 1 / line 2" model misdescribes the surface. Presets also enumerate combinations (`2^4 = 16`) that users would need to understand in order to pick one.
- *Drag-to-reorder field lists.* Reordering is heavy UI (an `AdwPreferencesRow` with drag handles, keyboard reorder actions, a string-array key). It also lets users put the excerpt first and push the project off-screen, which recreates the original complaint by choice. A fixed order is a rule the user can predict without a preview.

**Composition rule** (implemented in `render`):

```
name        = first prompt (unchanged)
description = join(" · ", [assistant?, project?, date?, excerpt?])   // fixed order, skip disabled/empty
```

- **Order: Assistant · Project · Date · Excerpt.** Metadata comes first because Shell cuts from the end. The project, which is what the maintainer wants to see, therefore survives whenever any description is visible. The excerpt varies per query and is the least predictable, so it goes last and takes the leftover width.
- **Excerpt without a snippet** (title-only match): the excerpt segment is omitted. There is no dangling `·`.
- **Project switch on, project unknown:** keep today's `Unknown project`. It tells the user something, and it keeps the layout predictable.
- **Everything off:** `description = ""`. Shell then shows only icon and title, which is valid. The first-prompt fallback name (`Untitled Claude Code session`) still carries the assistant, so a result never becomes a bare ID. I don't recommend forcing one switch to stay on (insensitive last row, or auto-re-enable). It is non-native, surprising, and protects nothing that matters.

**Budget: what gets cut first, in this order.**

1. Shell's end-ellipsis cuts the excerpt first, then the date, then the project. We accept this. It is the native behaviour, and the order above puts the least stable content last.
2. On our side, keep the existing caps (name 60, project 60, excerpt 100). Lower the **project cap in the description to 40**. Project names over 40 chars are rare, and the extra width does more good in the excerpt.
3. **Shrink the FTS snippet window** from 32 tokens to **12** (`snippet(messages_fts, 0, '', '', '…', 12)`, `shell_search.rs:244`). With 32 tokens and a 100-char cap, the match can sit after the visible part even today. With 12 tokens, FTS5 centers a short fragment on the match, so the bolded term lands in the first ~30 visible chars of the excerpt. This is a one-line change and it does not affect recall.
4. The total description length stays below 160 chars (3 + 40 + 15 + 100 + separators). Orca reads the whole string, so that is the screen-reader budget. It is acceptable, and the excerpt is opt-in anyway.

**Defaults:**

| Key | Default | Rationale |
|---|---|---|
| `search-provider-show-assistant` | `true` | The result `gicon` is the app icon, so the text is the **only** assistant signal. |
| `search-provider-show-project` | `true` | This is the missing origin signal, and it is on today. |
| `search-provider-show-date` | `true` | **Date stays.** With five visible results, it is the cheapest discriminator between two sessions in the same project, which is the accepted weak spot of the safe default (exploration, "The safe default is not free"). It costs at most 15 chars. |
| `search-provider-show-excerpts` | `false` (unchanged) | Privacy opt-in, as settled. |

- **New users:** output is identical to the shipped excerpt-off format.
- **Existing users with excerpts off:** no visible change.
- **Existing users with excerpts on:** the description changes from `snippet` to `Assistant · project · date · snippet`. This is the requested fix, but it also moves their excerpt to the right where it is more likely to be cut. Mention it in the release notes ("excerpts now follow the session details; turn details off to give them more room").

**Deviation from HIG:** none.

**Settled questions not reopened:** privacy opt-in default, rendering-only scope, truncating on our side, switch rather than combo for booleans, and the signpost row. **Explicitly left open:** per-assistant `gicon`. It is still blocked by Flatpak icon export, and if it ever lands, the default of `show-assistant` could flip to `false` to free about 14 chars.

### 3. Widget spec

```
AdwPreferencesPage "General"
└── AdwPreferencesGroup  title="System Search"
      description="Choose what follows each session’s first prompt in Activities search results."
    ├── AdwSwitchRow  title="Assistant"        (bind search-provider-show-assistant)
    ├── AdwSwitchRow  title="Project"          (bind search-provider-show-project)
    ├── AdwSwitchRow  title="Last activity"    subtitle="For example, “3 days ago”"   (bind search-provider-show-date)
    ├── AdwSwitchRow  title="Matching text"    subtitle="Transcript excerpts. Shown on screen shares and read by screen readers."
    │                                           (bind search-provider-show-excerpts — existing key)
    └── AdwActionRow  (existing signpost, activatable=false, unchanged)
```

- The row order **mirrors the output order**. The list itself shows the composition rule, which is why a live preview is unnecessary. The exploration already rejected a mock preview because it "can lie".
- Rename the excerpt row title from *"Show matching text in results"* to *"Matching text"* to match the noun-only siblings. The key stays the same, so the rename costs one string. The new subtitle states the consequence, which is what keeps "off" reading as the restrained state.
- The rows are independent. No `sensitive` coupling between them.

**Code touchpoints:**

- `data/dev.maciz.sessionschronicle.gschema.xml.in`: add the 3 keys. Update the `description` of `search-provider-show-excerpts` ("…appends an excerpt of the matching transcript text after the enabled details").
- `crates/core/src/database/shell_search.rs`:
  - Add `pub struct ShellResultFields { pub assistant: bool, pub project: bool, pub date: bool, pub excerpt: bool }` with `impl Default` set to `{true, true, true, false}`.
  - Change the signature to `render(&self, now, fields: ShellResultFields)`.
  - Add `const MAX_RENDERED_DESCRIPTION_PROJECT_CHARS: usize = 40`.
  - Change the snippet tokens from 32 to 12.
  - `load_metadata(.., show_excerpts, ..)` keeps its bool: only the excerpt toggles SQL work.
- `crates/search-provider/src/db_worker.rs`:
  - Replace the single `SHOW_EXCERPTS_KEY` read with a `read_fields(&gio::Settings, &SettingsSchema) -> ShellResultFields` that checks **each** key with `schema.has_key()` and falls back to `ShellResultFields::default()` per field.
  - `MetadataResponse.show_excerpts` becomes `fields: ShellResultFields`. `excerpt` stays forced to `false` when `expression` is `None`.
  - Keep reading per `GetResultMetas` call, so changes apply live.
  - Per-key guarding is mandatory, not defensive style. `crates/search-provider/tests/private_bus.rs:66-97` installs a test schema containing **only** `search-provider-show-excerpts`, and `gio::Settings::boolean` on a missing key aborts the process.
- `crates/search-provider/src/interface.rs`: pass `fields` through to `render`.
- `src/ui/modals/preferences.rs`: `build_system_search_group` returns the new rows. Type suggestion: return a small `SystemSearchRows { assistant, project, date, excerpt, signpost }` struct instead of a 6-tuple.

### 4. Accessibility checklist

- **Keyboard:** Tab and arrow keys move through the four switch rows and then the signpost row. Space or Enter toggles. No new focus traps. Escape closes the dialog as before.
- **Focus order:** matches the visual and output order (Assistant, Project, Last activity, Matching text, signpost).
- **Screen-reader labels:** `AdwSwitchRow` exposes its title as the accessible label and its subtitle as the description, so no explicit `accessible-label` is needed. Because the group description is announced on entering the group, the noun-only titles ("Project") are understandable in context.
- **Orca in the overview:** reads `name` and then the full `description`. With all details on, it hears "Claude Code · sessions-chronicle · 3 days ago", which is today's string. Users can now shorten what Orca reads, which helps screen-reader users too. How the `·` separator is spoken is unchanged from today.
- **High contrast:** stock rows, no custom CSS. The overview uses the Shell high-contrast stylesheet, which is out of our hands.
- **Large text / 200% scaling:** in Preferences, `AdwSwitchRow` titles wrap. In the overview, larger text shrinks the visible description, and the fixed metadata-first order then degrades predictably (excerpt goes first, then date). This is another argument against putting the excerpt first.
- **Reduced motion:** not applicable.

### 5. Adaptive behaviour

- **Narrow (Preferences dialog as a bottom sheet / ≤360 px):** rows stack and subtitles wrap. Nothing is side by side.
- **Wide:** standard boxed list.
- **Overview, narrow monitor or scaled:** the title takes most of the row, and only the leading description segments survive. Users who care about the excerpt can turn off Assistant or Last activity to free width. That is exactly the use case for per-element switches, and the strongest argument *for* the maintainer's variant over presets.

### 6. Implementation cost

| File | Change |
|---|---|
| `data/dev.maciz.sessionschronicle.gschema.xml.in` | +3 keys, 1 description edit |
| `crates/core/src/database/shell_search.rs` | `ShellResultFields`, new join logic in `render`, project cap 40, snippet tokens 12, tests |
| `crates/search-provider/src/db_worker.rs` | per-key guarded read, response field |
| `crates/search-provider/src/interface.rs` | pass-through |
| `crates/search-provider/tests/private_bus.rs` | schema fixture gains keys (and one case keeps the old single-key schema) |
| `src/ui/modals/preferences.rs` | 3 rows, retitle 1, return struct, update `system_search_rows_match_schema_and_design` |

New CSS: none. Reused: stock `AdwSwitchRow`, `AdwActionRow`. Complexity: **small**.

**Tests to add in `shell_search.rs`:**

- `ShellResultFields::default()` reproduces `"Claude Code · sessions-chronicle · 3 days ago"`. This is a regression lock on byte-identical default output.
- Excerpt on with snippet: `"Claude Code · sessions-chronicle · 3 days ago · match …"`. The project is present.
- Excerpt on, no snippet: no trailing separator.
- Project only: `"sessions-chronicle"`. Assistant and date off with excerpt on: `"sessions-chronicle · match …"`.
- All off: `description == ""`. All off with no first prompt: the name is still `Untitled Claude Code session`.
- Project of 61 chars is capped at 40 in the description. The existing multiline-project case still collapses.
- No combination yields a leading, trailing or doubled `" · "`, and none contains `\n`. This can be a table test over all 16 combinations.

**`db_worker.rs`:** a schema with only the excerpt key yields the default fields and does not abort. The existing `missing_schema_degrades_to_metadata_without_excerpts` test is extended to assert `fields == default`.

### 7. Verification

- The rendering is unit-tested in `shell_search.rs`. As the exploration notes, the Shell overview cannot be driven from `--sessions-dir tests/fixtures` because the provider reads the default database.
- **End-to-end, default index:**
  - Enable the provider in Settings ▸ Search, then toggle each switch and search in Activities without restarting anything (live read). Check that the results update on the next keystroke.
  - Take screenshots at 1920 px / 100% and at 200% scale with a 60-char title and all details plus the excerpt on. This confirms or refutes the 40–50-char estimate above.
- **Edge cases:**
  - A title-only match with excerpts on (no snippet, no dangling dot).
  - A session without a project.
  - A session without a first prompt and everything off.
  - A 4 KB pasted first prompt.
  - A multi-line stack-trace match.
  - Two sessions in the same project on the same day with date off: confirm their titles still separate them, or accept this as the user's choice.
  - Cold provider start with the GUI closed reads the persisted values.

### Strongest objection to the variant as stated

"Excerpt last" plus Shell's **single-line** layout means the excerpt, the only segment that carries match highlighting, is the **first thing ellipsized**. With a long first prompt and all three details on, turning on *Matching text* may show nothing but `…`. In that case the switch looks broken. This variant is still the right shape, but only if the snippet window shrinks so the match leads the excerpt, and if the release note tells excerpt users that turning details off gives the excerpt room. If screenshots show the excerpt is routinely invisible, the fallback is to cap `name` at about 40 chars when the excerpt is on. I don't recommend reordering, because that brings back the original "I don't see the project" problem.
