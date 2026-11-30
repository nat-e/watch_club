---
name: implement
description: "Implement a Linear ticket or feature: agree on a design, plan it as a LikeC4 diff, build it, review it with subagents and publish a pull request for feedback. Wait for the user to invoke lgtm."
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
2. If you were given a Linear ticket, assign it to the user and move it to In Progress.

## 2. Research

Load the `software-design` skill. Then run these searches in parallel exploration subagents (Claude: Haiku, high effort; Pi: `Explore`, which defaults to `openai/gpt-6-luna` at high thinking):

- The code the change touches, and how the codebase already solves similar problems.
- The idiomatic ways to solve it with the project's stack, how top products and engineering teams solve it, and their trade-offs.
- The UX prototype for this feature, if there is one.

For each non-trivial part, draft at least two designs and compare them by interface simplicity, information hiding and corner cases.

## 3. Decisions

Don't follow the ticket blindly: another agent may have written it without the user's review, or it may be outdated. Challenge the parts that add significant complexity: would a small change to the prototype, or dropping support for a corner case, make the code much simpler?

Ask only about decisions that change the design: technical or product choices with subtle trade-offs. Describe each option in one short sentence. Then recommend one option, and say why, in one sentence. Keep asking until every decision is settled.

## 4. Plan

Present the design for approval, with little prose. Leave out the UI, because the prototype shows it.

When the change needs a plan, as `architecture.md` says, the plan is a LikeC4 diff:

1. Write it, as `architecture.md` describes, with the changes to `docs/glossary.md`. Don't commit it yet: the user reviews it locally.
2. Start LikeC4's viewer. Give the user the problem or feature in one or two plain sentences, and links to the views the diff changes. Describe in the chat only what the views can't show.
3. Make the changes the user asks for in the working tree, and restart the viewer. Don't commit or push them: each push runs CI for a design that's still changing.
4. Once the user approves the design, commit the plan and the glossary together, and push them as the first commit of the draft pull request.

Otherwise, say why the change needs no plan, and present the design in the chat: the problem or feature in one or two plain sentences, and the interface changes, such as those of `packages/core`, in a ```diff block.

Implement once the user approves the design. When the design changes as you build, update the diff in a commit and tell the user.

## 5. Review

Launch every reviewer agent, in parallel.

Tell each reviewer that the user's explicit decisions, including the approved plan, are settled. List the choices you made yourself in its area as something to challenge, including where you departed from the ticket or the prototype. Don't ask a reviewer to look outside its area: each one drops findings outside it.

Then handle the findings:

- Apply the clear fixes in a review commit.
- When reviewers disagree, have them discuss it for 2 or 3 rounds and try to agree.
- Ask the user about trade-offs.

From now on, re-run the affected reviewers only after significant changes, on the commits since their last run.

## 6. Hand off

1. If the plan is a LikeC4 diff, apply it in a last commit, as `architecture.md` describes. Then mark the pull request ready and give the user its link.
2. When the user asks you to check the pull request comments, address them in new commits. You may push back on a comment you think is wrong. Reply in each comment's thread. Start every reply with the active assistant’s name (`Claude:` or `Pi:`), because you post under the user's account.
3. Keep addressing feedback. Wait for the user to invoke the `lgtm` skill before handing control to it.
