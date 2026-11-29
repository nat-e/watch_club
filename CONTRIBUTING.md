# Contributing

## Reporting bugs

Open a [GitHub issue](https://github.com/nat-e/watch_club/issues). For security problems, follow [SECURITY.md](SECURITY.md) instead.

## Setup

See [docs/dev.md](docs/dev.md).

## Checks

`pnpm check` runs every check that CI runs: Biome, rustfmt, Clippy, the TypeScript type checks, the translations, the architecture model, and that `packages/api/openapi.json` matches the server's API. `pnpm test` runs the tests. Run both before opening a pull request. `pnpm fix` formats the code.

CI also builds the Docker image, starts it and checks that the app responds.

## Documentation

- [`docs/glossary.md`](docs/glossary.md) describes each domain: its terms, which the code, the docs and the interface use, and its rules.
- [`docs/architecture`](docs/architecture) describes how WatchClub is built, as a [LikeC4](https://likec4.dev) model, down to the code of each domain and the database's tables. Its README shows the diagrams, and `pnpm c4` opens them with their details: a domain's component opens its code, the database the data model, and a use case the calls of the domains it goes through, as decision 1 describes. Update the code and the tables with the code and the migrations. After changing the model, run `pnpm fix` to update the README. `scripts/architecture-layout.mjs` lays out the System Context, Container and Component diagrams: a new element there needs its place in it.
- [`docs/decisions`](docs/decisions) records the decisions that shape WatchClub, one numbered file each, in the format of the first one. Write one for a decision that would be hard to undo, or that a reviewer would ask about. When a decision replaces another, mark the old one as superseded.
- The other files of [`docs`](docs) are guides, such as [setting up](docs/dev.md).

A change to the architecture starts with its plan: a LikeC4 diff of the model in `docs/architecture/diffs`, such as `import-media-files.c4`, the changes to the glossary, and a decision when it makes one. They come in the first commit of its pull request, so the plan is reviewed before the code: `pnpm c4` shows the diff in each view it changes. Once the code matches the plan, the last commit applies the diff with `pnpm exec likec4 diff apply <diff> docs/architecture`, deletes its file, and moves what `apply` added to `model.c4`, such as a foreign key, beside its kind. `pnpm check` fails on `rust` while a plan remains.

## Translations

The apps are translated into English and French with i18next. After changing text in the code:

1. Run `pnpm fix` to add the new messages to the `l10n` files of the app, or of `packages/core` for the messages both apps share.
2. Write their French translations.

## Pull requests

Open pull requests against the `rust` branch. They are squash merged, so the title becomes the commit message. [release-please](https://github.com/googleapis/release-please) reads these messages to pick the next version and write `CHANGELOG.md`, so titles must follow [Conventional Commits](https://www.conventionalcommits.org):

```
<type>(<optional scope>): <what changes>
```

| Type | Use for | Release |
| -- | -- | -- |
| `feat` | A new feature | Minor version (patch before 1.0) |
| `fix` | A bug fix | Patch version |
| `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`, `style`, `revert` | Everything else | None on its own |

Add `!` after the type for a breaking change, such as a new required setting: `feat!: …`. Before 1.0, breaking changes bump the minor version.

Examples:

- `fix: next episode returns the wrong episode`
- `feat(player): resume playback where you left off`
- `chore(deps): update axum`

A CI check rejects titles that don't follow this format.
