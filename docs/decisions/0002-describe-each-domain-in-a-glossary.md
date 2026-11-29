# 2. Describe each domain in a glossary

- Status: Accepted
- Date: 2026-11-24

## Context

Two files described the domain: `CONTEXT.md`, a glossary of its terms, the synonyms to avoid and its rules, and `docs/data-model.md`, the database's tables. They described the same concepts twice, and `CONTEXT.md` even defined Media and Media File twice.

## Decision

[`docs/glossary.md`](../glossary.md) is the only description of the domain's terms and rules. For each domain, it lists its terms and its rules. The database's tables are in the architecture model, as decision 1 describes. `CONTEXT.md` is gone, with its synonyms to avoid and its flagged ambiguities.

## Options considered

- **Terms, rules and tables in one file**, with the tables as Mermaid diagrams: each term beside its table, but a plan that changes a table shows as text only.
- **Both files, as they were**: nothing to change, but each concept described twice.

## Consequences

- One file to read and update for the terms and rules of a domain, and one model for its tables and its code.
- Terms without a table, such as Instance, Inbox or Library, sit in the domain that uses them.
- Without a list of synonyms to avoid, reviews must catch them.
