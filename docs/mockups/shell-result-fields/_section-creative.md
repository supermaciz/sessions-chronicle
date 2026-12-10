# Proposal — Creative: origin on the left, match on the right

**Date**: 2026-12-10  
**Mockup**: [`proposal-creative.svg`](proposal-creative.svg)

![Proposal — Creative](proposal-creative.svg)

**In one line:** stop fighting the one-line layout with character budgets. Give each slot of a Shell result one job: the **icon** carries the assistant, the **title** carries the project, and the **description** carries when and what matched.

---

## 1. Starting point

The other two proposals reached the same verdict independently, and gnome-shell 51.1's `js/ui/search.js` confirms it:

- A list result is **one horizontal row**: `[icon 24 px][name]` and then `[description]`.
- The description takes whatever width is left, and its end is ellipsized first.
- Search terms are highlighted in the description only.

The other two proposals keep every new field in the description, the slot Shell cuts first. Then they spend most of their design effort on budgets (project ≤ 24 or 40, snippet window 12 tokens, a possible title cut to 48) so that the excerpt survives.

This proposal moves the fields that must always be visible to the slots that are cut last.

## 2. Anatomy

```
[assistant icon]  <project> — <first prompt>    <date> [· …excerpt…]
 slot 1: icon      slot 2: title, ≤60 total      slot 3: description
```

- **Icon → assistant.** Today the per-row icon repeats the app icon that the provider column already shows, so the slot carries no information. The assistant symbolic icons (`claude-code-symbolic`, …) are already installed in hicolor by `data/icons/meson.build`. Flatpak exports only icons prefixed with the App ID, so we install five prefixed copies (`@APP_ID@-claude-code-symbolic.svg`, …) and the provider builds `format!("{app_id}-{slug}-symbolic")`. `AiAssistant::icon_name()` stays `&'static str`. This is Mii Beta's phase 2, brought forward to phase 1 because the layout depends on it.
- **Title → `project — first prompt`.**
  - The project is capped at 20 chars and the whole title at 60, as today.
  - With "Show project before the title" off, the title goes back to the bare first prompt.
  - The fallback `Untitled Claude Code session` keeps the project prefix.
- **Description → `date` + optional excerpt.**
  - The excerpt gets all the width that remains.
  - The snippet anchoring from the other proposals still applies, but it becomes a safety margin rather than a requirement.

## 3. Preferences

Three `AdwSwitchRow`s in the existing *System Search* group:

| Row | Key | Type | Default |
|---|---|---|---|
| Show project before the title | `search-provider-project-in-title` | `b` | `true` |
| Show assistant name | `search-provider-show-assistant` | `b` | `false` |
| Show matching text in results | `search-provider-show-excerpts` (shipped) | `b` | `false` |

- Group description: *"Each result shows its assistant's icon and when it was last active."*
- The date is not a switch, for the reason Mii Beta gives: it is what keeps repeated prompts ("continue", "/init") distinguishable.
- **Show assistant name** writes the assistant name at the start of the description. It exists for Orca users, because Shell does not announce the `St.Icon`. The default is `false` because the icon already carries the assistant for sighted users. **This is an accessibility regression at the default** compared with today, where the name is always spoken. A screen-reader user has to know to turn the switch on. This is this proposal's weakest point (see §5).

## 4. Why it is attractive

- **Origin can never be truncated away.** The user's complaint ("I don't see the project, the origin isn't clear") is solved by placement, not by budget tuning.
- **Projects line up in a column** on the left of the five rows, so scanning by origin takes one glance.
- **The excerpt gets 30–40 extra characters**, because the assistant name and project no longer sit in front of it.
- **Orca hears the project first**, which is what "where does this come from" means.

## 5. What it costs (honestly)

- **It breaks GNOME convention.** Files, Settings and Software put location or context in the description and keep the title for the thing itself. A title that starts with `sessions-chronicle —` on every row is noisy when all five results come from the same project.
- **The title no longer means "first prompt".** Up to 20 of its 60 chars go to the project, so long prompts are cut sooner.
- **Default output changes for every user**, not only for users with excerpts on. The other two proposals keep today's output byte for byte.
- **Packaging work in phase 1:** five prefixed icon copies, plus a Flatpak export check (a missing export shows `image-missing`, which is worse than the app icon).
- **Accessibility at the default** (see §3). It could be fixed by defaulting **Show assistant name** to `true`, but that gives back the description space this proposal exists to free.

## 6. Implementation cost

| File | Change |
|---|---|
| `crates/core/src/database/shell_search.rs` | `render(now, &ResultFields)`: build the title prefix, build the description as date plus optional parts, anchor the snippet, add tests |
| `crates/search-provider/src/db_worker.rs` | Read each key separately with a `has_key` guard (same as the other proposals) |
| `crates/search-provider/src/interface.rs` | `gicon` per assistant |
| `data/icons/meson.build` | 5 prefixed `install_data` copies |
| `data/dev.maciz.sessionschronicle.gschema.xml.in` | 2 new keys, update the excerpt key's description |
| `src/ui/modals/preferences.rs` | 2 new rows, group description, excerpt row subtitle |

Complexity: **small to medium**. The packaging part is what moves it out of "small".

## 7. When to choose it

Not now. Ship one of the two switch-based proposals first. If the screenshot checks they both require show that the excerpt is routinely invisible at 1366 px with 60-char titles, this layout is the structural fix. It is better than shortening the title. The per-assistant icon is worth shipping on its own regardless, as Mii Beta argues.
