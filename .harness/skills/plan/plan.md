# Plans

## What a plan is

A plan explains what changes beyond the ticket's few lines, how WatchClub will do it, and why. The ticket says what's wrong or what we want. The plan settles the product rules and technical design so `implement` can build without reopening decisions. The prototype shows the UI; the glossary defines the terms. The plan names the prototype and uses the terms without repeating them.

Give each change a plan as long as it needs:

- **Full plan**: use when the change touches the data model, an endpoint, a domain module's or `packages/core`'s public interface, a flow between containers, or a doc; or adds a container or an outside system. Write a short arc42 document at `dev/plans/<change>/plan.md` and draft the docs it adds or rewrites. The user reviews them in Plannotator.
- **Short plan**: use for other changes, such as a UI change or a clear bug fix. Write a few lines on what changes, the decisions, and any prototype. The user reviews it in the chat.

Keep plans out of the public repository. They live in `dev/plans`, which Git ignores, then in Linear. `example-plan.md` shows a full plan's tone and level of detail.

## arc42

A full plan follows arc42's numbered sections. Skip sections with nothing to say. Keep what the reader needs to approve the design: aim for two to four screens. Prefer tables, lists, and diagrams to prose.

1. **Introduction and goals**: what the change does and for whom, in a few sentences. List quality goals in order to settle the trade-offs below.
2. **Constraints**: what the design can't change, such as an outside system's limits or the user's decisions.
3. **Context and scope**: who and what the change talks to. Draw a diagram when containers or outside systems change. Say what the plan leaves out or drops from the ticket.
4. **Solution strategy**: the ideas behind the design.
5. **Building block view**: list the changed modules and their changes in a table. Then show the API endpoints, each changed domain module's public interface, and what `packages/core` exports.
6. **Runtime view**: show the main flows between containers and inside the server. Include product rules left open by the ticket and prototype unless a doc draft explains them.
7. **Deployment view**: changes to configuration, deployment, the dev catalog, or the seed.
8. **Crosscutting concepts**: the data model and concerns such as consistency, access, concurrency, failures, and client caching. Always include Observability, as [below](#observability).
9. **Architecture decisions**: a table with one line per decision, the option dropped, and why.
10. **Quality requirements**: a table of corner cases, each with an input and result. These become tests.
11. **Risks and technical debt**: known limits and costs that grow with the data.
12. **Glossary**: write out the glossary changes for `implement` to make, then name the other docs that change.

Leave out private helpers, SQL and the UI.

## Doc drafts

Draft each doc the change adds or rewrites in full under `dev/plans/<change>/docs/`, followed by the doc's path. For example: `dev/plans/import-ebooks/docs/sources/import-books.md`. The user reviews each doc as they'll read it; `implement` puts it at its path.

User docs at `docs/<area>/<topic>.md` explain how a part of the product works and why, for Instance Administrators and contributors. An area is a part of the product, such as `sources`, not a server domain. Keep them as short and simple as `docs/observability.md`: what to do and what to expect, not every rule.

Put small edits, such as a glossary entry, in section 12 instead of a draft. `docs/domains` and `docs/architecture` describe the current code. `implement` updates them with the code, as `../implement/architecture.md` says.

## Explaining the design

- Explain how it works, then why: "the marker only moves forward, so two tabs can't move it back".
- Give the cost when it matters: how many queries a read takes, what a write locks, and what grows with the data.
- Mark an open choice with `:::question` where it comes up.
- Show a diagram or signature only if it helps. First say what to notice.
- Use plain words, short sentences, and glossary terms. Don't repeat a diagram, table, or signature in prose.

## Show the change in its context

Show what exists beside what changes:

- Show touched existing parts one step away in grey: tables a new table references, or calls before and after a new call.
- Show a module's whole public interface in a `rust` block to keep Rust's colors. Split it with `// New`, `// Changed` (each old signature in a `// Was:` comment), `// Removed` (lines commented out), and `// Unchanged` for context. A new module needs none of these labels. Leave the database pool, clients, and encryption key out of signatures; keep the first sentence of each doc comment. Spell out each error enum so callers can see its variants.
- Use the same colors for new, changed, and removed parts in every diagram:

```text
classDef new fill:#dcfce7,stroke:#16a34a,color:#14532d
classDef changed fill:#fef3c7,stroke:#d97706,color:#78350f
classDef removed fill:#fee2e2,stroke:#dc2626,color:#7f1d1d,stroke-dasharray:4
classDef existing fill:#f1f5f9,stroke:#94a3b8,color:#475569
classDef error fill:#fee2e2,stroke:#dc2626,color:#7f1d1d
```

In a sequence diagram, frame new messages in an existing flow with a `rect`.

## Diagrams

- Draw links between tables, who talks to whom, or branches when a picture helps. Otherwise, use a list, table, or code.
- Use Mermaid blocks so Plannotator and Linear can draw them and the user can comment on a box or arrow.
- Show one idea per diagram, with at most about 10 boxes or 12 messages. Split larger diagrams.
- Use glossary terms. Label arrows with present-tense verbs from their source: "saves the Message".

### Data model

Draw an `erDiagram` of new and changed tables. Show existing tables they reference in grey, with only their keys. Use column comments for details the types miss, such as when a value is null. Add a sentence for each database rule the diagram can't show, such as a check.

### Flows between containers

- Use a `sequenceDiagram` with people, apps, the server, the database, and outside systems as participants. Leave out modules.
- Show the main path. Use `alt` for a variation that changes who talks.
- Label a server call with its endpoint, such as `POST /api/conversations`. Say what the database keeps, such as "saves the Conversation and its first Message, at once".

### Flows inside the server

Show a flow inside the server when it crosses several modules, uses a transaction, or has several errors. Use one of these, never a sequence diagram.

**Call outline**, by default: a `text` block with each call under its caller. Include checks, database steps, and the error each can return after a `→`.

```text
conversations::recommend(sender, content_id, recipients, text)
├─ checks there's a recipient besides the sender     → NoRecipients
├─ contents::content_type(content_id)                → ContentNotFound
└─ transaction
   ├─ inserts the Conversation
   └─ messages::insert_recommendation(conversation, sender, text)
```

**Railway**, when several steps can fail: a Mermaid `flowchart LR` with a straight main path to the result. Draw dashed branches from failing steps to their errors. Frame a transaction with a `subgraph`.

**Swimlanes**, when the flow goes back and forth between modules: a Graphviz `dot` block with a `cluster` per module and `newrank=true` to keep the order. Linear shows Graphviz as code.

## Observability

In section 8, give each item one line: what's new, or "nothing new" and why:

- **Traces**: name functions with `#[tracing::instrument]` and their fields. Use IDs only.
- **Metrics**: name each new metric, its type, its attributes, and the question it answers. `docs/observability.md` lists the existing HTTP, database, and job metrics.
- **Logs and errors**: name events worth logging and expected errors that must not reach Sentry.

Never log or trace PII, secrets or what Users write.

## Review

1. Write the plan in `dev/plans/<change>/plan.md`, and the doc drafts under `dev/plans/<change>/docs/`.
2. Show a short plan in the chat. Open a full plan and its drafts together for approval in Plannotator: `plannotator annotate dev/plans/<change>/plan.md <each draft> --gate --json`. The command blocks until the user decides. Run it as a background task that notifies you when it ends, so the user can keep talking to you, never as a detached process: in Pi, a background `general-purpose` subagent, `openai/gpt-6-luna` at low thinking, that runs it and returns its output. Give the user the URL, and act on the decision as soon as it arrives: the user shouldn't have to tell you.
3. Address comments in the files and reopen them until the user approves.
4. Attach the approved plan and drafts to the Linear ticket as separate documents. Use `save_document` with the ticket as parent and `Plan: <change>` or `Draft: <doc's path>` as title. Without a ticket, keep them in `dev/plans`.

If the design changes during the build, update the files and their Linear documents with `save_document`'s `patch`, then tell the user.

## After the merge

The pull request carries the plan's design into four places alongside the code:

- **The user docs**: the drafts at their paths.
- **The domain's page**, `docs/domains/<domain>.md`: what the domain does and its main flows between containers.
- **The LikeC4 model**, `docs/architecture`: the data model, context, containers, and components.
- **The code**: doc comments describing each module and its functions.
