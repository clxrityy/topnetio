# topnetio.com

This site and its API docs. One image built from this repository serves both
hostnames, and nginx picks what to serve from the Host header.

```include examples/showcase/projects/topnetio.toml
```

## What topnet made of it

```render examples/showcase vps1/topnetio/compose.yaml
```

- **`build`** became a Compose build from the git URL, with `site/Dockerfile`
  as the Dockerfile. No registry is needed: the host builds the image.
- **Routes** put the service on the `topnet-edge` network, the only network
  `cloudflared` shares with projects. A service without routes never joins it.
- **Hardening** is the default for every service: all capabilities dropped,
  `no-new-privileges`, a restart policy and labels that mark it as managed.

The `www` route is a redirect, so it reaches no service. It becomes a rule
that Cloudflare applies at the edge:

```render examples/showcase vps1/_tunnel/redirects.json
```

## Source

[clxrityy/topnetio](https://github.com/clxrityy/topnetio): the site is built
from `docs/` by `crates/topnet-site`.
