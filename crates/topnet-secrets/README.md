# topnet-secrets

Secret resolvers for [topnet](https://topnetio.com): they turn references such
as `op://vault/item/field` into values at apply time.

- `onepassword` (default): 1Password through the `op` CLI.
- `fake`: fixed values, for tests.

Implement `topnet_core::apply::SecretResolver` to add another secrets manager.
API docs: <https://docs.rs/topnet-secrets>.

Licensed under GPL-3.0-or-later.
