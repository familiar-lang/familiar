# Familiar

A general-purpose programming language for code that agents write and people read. The command is `fam`, and source files end in `.fam`. It will run on Windows x64 and Linux x64.

Familiar is in early development.

- The spec: [dev/design.md](dev/design.md)
- How we build it: [AGENTS.md](AGENTS.md) and [dev/](dev/)
- Contributing: [CONTRIBUTING.md](CONTRIBUTING.md)
- Security: [SECURITY.md](SECURITY.md)

## Quick start

To work on Familiar, install Rust with rustup. It picks up the pinned toolchain from `rust-toolchain.toml`. Then, from the repo's root:

```sh
cargo build --locked
bash scripts/gate.sh
```

The first builds `fam`. The second runs every check that runs locally. On Windows, run it in Git Bash.

Some tests make a file link or take away read access to a file or a folder. So on Windows the gate needs Developer Mode or an elevated shell, and on Linux it must not run as root.

## License

`MIT OR Apache-2.0`. Licensed under either of these, at your option:

- Apache License, Version 2.0, in [LICENSE-APACHE](LICENSE-APACHE)
- MIT license, in [LICENSE-MIT](LICENSE-MIT)
