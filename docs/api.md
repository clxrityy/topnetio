# API reference

The Rust API docs for every crate live under
[docs.topnetio.com/api/](https://docs.topnetio.com/api/):

- [`topnet_core`](https://docs.topnetio.com/api/topnet_core/index.html): the model, the compiler and the provider traits.
  The config schema is in [`topnet_core::raw`](https://docs.topnetio.com/api/topnet_core/raw/index.html).
- [`topnet_secrets`](https://docs.topnetio.com/api/topnet_secrets/index.html): secret resolvers.
- [`topnet_providers`](https://docs.topnetio.com/api/topnet_providers/index.html): transports and ingress appliers.
- [`topnet`](https://docs.topnetio.com/api/topnet/index.html): the CLI.

To build them locally, run `make doc-open`.
