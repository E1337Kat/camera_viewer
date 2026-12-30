#!/bin/sh
# Builds the UI into frontend/dist: the compiled Elm app (elm.js) next to a
# copy of everything in static/. The backend serves that directory.
#
# Needs `elm` 0.19.4 on the PATH. Run it from anywhere: ./frontend/build.sh
set -eu

cd "$(dirname "$0")"

# Empty dist/ rather than delete it: the development Compose file bind-mounts
# the directory, and a mount does not follow a directory that is recreated.
mkdir -p dist
find dist -mindepth 1 -delete

elm make src/Main.elm --optimize --output=dist/elm.js
cp -R static/. dist/
