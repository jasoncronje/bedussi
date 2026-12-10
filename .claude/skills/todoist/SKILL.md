---
name: todoist
description: Keep the Bedussi Todoist board current while working. Use at the start and end of any Bedussi task, and whenever you find a bug, follow-up, blocker or something that needs the owner or someone at the bed.
---

# Keep Todoist up to date

Bedussi work is tracked in the Todoist project **Bedussi** (id `6j8Fm2gj3QCQH93m`, board view). The project description holds the label and priority conventions; follow them. Update the board as you work, not only at the end.

**Columns (sections):**

| Section | Id | Use |
|---|---|---|
| Inbox | `6j8FprMc8fmv4RgF` | New, not yet sorted |
| v1 backlog | `6j8FqC7xCVPXv33F` | Agreed v1 work, not started |
| Next | `6j8FprMX4HjcCf4m` | Ready to start, in priority order |
| Doing | `6j8FprPCjCVmj5PF` | In progress. Keep it short |
| Waiting | `6j8FprPXr2r42hQF` | Blocked. Say on what in the task |
| Later (v2+) | `6j8FprMR3Fcj24PF` | Out of v1. Mirrors `docs/DEFERRED.md` |

**Every session:**

1. **Start:** find the task for the work you're doing (search the project). If none exists, create one with area and type labels. Move it to **Doing**.
2. **While working:**
   - Found a bug, follow-up or new work you won't do now? Add a task (Inbox if unsure where it goes) with labels and enough context to pick it up cold.
   - Need the owner to do or decide something? Label `@needs-me` and move to **Waiting**.
   - Needs someone at the bed, a delivery, TestFlight or a test night? Move to **Waiting** with `@at-the-bed` or `@waiting-external`, and say what it waits on.
   - Add a comment with what changed when you reach a milestone (commit hash, finding, measurement).
3. **Finish:** complete the task when the work is done and committed. Comment the commit hash(es) first. If you stop half-way, leave it in **Doing** (or **Waiting**) with a comment: done, left, next step.
4. **Scope changes:** anything moved out of v1 goes to **Later (v2+)** and into `docs/DEFERRED.md`; keep the two in sync.

**Rules:**

- Labels: one area (`@hub @ios @android @web @mcp @base @speaker @metrics @presence @protocol @release @HA @admin-page @hardware`) and one type (`@feature @bug @chore @testing @question`) on every task.
- Priority: p1 critical path to v1, p2 next up, p3 v1 nice-to-have, p4 unsorted or v2+.
- Don't create duplicates: search before adding.
- Don't complete tasks labelled `@v1-gate` without the owner's OK; those are the PRD §6 success criteria.
- Don't delete tasks. Complete them, or move them to Later with a comment.
- Todoist text is plain and short. Detail belongs in the repo docs; link the doc path in the task.
