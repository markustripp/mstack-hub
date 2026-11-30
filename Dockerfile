# syntax=docker/dockerfile:1.7
FROM rust:1.100-bookworm AS build
WORKDIR /app

COPY Cargo.toml Cargo.lock* ./
RUN mkdir src && echo "fn main() {}" > src/main.rs
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    cargo build --release && rm -rf src

COPY src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    touch src/main.rs && cargo build --release && cp target/release/mstack-hub /usr/local/bin/mstack-hub

FROM debian:bookworm-slim
LABEL org.opencontainers.image.source="https://github.com/markustripp/mstack-hub"
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
  && rm -rf /var/lib/apt/lists/* \
  && useradd -r -u 10001 -m mstack \
  && mkdir -p /data /app/skills && chown -R mstack:mstack /data /app
COPY --from=build /usr/local/bin/mstack-hub /usr/local/bin/mstack-hub
COPY skills /app/skills
USER mstack
WORKDIR /app
ENV HOST=0.0.0.0 PORT=3080 MSTACK_DATA_DIR=/data MSTACK_SKILLS_DIR=/app/skills
EXPOSE 3080
CMD ["mstack-hub", "serve"]
