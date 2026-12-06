# topnet-core

The model behind [topnet](https://topnetio.com): the estate config schema,
validation, the compiler to Docker Compose files and tunnel config, and the
traits for plugging in your own secrets managers, ingress kinds and hosts.

It does no IO: you pass the config files in and get files out, so it can be
embedded and tested without a network.

```rust
use std::path::Path;
use topnet_core::{MemFiles, compile, load};

let files = MemFiles::new().with("topnet.toml", "version = 1\n[hosts.vps1]\nssh = \"deploy@vps1\"\n");
let loaded = load(Path::new("topnet.toml"), &files);
let estate = loaded.estate.expect("valid");
let rendered = compile(&estate);
assert!(rendered.hosts.contains_key("vps1"));
```

See the `provider` module for adding providers, and `apply` for the
traits that resolve secrets and reach hosts. API docs:
<https://docs.rs/topnet-core>.

Licensed under GPL-3.0-or-later: a program that links this crate must be
distributed under the GPL too.
