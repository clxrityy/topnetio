# Install

## macOS and Linux

```sh
curl -fsSL https://topnetio.com/install.sh | sh
```

This runs the installer for the latest
[GitHub Release](https://github.com/clxrityy/topnetio/releases), which puts
`topnet` in `$XDG_BIN_HOME`, or in `~/.local/bin` if that isn't set.

## Fedora, RHEL and other dnf systems

Fedora 41 and later (dnf5):

```sh
sudo dnf config-manager addrepo --from-repofile=https://pkg.topnetio.com/rpm/topnet.repo
sudo dnf install topnet
```

On dnf4 systems, such as RHEL, add the repo with
`sudo dnf config-manager --add-repo https://pkg.topnetio.com/rpm/topnet.repo`
instead.

## Debian and Ubuntu

```sh
sudo curl -fsSLo /etc/apt/keyrings/topnet.asc https://pkg.topnetio.com/topnet.asc
sudo curl -fsSLo /etc/apt/sources.list.d/topnet.sources https://pkg.topnetio.com/deb/topnet.sources
sudo apt update && sudo apt install topnet
```

## With Rust

To download a prebuilt binary:

```sh
cargo binstall topnet
```

To build it instead:

```sh
cargo install topnet
```

## In a container

The image runs `topnet` with the current directory mounted as the estate:

```sh
docker run --rm -v "$PWD:/estate" ghcr.io/clxrityy/topnet validate
```

`render` writes files, so on Linux run it as yourself:

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/estate" ghcr.io/clxrityy/topnet render
```

## Release files

Every [GitHub Release](https://github.com/clxrityy/topnetio/releases) has the
archives for each platform, plus the `.rpm` and `.deb` files.

## From source

You need the Rust toolchain named in `rust-toolchain.toml` (rustup picks it up
automatically).

```sh
git clone https://github.com/clxrityy/topnetio
cd topnetio
cargo install --path crates/topnet --locked
```
