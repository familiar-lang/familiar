# 0002 Problem type URIs

- Status: Decided, 2026-12-04
- Decider: the maintainer

## Context

Most problem details bodies Familiar's runtime writes have the type `about:blank`. A few have an absolute https type URI under Familiar's own domain, fixed before language 1.0 (Problem details in `dev/design.md`). A type URI is an identifier clients may match on, so it should never change once published.

## Decision

Each type URI is the base `https://familiar-lang.org/problems/` plus the failure's name:

| Failure or refusal | Type URI |
| --- | --- |
| `Invalid` | `https://familiar-lang.org/problems/Invalid` |
| The cross-site refusal | `https://familiar-lang.org/problems/CrossSiteRequest` |
| `Refused`, in Data | `https://familiar-lang.org/problems/Refused` |
| `Truncated`, in Data | `https://familiar-lang.org/problems/Truncated` |
| `Exited`, with Jobs | `https://familiar-lang.org/problems/Exited` |

A built-in added later follows the same rule. The URIs don't have to resolve until Familiar's docs are published. When they do resolve, each gives a page a person can read, as RFC 9457 suggests.

## Reason

It is the rule the design already gives a project's own failures: the project's base plus the failure's name, as in `https://docs.example.com/problems/AccountLocked`. So a client sees one shape for every type URI. "Problem type" is RFC 9457's term. The cross-site refusal has no type name of its own, so its name comes from its title, `Cross-site request`. The project owns `familiar-lang.org`.

## Cost if wrong

Hours before the first release. After it, a change breaks every client that matches on the old URI.

## Source

- https://www.rfc-editor.org/rfc/rfc9457.html#section-3.1.1
