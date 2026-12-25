# GNOME search result fields — Design

**Date**: 2026-12-17  
**Status**: Implemented [#242](https://github.com/supermaciz/sessions-chronicle/pull/242) (merged 2026-12-18)  
**Issue**: none  
**Exploration**: [Choosing what a result shows](../../explorations/2026-12-10-gnome-search-result-fields-exploration.md) (see its Decision section)  
**Builds on**: [GNOME search provider](2026-08-03-gnome-search-provider-design.md)

## Intent

A GNOME Activities result must say where a session comes from. Today, turning on matching text replaces the whole description, so the project, the AI assistant and the date disappear. This design appends the excerpt instead, puts the project first, and lets users choose which fields appear.

## Goals

- Four independent switches: project, assistant name, last activity, matching text.
- The default result keeps the fields it shows today, with the project first.
- The matched term sits near the start of the excerpt.
- A changed setting applies to the next `GetResultMetas` call without restarting the provider, including inside Flatpak.

## Non-goals

- Per-assistant icons (a separate change, with Flatpak export checks).
- Reordering fields, or a live preview in Preferences.
- Any change to matching, ranking, result IDs or the database schema.

## Anti-goals

- Showing transcript excerpts to anyone who has not opted in.
- Aborting the provider because a GSettings schema or key is missing.

## Approaches

1. **Extend the existing renderer (chosen).** Replace the `show_excerpts` boolean with a set of four fields. The change is small and keeps the first prompt as the title. The excerpt remains the field Shell cuts first.
2. **Put the project in the title.** The project would be harder to cut off, but it would repeat on every row and depart from GNOME convention. This remains the fallback if the screenshot check fails.
3. **Show the assistant as an icon.** This saves text width but requires extra exported icons, and Orca does not announce the icon. Deferred.

## Settings

Add three keys to `data/dev.maciz.sessionschronicle.gschema.xml.in`. The existing excerpts key keeps its name, type and default, so there is no migration.

| Preferences row, in order | Key | Type | Default |
|---|---|---|---|
| Project | `search-provider-show-project` | `b` | `true` |
| Assistant name | `search-provider-show-assistant` | `b` | `true` |
| Last activity | `search-provider-show-date` | `b` | `true` |
| Matching text | `search-provider-show-excerpts` | `b` | `false` |

Update the excerpts key's description: it currently lists the fields shown when excerpts are off, which are now configurable.

In `src/ui/modals/preferences.rs`, the *System Search* group contains four `AdwSwitchRow`s bound to these keys, followed by the existing row that points to Settings ▸ Search. The group description is *Details shown in Activities search results*. *Matching text* has the subtitle *May reveal private session content*.

## Rendering

`ShellSearchMetadata::render` in `crates/core/src/database/shell_search.rs` takes a struct of four booleans instead of `show_excerpts`. Its `Default` implementation matches the table above.

### Title

- First prompt, whitespace collapsed, at most 60 characters (unchanged).
- If the prompt is missing or blank: `Untitled Claude Code session`, with the actual assistant's name, or `Untitled session` when *Assistant name* is off.

### Description

Join the enabled, nonempty fields with ` · ` in this order: project, assistant, last activity, excerpt.

```text
Default:      sessions-chronicle · Claude Code · 3 days ago
All four on:  sessions-chronicle · Claude Code · 3 days ago · …fix the pagination when the…
All off:      (title only)
```

- A missing or blank project reads `Unknown project` when *Project* is on.
- The project is limited to 60 characters, or **40 when the result displays an excerpt**. The 40 is provisional (see [Character limits](#character-limits)).
- An excerpt is displayed only when *Matching text* is on and a nonblank snippet exists. Otherwise the field is omitted, with no trailing separator.
- The description is always a single line.

### Excerpt

1. Call `snippet()` with `U+0002` and `U+0003` around matches, keeping the 32-token window.
2. Collapse whitespace and find the first opening marker.
3. Keep at most 12 characters before the match, starting at a word boundary when one is available.
4. Remove every `U+0002` and `U+0003`, including any that came from the transcript.
5. Limit the result to 40 characters, including a `…` at each end where text was cut. Count and cut on `char` boundaries.

If no marker is found, start from the beginning of the snippet. Shell does its own highlighting, so markers must never reach it.

## Reading settings in the provider

In `crates/search-provider/src/db_worker.rs`:

- Look up the schema before creating `gio::Settings`, as today. A missing schema gives the defaults for all fields.
- Check each key with `has_key` individually. A missing key gives that field's default without affecting the others.
- Read all four values for every metadata request and return them with the rows, so one response uses one consistent set.
- Load snippets only when *Matching text* is on and a match expression exists.

**Process pending GLib events before each read.** Without dconf access, as in our Flatpak, GSettings uses its `keyfile` backend. That backend reloads the file from a file-monitor event, which needs a GLib main context to be iterated. The provider runs on `async_io` and never iterates one. A small Python script reproduced the effect: the value stayed stale after the file changed, even through a new `Settings` object, and updated once the context was drained.

The worker thread that creates the `Settings` object therefore runs the default main context's pending events, without blocking, before reading. This also covers the existing excerpts switch.

## Character limits

The project limit can only be settled in a real GNOME Shell, so this check happens after implementation and before the PR. Compare limits of 40 and 24 characters at 1920 and 1366 px, at 100% and 200% scale where supported. Use a 60-character prompt, a long project name and a match late in the message, with these fields enabled:

- all four;
- project, last activity and matching text;
- project and matching text.

Keep the longest limit that leaves the project recognizable and the matched term visible. If neither works, stop and return to the exploration: try a 48-character title with excerpts and compare it with approach 2 before changing the title.

## Tests

**Rendering** (`shell_search.rs`)

- All 16 field combinations, with and without a snippet: order, separators, single line.
- Missing, blank and oversized projects and prompts, and both untitled titles.
- The default description is `sessions-chronicle · Claude Code · 3 days ago`.
- A 60-character project survives without an excerpt and is limited when one is displayed.
- Only *Matching text* on, with no snippet, gives an empty description.
- With a match at token 30 of a long message, the term starts within the first 15 characters of the excerpt.
- No marker remains, including when the transcript contains marker characters. Multibyte text is cut safely.

**Provider** (`crates/search-provider/tests/private_bus.rs`, `db_worker.rs`)

- A missing schema gives the default fields.
- A schema with only the excerpts key, and one with a subset of the new keys, both work.
- With the `keyfile` backend, changing each available key while the provider runs updates the description and leaves result IDs unchanged. Poll with a deadline, because file-monitor events arrive asynchronously.
- The current helper writes its keyfile group as the application ID. The backend expects the schema path without its outer slashes (`dev/maciz/sessionschronicle/Devel` in the test schema), so the helper must be corrected for this test to mean anything.

**Preferences** (`preferences.rs`)

- Row order, titles, subtitle, defaults and the binding of each switch.

**Manual**

- In a Flatpak build, change a switch while the provider is still running and confirm that the next search reflects it.

## Documentation

- Update the README paragraph about GNOME search to mention the configurable fields.
- Include an updated screenshot of the Preferences group in the PR.

## Left to the builder

- Names of the new types and helpers, and how the key-to-field mapping is written.
- How the preferences helper returns its rows to the tests.
