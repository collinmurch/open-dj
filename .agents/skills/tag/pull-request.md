# The pull request

It should take a minute to read. The title says what a user, or else the next developer, gets. Commits and
descriptions never name the tool or agent that wrote them.

```markdown
One or two sentences: what is different, and why.

## What changes
- What someone would notice, most important first. Then the code, if that is the point.
- Choices they might have made differently.

## How it looks
| Before | After |
|---|---|
| ![](before) | ![](after) |

## Tested
- What was run, and the result. Numbers, for speed.
- **Not tested:** what was not, and why.
```

- Leave out empty headings, and whatever the diff already says.
- Show only the pictures that matter, and link to the rest. Approved screenshots are in the repository, so link
  to one at a commit: `https://github.com/OWNER/REPO/raw/COMMIT/PATH`.
- Films stay on this machine. Say where, and which command makes them again.
- Push with `git push -u origin BRANCH`, then `gh pr create`.
