# topnetio

Declare a network topology once, then plan and apply it to your hosts.

topnetio is a Rust CLI (`topnet`) that compiles a declarative description of
services, routes and private edges into concrete Docker Compose stacks,
Cloudflare Tunnel ingress and DNS records, then applies them to a VPS over SSH.
Secrets are referenced from 1Password and never stored in config.

**Status:** early scaffold. No command works yet.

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

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
```
