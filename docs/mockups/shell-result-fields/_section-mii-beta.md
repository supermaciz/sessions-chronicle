# Proposal — Mii Beta

**Date**: 2026-12-10  
**Builds on**: [`2026-08-01-gnome-search-configurability-exploration.md`](../../explorations/2026-08-01-gnome-search-configurability-exploration.md) · [`2026-08-03-gnome-search-provider-design.md`](../../superpowers/specs/2026-08-03-gnome-search-provider-design.md)  
**Mockup**: [`proposal-mii-beta.svg`](proposal-mii-beta.svg)

![Proposal — Mii Beta](proposal-mii-beta.svg)

**Verdict in one line:** keep the maintainer's shape (independent switches, fixed order, excerpt last), but **cut the Date switch**, **anchor the excerpt on the match**, and stop designing for a "line 2" that GNOME Shell does not draw.

---

## 1. What is actually happening

### What we send

`ShellSearchMetadata::render` (`crates/core/src/database/shell_search.rs:106-139`) returns two strings.

- `name`: `first_prompt`, whitespace collapsed, at most 60 chars. Fallback: `Untitled <Assistant> session`.
- `description`: `Claude Code · sessions-chronicle · 3 days ago`. With `search-provider-show-excerpts` on, the FTS snippet (`snippet(messages_fts, 0, '', '', '…', 32)`, cut to 100 chars) **replaces** that whole string. It falls back to the metadata line only when there is no snippet.

So the maintainer's complaint is a mechanical fact, not a matter of taste. The switch says "show matching text". What it actually does is **delete the assistant, the project and the date**. The name hides the trade it makes. Read literally, the current switch should be called "Replace session details with matching text", and nobody would turn that on.

### What Shell draws (checked against GNOME Shell 51.1)

From `js/ui/search.js`, `ListSearchResult` (extracted from `libshell-51.so`), with CSS from `gnome-shell-light.css`:

- **One horizontal row, not two lines.** `list-search-result-content` is a horizontal `St.BoxLayout` holding `[icon 24 px][name]` and then `[description]` beside it. The description sits to the right of the title, in `#afafb1`. Every "line 1 / line 2" mockup ever drawn for this feature was wrong, including the one I drew in August. I'm pleading guilty here.
- **Only the first `\n` line of `description` is used** (`description.split('\n')[0]`).
- **Terms are highlighted in the description only, never in the title.** `_highlightTerms` runs the query terms through `Highlighter` (a case-insensitive regex that wraps them in bold markup) on the description. The title is a plain `St.Label`.
- **Both labels ellipsize at the end.** When the row runs out of width, Clutter's box layout gives the shortfall to the child furthest from its natural width. That child is the description, which is longer. In practice, **the tail of the description is what disappears first.**
- **The icon is `gicon`, 24 px.** Today it is the app icon on every row. The provider column on the left of the section already shows that same app icon at `PROVIDER_ICON_SIZE`, so the five per-row icons carry **zero bits** of information.
- **Orca:** the title label is the accessible name, and the description is linked with `DESCRIBED_BY`, so it gets read in full: our full string, not Shell's ellipsized one. The `St.Icon` is not announced.
- **The overview stays dark in light mode**: `.search-section-content` is `#38383b`. The mockup draws it that way on purpose.

### Surface count

There is one surface: the existing **System Search** group in `src/ui/modals/preferences.rs:217-245`. Nothing here justifies a second one.

---

## 2. What is wrong with the brief as stated

1. **"Excerpt last" alone hands the matched term to the scissors.** The excerpt sits last on a line that Shell cuts from the right. The current snippet is a 32-token window with no guarantee about where the match lands in it. So the bolded term is often the first thing Shell's ellipsis eats. The user then sees a grey fragment that doesn't contain the word they typed, and the one place Shell highlights anything goes to waste. *Excerpt last is right. An unanchored excerpt last is decoration.*
2. **The Date switch fails the knob test.** Toggling it changes something you can see, but there is no outcome anyone would deliberately choose it for. It also creates the all-off case, and that case collides with a settled constraint: results must stay distinguishable. First prompts repeat ("continue", "/init", "fix the tests"). Two such rows with no date are identical. A switch whose only effect is breaking a guarantee isn't a preference. It's a trap with a toggle on it.
3. **"Show assistant" must say what it controls.** If the icon ever carries the assistant (§3.4), a switch called "Show assistant" that leaves a Claude glyph on screen is lying. Name it after the text it removes.

---

## 3. What it should be

### 3.1 Fixed anatomy

```
[icon]  <first prompt, ≤60>   [Assistant · ][Project · ]<date>[ · …excerpt…]
         title (fixed)         description, fixed order, one line
```

- **Title**: always the first prompt. Not configurable. I agree with the maintainer here.
- **Date**: always present, the last metadata field. It is the distinguishability floor, and it costs about 12 chars.
- **Assistant name, Project, Matching text**: three independent switches.

### 3.2 Preferences: the System Search group

| Row | Widget | Key | Type | Default |
|---|---|---|---|---|
| Show assistant name | `AdwSwitchRow` | `search-provider-show-assistant` | `b` | `true` |
| Show project | `AdwSwitchRow` | `search-provider-show-project` | `b` | `true` |
| Show matching text in results | `AdwSwitchRow` (existing) | `search-provider-show-excerpts` | `b` | `false` |
| Turn system search on or off in Settings | `AdwActionRow`, `activatable(false)` (existing) | — | — | — |

Group description, which states the fixed parts so the missing Date switch doesn't look like an oversight:  
*"Each result shows the session's first prompt and when it was last active."*

Subtitle for the excerpt row (it now adds instead of replaces, and the privacy warning stays):  
*"A short excerpt around the match, after the date. Anyone who can see your screen can read it."*

**Defaults reproduce today's excerpt-off output byte for byte.** For the users who already enabled excerpts, this is an improvement, not a regression.

**The shipped `search-provider-show-excerpts` key keeps its name, type and default.** Only its rendering changes, from *replace* to *append*. GSettings has no key rename, a migration buys nothing, and the key name ("show excerpts") was always truthful. It was the renderer that lied. Update the key's `<description>` in `data/dev.maciz.sessionschronicle.gschema.xml.in`. Privacy is unchanged: a user who said yes to transcript text still gets transcript text, and a user who said no still gets none.

### 3.3 One line, one budget: who gets cut, in what order

We can't know Shell's pixel width, so we budget in chars on our side (Orca reads our string, as settled in August) and let Shell's end-ellipsis handle the rest.

- **Description cap stays 100 chars.**
- **Project: at most 24 chars**, ending in `…`. It is the only metadata field with unbounded length.
- **Excerpt: at most 40 chars, starting no more than ~12 chars before the first match.** Implementation: call `snippet()` with private markers (`'\u{2}'`, `'\u{3}'`) instead of `''`, find the first marker, keep two words of left context, drop the markers, then truncate. We strip the markers because Shell's `Highlighter` does its own bolding from the raw terms. Window size goes from 32 tokens to about 10, which also makes `snippet()` cheaper.
- **Cut order, from first to last:** the excerpt's right context (Shell), then the matched term (Shell, only on very narrow rows), then the project (our 24-char cap), and the date never. The excerpt goes first because it is the least important field and also the most sensitive, so the field that gets cut first is the one users least want on screen. Width pressure and privacy pull in the same direction, and that's the only reason this order works.
- **Title-only match** (no snippet): the excerpt segment is omitted, and no trailing ` · ` is left behind.
- **All three switches off**: description = `3 days ago`. No empty description and no insensitive-last-switch hack, because there is no all-off state left to protect against.

### 3.4 The icon: the right carrier for the assistant (phase 2, not a setting)

The per-row icon slot is 24 px of nothing today. Putting the **assistant's symbolic icon** there gives sighted users the assistant at zero line budget. That frees about 14 chars of description per row for project and excerpt.

It is **not a switch**. It replaces an icon that carries no information. The text switch stays, defaulting on, because Orca doesn't announce `St.Icon`. For screen-reader users the text is the *only* channel, so "Show assistant name" has a real reason to exist even after icons ship.

Honest cost:

- **Flatpak exports only app-ID-prefixed icons.** The spec verified that `dev.maciz.sessionschronicle-symbolic.svg` is exported, so the `-` separator works. Install **prefixed copies** next to the existing ones in `data/icons/meson.build`, as `@APP_ID@-claude-code-symbolic.svg` and so on (5 files, `rename:` as the app icon already does).
- **The cost the spec feared is avoidable.** `AiAssistant::icon_name()` stays `&'static str`, so in-app call sites are untouched. Only the provider builds `format!("{app_id}-{slug}-symbolic")`, and it already holds `app_id` for GSettings. The profile dependence lives in one function in one crate.
- **Render cost is negligible.** That's five themed-icon lookups per result page in the Shell process, the same as the app icon today, cached by St's texture cache.
- **Failure mode**: if an export goes missing, Shell shows `image-missing`, which is worse than the app icon. The Flatpak packaging check must assert the five files under `exports/share/icons/hicolor/symbolic/apps/`.

---

## 4. What it costs

| File | Change |
|---|---|
| `crates/core/src/database/shell_search.rs` | `render(now, &ResultFields)` replaces `show_excerpts: bool`. Join the optional segments, cap the project, anchor and trim the snippet. Tests for each switch combination and for title-only matches. |
| `crates/search-provider/src/db_worker.rs` | `excerpt_settings` becomes `result_field_settings`. **Each key is checked with `has_key` on its own.** A missing key degrades to its default (true, true, false) and never aborts, so a newer provider running against an older installed schema still works. |
| `crates/search-provider/src/interface.rs` | Pass `ResultFields` through. Phase 2: per-assistant `gicon`. |
| `data/dev.maciz.sessionschronicle.gschema.xml.in` | Two new keys, and an updated description for the excerpt key. |
| `src/ui/modals/preferences.rs` | Two `AdwSwitchRow`s plus `settings.bind`, and new group description and subtitle. |
| `data/icons/meson.build` (phase 2) | Five prefixed `install_data` copies. |

Net complexity: small. One struct replaces one bool. No new surface, no new state in the app crate, and no preview row. The August doc already noted that a preview "can lie", and since the row is ellipsized at a width only Shell knows, it would.

Adaptive behaviour: the Preferences dialog is unchanged. In the overview at 1366 px, the excerpt is what disappears, which is the intended direction.

## 5. Accessibility

- Every new row is an `AdwSwitchRow`, so it is focusable, toggles with Space, and announces as a switch with its title and subtitle. Escape closes the dialog as it does today.
- Orca reads `name`, then `description` in our fixed order: assistant, project, date, excerpt. The 100-char cap bounds the speech.
- The icon is decorative to AT, and that is exactly why the assistant-name text defaults on.
- Large text: Shell ellipsizes earlier, so the excerpt goes first and the date survives. That is acceptable by design.

## 6. Verification

- Unit-test `render` on all 8 switch combinations × {snippet, no snippet} × {project present, absent, 80 chars}. Check: no leading or trailing ` · `, the date is always present, the length is ≤ 100, and truncation lands on `char` boundaries.
- Anchoring test: a fixture message with the term at token 30 of 32 must produce an excerpt where the term starts within the first 15 chars.
- Drive the provider over D-Bus against the fixture DB (`--print-db-path --sessions-dir tests/fixtures`, as in the August doc). Do not use the overview for this. Toggle each key with `gsettings set` and diff `GetResultMetas`.
- Overview check on the default index at 1920 and 1366 px. If the excerpt never survives at 1366 with 60-char titles, cut `name` to 48 chars when excerpts are on. **Measure before deciding.** Otherwise "Show matching text" is a switch that only works on big monitors, which is a dead feature with a toggle.
- Schema skew: delete `search-provider-show-project` from a local compiled schema. The provider must still answer, with the project shown.
- What breaks first if corners are cut: the unanchored snippet. It passes every unit test and fails in front of the user, because the bold term sits past the ellipsis.
