# Contributing

Thanks for wanting to help. Issues and pull requests are welcome.

## Before you start

- For anything bigger than a small fix, open an issue first so we can agree on
  the approach before you spend time on it.
- Security problems go through [SECURITY.md](SECURITY.md), not public issues.

## Making a change

1. Set up as described in [docs/development.md](docs/development.md). You need
   the Rust toolchain from `rust-toolchain.toml`. rustup installs it for you.
2. Run `make check` before you open a pull request. It runs what CI's rust job
   runs: formatting, clippy, tests and docs.
3. If you changed the compiler's output on purpose, run `make golden` and
   review the golden-file diff. Commit the diff along with your change.
4. If you changed user-facing behaviour, update the guide in `docs/`.

Keep pull requests focused: one change per PR is easier to review and revert.

## Never commit secrets

Estates reference secrets (`op://vault/item/field`); they never contain them.
Use placeholder names and IDs, like the ones in `examples/estate/`, in tests,
examples and issues.

## License

By contributing, you agree that your contributions are licensed under
GPL-3.0-or-later, the same as the rest of the project.

Please follow the [code of conduct](CODE_OF_CONDUCT.md).
