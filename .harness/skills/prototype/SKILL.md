---
name: prototype
description: "Prototype UX before building it, like a product designer in Figma: show several variants as web app pages, let the user pick, and narrow each round until one design remains. Use when the user wants to prototype, explore, redesign or see variants of a screen, flow or component."
argument-hint: "[screen, flow or component]"
---

Prototype $ARGUMENTS with the user. With no argument, prototype what you've discussed so far. Ask if that's unclear.

A prototype answers "what should this look like, and how should it work" before you build anything. The user judges screenshots, not behavior. The user picks; you offer real choices in as few rounds as possible, with nothing for them to clean up.

## Where prototypes live

- `pnpm prototype <name>` creates `apps/web/prototypes/<name>/`, which Git ignores. It contains a `prototype.json` with its name, level and description, and an `index.tsx` page copied from `apps/web/src/components/prototypes/template.tsx`.
- Each top-level `.tsx` file exports its page as `PrototypePage`: `index.tsx` opens at `$APP_URL/dev/prototypes/<name>`, and `x.tsx` at `$APP_URL/dev/prototypes/<name>/x`. Put shared page code in a subfolder. `$APP_URL/dev/prototypes` lists the prototypes. `APP_URL` is in `.env`. Sign in as `admin`, with the password `passw0rd`.
- A page draws `AppShell` from `apps/web/src/components/layouts/app-shell.tsx`. To change the navigation, copy it into the prototype.
- `PrototypeControls` is a flask button that opens a panel with a `VariantPicker` per axis. Place it at the end of the page's top bar: in `Page`'s `actions`, or in the bar the prototype draws. `defineAxis` describes an axis, and `useVariant` reads it.
- The design system is the theme in `packages/core/src/theme.css`, the shadcn components in `apps/web/src/components/ui`, and the app's own components. Use the app's translation keys or plain English for text.
- Prototypes are web only. The mobile app adapts the chosen design when it's built.
- Only the dev server loads prototypes, when they open. A production build contains none of their code, and `pnpm check` skips them.
- A new worktree gets a copy of the primary worktree's prototypes, and `wt remove` or `wt merge` copies its new and changed prototypes back. Existing worktrees never get them.
- Delete a prototype by deleting its folder. Shared prototype tooling stays in tracked code, in `apps/web/src/components/prototypes`.

## 1. Level

The user works at one of three levels. Name the level you infer from their request and confirm it before building anything. A mismatch wastes a whole round: minimal changes when they wanted new ideas, or invented data when they wanted today's model reshaped.

| Level | Data model | Structure | Look |
| --- | --- | --- | --- |
| Explore | may invent data and features | new ideas, new layouts, new ways the product could work | design system |
| Reshape | fixed: only what the project has | a new layout of the same information | design system |
| Polish | fixed | fixed | one element varies, down to the pixel |

A round can mix levels, one per axis: "the nav at Explore, the button at Polish".

## 2. Frame

In the same message:

- State the screen's goal and the user's task in two or three lines: why someone opens it, the one answer they need, and what they do next. Every element on screen must serve that goal, so write it before you design.
- State what stays fixed and what varies: this round's axes. Several axes, each with its own variants, let the user decide more in one pass. Default to 3 variants per axis. At Explore, build 3 to 5 broadly different concepts. When something exists today, build 2 close to it and 3 new.
- Ask at most 3 questions, each with a recommended answer. Once the level and axes are clear, don't ask about details: invent them and say what you chose.

Decisions recorded in the glossary, docs or earlier prototypes hold unless the user reopens them. "Inspired by Netflix" describes a style, not another screen. "Reuse today's X" means copy the `rust` branch's latest code exactly and change only what was asked.

## 3. Research

Start a `ux-researcher` subagent in the background at Explore and Reshape. At Polish, start one when the element has a known idiom, such as search fields, filter chips, share dialogs or tab bars. Give it the goal, task, level and axes. Build while it works, incorporate its findings when they arrive, and summarize them in three to five lines when you present.

## 4. Build

Show the minimum. Start from the goal and show only what answers it: available data alone is no reason to show it. Show one fact per element, never a text block that packs several. The user adds information by asking for it; this costs less than removing it. Keep details, secondary actions and metadata one tap away.

Follow the design system as if you were shipping the prototype: use only tokens and components, match the app's exact sizes for the same element elsewhere, and avoid gradients, patterns or decorative extras. Use one shared component per repeated pattern: a one-off on one page is a bug. When the design system and the best products disagree, follow the products and treat the design system as a starting point.

A prototype is a full app page, never an isolated component. Draw `AppShell` and the `rust` branch's whole page, with sample data, around the part that varies. This lets the user judge it in context. Each axis is a `VariantPicker` whose selected option shows a one-line pitch. When a round reshapes a chosen design, keep that design as the first option so going back costs nothing. Sample data is also an axis, such as `?data=empty`: it shows every state the user needs to judge (empty, long, new, unread, in progress, failed) and never clears a state the user came to see. Use the titles and posters of the free works in `dev/catalog/ATTRIBUTION.md`, or invented ones, and the test account.

Phones and desktop share one layout with CSS-only differences. A fix the user asks for "on mobile" changes nothing on desktop. Phone controls follow iOS and Material idioms. Apply a rule the user gives for one page to every page and both widths in the same change.

Build only what a screenshot can show. A button that only shows a flash is fine.

## 5. Check

1. Run `pnpm --filter web check:prototypes` with no errors.
2. Capture every page and option at phone and desktop widths with `shots.mjs`, next to this file: `node .harness/skills/prototype/shots.mjs --url $APP_URL --login /sign-in --user admin --pass passw0rd <name>=dev/prototypes/<name>?layout=… …`. Its header documents the options; `click=[aria-label="Prototype controls"]` opens the panel. Check the images for overflow, clipping, drift between pages and missing states.

The user looks at the running app: never send them screenshots.

## 6. Present

In one message, give the URL and how to switch; one line per variant, named by its main idea and, only if research verified it, its inspiration ("Shelf, like a Netflix row"); what every variant shares; the choices you made that they should confirm; and at most 3 questions.

## 7. Next round

The user picks. In the same turn, delete the variants they didn't pick, their pages and their panel options, unless the user asks to keep one. Narrow the axes and return to step 1 for the next round.

When one design remains and nothing remains to switch:

1. If running standalone (outside the `spec` skill), run `feasibility-reviewer` on it with the level, apply the clear fixes, and ask the user at most 3 questions about simplifications and trade-offs. When called from `spec`, skip `feasibility-reviewer`—`spec-reviewer` covers architecture and feasibility on the full spec.
2. Record the decisions in the prototype's doc comment at the top of its `index.tsx`: what was decided, what was rejected and why. When called from `spec`, link `$APP_URL/dev/prototypes/<name>` and feed the settled decisions into the spec; otherwise record agreed domain changes in `docs/glossary.md` and open a ticket when asked.

Brief every subagent with the user's decisions listed separately from your own choices, so it challenges the right things.
