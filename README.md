# topnetio

Declare a network topology once, then plan and apply it to your hosts.

topnetio is a Rust CLI (`topnet`) that compiles a declarative description of
services, routes and private edges into concrete Docker Compose stacks,
Cloudflare Tunnel ingress and DNS records, then applies them to a VPS over SSH.
Secrets are referenced from 1Password and never stored in config.

**Status:** early. `topnet validate` works; `render`, `plan` and `apply` are next.

```sh
make validate                                   # the example estate
make validate ESTATE=path/to/topnet.toml        # your own
```

`examples/estate/` is a template estate: one VPS running the topnetio site, a
test fixture, and a reference topology for daily-set. The config format is
documented in the `topnet_core::raw` module (see the API docs).

- Website: <https://topnetio.com>
- API docs: <https://docs.topnetio.com>

## Layout

| Path | Purpose |
| --- | --- |
| `crates/topnet-core` | Pure model: schema, validation, compiler, plan types |
| `crates/topnet-secrets` | Secret references and the 1Password resolver |
| `crates/topnet-providers` | SSH/local transport, Docker host, Cloudflare Tunnel |
| `crates/topnet-cli` | The `topnet` binary |
| `site/` | Landing page image for topnetio.com |
| `docs.Dockerfile` | Rust API docs image for docs.topnetio.com |

## Development

Run `make` to list every task. The common ones:

```sh
make check        # fmt-check, clippy, test, doc: what CI's rust job runs
make fmt          # format the code
make doc-open     # build the API docs with the crate index and open them
make images smoke # build the site and docs images and smoke-test them (Docker)
make ci           # everything CI runs, including cargo-deny and shellcheck
```

CI calls the same targets, so a green `make check` locally means a green rust job.
