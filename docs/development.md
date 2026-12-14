# Development

Run `make` to list every task. CI calls the same targets, so a green
`make check` locally means a green rust job in CI.

```sh
make check        # fmt-check, clippy, test, doc: what CI's rust job runs
make fmt          # format the code
make doc-open     # build the API docs with the crate index and open them
make site         # build topnetio.com from docs/ into target/site
make site-dev     # build it, then serve it through the production nginx config (Docker)
make image-site smoke # build the site image and smoke-test it (Docker)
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
| `crates/topnet-site` | Builds topnetio.com from `docs/` (not published) |
| `docs/` | The pages of topnetio.com, as Markdown; `SUMMARY.md` is the nav |
| `site/` | The page template, CSS, logo, nginx config and the image for topnetio.com and docs.topnetio.com |
| `examples/estate/` | A generic example estate, rendered and checked in CI |
| `examples/showcase/` | The real projects on the Examples pages, rendered into the site at build time |
| `packaging/` | Release packaging: `.rpm`/`.deb`, the container image, the dnf/apt repo files |

## Golden files

The compiler's output for the example estate is checked in under
`crates/topnet-core/tests/golden/`. When you change the compiler on purpose,
run `make golden` and review the diff before committing it.

## The site

topnetio.com is plain Markdown in `docs/`, built by `crates/topnet-site`:

- `docs/SUMMARY.md` lists the pages in order; `# Headings` in it become nav
  labels. Every page must be listed.
- Links between pages are relative `.md` links, so they work on GitHub too.
  Links to other files in the repository become GitHub links. A broken link
  or a missing `#anchor` fails the build.
- Code is highlighted at build time (TOML, YAML, JSON, shell, Rust), so the
  site needs no JavaScript.
- A fenced block tagged `include <path>` inlines a file from the repository.
  One tagged `render <estate dir> <host>/<file>` inlines what `topnet render`
  writes for that estate, so examples always match the compiler:

  ````md
  ```render examples/showcase vps1/hbd/compose.yaml
  ```
  ````

- `site/layout.html` is the one page template, and `site/static/` (CSS, logo)
  is copied as is.

Run `make site-dev`, then `make site-sync` in another terminal and refresh to
see changes. It serves the build through the production nginx config, so
headers and the CSP match. The files are copied into the container rather than
mounted, because Docker Desktop can't always share folders on external drives.

## Releases

Releases are automated. Merging release-plz's release PR publishes the crates
to crates.io and tags `v<version>`; dist then builds the GitHub Release, and
the `linux-packages` and `image` jobs add the `.rpm`/`.deb` files and the
container image, `ghcr.io/clxrityy/topnet`.

GHCR creates a new package as private. After the first image push, make it
public once on the package's page, under Package settings → Danger Zone →
Change visibility. The API can't change it.
