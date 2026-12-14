# One VPS, three projects

These pages walk through a real estate: one VPS running three unrelated
projects behind one Cloudflare Tunnel.

| Project | Hostnames | Shape |
| --- | --- | --- |
| [topnetio.com](topnetio.md) | `topnetio.com`, `docs.topnetio.com`, `www` | one static site, two hostnames, one redirect |
| [hbd.clxrity.xyz](hbd.md) | `hbd.clxrity.xyz` | a Next.js app and a private Postgres |
| [Daily Set](daily-set.md) | `set.clxrity.xyz`, `rt.set.clxrity.xyz` | two public services sharing a private broker |

The hostnames are real. The SSH target, account ID, app IDs and 1Password
references are placeholders. The estate is in
[`examples/showcase/`](../../examples/showcase), and every output on these
pages is rendered from it when the site is built, so it is always what the
current `topnet` produces.

## The estate root

One host, one secrets manager, one tunnel:

```include examples/showcase/topnet.toml
```

## Try it

```sh
git clone https://github.com/clxrityy/topnetio && cd topnetio
topnet -c examples/showcase/topnet.toml validate
topnet -c examples/showcase/topnet.toml render
```

`validate` warns that the `build.ref` values are branch names. That is on
purpose here, so the examples stay current. For a real deploy, pin a full
commit SHA so the same config always builds the same image.

## What every project gets

The host stack runs `cloudflared`, which dials out to Cloudflare. That is why
the host needs no open ports besides SSH:

```render examples/showcase vps1/_host/compose.yaml
```

Each hostname gets a proxied DNS record pointing at the tunnel:

```render examples/showcase vps1/_tunnel/dns.json
```
