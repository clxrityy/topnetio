# topnetio.com (the site, built from docs/) and docs.topnetio.com (the Rust API
# docs under /api/), in one image. nginx picks by Host header.
# Build context: the repository root.  docker build -f site/Dockerfile .
FROM docker.io/library/rust:1.99.1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates ./crates
COPY scripts/docs-index.sh ./scripts/docs-index.sh
# Its own layer, so editing a page doesn't rebuild the generator or the API docs.
ENV RUSTDOCFLAGS="-D warnings"
RUN cargo build -p topnet-site --release --locked \
    && cargo doc --workspace --exclude topnet-site --all-features --no-deps --locked --document-private-items \
    && sh scripts/docs-index.sh target/doc
COPY docs ./docs
COPY examples ./examples
COPY site ./site
COPY README.md LICENSE ./
RUN target/release/topnet-site build --out /out/site \
    && mkdir -p /out/docs \
    && cp -R target/doc /out/docs/api

FROM docker.io/nginxinc/nginx-unprivileged:stable-alpine
COPY site/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /out/site /usr/share/nginx/site
COPY --from=build /out/docs /usr/share/nginx/docs
EXPOSE 8080
