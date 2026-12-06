# The topnet CLI in a container, for CI pipelines:
#   docker run --rm -v "$PWD:/estate" ghcr.io/clxrityy/topnet validate
# Built by .github/workflows/image.yml from the release binaries, which
# scripts/fetch-release-bins.sh puts in packaging/bin/<arch>/topnet.
FROM docker.io/library/alpine:3.25
RUN apk add --no-cache ca-certificates openssh-client \
    && adduser -D -u 10001 topnet
ARG TARGETARCH
COPY --chmod=0755 bin/${TARGETARCH}/topnet /usr/local/bin/topnet
USER topnet
WORKDIR /estate
ENTRYPOINT ["topnet"]
CMD ["--help"]
