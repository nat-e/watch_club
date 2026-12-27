# WatchClub Spec Conventions

These project rules extend the global `spec` skill. Keep specs short and plain.

## Storage and review

- Save specs locally to `dev/plans/<slug>.md` (gitignored). Never commit specs to this public repository, and do not archive them in Linear.
- Review and approve locally in Plannotator.

## Terms and context

- Use the terms from `docs/glossary.md`.
- Show touched existing parts one step away in grey so changes are easy to spot in context.
- State costs when they matter: queries per read, write locks, and what grows with data size.

## Interfaces

- List changed or new HTTP endpoints in a table: `Endpoint | Does | Request → response | Errors`.
- Show each changed Rust domain module's public interface in a `rust` block split with `// New`, `// Changed` (put the old signature in a `// Was:` comment), `// Removed` (commented out), and `// Unchanged` for context. Leave out database pools, clients, and encryption keys; keep the first sentence of doc comments; spell out error enums.
- List changed `packages/core` exports when client business logic changes.

## Diagrams

Use Mermaid blocks with consistent colors for changes:

```text
classDef new fill:#dcfce7,stroke:#16a34a,color:#14532d
classDef changed fill:#fef3c7,stroke:#d97706,color:#78350f
classDef removed fill:#fee2e2,stroke:#dc2626,color:#7f1d1d,stroke-dasharray:4
classDef existing fill:#f1f5f9,stroke:#94a3b8,color:#475569
classDef error fill:#fee2e2,stroke:#dc2626,color:#7f1d1d
```

- **Data model (`erDiagram`):** show new and changed tables, plus referenced existing tables in grey with keys only. Use column comments for details types miss, and add a sentence for rules the diagram cannot express (such as checks).
- **Flows between containers (`sequenceDiagram`):** use people, apps, the server, the database, and outside systems as participants (no internal modules). Label server calls with their endpoint (`POST /api/...`). Frame new messages in an existing flow with `rect`.
- **Flows inside the server:** use when a flow crosses modules, runs a transaction, or has several errors. Default to a text call outline showing checks, database steps, and returned errors after `→`:

```text
conversations::recommend(sender, content_id, recipients, text)
├─ checks there's a recipient besides the sender     → NoRecipients
├─ contents::content_type(content_id)                → ContentNotFound
└─ transaction
   ├─ inserts the Conversation
   └─ messages::insert_recommendation(conversation, sender, text)
```

  Use a Mermaid railway (`flowchart LR` with a straight main path, dashed branches to error nodes, and `subgraph` transactions) when several steps can fail.

## Observability

For server changes, include one line per item (or "nothing new" and why):

- **Traces:** functions with `#[tracing::instrument]` and ID-only fields.
- **Metrics:** new metrics, type, attributes, and the question each answers (`docs/observability.md` lists existing ones).
- **Logs and errors:** events worth logging and expected errors kept out of Sentry. Never log or trace PII, secrets, or user-written text.

## Docs and glossary

- List glossary edits (`docs/glossary.md`) and any user docs (`docs/<area>/<topic>.md`) that must be added or updated.
- `docs/architecture` (LikeC4) and `docs/domains` describe current code and are updated alongside the code during implementation.
