# Agent skill CLI design

Terminal users can discover the skills bundled with Sessions Chronicle and retrieve a skill by name. The v1 catalog contains `query-sessions`. This design covers terminal discovery and retrieval. Skill installation, the Preferences interface, and commands that query the index are outside its scope.

## Approaches

| Format | Trade-off |
| --- | --- |
| Aligned columns | Uses the longest skill name to set the description column. Readers can scan names and descriptions separately. |
| A visible dash between name and description | Gives each row a clear separator. Description positions vary with name length. |

The user chose aligned columns. The v1 output is plain text intended for terminal users.

## Command behavior

`sessions-chronicle --list-skills` writes one line per skill to stdout. Each line contains the name padded to the width of the longest name, four spaces, and a short description. The listing starts with the first skill and ends with a newline.

```text
query-sessions    Search indexed sessions, transcripts, and tool calls
```

`sessions-chronicle --print-skill query-sessions` writes the bundled [`SKILL.md`](../../../skills/query-sessions/SKILL.md) to stdout byte for byte, including its frontmatter and existing line endings. An unknown name yields an error on stderr that lists the available names, empty stdout, and exit status 2.

Both options are local to the invoking process, following the `--print-db-path` startup path. They exit before GTK initialization and can run without a display, a registered GResource, or an indexed database. Successful requests exit with status 0. The README and `--help` describe both options. Flatpak users pass the same options after their installed app ID in `flatpak run`.

## Implementation decisions proposed for approval

- Use the sample description above as the initial catalog summary. Keep the name, summary, and embedded Markdown in one registry in the core crate so Preferences can reuse the same values later. The frontmatter description continues to serve AI assistants that load the skill.
- Follow existing local argument conventions by accepting `--print-skill NAME` and `--print-skill=NAME` before the `--` delimiter. Treat the three output options (`--list-skills`, `--print-skill`, and `--print-db-path`) as mutually exclusive so each invocation has a single stdout contract. `--sessions-dir` may accompany a skill option because the bundled content is independent of the chosen index.
- Verify the parser preserves the forwarding of existing GTK arguments and the delimiter. Check exact stdout for listing and printing, column alignment with two different name widths, and the unknown-name exit status. Run the skill commands without a display to verify early exit.

[Related exploration on agent skill access from the GUI](../../explorations/2026-11-28-agent-skill-access-exploration.md)
