# Development

Run `make` to list every task. CI calls the same targets, so a green
`make check` locally means a green rust job in CI.

```sh
make check        # fmt-check, clippy, test, doc: what CI's rust job runs
make fmt          # format the code
make doc-open     # build the API docs with the crate index and open them
make site         # build topnetio.com from docs/ into target/site
make site-dev     # build it, then serve it through the production nginx config (Docker)
make image-site smoke # build the site image and smoke-test it (Docker)
make ci           # what CI runs, including cargo-deny and shellcheck
make smoke-packages # build the .rpm, .deb and CLI image, and install each (Linux and Docker)
make golden       # accept compiler output changes, then review the diff
```

## Repository layout

| Path | Purpose |
| --- | --- |
| `crates/topnet-core` | Pure model: schema, validation, provider traits, compiler |
| `crates/topnet-secrets` | Secret resolvers: 1Password (`op`), and a fake for tests |
| `crates/topnet-providers` | Transports and ingress appliers: local, and fakes for tests |
| `crates/topnet` | The `topnet` binary |
| `crates/topnet-site` | Builds topnetio.com from `docs/` (not published) |
| `docs/` | The pages of topnetio.com, as Markdown; `SUMMARY.md` is the nav |
| `site/` | The page template, CSS, logo, nginx config and the image for topnetio.com and docs.topnetio.com |
| `examples/estate/` | A generic example estate, rendered and checked in CI |
| `examples/showcase/` | The real projects on the Examples pages, rendered into the site at build time |
| `packaging/` | Release packaging: `.rpm`/`.deb`, the container image, the dnf/apt repo files |

## Golden files

The compiler's output for the example estate is checked in under
`crates/topnet-core/tests/golden/`. When you change the compiler on purpose,
run `make golden` and review the diff before committing it.

## The site

topnetio.com is plain Markdown in `docs/`, built by `crates/topnet-site`:

- `docs/SUMMARY.md` lists the pages in order; `# Headings` in it become nav
  labels. Every page must be listed.
- Links between pages are relative `.md` links, so they work on GitHub too.
  Links to other files in the repository become GitHub links. A broken link
  or a missing `#anchor` fails the build.
- Code is highlighted at build time (TOML, YAML, JSON, shell, Rust), so the
  site needs no JavaScript.
- A fenced block tagged `include <path>` inlines a file from the repository.
  One tagged `render <estate dir> <host>/<file>` inlines what `topnet render`
  writes for that estate, so examples always match the compiler:

  ```
  render examples/showcase vps1/hbd/compose.yaml
  ```

- `site/layout.html` is the one page template, and `site/static/` (CSS, logo)
  is copied as is.

Run `make site-dev`, then `make site-sync` in another terminal and refresh to
see changes. It serves the build through the production nginx config, so
headers and the CSP match. The files are copied into the container rather than
mounted, because Docker Desktop can't always share folders on external drives.

## Releases

Releases are automated. Merging release-plz's release PR publishes the crates
to crates.io and tags `v<version>`; dist then builds the GitHub Release, and
the `linux-packages` and `image` jobs add the `.rpm`/`.deb` files and the
container image, `ghcr.io/clxrityy/topnet`.

GHCR creates a new package as private. After the first image push, make it
public once on the package's page, under Package settings → Danger Zone →
Change visibility. The API can't change it.

If one of those two jobs fails, fix the cause on `master`, then run it again
for the same release:

```sh
gh workflow run linux-packages.yml -f tag=v0.1.1
gh workflow run image.yml -f tag=v0.1.1
```

### The dnf and apt repository

pkg.topnetio.com is a Cloudflare R2 bucket. Until the secrets below exist,
releases still get `.rpm` and `.deb` files, but unsigned, and the repository
isn't updated. To set it up, once:

1. In the Cloudflare dashboard, open **R2 object storage** and create a bucket
   named `topnet-pkg` with the default settings. The bucket has to be in the
   account that has the topnetio.com zone.
2. In the bucket's **Settings**, under **Custom Domains**, add
   `pkg.topnetio.com`. This also creates the DNS record. Wait until its status
   is **Active**. Leave the r2.dev URL disabled.
3. Back on the R2 overview, under **Account Details**, select **Manage** next
   to **API Tokens** and create an Account API token with Object Read & Write
   on that bucket only. The secret access key is shown only once.
4. Check the bucket and save its credentials. The script asks for the S3
   endpoint and the token's two keys. It saves them as GitHub secrets only
   after a test file has gone up and come back from pkg.topnetio.com:

   ```sh
   sh scripts/setup-pkg-bucket.sh
   ```

5. Create the signing key in a keyring of its own. `gpg` asks for a
   passphrase; generate one in 1Password and keep it there.

   ```sh
   export GNUPGHOME="$(mktemp -d)" GPG_TTY="$(tty)"
   gpg --quick-gen-key 'topnet packages' rsa4096 sign never
   gpg --armor --export-secret-keys 'topnet packages' > "$GNUPGHOME/topnet.key"
   gh secret set PKG_GPG_PRIVATE_KEY < "$GNUPGHOME/topnet.key"
   gh secret set PKG_GPG_PASSPHRASE
   echo "$GNUPGHOME/topnet.key"
   ```

   The last secret prompts for the passphrase. Add the `topnet.key` file to
   1Password as a document. Check that both the file and the passphrase are
   there before you delete the temporary directory. If the key is lost,
   everyone who installed from the repository has to trust a new one.

The next release publishes there. For a release that is already out, run
`linux-packages.yml` by hand as above.
