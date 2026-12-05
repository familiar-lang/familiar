# 0001 License

- Status: Decided, 2026-12-04
- Decider: the maintainer

## Context

The design asks for a permissive license, chosen before the first public commit and named by its SPDX identifier (Open source in `dev/design.md`). The repository is public from its first commit.

## Decision

`MIT OR Apache-2.0`. The repository holds both texts, as `LICENSE-MIT` and `LICENSE-APACHE`, and `Cargo.toml` names the SPDX expression.

## Reason

It is the norm for Rust projects, including the Rust compiler and Cargo. Apache-2.0 brings a patent grant, and MIT keeps the code usable in GPLv2 projects. Contributors and users from the Rust world expect it.

## Cost if wrong

Days or more. Once others contribute, a change needs each contributor's consent.

## Source

- https://spdx.org/licenses/MIT.html
- https://spdx.org/licenses/Apache-2.0.html
- https://doc.rust-lang.org/cargo/reference/manifest.html#the-license-and-license-file-fields
