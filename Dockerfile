FROM debian:trixie-slim

# Versions aren't pinned: the trixie-slim base moves with Debian point releases, and a pin
# would break the build each time one replaces the pinned version.
# hadolint ignore=DL3008
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Add AWS RDS global bundle into the Debian trust store
RUN curl -sSL https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem \
    -o /usr/local/share/ca-certificates/rds-ca.crt \
    && update-ca-certificates

COPY target/x86_64-unknown-linux-musl/release/dispatcherd /usr/local/bin/dispatcherd
COPY target/x86_64-unknown-linux-musl/release/dispatcher-cli /usr/local/bin/dispatcher-cli
COPY target/x86_64-unknown-linux-musl/release/worker /usr/local/bin/worker

CMD ["dispatcherd"]
