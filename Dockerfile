FROM debian:trixie-slim

RUN apt-get update && apt-get install -y \
    ca-certificates \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Add AWS RDS global bundle into the Debian trust store
RUN curl -sSL https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem \
    -o /usr/local/share/ca-certificates/rds-ca.crt \
    && update-ca-certificates

COPY target/release/dispatcherd /usr/local/bin/dispatcherd
COPY target/release/dispatcher-cli /usr/local/bin/dispatcher-cli
COPY target/release/worker /usr/local/bin/worker

CMD ["dispatcherd"]
