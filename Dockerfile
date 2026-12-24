# Dienst und Pipeline; die Daten kommen zur Laufzeit (Volume), nie ins Image.
FROM rust:1-bookworm AS bau
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release --locked -p geo-api -p geo-pipeline

FROM registry.k8s.io/kubectl:v1.34.1 AS kubectl

FROM debian:bookworm-slim
# links the package on GitHub to its repository
LABEL org.opencontainers.image.source="https://github.com/morta5/toyu-place-search" \
      org.opencontainers.image.description="Self-hosted address and place search" \
      org.opencontainers.image.licenses="AGPL-3.0-only"
# curl, pv und kubectl braucht deploy/geo-veroeffentlichen (Stand an laufende Pods liefern)
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl pv tini && rm -rf /var/lib/apt/lists/*
COPY --from=kubectl /bin/kubectl /usr/local/bin/kubectl
COPY --from=bau /src/target/release/geo-dienst /src/target/release/geo-pipeline /usr/local/bin/
COPY deploy/geo-veroeffentlichen /usr/local/bin/geo-veroeffentlichen
COPY deploy/geo-start /usr/local/bin/geo-start
RUN mkdir /data && chown 10001:10001 /data
VOLUME /data
USER 10001:10001
EXPOSE 8001
ENTRYPOINT ["tini", "--"]
CMD ["geo-start"]
