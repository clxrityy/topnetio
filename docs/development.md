# Development

Run `make` to list every task. CI calls the same targets, so a green
`make check` locally means a green rust job in CI.

```sh
make check        # fmt-check, clippy, test, doc: what CI's rust job runs
make fmt          # format the code
make doc-open     # build the API docs with the crate index and open them
make book-serve   # preview this guide with live reload (needs mdbook)
make site-dev     # preview the landing page with live edits (Docker)
make images smoke # build the site and docs images and smoke-test them (Docker)
make ci           # everything CI runs, including cargo-deny and shellcheck
make golden       # accept compiler output changes, then review the diff
```

## Repository layout

| Path | Purpose |
| --- | --- |
| `crates/topnet-core` | Pure model: schema, validation, provider traits, compiler |
| `crates/topnet-secrets` | Secret resolvers: 1Password (`op`), and a fake for tests |
| `crates/topnet-providers` | Transports and ingress appliers: local, and fakes for tests |
| `crates/topnet` | The `topnet` binary |
| `docs/` | This guide (mdBook), served at docs.topnetio.com |
| `site/` | The landing page image for topnetio.com |
| `docs.Dockerfile` | The docs.topnetio.com image: this guide, plus the API docs under `/api/` |
| `examples/estate/` | An example estate, rendered and checked in CI |
| `packaging/` | Release packaging: `.rpm`/`.deb`, the container image, the dnf/apt repo files |

## Golden files

The compiler's output for the example estate is checked in under
`crates/topnet-core/tests/golden/`. When you change the compiler on purpose,
run `make golden` and review the diff before committing it.

## Docs and the landing page

- The guide is plain markdown in `docs/`. Install mdBook with
  `cargo install mdbook --locked`, then run `make book-serve`.
- The landing page is static HTML and CSS in `site/public/`. `make site-dev`
  serves it through the production nginx config, so headers and the CSP match,
  and edits show up when you refresh the page.

## Releases

Releases are automated. Merging release-plz's release PR publishes the crates
to crates.io and tags `v<version>`; dist then builds the GitHub Release, and
the `linux-packages` and `image` jobs add the `.rpm`/`.deb` files and the
container image.
