# Proposal C: Landed

**Mockup:** [`proposal-c-landed.svg`](proposal-c-landed.svg)

A commit subject is a summary of the work that a person approved, and many are already in the index.

## Behaviour

- Selecting a project shows its bursts, newest first. A burst is a run of project messages with no gap longer than 4 hours.
- The burst title is the branch or branches its sessions committed to. With no commit in the output, the title is "No commit found".
- Commits are listed under the session that printed them: three, then "N more commits".
- Activating a session opens its transcript. Activating a commit opens the transcript at the tool call that made it.

## Data rules

- Select tool calls whose `input_json` contains a `git commit` command. Parse `[branch hash] subject` in `output_text`.
- Attribute commits made in a subagent session to the parent session.
- Within one session, collapse commits with the same subject and keep the last hash. This removes most amended commits (19 repeated subjects in this project).
- Codex wraps some output in JSON, so its text must be unescaped before parsing.
- The query returns 928 candidate rows in about 0.1 s on the full index. It belongs on a background worker. A later version could store the result at index time, which needs a migration.

## What the data gives

Parsing this project finds 812 commit hashes in 343 of its 904 sessions. Of the 323 bursts, 215 have at least one.

Of those 812 hashes, 605 no longer exist in the repository, mostly because branches were squashed or rebased. The index is the only place that still links them to a session. The hash is therefore a label, not a link.

| AI assistant | `git commit` calls that show a hash |
|---|---|
| Kimi Code | 11 of 11 |
| OpenCode | 635 of 870 |
| Codex | 158 of 230 |
| Claude Code | 0 of 67 |

Claude Code used `git commit -q` in 63 of its 67 calls, and a quiet commit prints no hash.

## Cost and limits

- **Widgets:** a grouped list with a new row type for commits. No custom drawing except the short rail.
- **Accessibility:** each commit is a focusable row, labelled "Commit, subject, branch". The rail is decorative.
- **20 sessions:** fine, if the project uses git from its AI assistants. Otherwise every title reads "No commit found" and the view is worse than Proposal A.
- **900 sessions:** bursts must load in pages.
- **Narrow width:** hashes are hidden first, then the date moves under the title.
- **Analytics:** no dependency either way.
- **Complexity:** M. The parser is small; its test matrix across four assistants is not.

## Strongest objection

The coverage hole is one whole assistant. A user who works only in Claude Code could see a project with hundreds of commits described as having none. That makes commits a good annotation and a poor backbone.
