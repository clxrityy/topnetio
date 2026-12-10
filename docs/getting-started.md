# Getting started

An **estate** is a directory with a `topnet.toml` at its root (your hosts,
secrets manager and ingress) and one file per **project** (the services
deployed together on one host).

## Write a starter estate

```sh
topnet init my-estate
cd my-estate
```

This writes `topnet.toml` and `projects/hello.toml`, both commented. Existing
files are never overwritten. Replace the placeholder SSH target, Cloudflare
account ID and hostnames with your own.

## Check it

```sh
topnet validate
```

`topnet` reads `topnet.toml` from the current directory. Pass
`-c path/to/topnet.toml` to use another one. Validation reports every problem
it finds, with the file and the key path (for example
`projects/demo.toml: services.web.routes[0].port`), and exits non-zero if
there are errors.
Unknown keys are errors, so a typo never becomes a silently ignored setting.

## Render it

```sh
topnet render
```

`render` writes what each host would run to `.topnet/out/`, without touching
any host:

```text
.topnet/out/
  vps1/
    _host/compose.yaml          the host stack (cloudflared)
    _host/secrets/*.env
    _tunnel/ingress.json        the tunnel's routing rules
    _tunnel/dns.json            the DNS records it needs
    _tunnel/redirects.json      redirects such as www to the apex
    hello/compose.yaml          one compose file per project
    hello/secrets/*.env
```

Secrets appear only as `<op://...>` placeholders. They are resolved when
`apply` runs, so rendered files are safe to inspect.

Use `--host` or `--project` to limit the output, and `--out` to write
somewhere else.

## A larger example

[`examples/estate/`](https://github.com/clxrityy/topnetio/tree/master/examples/estate)
is an example estate with placeholder names. It has one VPS running a website
with its docs, a test fixture, and a multi-service app behind a private message
broker:

```sh
topnet -c examples/estate/topnet.toml render
```

Next: [Configuration](configuration.md).
