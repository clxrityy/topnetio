# Daily Set

[Daily Set](https://set.clxrity.xyz) is a daily card puzzle with live
leaderboards. A FastAPI backend and a Go WebSocket gateway both talk to a NATS
message broker, which stays private.

```include examples/showcase/projects/daily-set.toml
```

## What topnet made of it

```render examples/showcase vps1/daily-set/compose.yaml
```

- **Two hostnames, two services.** `set.clxrity.xyz` reaches `app` and
  `rt.set.clxrity.xyz` reaches `realtime`. Both are on the edge network.
- **One private edge, two clients.** Both services list `nats.client`, so both
  join `to-nats`. NATS's monitor port is not listed by anyone, so nothing else
  can use it.
- **Two builds from one repository.** `realtime` uses `context = "realtime"`
  to build from a subdirectory of the same git repository.
- **Volumes** are named volumes per service (`app-data`, `nats-data`), and
  Compose prefixes them with the project name, so they survive redeploys and
  never collide with another project's.

## Source

[clxrityy/daily-set](https://github.com/clxrityy/daily-set): the project file
lives at `deploy/topnet.toml`.
