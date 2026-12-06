# Releasing topnet

Releases are automated. Merge to `master` as usual; release-plz keeps a
release PR open that bumps the version and the changelog. Merging the release
PR does the rest:

1. **release-plz** (`.github/workflows/release-plz.yml`) publishes
   `topnet-core`, `topnet-secrets`, `topnet-providers` and `topnet` to
   crates.io, then pushes the tag `v<version>`.
2. **dist** (`.github/workflows/release.yml`, generated from
   `dist-workspace.toml`) builds `topnet` for macOS and Linux (x86_64 and
   arm64; Linux builds are static musl binaries) and creates the GitHub
   Release with the archives, checksums and `topnet-installer.sh`.
3. **Linux packages** (`.github/workflows/linux-packages.yml`) build `.rpm` and
   `.deb` files from the release binaries with nfpm (`packaging/nfpm.yaml`),
   sign the `.rpm` files, attach everything to the release, and publish the
   dnf and apt repositories at `pkg.topnetio.com`.
4. **Image** (`.github/workflows/image.yml`) pushes
   `ghcr.io/clxrityy/topnet:<version>` (and `latest`) for amd64 and arm64.

`https://topnetio.com/install.sh` redirects to the latest release's
`topnet-installer.sh` (see `site/nginx.conf`). `cargo binstall topnet` finds
the release archives through `[package.metadata.binstall]` in
`crates/topnet/Cargo.toml`.

## While the repository is private

Releases are held: both release-plz jobs are skipped while the repository is
private (see the `if:` in `release-plz.yml`). Publishing to crates.io would
make the source public, and most install channels would not work anyway:

- `topnetio.com/install.sh` and the installer it serves download from GitHub
  Releases, which return 404 to anyone signed out.
- `cargo binstall` can't fetch the archives and falls back to building from
  source.
- `docker pull ghcr.io/clxrityy/topnet` is denied.
- The estate builds the site and docs images from this repository's git URL,
  so the VPS can't build them either.

CI still runs. Private repositories pay for Actions minutes, and macOS minutes
count ten times, so CI runs macOS only on `master`, not on pull requests.

### Going public

1. Make the repository public.
2. Set the secrets below, if they aren't set yet.
3. Push to `master`. release-plz opens the release PR; merge it to release.
4. After the first release, make the GHCR package public (see below).
5. Point `topnetio.com` and `docs.topnetio.com` at the VPS, and connect
   `pkg.topnetio.com` to the R2 bucket.

## One-time setup

### Secrets and variables

Add these under **Settings → Secrets and variables → Actions**.

| Name | Kind | What |
| --- | --- | --- |
| `RELEASE_PLZ_TOKEN` | secret | Fine-grained personal access token for this repo with **Contents** and **Pull requests** read/write. A tag pushed with the default `GITHUB_TOKEN` would not start `release.yml`. |
| `CARGO_REGISTRY_TOKEN` | secret | crates.io API token with the `publish-new` and `publish-update` scopes. Once the crates exist you can switch to crates.io trusted publishing instead. |
| `PKG_GPG_PRIVATE_KEY` | secret | ASCII-armored private key that signs the `.rpm` files and the repository metadata. |
| `PKG_GPG_PASSPHRASE` | secret | Its passphrase (empty if it has none). |
| `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY` | secret | R2 API token with Object Read & Write on the bucket. |
| `R2_ENDPOINT` | secret | `https://<account-id>.r2.cloudflarestorage.com` |
| `R2_BUCKET` | variable | The bucket name, such as `topnet-pkg`. |

`RELEASE_PLZ_TOKEN` expires, and when it does the release PR stops updating.
Set a calendar reminder to rotate it.

Without the signing key or the R2 settings, releases still work: the packages
are attached to the GitHub Release unsigned, and `pkg.topnetio.com` is left
alone (the workflow logs a warning).

### Signing key

```sh
gpg --quick-generate-key "topnet packages" ed25519 sign 3y
gpg --armor --export-secret-keys "topnet packages" > topnet-signing.key  # -> PKG_GPG_PRIVATE_KEY
shred -u topnet-signing.key                                              # once it's stored
```

Keep a backup of the key. The public half is published as
`https://pkg.topnetio.com/topnet.asc`. Changing keys later means everyone has
to import the new one.

### pkg.topnetio.com

1. Create an R2 bucket (for example `topnet-pkg`).
2. In the bucket's settings, connect the custom domain `pkg.topnetio.com`.
   Cloudflare creates the DNS record.
3. Create an R2 API token for the bucket and set the secrets above.

The first release that runs with these set publishes the repository.

### GHCR

After the first release, open the `topnet` package on GitHub (**Packages**)
and set its visibility to **public**.

## Changing the release setup

- Edit `dist-workspace.toml`, then run `make release-yml`. It regenerates
  `release.yml` and fixes the local job paths, which dist 0.34.0 writes as
  `$/...` instead of `./...`.
- To try the Linux packaging locally, put Linux binaries in
  `target/pkg/bin/amd64/topnet` and `target/pkg/bin/arm64/topnet` and run
  `make packages`. It runs nfpm through Docker if nfpm isn't installed.
- `scripts/publish-pkg-repo.sh` builds the repository layout. Read its header
  before running it outside CI.
