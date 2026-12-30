# Using the crates

`topnet` is built from library crates that you can use to build your own
tooling on the same model. They are on
[crates.io](https://crates.io/crates/topnet-core).

| Crate | What it does |
| --- | --- |
| [`topnet-core`](https://docs.topnetio.com/api/topnet_core/index.html) | The pure model: schema, validation, provider traits, compiler. No IO. |
| [`topnet-secrets`](https://docs.topnetio.com/api/topnet_secrets/index.html) | Secret resolvers: 1Password (`op`), and a fake for tests. |
| [`topnet-providers`](https://docs.topnetio.com/api/topnet_providers/index.html) | Transports and ingress appliers: local, and fakes for tests. |
| `topnet` | The CLI. |

## Load, validate and compile

`topnet-core` takes config files in and gives files out, so it can be embedded
and tested without a network:

```rust
use std::path::Path;
use topnet_core::{MemFiles, compile, load};

let files = MemFiles::new().with("topnet.toml", "version = 1\n[hosts.vps1]\nssh = \"deploy@vps1\"\n");
let loaded = load(Path::new("topnet.toml"), &files);
let estate = loaded.estate.expect("valid");
let rendered = compile(&estate);
assert!(rendered.hosts.contains_key("vps1"));
```

## Add your own providers

- New secrets managers and ingress kinds plug in through the traits in
  `topnet_core::provider`. Register them in a `Registry`, then call
  `load_with` and `compile_with`.
- `topnet_core::apply` defines the traits for the parts that touch the world:
  `SecretResolver`, `Transport` and `IngressApplier`. `topnet-secrets` and
  `topnet-providers` implement them behind cargo features.

## License

Every crate is GPL-3.0-or-later. A program that links a topnet crate must also
be distributed under the GPL.
