# Builds the app image: the UI and the server are each compiled in an image of
# their own, then copied into a small one that holds no compiler and no source.
#
# No secret belongs in here. config/app.toml is mounted when the container runs
# (see compose.yaml), and .dockerignore keeps it out of the build.

# --- Build the UI ---
# The Node image is here only to run the TypeScript compiler.
FROM node:26.15.1-trixie-slim AS frontend-build
RUN apt-get update \
    && apt-get install --yes --no-install-recommends ca-certificates curl

# The checksum pins the exact compiler; the build stops if the download differs.
RUN curl --fail --silent --show-error --location --output /tmp/elm.gz \
        https://github.com/elm/compiler/releases/download/0.19.4/elm-0.19.4-linux-x64.gz \
    && echo "f1358d8a618acb9d6e13343fdeb65941ac1153beebe353074a5e2d85b163f7b1  /tmp/elm.gz" | sha256sum --check \
    && gunzip --stdout /tmp/elm.gz > /usr/local/bin/elm \
    && chmod +x /usr/local/bin/elm

WORKDIR /build

# The TypeScript compiler, at exactly the version and checksum recorded in
# package-lock.json. It needs no install scripts, so none are allowed to run.
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --ignore-scripts

COPY frontend/ ./
RUN ./build.sh

# --- Compile the server ---
FROM rust:1.101.0-slim-trixie AS backend-build
WORKDIR /build
COPY backend/ ./
RUN cargo build --release --locked

# --- The image that runs ---
FROM debian:trixie-slim

# curl is only for the health check in compose.yaml.
RUN apt-get update \
    && apt-get install --yes --no-install-recommends curl \
    && rm -rf /var/lib/apt/lists/*

# The app needs no privileges, so it does not run as root. The id is 1000
# because that is usually the first user on a Linux host: config/app.toml can
# then stay readable by its owner only (chmod 600) and still be read in here.
RUN useradd --uid 1000 --no-create-home --shell /usr/sbin/nologin app

COPY --from=backend-build /build/target/release/private-webcam /usr/local/bin/private-webcam
COPY --from=frontend-build /build/dist /app/ui

USER app
ENV APP_CONFIG=/config/app.toml
ENV APP_UI_DIR=/app/ui

# With no argument this starts the server. `add-user` can be given instead:
#   docker compose run --rm app add-user
ENTRYPOINT ["private-webcam"]
