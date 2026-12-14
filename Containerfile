# jellyfin-discovery-static's image: the program compiled on Rust's Alpine image (musl, so linked statically), after
# the checks CLAUDE.md requires before a commit, then copied into an empty image with nothing else. Built and
# published by .github/workflows/image.yml.
FROM docker.io/library/rust:alpine AS build
RUN rustup component add rustfmt clippy
WORKDIR /src
COPY Cargo.toml Cargo.lock rustfmt.toml clippy.toml ./
COPY src src
RUN cargo fmt --check \
 && cargo clippy --all-targets --locked -- -D warnings \
 && cargo test --locked \
 && cargo build --release --locked

FROM scratch
LABEL org.opencontainers.image.source="https://github.com/eKristensen/jellyfin-discovery-static"
LABEL org.opencontainers.image.description="A static responder for Jellyfin's client discovery"
COPY --from=build /src/target/release/jellyfin-discovery-static /jellyfin-discovery-static
# An unprivileged user: the program needs no privilege, as port 7359 is above 1024.
USER 65534:65534
ENTRYPOINT ["/jellyfin-discovery-static", "/config/jellyfin-discovery-static.conf"]
