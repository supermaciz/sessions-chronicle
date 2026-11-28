# Proposal — Mii Beta

![Mii Beta proposal](proposal-mii-beta.svg)

**Verdict in one line:** each skill has exactly two artifacts, **its text** and **the command that prints its text**. So each skill gets **one row with two buttons**, each button next to the thing it copies, in **one new Preferences group built to hold a list**. There is no dialog, no menu item and no preview. No label anywhere says where to paste.

## What the system actually does

- **A skill is a static file baked into the binary.** `query-sessions` today, more later. Its bytes change only when the app version changes. Copy and `--print-skill` must produce **identical bytes**, or "the skill" means two different things depending on where you got it.
- **The command is per skill, not per app.** `--print-skill query-sessions` takes the skill name as an argument. With N skills there are N commands. Only `--list-skills` is app-level.
- **The command form depends on how the app runs, and the app knows how it runs.** `is_flatpak()` already exists (`src/utils/terminal.rs:8`, `/.flatpak-info` or `FLATPAK_ID`). `APP_ID` separates stable from Devel (`dev.maciz.sessionschronicle.Devel` is a different Flatpak *and* a different DB directory, `crates/core/src/session_sources.rs:134`). Natively, `std::env::current_exe()` tells whether `sessions-chronicle` on `PATH` is this binary or whether the user is running from `builddir`.
- **The frontmatter `description` is not UI text.** It is written to make an agent load the skill ("Use when the user asks about…"). Shown as a row subtitle it would read like a prompt fragment, because that is what it is.
- **The clipboard is owned by the process.** On GNOME/Wayland there is no clipboard manager by default. If the user copies and then quits the app before pasting, the paste is empty. This matters for verification (below), not for the design.

## The surface: Preferences ▸ General ▸ **Agent Skills**

A new `AdwPreferencesGroup`, placed directly **above "Advanced"**. It is not a primary-menu item: the copy is a one-time action, and the primary menu is for things people reach repeatedly (Indexing Status, Preferences, Keyboard, About).

- **Group title:** `Agent Skills`. That is the external format's name, which the project terminology allows. The prose around it says "AI assistant".
- **Group description:** `Instructions an AI assistant can follow to read your sessions. Copy one here, or print it with the command shown on its row.`  
  It says what a skill *is* and the two ways to get one. It says nothing about where it goes. That stays the user's choice, as the brief requires.

### One row per skill (`AdwActionRow`)

| Part | Content | Source |
|---|---|---|
| Title | `query-sessions` | the skill's `name`, the same token as the CLI argument and the frontmatter |
| Subtitle, line 1 | `Search and read past sessions from the local index · schema 23` | registry `summary` + `schema` |
| Subtitle, line 2 | the exact command for this machine, in `<tt>`, wrapping at spaces | built at runtime (below) |
| Suffix 1 | flat icon button `utilities-terminal-symbolic`, tooltip and accessible label **"Copy command"** | copies line 2 |
| Suffix 2 | text button **"Copy SKILL.md"** | copies the skill's bytes |

**Why the title is the raw name `query-sessions` and not "Query Sessions":** the user will type or read that token in the command one line below, in `--list-skills`, and in their assistant's skill list. One name in four places. A prettified title would be a fifth name for the same thing.

**Why "Copy SKILL.md" and not "Copy Skill" or "Copy for Assistant":** the button copies the file, frontmatter included, byte for byte. The label names the file, not a destination. "Copy for Assistant" presumes where it goes. "Copy Skill" is vague when the row has two copy buttons.

**Why two buttons and not one:** they copy two different things for two different places. The text goes wherever the user wants a snapshot. The command goes into a terminal, a script, or an agent that can run it, and it always prints the *current* version. A single button would have to guess, and a split button would hide the command, which scope item 3 says must be visible. Two buttons stay distinguishable because one has a text label and one has a terminal glyph, and each sits next to what it copies.

**Toasts:** `query-sessions SKILL.md copied` and `Command copied` (2 s, matching the existing "Path copied to clipboard"). Neither toast suggests a next step.

### The command shown is the one that works here, never a template

| Running as | Line 2 shows |
|---|---|
| Stable Flatpak | `flatpak run dev.maciz.sessionschronicle --print-skill query-sessions` |
| Devel Flatpak | `flatpak run dev.maciz.sessionschronicle.Devel --print-skill query-sessions` |
| Native, `sessions-chronicle` on `PATH` resolves to `current_exe()` | `sessions-chronicle --print-skill query-sessions` |
| Native, not on `PATH` (builddir, `cargo run`) | `<absolute current_exe path> --print-skill query-sessions` |

The Flatpak form uses `APP_ID`, not a literal, so Devel users never copy a command that prints the stable build's skill. If `PATH` resolution fails, the fallback is the absolute path. A command that does not run when pasted is a dead affordance.

### One registry, two consumers

```rust
struct Skill { name: &'static str, summary: &'static str, schema: i64, text: &'static str }
pub const SKILLS: &[Skill] = &[ /* query-sessions, include_str!(…) */ ];
```

The Preferences group iterates `SKILLS`. `--list-skills` prints `name  (schema N)` followed by the indented `summary`. `--print-skill <name>` prints `text`. Because the GUI and the CLI read the same slice, they cannot disagree about names, summaries or bytes. Adding a skill means one array entry, and its row appears automatically. That is the whole "must hold a list" requirement, met without a list widget, a search field or a selection model that would be overkill for one item.

`--list-skills` is documented in the README and `--help`, not on the row. It is for agents and scripts discovering what exists, and the row already shows the one skill it describes.

## Challenging the other two

**(A) HIG: "Agent Skills" group above Advanced, one row per skill, command on the row, terminal-icon + "Copy" suffixes, `--list-skills` footer.** A and this proposal reached the same structure independently: same group, same placement, the command on the skill's row, two suffixes. That convergence is the strongest evidence for the structure. The disagreements are in the details, and each detail is a place where the UI says something slightly untrue:

- **`$ ` prefix in the displayed command.** The subtitle reads `$ flatpak run …`. The terminal button copies without it, but the text is visible and selectable, and anyone who selects it by hand pastes `$ flatpak …` and gets `$: command not found`. The prompt glyph is decoration placed inside copyable text. Drop it, since `<tt>` already marks the line as a command.
- **Title "Query Sessions" vs `query-sessions`.** The row sits one line above a command containing `query-sessions`, and the toast says `Skill "query-sessions" copied`. That is two names for one thing in the same row. The raw name is the one the user will meet in `--list-skills` and in their assistant's skill list.
- **"Copy" vs "Copy SKILL.md".** With two copy buttons on the row, a bare "Copy" leaves the user to guess which of the two things it copies. A's own mockup needs a caption to explain it ("'Copy' = the skill text · terminal icon = the command"). A label that needs a caption is the wrong label.
- **Group description, line 2: "Copy one and paste it wherever your assistant reads instructions."** That presumes the destination, and the scope says the UI must not. My description names the two ways to get a skill and stops.
- **`--list-skills` footer: fine, but premature.** A selectable footer label is a reasonable way to show it. With one skill it is a third command in a group that already shows one, and it answers a question ("what else is there?") that the row list answers visually. I'd move it to README and `--help` until there are two or more skills, then reconsider. This is a judgment call, not an error.
- **Gaps in A's spec,** not mistakes in what it draws: no absolute-path fallback for native runs off `PATH` (A says only "Native builds show `sessions-chronicle`…", which fails from `builddir`), no override-mode line, no `APP_ID`-based Devel command, and no per-skill accessible labels on the two buttons (with N rows, "Copy" announced N times is useless to a screen reader).

**(C) Creative: primary-menu dialog, rendered preview, big Copy, terminal strip, draggable card.**
- **A window for one copy action** is surface multiplication. It also takes a primary-menu slot for something done once per app upgrade.
- **The rendered preview is the wrong rendering.** The markdown renderer is built for transcripts. It would hide the frontmatter, turn the SQL fences into styled blocks and reflow the text. So the user inspects a *different* document from the bytes they copy. The concern behind it is legitimate: you are handing an agent instructions to run SQL on your history, and you should be able to read them. But the honest preview is the source, and the source is one command away (`--print-skill query-sessions | less`) and visible wherever you paste it.
- **Drag-as-text** is a third path to the same bytes. It has no visible affordance in a modal dialog, and the targets that accept it are mostly terminals, which then run whatever lines you dropped. That is not a feature you want to discover by accident.
- What C gets right: the command should be **visible**, not tucked into a menu. Kept.

**Withdrawn from my earlier draft: renaming "Advanced" to "Database".** It was right when the only skill read the database. The skills list must hold future skills that may not, and putting a list under "Database" would make the group title false the day the second skill ships. "Advanced" keeps Database Location and Reset; "Agent Skills" sits above it.

## Drift: reported where the eye is

The app cannot know where a copied skill ended up, so it never tracks staleness. The skill does at query time, because it can see both its own stamp and the DB:

1. `PRAGMA user_version`.
2. **Equal to the stamp:** proceed.
3. **Higher than the stamp:** run the documented queries anyway. If they succeed, answer with a one-line note. If one fails with `no such column` / `no such table`, the skill tells the agent to **ask the user** whether to read the current version with `<command> --print-skill query-sessions`. The skill text includes both forms, native and `flatpak run`. Reading stdout into context needs no file. Rewriting the file the skill was loaded from happens **only if the user says so**, because the app's "no writes" rule should not be quietly broken by the agent either.
4. **Lower than the stamp** (downgrade, or a copy from a newer Devel build): same flow, worded as "older".
5. **DB not found:** `Open Sessions Chronicle once to build its index`. Never create the file, never use `immutable=1`.

Breaking only on real query failure matters because several migrations (5, 10, 17, 22) only clear `file_fingerprints`. A skill that refused to run on every `user_version` bump would raise false alarms after harmless upgrades.

**Skill DB discovery order** (inside `SKILL.md`): `sessions-chronicle --print-db-path`, then `flatpak run dev.maciz.sessionschronicle --print-db-path`, then the well-known stable paths. `--print-db-path` exits before `gtk::init()` (`src/main.rs:81`), so it is cheap, and it is the only resolver that knows the Devel ID and any future path change.

## Keeping "schema 23" true

The subtitle's `schema 23` is a claim, so it needs a test:

- `pub const SCHEMA_VERSION: i64 = 23` in `crates/core/src/database/schema.rs`, replacing reliance on the inline `PRAGMA user_version = 23`.
- An integration test migrates a fresh DB, extracts every fenced `sql` block from each registered skill's text, runs them read-only with placeholder bindings, and asserts that `Skill::schema == SCHEMA_VERSION` and that the frontmatter stamp matches.
- A layout change that breaks a documented query fails CI. A fingerprint-only migration costs a one-line bump. The number on screen is the number CI verified.

Without this test, the row shows a version label that drifts silently away from the file it describes. Better not to ship the row than to ship that.

## Edge states

| Situation | Behavior |
|---|---|
| Override mode (`--sessions-dir`, `sessions-override.db`) | the subtitle gets a third line: `Reads your regular index, not this window's database`. The skill discovers `sessions.db` through `--print-db-path` without `--sessions-dir`, and the row says so instead of letting the user assume otherwise. The command shown is unchanged, since the skill text does not depend on the mode |
| Devel build | `APP_ID`-based command; the skill's `--print-db-path` step finds the Devel DB |
| Native from builddir | absolute-path command (above) |
| Unknown skill name on the CLI | `--print-skill nope` prints `unknown skill: nope` plus the `--list-skills` output to stderr and exits 2, so an agent sees the valid names |
| Narrow (360 px) | the command wraps at spaces (`subtitle_lines(0)`); the two suffixes keep their size. The Flatpak command takes two lines, which is acceptable for a dialog read once |
| App quit before paste | clipboard empty on stock GNOME (no clipboard manager). That is the platform's behavior, not ours. The command is the copy that survives |

## What I delete, and why nothing is lost

- **From A: the `$ ` prefix, the prettified title and the bare "Copy" label.** The structure stays; these three details each say something slightly untrue. Also from A: the "paste it wherever your assistant reads instructions" line, which presumes the destination.
- **C's dialog and primary-menu entry.** A window for one copy action.
- **C's rendered preview.** It renders away the bytes being copied. The source is available via `--print-skill … | less` and at the paste site.
- **C's draggable card.** A third, invisible path to the same bytes.
- **Any "paste into your assistant" or "for Claude Code" wording.** It presumes the destination.
- **My own Advanced → Database rename.** False once a non-DB skill exists.

## Accessibility

- Tab order in the row: Copy command → Copy SKILL.md. Both are real `GtkButton`s and activate with Space/Enter.
- The icon-only button sets `accessible-label` to "Copy command for query-sessions", and Copy SKILL.md to "Copy query-sessions SKILL.md". With N rows, a screen reader user must hear which skill each button acts on. A tooltip alone is not announced.
- Escape closes the Preferences dialog as usual; no new modal is added.
- Toasts are announced by the `AdwPreferencesDialog` toast overlay.
- Large text and high contrast: only stock widgets and the existing `<tt>` subtitle markup (the same as Database Location), with no custom CSS.

## What this costs to build

- `crates/core/src/skills.rs` (new, small): the `Skill` registry with `include_str!` of `skills/query-sessions/SKILL.md`. Embedding it in the binary instead of the gresource keeps the CLI path free of resource registration, since it runs before `gtk::init()`.
- `src/startup.rs` / `src/main.rs`: `--print-skill <name>` and `--list-skills` as local options next to `--print-db-path`, plus their parse tests (mirroring the existing `print_db_path_*` tests).
- `src/ui/modals/preferences.rs`: one `build_agent_skills_group(override_mode)` loop over `SKILLS`, a command builder that reuses `is_flatpak()` (move it to `utils` if it needs to be shared), and two clipboard handlers. About 80 lines, plus a `#[gtk::test]` for labels like `system_search_rows_match_schema_and_design`. `Init` gains `override_mode: bool`.
- `crates/core/src/database/schema.rs`: `SCHEMA_VERSION`.
- `tests/`: the SQL-block execution test.
- `README.md` / `--help`: one "Agent skills" section naming both CLI options.

Net: one group, one row per registry entry, no new component, no new `App` message, no new window, no GSettings key, and no renderer reuse that would need its own edge cases.
