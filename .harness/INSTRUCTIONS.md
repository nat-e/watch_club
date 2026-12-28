# LLM Instructions

- Load the `software-design` skill and read `a-philosophy-of-software-design.md` before writing any code
- Load the `rust` skill before writing Rust
- Load the `typescript` skill before writing TypeScript
- Load the `copywriting` skill before writing interface text, in components or in the translation files
- Load the `database` skill before writing SQL, migrations or code that reads or writes the database

## Worktrees and Local Server

- You work in one worktree: the current directory. Do not access other worktrees files or processes unless explicitely asked.
- Each worktree has its own ports, URL and database, in `.env`: `PORT`, `WEB_PORT`, `APP_URL` and `DATABASE_URL`. Sign in at `APP_URL` as `admin`, with the password `passw0rd`
- process-compose runs the worktree's dev processes, which `process-compose.yaml` describes: the server, the web app, and those started on demand, such as Expo's dev server and LikeC4's viewer.
- `pnpm dev` starts the server and the web app unless they run, and waits until they're ready. Turn on what your work needs, such as `pnpm dev on expo` for the mobile app, and off when done, with `pnpm dev off expo`. Never wait with `sleep`, or with `process-compose project is-ready --wait`, which hangs once a process was stopped
- The server restarts and the web app reloads by themselves when code changes: don't restart them
- `process-compose process logs server -n 200` reads a process's logs, and `process-compose process restart server` restarts it
- After changing `.env` or `process-compose.yaml`, run `process-compose down && pnpm dev`
- The mobile app runs in a development build, which only has the native code it was built with. When a change adds or upgrades a package with native code, which has an `android` or `ios` folder, or changes the plugins in `app.json`, rebuild it with `turbo run android --filter=mobile` and tell the user. Say it in the pull request too: every developer must rebuild after merging it
- Check a change in the apps themselves with the `e2e` MCP server: it opens a live session on the web app, the iOS Simulator or the Android Emulator, on the worktree's end-to-end test stack, without a test file. Close the session before `pnpm test:e2e`: they share the devices and the test database. See the end-to-end tests in `docs/dev.md`
- Never run the server or the web app another way, such as with `cargo run`, `vite` or `nohup`. Never stop a process by name, such as with `pkill` or `killall`: it stops other worktrees' processes too. `process-compose` only reaches this worktree's
- Never stop or restart the Docker containers, such as Postgres: all the worktrees share them

## Workflow: Tickets, Specs, and Implementation

- Tickets live in Linear, in the Watch Club team. They're short, as the `tickets` skill says: a bug, or an idea in a few sentences. New tickets go in Backlog: they're not planned yet.
- Use the global `spec` skill to design a change. Follow `.harness/spec-conventions.md` for WatchClub's spec conventions.
- Specs live locally in `dev/plans/<slug>.md` (gitignored) and are reviewed in Plannotator: never commit specs to this public repository, and do not archive them in Linear.
- Use the global `implement` and `review` skills to build and review a change, following `.harness/implement-conventions.md`. Read `.harness/architecture-docs.md` before changing `docs/architecture` or `docs/domains`.

## Prototypes

- Prototypes are dev-only pages of the web app in `apps/web/prototypes/<name>` (gitignored), created with `pnpm prototype <name>` and served at `$APP_URL/dev/prototypes/<name>`. Load the `prototype` skill before creating or changing one, and link its URL in the spec's *UI & Prototypes* section.

## Rules

- Do not modify `.harness` without being prompted to do so. Harness improvement is always done in a separate session.
- Be conservative with proposing documentation changes. All documentation outside `.harness` is intended for humans and must be written in a simple, concise style. The goal is not to be exhaustive, but to present the main features and decisions of the product. When proposing changes, make sure to write with the same tone and level of detail. Prefer reframing statements to pure additions that lead to AI-slop.
- Use the terms of `docs/glossary.md` in code and docs.
- Never log User's IP addresses, PII or secrets.
- Never use the names or metadata of copyrighted works in tests, fixtures, examples, comments or prototypes: titles, characters, cast, overviews, posters, catalog IDs, or the names of real release files. Invent them, such as `Example Movie (2001)`, or use works in the public domain or under a free license, such as those in `dev/catalog/ATTRIBUTION.md`. This includes answers recorded from TMDB, Hardcover or sportarr.net: keep their shape and replace their content.
- Security threat model: WatchClub is self-hosted and reachable from the internet, but invite-only. Attackers are anyone without an account and signed-in Users accessing what is not theirs. Trust the Instance Administrator and whoever runs the server, and leave out denial of service.
- When implementing client code, keep feature parity between web and mobile. Aim to share most business logic code in `packages/core` and keep the two client apps' files organized the same way, under the same folder names.
- Business logic, such as fetching what a poster card shows and deciding what it shows, goes in `packages/core`, in its domain's folder. Each app only draws it
- End-to-end tests only cover core user flows: one long test per feature, in `e2e/tests`. By default, don't add any. Test options, edge cases and fixed bugs in `packages/core` or the server
- When a feature changes a core flow, update that flow's test. Only add a new one when the spec names it
- Commit messages and PR titles follow Conventional Commits (`feat: …`, `fix(inbox): …`)

## Coding Style

- Prefer explicit, easy to understand code to compact code.
- Name functions so that `module::function` (or `Type::method`) alone tells a reader what it does and why it exists, without reading its body or its callers. Use a verb and its object, such as `requests::availability_by_content`, not a bare noun such as `availabilities` or a vague verb such as `refresh`.
- Name variables, constants, fields and parameters after what they hold, so a reader understands them without reading how they're computed: `unlinked_content_ids`, not `ids` or `result`. Booleans read as a question (`is_in_library`), and constants say what they limit (`MAX_CONTENTS_PER_AVAILABILITY_CALL`). Short names are fine only in tiny closures and loops, or by convention (`tx`, `db`, `t`).
- Use white space judiciously: separate the major blocks of a function with blank lines, like paragraphs, so the reader sees its steps, such as checks, work and result. Start a block with a short comment when its purpose isn't obvious.

### Comments

- Modules, classes and functions should be presented by a documentation comment.
- Comments should be written with simple terms to be easily understandable. The goal of a comment is to present what the object represents, it's main functionality with necessary context. They should not paraphrase or exhaustively describe what the code does.
- Pieces of code that are not obvious should be commented to explain why they are necessary. If it is related from a bug in a third party library, provide a link to a Github Issue or Pull Request in a // TODO comment indicating how to simplify it when it lands, if one exists.
