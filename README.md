# <img src="https://topnetio.com/favicon.svg" alt="" width="28" height="28"> topnetio

[![CI](https://github.com/clxrityy/topnetio/actions/workflows/ci.yml/badge.svg)](https://github.com/clxrityy/topnetio/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/topnet.svg)](https://crates.io/crates/topnet)
[![site](https://img.shields.io/badge/guide-topnetio.com-blue)](https://topnetio.com)
[![license](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)

topnetio is my way of managing the network around my projects

you can use it too

```sh
curl -fsSL https://topnetio.com/install.sh | sh
topnet init my-estate && cd my-estate
topnet validate && topnet render
```

early preview: `validate` and `render` work, `plan` and `apply` are next.

- [install](docs/install.md) (dnf, apt, cargo, docker)
- [getting started](docs/getting-started.md)
- [configuration](docs/configuration.md)
- [crates](docs/crates.md)

[GPL-3.0-or-later](LICENSE) | [CONTRIBUTING](CONTRIBUTING.md)
