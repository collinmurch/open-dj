---
name: tag
description: Take a piece of work from a request to a draft pull request that has been built, tested and looked at, without supervision. Use when somebody tags a task, or hands one over to come back to when it is done.
---

# Tag

Somebody hands over work, leaves, and comes back to a draft pull request. They read what it says and look
at its pictures before they read any code. The work is done when that is enough for them to trust it.

[AGENTS.md](../../../AGENTS.md) says how the code is organised, and holds here too.

1. **Say what will be true.** Read the request and the code it touches. List what will be different when
   it is done, each as something that can be seen, heard or run. Keep one checklist, and tick it off in
   place. Ask only if two readings lead to different products, and then everything at once. Otherwise
   choose, and say so in the pull request.
2. **Work in a worktree of your own**, on a branch named after the work. If you did not start in one, make
   it with the tools you were given, or with git if there are none.
3. **Show that it is missing.** Read [verifying.md](verifying.md) and choose how much to test. Write that
   first, and see it fail for the right reason.
4. **Make it so.** If the change is awkward, first make it easy, in a commit that changes no behaviour.
   When a lint stops you, it is the design that it is about: do what its message says. Never raise a
   limit, or split something only to fit under one.
5. **Verify.** Run it, look at it and listen to it, as [verifying.md](verifying.md) says.
6. **Have it reviewed.** Give a fresh agent the list from step 1, the diff and the pictures, but not your
   reasons. Without one, read the diff yourself from the top, as a stranger. Ask what is missing, what
   can go, and what a next change would trip over. Fix that, and verify again.
7. **Open a draft pull request**, as [pull-request.md](pull-request.md) says. Replies to it continue the
   same work, on the same branch.

If you are blocked, open the draft anyway: first what is in the way and what you tried, then what works.
A check is never weakened to get past it.

If you make the same mistake twice, or have to be told something, change what let it happen, in this
order: the code, so that it cannot be written; a lint, whose message says what to do; and only then a
sentence in AGENTS.md or here.
