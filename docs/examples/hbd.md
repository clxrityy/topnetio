# hbd.clxrity.xyz

[hbd](https://hbd.clxrity.xyz) is a Discord bot that wishes people a happy
birthday, with a web dashboard. It is a Next.js app with a Postgres database
that must never be reachable from the internet.

```include examples/showcase/projects/hbd.toml
```

## What topnet made of it

```render examples/showcase vps1/hbd/compose.yaml
```

- **`connects = ["db.pg"]`** created the `to-db` network. It is `internal`, so
  it has no route to the internet, and only `web` and `db` are on it.
- **`db` has no routes**, so it is not on the edge network: `cloudflared`
  cannot reach it, and neither can any other project on the host.
- **`${db.pg.host}`** resolved to `hbd--db`, the database's private name.
  Names are prefixed with the project, so two projects can both have a `db`.
- **`capabilities`** added back only what the Postgres entrypoint needs, on
  top of dropping everything else.

## Secrets

Secrets are kept apart from `environment`, in a file per service. In rendered
output they are only references; `apply` resolves them with 1Password when it
writes them to the host:

```render examples/showcase vps1/hbd/secrets/web.env
```

## Source

[clxrityy/clxrity.xyz, branch `hbd`](https://github.com/clxrityy/clxrity.xyz/tree/hbd):
the project file lives at `deploy/topnet/hbd.toml`.
