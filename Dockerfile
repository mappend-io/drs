FROM scratch
COPY target/x86_64-unknown-linux-musl/release/dispatcherd /dispatcherd
COPY target/x86_64-unknown-linux-musl/release/dispatcher-cli /dispatcher-cli
COPY target/x86_64-unknown-linux-musl/release/worker /worker
CMD ["/dispatcherd"]
