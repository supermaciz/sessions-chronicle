# Agent skill access from the GUI — Exploration

**Date**: 2026-11-28  
**Status**: **Proposed** — recommendation in [Recommendation](#recommendation), pending sign-off.  
**Issue**: [#232 — feat: agent skill to query the sessions SQLite database](https://github.com/supermaciz/sessions-chronicle/issues/232)  
**Related**: [`docs/IDEAS.md`](../IDEAS.md) — the later read-only JSON CLI / MCP, out of scope here.  
**Scope of this doc**: not the content of the skill, but how the GTK app **hands it over** and **points at the CLI that prints it**.

---

## Decided before this exploration

These were settled in conversation on 2026-11-28 and are not reopened by the proposals:

1. **The app copies the skill to the clipboard.** It never writes, exports or installs a file, uses no portal, and never reads AI assistant skill folders. This answers #232 open question 2 for v1.
2. **Where the user pastes it is their choice** — an assistant chat, a file they create, anything. The UI never names or presumes a destination.
3. **A CLI prints a skill to stdout:** `sessions-chronicle --print-skill query-sessions`, plus `sessions-chronicle --list-skills`. A flag with a value rather than a subcommand, to match the existing `--print-db-path` / `--sessions-dir` style.
4. **The skill is named `query-sessions`.** More skills may follow, so the UI must hold a list even though it has one item today.
5. **The app shows the CLI command somewhere**, so the terminal path is discoverable from the GUI.

## Ground facts the proposals reason from

- **Existing surfaces.** Primary menu: *Indexing Status…*, *Preferences*, *Keyboard*, *About* (`src/app/mod.rs:256`). Preferences is one `AdwPreferencesPage` *General* with groups *Session Resumption*, *System Search*, *Advanced*; *Advanced* holds a copyable *Database Location* row and *Reset session index* (`src/ui/modals/preferences.rs:97-150`). The copy-to-clipboard + toast pattern already exists there (`preferences.rs:111-128`).
- **The CLI slots in next to `--print-db-path`.** It is a local option, not forwarded to a running instance (`src/startup.rs:54`), and it returns before `gtk::init()` (`src/main.rs:81`). `--print-skill` and `--list-skills` must join that local list, and should read the skill bytes with `include_str!` so they do not depend on the GResource being registered.
- **The app knows which command to show.** `is_flatpak()` (`src/utils/terminal.rs:8`) already detects Flatpak (`/.flatpak-info` or `FLATPAK_ID`). The displayed command must be built from `config::APP_ID` (`src/config.rs.in:1`), not hardcoded: the Devel build's command is `flatpak run dev.maciz.sessionschronicle.Devel --print-skill query-sessions`, otherwise Devel users copy a command that prints the *stable* build's skill. Native: `sessions-chronicle --print-skill query-sessions` — but only if that name on `PATH` resolves to `std::env::current_exe()`; a run from `builddir` or `cargo run` needs the absolute path, or the command does not run when pasted.
- **The clipboard belongs to the process.** Stock GNOME has no clipboard manager: copy, quit the app, paste → nothing. Platform behaviour, not ours, but worth a verification step — and one more reason the CLI path must exist.
- **There is a Markdown renderer.** `render_markdown` (`src/ui/markdown.rs:993`) already renders assistant transcripts, including code blocks through GtkSourceView — reusable for a skill preview.
- **One source of bytes.** The clipboard, the CLI and any preview must emit the same file. A copy that differs from `--print-skill` would make "paste it" and "run this" two different features.
- **Drift is the skill's job, not the UI's.** Carried over from the first round of this exploration: the skill checks `PRAGMA user_version` at query time, runs the documented queries anyway on a mismatch, and only stops on `no such column` / `no such table`, offering to refresh itself with `--print-skill` (asking first). A strict equality check would cry wolf: several migrations (5, 10, 17, 22) only clear `file_fingerprints`. A CI test that runs every `sql` block of the bundled skill against a freshly migrated database keeps its *"checked against schema 23"* claim true. None of the proposals needs UI for drift.
- **Database discovery is in the skill too.** `--print-db-path` first (it knows the Devel and `--sessions-dir` paths), then the well-known native and Flatpak paths.

## Where all three proposals agree

1. **Copy and `--print-skill` emit identical bytes.** No path or user-specific data is stamped into the copied text.
2. **The displayed command adapts to the build** (native, Flatpak, Flatpak Devel) — the user only ever sees the one that works for them.
3. **The toast says what is on the clipboard**, never where to put it.
4. **Nothing in the headerbar or the sidebar.** Copying a skill is occasional, not a daily control.

They diverge on **where the skills live in the UI**, **how much of the skill the user sees before copying**, and **how the command is presented**.

---

## Proposal A — GNOME HIG
*One group in Preferences, one row per skill*

![Proposal A — GNOME HIG](../mockups/agent-skill-access/proposal-hig.svg)

A new **Agent Skills** `AdwPreferencesGroup` on the *General* page, directly above *Advanced*. Description: *"Skills teach AI assistants to search your indexed sessions, read-only. Copy one and paste it wherever your assistant reads instructions."* — wording that explains the purpose without naming a destination.

- **One `AdwActionRow` per skill.** Title *Query Sessions*; subtitle line 1 *"Search sessions, transcripts and tool calls · schema 23"*; subtitle line 2 the **exact command** in monospace, `$ flatpak run dev.maciz.sessionschronicle --print-skill query-sessions` (or the native form). The command is always visible, not hidden behind a button — that is requirement 5.
- **Two suffixes.** A **Copy** text button (copies the skill; toast *"Skill "query-sessions" copied"*) and an icon-only button with a terminal glyph, tooltip and accessible label *Copy Terminal Command* (toast *"Terminal command copied"*). The text label goes on the primary action; the icon is the secondary one.
- **Group footer:** a selectable label *"List all skills from a terminal: `… --list-skills`"*. It scales: a second skill adds a row, the footer stays.

**Why this shape.** Stock widgets only (`PreferencesGroup`, `ActionRow`, `Button`, `Toast`), the same copy pattern as *Database Location* a few rows below, no new window, no menu entry. A second skill costs one row.

**Weaknesses.** Discovery: Preferences is the last place someone looks for a new capability. The command line in the subtitle is long — at narrow widths it ellipsizes or wraps, and an ellipsized command is unreadable even though the copy button still works. The user copies a document they have never seen.

---

## Proposal B — Mii Beta
*One row per skill. The command lives on the row it prints*

![Proposal B — Mii Beta](../mockups/agent-skill-access/proposal-mii-beta.svg)

Each skill has exactly two artifacts — **its text** and **the command that prints its text** — so each skill gets one row with two buttons, each next to the thing it copies, in a new **Agent Skills** group above *Advanced*. No dialog, no menu item, no preview.

- **Row title is the raw name `query-sessions`**, not *Query Sessions*: the user meets that token in the command one line below, in `--list-skills`, and in their assistant's skill list. *"One name in four places. A prettified title would be a fifth name for the same thing."*
- **Subtitle:** a summary + `schema 23`, then the exact command in `<tt>`, wrapping at spaces (`subtitle_lines(0)`).
- **Buttons:** an icon-only `utilities-terminal-symbolic` (*Copy command*) and a text button **Copy SKILL.md** — the label names the file, not a destination; *"Copy Skill"* is vague when a row has two copy buttons. Accessible labels include the skill name (*"Copy command for query-sessions"*) so N rows stay distinguishable to a screen reader.
- **The command is the one that works here, never a template:** `flatpak run <APP_ID> …` for stable and Devel, `sessions-chronicle …` when `PATH` resolves to `current_exe()`, the absolute binary path otherwise.
- **One registry, two consumers.** A `Skill { name, summary, schema, text }` slice in `crates/core/src/skills.rs` (`include_str!`) feeds the Preferences rows, `--list-skills` and `--print-skill`, so the GUI and CLI cannot disagree. The row summary comes from the registry, **not** from the frontmatter `description`, which is written to make an agent load the skill (*"Use when the user asks about…"*) and reads like a prompt fragment in a UI. A new skill is one array entry; its row appears automatically.
- **`--list-skills` lives in the README and `--help`**, not in the UI: it serves agents and scripts discovering what exists, and the rows already show every skill.
- **Override mode** (`--sessions-dir`) adds a subtitle line: *"Reads your regular index, not this window's database."* Unknown skill on the CLI → names the valid ones on stderr, exit 2.

→ full detail, edge-state table and a11y notes: [`_section-mii-beta.md`](../mockups/agent-skill-access/_section-mii-beta.md)  
Cost: the registry, two local CLI options with parse tests, ~80 lines in `preferences.rs`, `SCHEMA_VERSION`, the SQL-block test, a README section. No new component, no new `App` message, no GSettings key.

### A and B converged

A and B reached the same structure independently — same group, same placement, the command on the skill's row, two copy buttons — which is the strongest signal in this exploration. Mii Beta's remaining disagreements with A:

- **No `$ ` before the command.** Someone who copies the shown text by hand pastes `$ flatpak …` and gets `$: command not found`.
- **One name, not two.** A's title says *Query Sessions* while the command and toast on the same row say `query-sessions`.
- **A bare *Copy* label needs a caption** to say which of two buttons copies what — A's own mockup has one. *"A label that needs a caption is the wrong label."*
- **A's group description presumes a destination** (*"paste it wherever your assistant reads instructions"*), which the scope rules out.
- **The `--list-skills` footer** is a judgment call, not an error — premature with one skill.
- **Gaps in A's spec:** no absolute-path fallback for native runs from `builddir`, no override-mode line, no per-skill screen-reader labels.

### B on C

- **The rendered preview shows a different document from the one copied.** `render_markdown` is built for transcripts: it drops the frontmatter, styles the SQL fences and reflows the text. C's *Source* tab mitigates this, but then the preview's default view is the less honest one.
- **A window for one occasional copy** takes a primary-menu slot.
- **Drag-as-text** is a third, invisible path to the same bytes — and the targets that accept it are often terminals, which then run whatever lines were dropped.
- What C gets right, and B keeps: the command must be **visible**, not tucked away.

---

## Proposal C — Creative
*A skill is a document — show it like one before it is copied*

![Proposal C — Creative](../mockups/agent-skill-access/proposal-creative.svg)

Copying text you have not read is an act of trust, and the skill is a document the user is about to hand to an agent with shell access. So the creative proposal makes the skill something you **look at**, then copy.

- **Entry: *Agent Skills…* in the primary menu**, in the first section next to *Indexing Status…*: both describe the index and who can read it, neither is a setting.
- **The dialog** is an `AdwDialog` hosting an `AdwNavigationSplitView`. The sidebar lists skills (one today, *Query Sessions* / `query-sessions`); it collapses to a single page on narrow windows. A second skill adds a sidebar row.
- **The content pane is the skill itself**, rendered by `render_markdown` — the same renderer as assistant messages, so headings, SQL blocks and inline code look exactly like a transcript. An `AdwToggleGroup` switches **Preview / Source**; *Source* shows the raw Markdown in a monospace view, byte-identical to what gets copied.
- **One primary button, *Copy Skill*** (pill, suggested action), under the card. Toast *"Skill copied"*.
- **The card is draggable as text** (`GtkDragSource` with a `text/plain` `GdkContentProvider`, same bytes as *Copy Skill*). Dropping it on a chat box, an editor or a terminal pastes it. It creates no file — the drop target decides what happens, which is the "user's choice" constraint expressed as an interaction.
- **A terminal strip** docked at the bottom of the content pane: dark, monospace, `$ flatpak run dev.maciz.sessionschronicle --print-skill query-sessions` with a copy button. It reads as the terminal twin of the button above.

**Why.** It answers the question a cautious user actually has — *what am I about to give my agent?* — and makes the CLI visible as the same thing in another form, not as an extra setting. It reuses the renderer the app already ships.

**Weaknesses.** It is the biggest build: a new component, a split view, a drag source. A rendered preview of a document whose primary reader is an agent may look like documentation the user is expected to read. Drag-and-drop is invisible until someone tells you it exists, so it can only be a bonus, never the only path. And the primary menu gains an entry for an occasional action.

---

## Comparison

| Criterion | A — HIG | B — Mii Beta | C — Creative |
|---|---|---|---|
| Surface | Preferences group, one row per skill | Preferences group, one row per skill | Primary menu → dialog with split view |
| Row / item title | *Query Sessions* | **`query-sessions`** (same token as CLI) | *Query Sessions* + `query-sessions` |
| Copy button label | *Copy* | **Copy SKILL.md** | **Copy Skill** (primary pill) |
| Command visible | ✅ row subtitle | ✅ row subtitle, wraps | ✅ terminal strip |
| Command when not on `PATH` | not specified | **absolute path** | not specified |
| `--list-skills` shown | group footer | README / `--help` only | ❌ |
| See the skill before copying | ❌ | ❌ (`--print-skill … \| less`) | ✅ rendered + Source |
| Drag as text | ❌ | ❌ | ✅ |
| Holds N skills | +1 row | +1 registry entry → +1 row | +1 sidebar row |
| GUI/CLI single source | implied | **explicit registry** | implied |
| Override-mode caveat | ❌ | ✅ | ❌ |
| New components | none | none | 1 dialog + split view + drag source |
| Discoverability | low | low | medium (menu entry) |
| Complexity | Small | **Small** | Medium |

---

## Recommendation

> **Ship B. It is A, refined by the edge cases. Keep C's one valid point — the command is visible — and drop its dialog.**

**1. The inline row wins over the dialog.** A and B reached the same structure independently: a Preferences group above *Advanced*, one row per skill, the command visible on the row of the skill it prints, two copy buttons. C answers a real worry (*what am I handing my agent?*) with a window, a split view, a renderer reuse and a drag source — for an action done once per app upgrade. The honest answer to that worry is the source text, which the user sees wherever they paste it.

**2. Take B's details over A's.**
- **Title `query-sessions`.** One name across row, command, `--list-skills` and the assistant's skill list.
- **Copy SKILL.md.** Names what is copied, distinguishes the two buttons, presumes no destination.
- **Absolute-path fallback** when `sessions-chronicle` on `PATH` is not this binary. A command that fails when pasted is worse than no command.
- **Registry-sourced summary** rather than the frontmatter `description`, which is written for agents.
- **Override-mode line** — cheap, and it prevents a confusing assumption.
- **Accessible labels that name the skill**, so the design survives the second skill.
- **No `$ ` prompt in the displayed command**, and **no destination in the group description** — B's wording: *"Instructions an AI assistant can follow to read your sessions. Copy one here, or print it with the command shown on its row."*

**3. `--list-skills` stays out of the UI** (B over A). With every skill already listed as a row, a footer advertising a command that lists the same rows adds a line without adding information. It belongs in `--help` and the README, where agents and scripts look.

**4. The registry and the CI test are part of the feature, not follow-ups.** The registry is what makes "GUI and CLI cannot disagree" structural; the SQL-block test is what makes *schema 23* on the row a fact.

**Deferred:** a Source view of the skill (C's honest half). Revisit only if users ask what they are copying; it would be a monospace text view in the row's expander, not a dialog.

**Rejected:** C's dialog and primary-menu entry, the rendered preview, drag-as-text, any wording that names a destination.

**Complexity: Small** — one registry module, two local CLI options, one Preferences group (~80 lines), one constant, one test, one README section.

---

## Open questions

- **Two descriptions or one?** B separates the registry `summary` (UI and `--list-skills`) from the frontmatter `description` (written for agents). That is two strings to keep aligned; the alternative is one string that serves agents first and reads awkwardly in the UI.
- **Should the copied text include anything beyond the file** (a leading comment such as *"Save as query-sessions/SKILL.md"*)? The decisions above say no — the user chooses — but it is worth confirming once the skill exists.
- **`--list-skills` output format.** Plain `name  description` columns for humans, or also a machine-readable form? Out of scope unless an agent needs it.
- **Discoverability beyond the chosen surface.** A and B both sit in Preferences, the least discoverable place in the app. A README section and the release notes are certain; an in-app hint (empty search state, landing page) is a separate decision.
- **Verification:** copy, quit the app, paste — confirm the empty-clipboard behaviour on stock GNOME and decide whether it needs a mention.

## Sources

- [#232 — feat: agent skill to query the sessions SQLite database](https://github.com/supermaciz/sessions-chronicle/issues/232)
- [GNOME HIG — Boxed lists](https://developer.gnome.org/hig/patterns/containers/boxed-lists.html)
- [libadwaita — AdwNavigationSplitView](https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/class.NavigationSplitView.html)
- [GTK 4 — GtkDragSource](https://docs.gtk.org/gtk4/class.DragSource.html)
