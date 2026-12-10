# Configuration

An estate is plain TOML. This page shows the layout. The complete reference,
covering every key and what it accepts, is the
[`topnet_core::raw`](https://docs.topnetio.com/api/topnet_core/raw/index.html)
module in the API docs.

## The estate root: `topnet.toml`

```toml
version = 1
include = ["projects/*.toml"]

# A machine reached over SSH. `ssh` is anything `ssh` accepts,
# including a Host alias from ~/.ssh/config.
[hosts.vps1]
ssh = "deploy@vps1.example.com"
root = "/opt/topnetio"           # where topnet keeps its files on the host

# Where secret references are resolved at apply time.
[secrets]
provider = "1password"

# How the public reaches vps1. cloudflared dials out to Cloudflare,
# so the host needs no open ports besides SSH.
[ingress.public]
provider = "cloudflare-tunnel"
host = "vps1"
account_id = "0123456789abcdef0123456789abcdef"
api_token = "op://infra/cloudflare/api-token"
```

## A project: `projects/*.toml`

A project is a set of services deployed together on one host. Each project
becomes one Docker Compose file.

```toml
project = "demo"
host = "vps1"

# A public service: traffic for demo.example.com reaches port 8080.
[services.web]
image = "docker.io/library/nginx:1.27"
ports = { http = { port = 8080, scheme = "http" } }
routes = [{ hostname = "demo.example.com" }]
health = { path = "/health", port = "http" }
connects = ["cache.redis"]                   # may reach cache's redis port
env = { CACHE_URL = "${cache.redis.url}" }   # resolves to the private address

# A private service: no routes, reachable only by services that connect to it.
[services.cache]
image = "docker.io/library/redis:7-alpine"
ports = { redis = { port = 6379, scheme = "redis" } }
```

## The ideas behind it

- **Routes** make a service public. Each route is a hostname in a zone of your
  Cloudflare account. A route can also be a redirect, such as `www` to the
  apex.
- **Connects** are the private edges. A service can reach another service's
  port only if it lists it in `connects`. Everything else stays isolated.
- **Secrets** are references such as `op://vault/item/field`. Put them in
  `secrets = { NAME = "op://..." }` on a service, or in provider settings such
  as `api_token`. They are never written to rendered files.
- **Interpolation**: in `env` values, `${service.port.url}`, `.host` and
  `.port` resolve to the private address of a port in the same project, such as
  `redis://demo--cache:6379`. Write `$$` for a literal `$`.
- **Builds**: instead of `image`, a service can `build` from a git repository
  (`build = { git = "...", ref = "main", context = "web" }`).

See the [example estate](https://github.com/clxrityy/topnetio/tree/master/examples/estate)
for all of these together.
