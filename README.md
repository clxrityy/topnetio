# topnetio

Declare a network topology once, then plan and apply it to your hosts.

topnetio is a Rust CLI (`topnet`) that compiles a declarative description of
services, routes and private edges into concrete Docker Compose stacks,
Cloudflare Tunnel ingress and DNS records, then applies them to a VPS over SSH.
Secrets are referenced from 1Password and never stored in config.

**Status:** early. `topnet validate` and `topnet render` work; `plan` and `apply` are next.

## Install

These channels open with the first release (0.1.0). Until then, build from
source with `cargo install --path crates/topnet`.

```sh
curl -fsSL https://topnetio.com/install.sh | sh          # macOS and Linux

# Fedora 41+ (dnf5). On dnf4 (RHEL and others): sudo dnf config-manager --add-repo <same URL>
sudo dnf config-manager addrepo --from-repofile=https://pkg.topnetio.com/rpm/topnet.repo
sudo dnf install topnet

# Debian and Ubuntu
sudo curl -fsSLo /etc/apt/keyrings/topnet.asc https://pkg.topnetio.com/topnet.asc
sudo curl -fsSLo /etc/apt/sources.list.d/topnet.sources https://pkg.topnetio.com/deb/topnet.sources
sudo apt update && sudo apt install topnet

cargo binstall topnet                                     # or: cargo install topnet
docker run --rm -v "$PWD:/estate" ghcr.io/clxrityy/topnet validate
```

Every release also has the archives, `.rpm` and `.deb` files on
[GitHub Releases](https://github.com/clxrityy/topnetio/releases).

## Start

```sh
topnet init my-estate                           # write a starter estate
topnet -c my-estate/topnet.toml validate        # check it
topnet -c my-estate/topnet.toml render          # write what each host runs to .topnet/out/
```

`render` writes, per host, a compose file per project, the host stack
(cloudflared), and the tunnel's routing rules, DNS records and redirects.
Secrets appear only as `<op://...>` placeholders.

`examples/estate/` is an example estate with placeholder names: one VPS
running a website with its docs, a test fixture, and a multi-service app
behind a private message broker. The config format is
documented in the `topnet_core::raw` module (see the API docs).

- Website: <https://topnetio.com>
- API docs: <https://docs.topnetio.com>

## Layout

| Path | Purpose |
| --- | --- |
| `crates/topnet-core` | Pure model: schema, validation, provider traits, compiler |
| `crates/topnet-secrets` | Secret resolvers: 1Password (`op`), and a fake for tests |
| `crates/topnet-providers` | Transports and ingress appliers: local, and fakes for tests |
| `crates/topnet` | The `topnet` binary |
| `site/` | Landing page image for topnetio.com |
| `docs.Dockerfile` | Rust API docs image for docs.topnetio.com |
| `packaging/` | Release packaging: `.rpm`/`.deb`, the container image, the dnf/apt repo files |

## Using the crates

The crates will be on crates.io with the first release, so you can build your
own tooling on the same model:

- `topnet-core` loads, validates and compiles an estate. It does no IO.
- New secrets managers and ingress kinds plug in through the traits in
  `topnet_core::provider`. Register them in a `Registry` and call `load_with`
  and `compile_with`.
- `topnet_core::apply` defines the traits for the parts that touch the world:
  `SecretResolver`, `Transport` and `IngressApplier`. `topnet-secrets` and
  `topnet-providers` implement them behind cargo features.

See the API docs at <https://docs.topnetio.com>.

## License

GPL-3.0-or-later, for the binary and every crate. A program that links a
topnet crate must also be distributed under the GPL.

## Development

Run `make` to list every task. The common ones:

```sh
make check        # fmt-check, clippy, test, doc: what CI's rust job runs
make fmt          # format the code
make doc-open     # build the API docs with the crate index and open them
make images smoke # build the site and docs images and smoke-test them (Docker)
make ci           # everything CI runs, including cargo-deny and shellcheck
make golden       # accept compiler output changes, then review the diff
```

CI calls the same targets, so a green `make check` locally means a green rust job.

Releases are automated; see [packaging/README.md](packaging/README.md).
