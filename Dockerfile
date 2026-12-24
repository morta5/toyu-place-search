# Dienst und Pipeline; die Daten kommen zur Laufzeit (Volume), nie ins Image.
FROM rust:1-bookworm AS bau
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo build --release --locked -p geo-api -p geo-pipeline

FROM registry.k8s.io/kubectl:v1.34.1 AS kubectl

FROM debian:bookworm-slim
# curl, pv und kubectl braucht deploy/geo-veroeffentlichen (Stand an laufende Pods liefern)
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl pv && rm -rf /var/lib/apt/lists/*
COPY --from=kubectl /bin/kubectl /usr/local/bin/kubectl
COPY --from=bau /src/target/release/geo-dienst /src/target/release/geo-pipeline /usr/local/bin/
COPY deploy/geo-veroeffentlichen /usr/local/bin/geo-veroeffentlichen
USER 10001:10001
CMD ["geo-dienst"]
