# Plans

## What a plan is

A plan is the design of a change: what it does beyond the ticket's few lines, how WatchClub will do it, and why. It's one Markdown document at `dev/plans/<change>.md`, which Git ignores. The user reviews it before any code is written.

The ticket only says what's wrong or what we want. The plan settles the rest: the product rules, such as who may do what and what happens in corner cases, and the technical design. The prototype shows the UI and the glossary defines the terms: the plan names the prototype and uses the terms, without repeating either.

It reads like a design document, not a list of interfaces: it explains the approach, then each part of it, with the reasons and the options dropped. The tables, endpoints and functions come up where the explanation needs them, and in full in the Reference, at the end.

It's not a template. Each change shows what it needs, in the order that explains it best. `example-plan.md` shows a plan's tone and level of detail. A plan settles every decision: it's done when the user approves it with no open question.

Every change gets a plan of the length it needs:

- **Full plan**, when the change touches the data model, an endpoint, the public interface of a domain module or of `packages/core`, or a flow between containers, or adds a container or a system outside. It follows the [Shape](#shape) below, and the user reviews it in Plannotator.
- **Short plan**, for the other changes, such as a UI change or a clear bug fix: a few lines on what changes, the decisions and the prototype, if any. The user reviews it in the chat.

Plans never go in the repository, which is public: they live in `dev/plans` while the user reviews them, then in Linear.

## Shape

1. **Summary**: what the change does and its technical approach, in a few plain sentences: where the change goes and the choices it rests on.
2. **Behavior**: the product rules that the ticket and the prototype leave open, and the prototype's name, if any.
3. **Out of scope**: what the design leaves out, such as a mechanism the change could have used, and what it drops from the ticket.
4. **Overview**: where the change sits, and the idea the design rests on. The pictures that carry it, such as the components it touches and the main flows between containers.
5. **Design**: a section per part of the design, in an order where each builds on the last, such as the data model, then the writes, then the reads. Each explains how it works and why, and the trade-offs it makes. Concerns such as consistency, access, concurrency, failures and the clients' caching get a section where they shape the design.
6. **Alternatives**: the designs dropped, with why, in a line or two each.
7. **Observability**: always there, even to say nothing changes.
8. **Reference**: the full contracts, as the [Reference](#reference) section says.
9. **Docs**: glossary changes in full, since `implement` makes them, and changes to the docs that describe how WatchClub works.

Aim for three to six screens, Reference included. Leave out private helpers, SQL and the UI.

## Explaining the design

- Explain the mechanism, then why: "the marker only moves forward, so two tabs can't move it back".
- Name a section after the part of the design it explains, such as "Reading the Inbox" or "Access".
- Give the cost of a choice when it matters: the queries a read takes, what a write locks, what grows with the data.
- Say what each choice trades off, and the option dropped, where the choice is made. A choice still open is a `:::question` at that point.
- Show a diagram or a signature only where it helps, and say first what to notice in it. In the Design, show only the functions a section is about: the Reference has the rest.
- Plain words and short sentences, in the glossary's terms. Don't repeat in prose what a diagram or a signature shows.

## Show the change in its context

The user must see what exists and what changes together:

- A diagram shows the existing parts the change touches, one step away, in grey: the tables a new table references, the calls before and after a new one.
- A module's interface is a `rust` block of its whole public interface, so it keeps Rust's colors. Comments split it into `// New`, `// Changed`, with each old signature in a `// Was:` comment, `// Removed`, with its lines commented out, and `// Unchanged`, the context. A new module's block needs none.
- New, changed and removed parts have the same colors in every diagram, with these classes:

```text
classDef new fill:#dcfce7,stroke:#16a34a,color:#14532d
classDef changed fill:#fef3c7,stroke:#d97706,color:#78350f
classDef removed fill:#fee2e2,stroke:#dc2626,color:#7f1d1d,stroke-dasharray:4
classDef existing fill:#f1f5f9,stroke:#94a3b8,color:#475569
classDef error fill:#fee2e2,stroke:#dc2626,color:#7f1d1d
```

In a sequence diagram, a `rect` frames the new messages of an existing flow.

## Diagrams

- Draw when a picture shows what prose can't: links between tables, who talks to whom, branches. Otherwise, write a list, a table or code.
- Use Mermaid blocks: Plannotator draws them, and the user comments on a box or an arrow.
- One idea per diagram, up to about 10 boxes or 12 messages: split a bigger one.
- Say in a sentence before each diagram what to look at, and don't repeat it after.
- Use the glossary's terms. Label an arrow with a present-tense verb, from its source: "saves the Message".

### Data model

- An `erDiagram` of the new and changed tables, with the existing tables they reference, in grey, with only their keys. A column's comment says what its type doesn't, such as when it's null.
- Then a sentence for each rule the database keeps that the diagram can't show, such as a check. Leave out the SQL: the migration shows it.

### Flows between containers

- A `sequenceDiagram` whose participants are people, the apps, the server, the database and the systems outside. Never modules.
- Show the main path. A variation that changes who talks gets an `alt`. Errors go in the API's table.
- A call to the server shows its endpoint, such as `POST /api/conversations`. A step in the database says what it keeps, such as "saves the Conversation and its first Message, at once".

### Flows inside the server

Show a flow inside the server when it goes through several modules, a transaction or several errors. Never with a sequence diagram: pick one of these three for each flow.

**Call outline**, by default. A `text` block, with each call under its caller, its checks and database steps, and the error each can end in after a `→`. Fits a straight flow, and shows what runs inside what, such as a transaction.

```text
conversations::recommend(sender, content_id, recipients, text)
├─ checks there's a recipient besides the sender     → NoRecipients
├─ contents::content_type(content_id)                → ContentNotFound
└─ transaction
   ├─ inserts the Conversation
   └─ messages::insert_recommendation(conversation, sender, text)
```

**Railway**, when several steps can fail. A Mermaid `flowchart LR`: the main path runs straight to the result, and each step that can fail branches off, dashed, to its error. A `subgraph` frames a transaction.

```text
flowchart LR
  start(["recommend"]) --> recipients["a recipient besides the sender"] --> done(["ConversationId"])
  recipients -. no .-> noRecipients(["NoRecipients"])
  class noRecipients error
```

**Swimlanes**, when the flow goes back and forth between modules or domains. A Graphviz `dot` block, with a `cluster` per module, and the steps in order from top to bottom. It needs `newrank=true`, or Graphviz mixes up the order. A box's text names its error after a `→`. `BEGIN` and `COMMIT` label the arrows that start and end a transaction.

```text
digraph recommend {
  newrank=true
  subgraph cluster_conversations { label="conversations"; recommend; insertConversation }
  subgraph cluster_contents { label="contents"; contentType [label="content_type\n→ ContentNotFound"] }
  recommend -> contentType
  contentType -> insertConversation [label="BEGIN"]
}
```

## Observability

A few lines, each with what's new, or "nothing new" and why:

- **Traces**: the functions with `#[tracing::instrument]`, and their fields: IDs only.
- **Metrics**: each new one, with its type, its attributes and the question it answers. HTTP, database and job metrics already exist, as `docs/observability.md` lists.
- **Logs and errors**: the events worth a log, and the expected errors, which must not reach Sentry.

Never log or trace PII, secrets or what Users write.

## Reference

The exact contracts, in full, so the user can check them after the story:

- **API**: a table of the endpoints, with what each does, its request and response, and its errors. Say once who may call them.
- **Each domain module that changes**: its public interface, each function's signature with the first sentence of its doc comment. Signatures leave out the database pool, the clients and the encryption key. Spell out each error enum: callers handle its variants.
- **Shared client logic**: the TypeScript signatures `packages/core` exports, with a doc comment each.

## Review

1. Write the plan in `dev/plans/<change>.md`.
2. Show a short plan in the chat. Open a full plan with Plannotator, as an approval, in the background, so that the user can keep talking to you: the `plannotator` tool with `gate: true`, or `plannotator annotate dev/plans/<change>.md --gate --json > dev/plans/<change>.review.json &`. Give the user its URL, and read the decision when they say they're done.
3. Address the user's comments in the file, and show it again, until the user approves.
4. Save the approved plan in Linear, as a document of the ticket: `save_document`, with the ticket as its parent and `Plan: <change>` as its title. Linear draws Mermaid, but shows Graphviz as code. With no ticket, the plan stays in `dev/plans`.

When the design changes as you build, update the plan's file and its Linear document, using `save_document`'s `patch` for Linear, and tell the user.

## After the merge

What a plan describes lives on in three places, which the pull request updates with the code, as `../implement/architecture.md` says:

- **The domain's page**, `docs/domains/<domain>.md`: what the domain does, and its main flows between containers.
- **The LikeC4 model**, `docs/architecture`: the data model, the context, the containers and the components.
- **The code**: the doc comments describe each module and its functions.
