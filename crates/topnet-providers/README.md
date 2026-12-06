# topnet-providers

Providers for [topnet](https://topnetio.com) that observe and change real
infrastructure: transports that run commands and write files on hosts, and
ingress appliers that configure provider APIs.

- `local` (default): a transport for this machine.
- `fake`: an in-memory transport and ingress applier, for tests.

SSH and Cloudflare Tunnel arrive with `topnet apply`. Implement the traits in
`topnet_core::apply` to add your own. API docs:
<https://docs.rs/topnet-providers>.

Licensed under GPL-3.0-or-later.
