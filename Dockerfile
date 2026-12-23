FROM rust:1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY ui ui
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/heinji /usr/local/bin/heinji
# Hosted mode serves only the key-protected API. Pass GEMINI_API_KEY and HEINJI_API_KEY as secrets.
ENV HOST=0.0.0.0 PORT=8080
EXPOSE 8080
USER nobody
CMD ["heinji"]
