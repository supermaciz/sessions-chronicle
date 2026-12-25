# Agent skill CLI design

**Date**: 2026-11-29  
**Status**: Implemented [#233](https://github.com/supermaciz/sessions-chronicle/pull/233) (merged 2026-11-29)  
**Issue**: [#232 — feat: agent skill to query the sessions SQLite database](https://github.com/supermaciz/sessions-chronicle/issues/232)  
**Exploration**: [Agent skill access from the GUI](../../explorations/2026-11-28-agent-skill-access-exploration.md)

## Intent

Sessions Chronicle ships an agent skill, [`query-sessions`](../../../skills/query-sessions/SKILL.md), that teaches AI assistants to read the local session index. Users and assistants need a supported way to get the version of that skill that matches the installed app. This design adds two terminal options, `--list-skills` and `--print-skill NAME`, for that purpose.

The CLI has three consumers:

1. **Terminal users** who want to read the skill or save it themselves (`sessions-chronicle --print-skill query-sessions > SKILL.md`).
2. **AI assistants** that refresh their copy of the skill. The bundled skill already tells them to: on `no such table` or `no such column`, it asks for a skill matching the app version and states that *"newer builds print it with `--print-skill query-sessions`"*.
3. **The future Preferences group** (proposal B in the exploration). It shows the exact command for each skill and copies the same bytes the CLI prints. That group consumes the registry defined here, and it is designed separately.

## Goals

- `--list-skills` shows every bundled skill with a one-line summary.
- `--print-skill NAME` writes a bundled skill to stdout byte for byte.
- Both options work without a display, a registered GResource, or an indexed database, the same way `--print-db-path` does.
- One registry in the core crate is the only source for skill names, summaries, and text, so the GUI and the CLI cannot disagree later.

## Non-goals

- Installing, exporting, or writing skills to AI assistant directories.
- Preferences UI. The registry is shaped for it, but no UI work is part of this design.
- Commands that query the index (a JSON CLI or MCP, see `docs/IDEAS.md`).
- A machine-readable `--list-skills` format.
- The CI test that runs every `sql` block of the bundled skill against a freshly migrated database. It checks the skill's content, not the CLI. It belongs to the work that adds the schema number to the registry for Preferences.
- Changing `--print-db-path` behavior.

## Anti-goals

- Output that differs from the file in the repository. That includes no added header, path, version stamp, or trailing newline.
- Shipping the repository's development skills. `skills/` also contains `bump-version`, `jscpd`, `learn-rust`, `pr-quiz`, and others, and none of them may appear in `--list-skills`.
- A panic or a Rust backtrace when the output is piped into `head` or `less` and the reader exits early.

## Approaches

The approach (local early-exit options plus a core registry) was settled in the exploration. Only the `--list-skills` format was open:

| Format | Trade-off |
| --- | --- |
| **Aligned columns** (chosen) | The longest name sets the width of the name column. Readers can scan names and descriptions separately. |
| A visible dash between name and description | Gives each row a clear separator, but the descriptions start at different columns. |

The user chose aligned columns. The output is plain text for people reading it in a terminal.

## Skill registry (`crates/core/src/skills.rs`)

A new public module in `sessions-chronicle-core`, exported from `lib.rs`:

```rust
pub struct Skill {
    pub name: &'static str,
    pub summary: &'static str,
    pub text: &'static str,
}

pub const SKILLS: &[Skill] = &[Skill {
    name: "query-sessions",
    summary: "Search indexed sessions, transcripts, and tool calls",
    text: include_str!("../../../skills/query-sessions/SKILL.md"),
}];

pub fn find(name: &str) -> Option<&'static Skill>;
pub fn format_listing(skills: &[Skill]) -> String;
```

- **Explicit list, not a directory scan.** A skill ships only when it has an entry in `SKILLS`. That keeps the development skills out.
- **`include_str!` reaches outside the crate** (`crates/core/` → repository root). This works for every build we run: Cargo workspace builds, Meson (which calls Cargo on the workspace root manifest), and both Flatpak manifests (`"type": "dir", "path": "../"`). The core crate is not published, so the paths that `cargo package` allows do not apply. Cargo reruns the build when the included file changes.
- **The summary is separate from the frontmatter `description`.** The frontmatter is written so that an agent decides to load the skill ("Use this whenever…"). The summary is a short line for people. The exploration lists this as an open question, and this design takes the two-string answer.
- **The summary is not translated in v1.** The CLI exits before `textdomain()` runs, and agents parsing the output benefit from stable English. When Preferences displays the summary, it can pass the string through `gettext` at display time. Marking it for `xgettext` is deferred to that work.
- **No `schema` field yet.** Preferences adds it together with the SQL-block test that makes the number trustworthy.
- **Order** is the declaration order in `SKILLS`, which is also the listing order. New skills are appended.
- Names are unique, lowercase kebab-case, and match the `name:` frontmatter of their file. A unit test enforces all three.

## Command behavior

### `--list-skills`

Writes `format_listing(SKILLS)` to stdout. Each line contains the skill name padded on the right to the width of the longest name, followed by four spaces, the summary, and `\n`. There is no header, no blank line, and no trailing space.

```text
query-sessions    Search indexed sessions, transcripts, and tool calls
```

Width is counted in `char`s. Kebab-case ASCII names make this equal to display width.

### `--print-skill NAME` / `--print-skill=NAME`

- **Known name:** writes `Skill::text` to stdout with `write_all`, unchanged. It keeps the frontmatter and the file's line endings (currently LF, ending with a newline), and it adds nothing. Exit status 0.
- **Unknown name:** stdout stays empty. stderr gets one line, `error: unknown skill 'NAME'; available skills: query-sessions` (names comma-separated, in registry order). Exit status 2, the same status clap uses for usage errors.
- **Missing value** (`--print-skill` at the end, or followed by `--` or another option): clap's standard "a value is required" error, exit 2.
- **Name matching is exact** and case-sensitive.

### Output errors

The skill output goes through a small helper that locks stdout, calls `write_all`, and then calls `flush`:

- `ErrorKind::BrokenPipe` → exit 0 silently. The reader chose to stop (`| head`, quitting `less`).
- Any other write error → `error: failed to write to stdout: …` on stderr, exit 1.

`println!` is not used for skill output, because it panics on EPIPE. Rust ignores `SIGPIPE`, so the error does reach us.

### Combining options

- `--list-skills`, `--print-skill`, and `--print-db-path` are mutually exclusive (clap `conflicts_with_all`). Each invocation has a single stdout contract. A conflict is a clap error, exit 2.
- `--sessions-dir` may accompany any of them. It does not change skill output.
- All three options are recognized only before the `--` delimiter, like the existing local options. After `--`, they are forwarded to GApplication unchanged.
- The skill options exit before `gtk::init()`, logging setup, gettext binding, and GResource registration. They do not contact a running instance.

## Code changes

- **`crates/core/src/skills.rs`** (new) and `crates/core/src/lib.rs`: the registry above.
- **`src/startup.rs`**:
  - `LocalArgs` gains `list_skills: bool` (doc: *"List bundled agent skills and exit."*) and `print_skill: Option<String>` (`value_name = "NAME"`, doc: *"Print a bundled agent skill to stdout and exit."*). The three output options get `conflicts_with_all`.
  - `parse_invocation` routes `--list-skills`, `--print-skill` (plus its value, using the same peek rule as `--sessions-dir`), and `--print-skill=…` to `local_args`.
- **`src/main.rs`**: after `parse_invocation`, and next to the `print_db_path` branch, handle `list_skills` and `print_skill` with the output helper. Exit through `std::process::exit` with the codes above.
- **`README.md`**: a new "Command-line options" section after "Build from source (native)". It covers `--sessions-dir`, `--print-db-path`, `--list-skills`, and `--print-skill NAME`, with the native and `flatpak run dev.maciz.sessionschronicle …` forms, and the example `sessions-chronicle --print-skill query-sessions > SKILL.md`. Devel users substitute `dev.maciz.sessionschronicle.Devel`.

## Verification

Unit tests in `crates/core/src/skills.rs`:

- `format_listing` with two synthetic skills of different name lengths. Both summaries start at the same column, the shorter name is padded, there are four spaces after the longest name, and every line ends with `\n`.
- Every `SKILLS` entry has a unique kebab-case name that equals the `name:` in its frontmatter. Every `text` is non-empty and starts with `---\n`.
- `find` returns the entry for `query-sessions` and `None` for `Query-Sessions` and `nope`.

Parser tests in `src/startup.rs`:

- `--print-skill query-sessions` and `--print-skill=query-sessions` populate `print_skill`. The GApplication arguments remain only the program name.
- `--list-skills` after `--gapplication-service` stays local, and the service option is still forwarded.
- `-- --list-skills` is forwarded and not parsed as local.
- `--print-skill` alone, `--print-skill --list-skills`, and `--list-skills --print-db-path` are clap errors.
- `--sessions-dir DIR --list-skills` parses.

Integration tests in `tests/cli_agent_skills.rs`, following `tests/cli_print_db_path.rs`:

- `--print-skill query-sessions` stdout equals `std::fs::read("skills/query-sessions/SKILL.md")` byte for byte. stderr is empty and the exit status is 0.
- `--list-skills` stdout equals `format_listing(SKILLS)`, and it contains `query-sessions`.
- `--print-skill nope` returns exit 2, empty stdout, and stderr containing `unknown skill 'nope'` and `query-sessions`.
- `--help` mentions `--list-skills` and `--print-skill`.
- Without a display: run with `DISPLAY` and `WAYLAND_DISPLAY` removed from the environment, and check that both skill options succeed. This proves the exit happens before GTK.
- Broken pipe: spawn `--print-skill query-sessions` with piped stdout, drop the read end right away, and check that the exit status is 0 and stderr contains no `panicked`.

Plus the Definition of Done in `AGENTS.md`: `cargo fmt`, `cargo clippy -D warnings`, and the headless test suite. A Flatpak build is not required because no packaging files change. One manual `flatpak run … --print-skill query-sessions` after the next Flatpak build confirms the `include_str!` path.

## Left to the builder

- The exact name and location of the stdout helper (in `main.rs` or a small `src/cli.rs`).
- Whether `find` is a free function or a method on a registry type.
- The wording inside the README section, within the content listed above.

## Calls made in this revision (not yet confirmed by the user)

- Broken pipe exits 0 silently, and other write errors exit 1.
- The summary stays untranslated in v1, and `gettext` is applied at display time when Preferences ships.
- The `schema` registry field and the SQL-block CI test are deferred to the Preferences work.
- Listing order is registry declaration order.
- Name matching is exact and case-sensitive.
- The README gains a "Command-line options" section, because none exists today.
