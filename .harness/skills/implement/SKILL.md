---
name: implement
description: "Implement a Linear ticket or feature from its approved plan, made with the plan skill: build it, review it with subagents and publish a pull request for feedback. Wait for the user to invoke lgtm."
disable-model-invocation: true
argument-hint: "[ticket-id or feature]"
---

Implement the ticket or feature supplied by the user. With no argument, implement what you've discussed so far, and ask if that's unclear.

The `implement` skill stops at a reviewed pull request. Until the user explicitly invokes the `lgtm` skill, do not perform or trigger merges, deployments (including previews), release publication, changes to deployed systems or their data, or worktree removal. Design approval, passing checks and requests to deploy do not replace this invocation. Never invoke the `lgtm` skill on the user's behalf. When the user invokes it, follow that skill and the project's deployment rules.

The user manages worktrees with worktrunk (`wt`). Never touch another worktree's code.

Minimizing complexity is the priority: prefer deep modules, simple interfaces and fewer corner cases over small diffs or less work. Follow the `software-design` skill.

Open a draft pull request with your first commit, then push each part as a granular commit. Start the pull request's description with `Fixes` and the Linear ticket's ID, such as `Fixes ABC-123`: Linear closes the ticket when the pull request merges. Commit only the files you changed. Never amend, rebase or force-push: GitHub shows the user only the commits added since their last review.

Before each push, run `pnpm check` and `pnpm test`. After each push, watch the CI run in the background until it ends. Fix any failure at once.

Use the host’s subagent completion notifications. For background commands, retain the task/session handle and collect its result before claiming completion.

## 1. Start

1. If the current branch is `rust`, stop and ask the user to create a worktree with `wt switch --create <branch>` and invoke the `implement` skill there.
2. If the ticket isn't Planned, or the feature has no approved plan, plan it first with the `plan` skill.
3. If you were given a Linear ticket, assign it to the user and move it to In Progress.
4. Unless the plan is already in `dev/plans`, copy it there from its `Plan: <change>` document in Linear. Open the prototype it names.

## 2. Build

Build what the plan describes: the user approved its decisions. Ask the user about any decision it leaves open.

In the draft pull request's first commit, put each doc draft at its path. Get drafts from their `Draft: <doc's path>` documents in Linear, or from `dev/plans` if they're there. Make the glossary changes in section 12 of the plan. Link the pull request description to the ticket, never to the plan's content. Update `docs/architecture` and `docs/domains` with the code, as `architecture.md` says. If the design changes during the build, update the plan as `../plan/plan.md` says and tell the user.

## 3. Review

Launch every reviewer agent, in parallel.

Tell each reviewer that the user's explicit decisions, including the approved plan, are settled, and give it the plan's path in `dev/plans`. List the choices you made yourself in its area as something to challenge, including where you departed from the plan or the prototype. Don't ask a reviewer to look outside its area: each one drops findings outside it.

Then handle the findings:

- Apply the clear fixes in a review commit.
- When reviewers disagree, have them discuss it for 2 or 3 rounds and try to agree.
- Ask the user about trade-offs.

From now on, re-run the affected reviewers only after significant changes, on the commits since their last run.

## 4. Hand off

1. Mark the pull request ready and give the user its link.
2. When the user asks you to check the pull request comments, address them in new commits. You may push back on a comment you think is wrong. Reply in each comment's thread. Start every reply with the active assistant’s name (`Claude:` or `Pi:`), because you post under the user's account.
3. Keep addressing feedback. Wait for the user to invoke the `lgtm` skill before handing control to it.
