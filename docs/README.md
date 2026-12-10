# topnetio

topnetio lets you describe the network around your projects once: which
services run on which host, which hostnames reach them from the internet, and
which services may talk to each other privately. The `topnet` CLI turns that
description into what each host actually runs:

- a Docker Compose file per project, with a private network per connection
- the host stack that runs `cloudflared`
- the Cloudflare Tunnel's routing rules, DNS records and redirects

Secrets are referenced from 1Password (`op://vault/item/field`) and are never
stored in the config.

## Status

Early preview. `topnet init`, `validate` and `render` work. `plan` (show what
would change) and `apply` (change it over SSH and through the Cloudflare API)
are next.

## Where to go next

- [Install](install.md) the `topnet` binary.
- [Getting started](getting-started.md): write an estate and render it.
- [Configuration](configuration.md): how an estate is laid out.
- [Using the crates](crates.md): build your own tooling on the same model.
- [API reference](https://docs.topnetio.com/api/): the Rust API docs,
  including the full config schema.

The source is on [GitHub](https://github.com/clxrityy/topnetio), licensed
GPL-3.0-or-later.
