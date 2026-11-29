# The architecture model

`docs/architecture` describes WatchClub as one LikeC4 model, at the levels of the C4 model, down to each domain's code and the database's tables. Every diagram comes from this one model, so diagrams can't disagree. A change to the architecture starts as a plan: a diff of the model, which the user reviews as diagrams before the code is written.

`pnpm check` validates the model, but not that it matches the code: update the model with the code and the migrations, in the same pull request.

Read LikeC4's skill, `node_modules/likec4/skills/likec4-dsl/SKILL.md`, for the syntax.

## Files

- `specification.c4`: the kinds of elements, and the `planned` tag.
- `model.c4`: the people, WatchClub's containers, and the systems it calls.
- One file per domain, such as `contents.c4`: its component, with links to its code, and the systems only it calls.
- `code/<domain>.c4`: the domain's code.
- `data-model.c4`: the tables, and their foreign keys at the end.
- `views.c4`: the views, in reading order, and in `global` the rules several views share.
- `customization.tsx` draws columns, fields and functions as rows. `scripts/architecture-layout.mjs` writes the layouts, which Git ignores: the grid of the views 1 to 3, the rows, and the compare views of each plan.

`docs/glossary.md` is the only description of each domain's terms and rules. The model uses its terms. Mark what it describes that isn't built yet with the `#planned` tag, or the `planned` kind for a relationship: the views draw them in amber. A term without a table sits in the domain that uses it.

## Elements

- A domain's code: its modules, the structs that help understand them, and their functions. These are the public functions, and the internal ones that a call of the domain, a view 6, goes through.
- A function's `signature`, and the first sentence of its doc comment as `doc`, are metadata, so that a diff can change them. So are a field's or a single-value struct's `type`, and the `visibility` of what isn't public.
- A signature leaves out the database pool, the clients and the encryption key the function takes, and shows what it returns when it succeeds: errors come in a `Result`.
- The tables are as the migrations create them, without `inserted_at`. A column has its type and keys in its `type`, and a table or a column a note in its `doc`. A foreign key is a relationship between two columns.
- No relationship links the API or the Jobs component to one domain, or one domain to another: those of the Domains component cover them. The use cases and calls, the views 5 and 6, show which domain calls which.

## Views

Each view's title starts with its number:

- `0. Data Model`: the tables, in a group for each domain.
- `1. WatchClub Context`, `2. WatchClub Containers` and `3. Server Components`. The layout script places their elements on a grid: give a new one its place there, or `pnpm fix` fails.
- `4. Server - <Domain> Code Interfaces`: the view `<domain>-code`, which the domain's component opens.
- `5. Use Case: <what someone does>`, such as `redeem-invitation`: something a person or a job does that takes several calls or people.
- `6. <module::function>`, such as `accounts-invitations-redeem`: the call of a domain that a use case opens, or of an internal function that another view 6 opens.

The views 5 and 6 are dynamic views, with `variant sequence`.

A use case lists its participants in this order: the people, the apps, the API, the domain, through its `<domain>-domain` predicate group, the database, then the systems outside. An app's call to the API shows the endpoint, such as `POST /api/invitations`, with its main parameters as its technology. The API's call into a domain shows the function, such as `invitations::redeem(code, username, password, locale)`. It opens the call's view 6, with `navigateTo`, when the call goes through several of the domain's modules, calls another component or a system outside the server, or writes several times to the database.

A call lists the API or the Jobs component, the domain's frame with its modules in the order they show, then the database and the systems they call. It uses the `domain-call` style group. An arrow to a module shows the function it calls, and an arrow back what comes back when it matters. An arrow to the database says what it does, such as `inserts the User`, not its SQL. A `try 'transaction'` block draws a database transaction.

A call shows one level: when the function calls internal functions of its module that have a flow of their own, each is an arrow from the module to itself, which opens the function's own view 6. That view starts with the same arrow. The function's other steps show inline.

A description says, in a few sentences and in the glossary's terms, what the view shows and what the diagram doesn't make obvious, such as why a transaction locks a row. An arrow's label is a present-tense verb, from its source: `creates an Invitation, and shares its link`.

A new domain needs its file, its component, its code file and view 4, its group in the data model, its predicate group, and its place on the grid.

## Plans

A change needs a plan when it changes what the model describes: a domain's modules or functions, a table or a column, a use case or a call, a container or a system outside. Other changes, such as to the UI only, need none.

The plan is a diff in `docs/architecture/diffs`, named after the change, such as `import-media-files.c4`. It comes with the changes to `docs/glossary.md`, in the first commit of the pull request.

- A diff removes and adds elements and relationships, and changes the tags, links and metadata of existing elements. To change a relationship, it removes it and adds the new one. It can't change an existing element's title or description: describe that change in the chat, and make it when you apply the diff.
- A diff can't hold views. Write a new view in `views.c4`: it can use what the diff adds, and the diff lists it among the views it changes.
- `pnpm fix` formats the model and writes its layouts. `scripts/architecture.sh --check` validates it.

Show the plan in LikeC4's viewer:

- `process-compose process start c4` starts it, at `http://localhost:$C4_PORT`. When `pnpm fix` fails, the viewer stops, and `process-compose project is-ready --wait` never returns.
- It lays out the views when it starts: run `process-compose process restart c4` after changing the model or a plan.
- `pnpm exec likec4 diff list docs/architecture` lists the views a plan changes. Give the user their links, `/view/<id>/`: a view's panel switches between As-is, Changes and To-be.

Once the code matches the plan, the last commit applies it:

1. `pnpm exec likec4 diff apply <diff> docs/architecture` merges it into the model, and deletes it.
2. `apply` writes the relationships it adds to `model.c4`: move each beside its kind, such as a foreign key to the end of `data-model.c4`.
3. Run `pnpm fix`.

`pnpm check` fails on the `rust` branch while a plan remains.

## LikeC4 upgrades

LikeC4 lays out a plan's compare views by itself: `patches/likec4@1.61.0.patch` makes it use our layouts. Each upgrade must redo the patch, and check `customization.tsx`, which uses an API LikeC4 marks as experimental.
