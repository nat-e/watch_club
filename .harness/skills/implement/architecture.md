# The architecture docs

Two docs describe how WatchClub is built: the LikeC4 model in `docs/architecture`, and a page per domain in `docs/domains`. They describe the code as it is, never what's planned: update them with the code and the migrations, in the same pull request. Specs, which describe a change before it's built, follow `../../spec-conventions.md` and never go in the repository.

`docs/glossary.md` is the only description of each domain's terms and rules. Both docs use its terms.

## The LikeC4 model

`docs/architecture` describes WatchClub as one LikeC4 model, at the first levels of the C4 model, with the database's tables. Every diagram comes from this one model, so diagrams can't disagree. `pnpm check` validates the model, but not that it matches the code: the `architecture-reviewer` checks that.

Read LikeC4's skill, `node_modules/likec4/skills/likec4-dsl/SKILL.md`, for the syntax.

### Files

- `specification.c4`: the kinds of elements.
- `model.c4`: the people, WatchClub's containers, and the systems it calls.
- One file per domain, such as `contents.c4`: its component, with a link to its code, and the systems only it calls.
- `data-model.c4`: the tables, and their foreign keys at the end.
- `views.c4`: the views, in reading order.
- `customization.tsx` draws a table's columns as rows. `scripts/architecture-layout.mjs` writes the layouts, which Git ignores: the grid of the views 1 to 3, and the rows.

### Elements

- The tables are as the migrations create them, without `inserted_at`. A column has its type and keys in its `type`, and a table or a column a note in its `doc`, as metadata. A foreign key is a relationship between two columns.
- No relationship links the API or the Jobs component to one domain, or one domain to another: those of the Domains component cover them.

### Views

Each view's title starts with its number:

- `0. Data Model`: the tables, in a group for each domain.
- `1. WatchClub Context`, `2. WatchClub Containers` and `3. Server Components`. The layout script places their elements on a grid: give a new one its place there, or `pnpm fix` fails.

A view's description says, in a few sentences and in the glossary's terms, what the diagram doesn't make obvious. An arrow's label is a present-tense verb, from its source.

### Checks and viewer

- `pnpm fix` formats the model and writes its layouts. `scripts/architecture.sh --check` validates it.
- `process-compose process start c4` starts LikeC4's viewer, at `http://localhost:$C4_PORT`. It lays out the views when it starts: run `process-compose process restart c4` after changing the model. When `pnpm fix` fails, the viewer stops, and `process-compose project is-ready --wait` never returns.
- `customization.tsx` uses an API LikeC4 marks as experimental: check it after each LikeC4 upgrade.

## The domain pages

`docs/domains/<domain>.md` says what a domain does, in a sentence or two, then shows its main flows between containers, as `../../spec-conventions.md`'s "Flows between containers" describes: a heading, a sentence or two on what the diagram doesn't make obvious, and a Mermaid `sequenceDiagram`. A few flows, the ones that explain the domain, not one per endpoint.

A new domain needs its file, its component, its group in the data model and its place on the grid in the model, and its page.
