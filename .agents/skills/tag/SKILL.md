---
name: tag
description: Take a piece of work from a request to a pull request that has been built, tested and looked at, without supervision. Use when somebody tags a task, or hands one over to come back to when it is done.
---

# Tag

Somebody hands over work, leaves, and comes back to a finished pull request. Its description and pictures should
be enough for them to trust it before they read any code. [AGENTS.md](../../../AGENTS.md) applies here too.

1. **Define done.** Read the request and the code it touches. List what will be different, each as something
   that can be seen, heard or run, and tick it off as you go. Ask only if two readings lead to different
   products, and then ask everything at once. Otherwise choose, and say so in the pull request.
2. **Work in your own worktree**, on a branch named after the work.
3. **Write the test first.** Read [verifying.md](references/verifying.md) to choose how much to test, and see it fail for
   the right reason.
4. **Make the change.** If it is awkward, first refactor in a commit that changes no behaviour. When a lint
   stops you, fix the design as its message says. Never raise a limit, or split something only to fit one.
5. **Verify.** Run it, look at it and listen to it, as [verifying.md](references/verifying.md) says.
6. **Get a review.** Give a fresh agent the list from step 1, the diff and the pictures, but not your reasons.
   Without one, read the diff yourself from the top. Ask what is missing, what can go, and what the next change
   would trip over. Fix that, and verify again.
7. **Open a pull request**, as [pull-request.md](references/pull-request.md) says. Handle replies on the same branch.

Open a draft only if you are blocked. Start it with what is in the way and what you tried, then what works.
Never weaken a check to get past it.

If you repeat a mistake, or have to be told something, prevent it: in the code, or else with a lint, or else with
a sentence in AGENTS.md or here.
