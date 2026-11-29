# 1. Describe the architecture with a LikeC4 model

- Status: Accepted
- Date: 2026-11-23

## Context

WatchClub's docs were prose: the README, the guides in `docs/` and a glossary. None showed how the apps, the server and the systems they call fit together.

Agents write most of the code, from plans we agree on in their chat. A plan stays in that chat, so a reviewer can't see it, and later sessions can't find it. Written as changes to diagrams in text, a plan makes a reviewer imagine the diagrams.

Diagrams drawn by hand, such as Mermaid in Markdown, drift apart: each one repeats the elements, and nothing checks them.

## Decision

One [LikeC4](https://likec4.dev) model, in [`docs/architecture`](../architecture), describes WatchClub at the levels of the [C4 model](https://c4model.com): who uses it and the systems it calls, its containers, the server's components (one per domain), the code of each domain and its use cases, with the database's tables. Its elements use the terms of the glossary, `docs/glossary.md`, and what the glossary describes but isn't built yet is tagged `#planned`.

- Each domain of the server has its file, such as `contents.c4`, and its code is in `code/`, such as `code/contents.c4`: its modules, with the structs and functions that help understand them and the first sentence of their docs. The tables are in `data-model.c4`. The views, in reading order, are in `views.c4`.
- `pnpm fix` draws the views as Mermaid diagrams in `docs/architecture/README.md`, which GitHub shows. `pnpm check`, which CI runs, validates the model and fails when the README doesn't match it.
- `pnpm c4` opens the views in LikeC4's viewer, with each element's description and technology, and the use cases step by step. A domain's component opens its code, and the database the data model, whose columns, fields and functions `customization.tsx` draws as rows.
- The views are numbered: 0. the data model, 1. the context, 2. the containers, 3. the server's components, 4. the code of each domain, 5. the use cases, and 6. the calls of the domains they go through. A use case is something a person or a job does that takes several calls or people, as a sequence. Its steps in a domain open the sequence of the domain's call when the call goes through several of the domain's modules, calls another component or a system outside the server, or writes several times to the database. A sequence draws a database transaction as a `try 'transaction'` block.
- A change to the architecture is planned as a LikeC4 diff, a file of `docs/architecture/diffs` such as `import-media-files.c4`, in the first commit of its pull request, with the changes to the glossary and a decision when it makes one. `pnpm c4` compares the views it changes before and after it: what it adds in green, removes in red and changes in orange. The last commit of the pull request applies it, with `likec4 diff apply`, and deletes its file.
- Decisions that shape WatchClub go in `docs/decisions`, one numbered file each, in the format of this one.

## Options considered

- **Mermaid diagrams written by hand**: nothing to install, but each diagram repeats its elements, and they drift apart.
- **Structurizr DSL**, the C4 model's own tool: its tools come as a Java app or a Docker image, outside our JavaScript and Rust toolchains.
- **A docs site**, such as Astro Starlight with LikeC4's Vite plugin: interactive diagrams beside every guide, but another app to build and host, and GitHub Pages already serves the Cast receiver.
- **Plans as edits to the model, compared with the base branch by a script**: no diff to apply, but a script to maintain, which would miss what LikeC4's diffs can't express, such as a new description.
- **The code and the tables in Markdown**, as trees and Mermaid diagrams: simpler to write, but a plan shows as text only.

## Consequences

- Every diagram comes from one model, so they can't disagree, and pull requests show changes to the architecture as text.
- Agents can query the model through LikeC4's MCP server, `likec4 mcp`.
- On GitHub, the diagrams leave out descriptions and technologies, and the use cases lose the order of their steps. The `.c4` files and `pnpm c4` show them in full. LikeC4 has an open request to draw them as Mermaid sequence diagrams: [likec4/likec4#3359](https://github.com/likec4/likec4/issues/3359).
- We write the model by hand, the code views and the tables too. The check catches a broken model, not one that no longer matches the code or the migrations: reviews must catch that.
- A diff adds and removes elements, and changes their tags, links and metadata, not their titles or descriptions. Signatures, types and docs are metadata, so that a diff can change them. A new description shows in the text of the plan only.
- LikeC4 lays out the compare views of a diff by itself, ignoring our layouts: `patches/likec4@1.61.0.patch` gives them the layouts that `scripts/architecture-layout.mjs` writes. Each LikeC4 upgrade must redo it, and check `customization.tsx`, which uses an API LikeC4 marks as experimental.
