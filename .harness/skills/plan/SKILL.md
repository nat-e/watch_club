---
name: plan
description: "Plan a Linear ticket or feature with the user: settle its decisions, prototype its UI if needed, and write an arc42 plan and doc drafts as documents of the ticket, which the user reviews in Linear and validates for the implement skill."
disable-model-invocation: true
argument-hint: "[ticket-id or feature]"
---

Plan the ticket or feature the user gives. With no argument, plan what you've discussed so far, and ask if that's unclear.

A ticket only says what's wrong or what we want. Planning settles the rest with the user: the product rules, the UI in a prototype, and the technical design. The `implement` skill can then build it without reopening decisions. The plan records them all, at the length the change needs: a few lines for a small fix.

Minimizing complexity is the priority: prefer deep modules, simple interfaces and fewer corner cases over small diffs or less work. Follow the `software-design` skill.

Planning changes no tracked files, so it can run in any worktree: the plan, its glossary changes and its doc drafts go in Linear, for `implement` to make.

## 1. Research

Read the ticket and its comments, and move it to Planning. Load the `software-design` skill. Then run these searches in parallel exploration subagents (Claude: Haiku, high effort; Pi: `Explore`, which defaults to `openai/gpt-6-luna` at high thinking). Scale them to the change: a small fix needs only a look at the code it touches.

- The code the change touches, and how the codebase already solves similar problems.
- The idiomatic ways to solve it with the project's stack, how top products and engineering teams solve it, and their trade-offs.
- The UX prototype for this feature, if there is one.

For each non-trivial part, draft at least two designs and compare them by interface simplicity, information hiding and corner cases.

## 2. Prototype

If no prototype shows the change yet, use the `prototype` skill when the change needs UI design, such as a new screen or flow, or the ticket has the Needs Prototype label. A change that follows the app's existing patterns needs none.

## 3. Decisions

Don't follow the ticket blindly: it may be outdated, or an agent may have written it without the user's review. Challenge the parts that add significant complexity: would a small change to the prototype, or dropping support for a corner case, make the code much simpler?

Ask only about decisions that change the design: product or technical choices with subtle trade-offs. Describe each option in one short sentence. Then recommend one option, and say why, in one sentence. Keep asking until every decision is settled.

## 4. Plan

Write the plan and doc drafts, and address the user's review, as `plan.md` says. Once the user approves, the ticket is in Plan Validated, ready for the `implement` skill.
