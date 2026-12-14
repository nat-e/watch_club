# WatchClub Implement & Review Conventions

These project rules extend the global `implement` and `review` skills.

## Branch and pull request

- Do not implement directly on `rust`: create a worktree first (for example with `wt switch --create <branch>` or `wt`).
- Open pull requests against `rust` (`gh pr create --base rust`), unless stacking on another feature branch.
- Follow Conventional Commits for commit messages and PR titles (`feat: …`, `fix(inbox): …`).

## Linear tickets

- When implementing a Linear ticket, assign it to the user and move it to `In Progress`.
- Start the pull request description with `Fixes <TICKET-ID>` (for example `Fixes WC-123`) so Linear closes the ticket when the PR merges.
- Never link the pull request description to local spec files.

## Specs, prototypes, and docs

- Specs live locally in `dev/plans/<slug>.md` (gitignored). Never commit specs to this public repository.
- Open any prototype linked by the spec.
- Apply glossary edits from the spec to `docs/glossary.md`, update any user docs the spec names, and update `docs/architecture` (LikeC4) and `docs/domains` alongside the code as `.harness/architecture-docs.md` describes.

## Checks and tests

- Run `pnpm check` and `pnpm test` before each push.
- If a change touches Rust queries, run `cargo sqlx prepare --workspace -- --all-targets --all-features` in `apps/server` and commit `apps/server/.sqlx/`.

## WatchClub reviewers

In addition to the global reviewers (`software-design-reviewer`, `bug-reviewer`, `rust-reviewer`, `typescript-reviewer`), launch each WatchClub reviewer in `.pi/agents/` whose area the change touches:

- `openapi-reviewer` for API endpoint, extractor, error, or schema changes
- `database-reviewer` for SQL, migrations, indexes, or database access changes
- `copywriting-reviewer` for interface text or translation changes
- `architecture-reviewer` for server, migration, `docs/architecture`, or `docs/domains` changes
