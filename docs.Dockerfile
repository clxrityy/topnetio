# Rust API docs for docs.topnetio.com. Build context: repository root.
FROM docker.io/library/rust:1.99.1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates ./crates
COPY scripts/docs-index.sh ./scripts/docs-index.sh
ENV RUSTDOCFLAGS="-D warnings"
RUN cargo doc --workspace --all-features --no-deps --locked --document-private-items \
    && sh scripts/docs-index.sh target/doc

FROM docker.io/nginxinc/nginx-unprivileged:stable-alpine
COPY site/nginx-docs.conf /etc/nginx/conf.d/default.conf
COPY --from=build /src/target/doc/ /usr/share/nginx/html/
EXPOSE 8080
