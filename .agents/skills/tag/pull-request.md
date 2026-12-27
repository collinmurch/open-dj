# The pull request

Short enough to read in a minute. Its title is what a user, or else the next person here, gets. Commits
and descriptions name no tool or agent that wrote them.

```markdown
One or two sentences: what is different, and why.

## What changes
- What someone would notice, most important first. Then what the code is like now, if that is the point.
- Anything you chose that they might have chosen otherwise.

## How it looks
| Before | After |
|---|---|
| ![](before) | ![](after) |

## Tested
- What was run, and what came of it. Numbers, for speed.
- **Not tested:** what was not, and why.
```

- Leave out a heading with nothing under it, and whatever the diff already says.
- Show the few pictures that tell the story, and link to the rest. Approved screenshots are in the
  repository, so a link to one at a commit works: `https://github.com/OWNER/REPO/raw/COMMIT/PATH`.
- A film stays on this machine. Say where it is, and which command makes it again.
- Push with `git push -u origin BRANCH`, then `gh pr create --draft`.
