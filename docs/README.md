# topnetio

topnetio lets you describe the network around your projects once, in plain
TOML kept in git:

- which services run on which host
- which hostnames reach them from the internet
- which services may talk to each other privately

The `topnet` command turns that description into what each host actually runs:
a Docker Compose file per project, the host's `cloudflared` stack, and the
Cloudflare Tunnel's routes, DNS records and redirects. No open ports besides
SSH, no clicking through dashboards, and no secrets in the repository.

```sh
curl -fsSL https://topnetio.com/install.sh | sh
```

## This site, as an example

The page you are reading is deployed by this file:

```include examples/showcase/projects/topnetio.toml
```

`topnet render` turns it into a Compose project for the host:

```render examples/showcase vps1/topnetio/compose.yaml
```

and into the tunnel's routing rules, shared by every project on the host
(here: this site, [hbd](examples/hbd.md) and [Daily Set](examples/daily-set.md)):

```render examples/showcase vps1/_tunnel/ingress.json
```

## How it works

```text
 your estate (git)            topnet                   each host
 ─────────────────            ──────                   ─────────
 topnet.toml        ──▶  validate ─▶ render  ──▶  projects/*/compose.yaml
 projects/*.toml                    plan     ──▶  _host/compose.yaml (cloudflared)
 op://vault/item/field              apply    ──▶  tunnel routes + DNS records
```

1. **Validate** reads the estate and reports every problem at once, with the
   file and the key path. Unknown keys are errors, so a typo never becomes a
   silently ignored setting.
2. **Render** writes what each host would run to `.topnet/out/`, without
   touching anything. Secrets appear only as `<op://...>` placeholders.
3. **Plan** and **apply** (coming next) show the difference from what is
   running, then make it so over SSH and the Cloudflare API.

## Status

Early preview. `topnet init`, `validate` and `render` work. `plan` and `apply`
are next.

## Where to go next

- [Install](install.md) the `topnet` binary.
- [Getting started](getting-started.md): write an estate and render it.
- [Configuration](configuration.md): how an estate is laid out.
- [Examples](examples/README.md): real projects, with what topnet makes of them.
- [Using the crates](crates.md): build your own tooling on the same model.

The source is on [GitHub](https://github.com/clxrityy/topnetio), licensed
GPL-3.0-or-later.
