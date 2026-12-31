#!/bin/sh
# Builds the UI into frontend/dist, the directory the backend serves:
#   elm.js                    the Elm app, compiled from src/
#   main.js, cam-player.js    compiled from the TypeScript in ts/
#   everything in static/     copied as it is
#
# Needs on the PATH: `elm` 0.19.4, and Node 16.20 or newer for the TypeScript
# compiler. Run `npm ci` in this folder once to install the compiler.
# Run it from anywhere: ./frontend/build.sh
set -eu

cd "$(dirname "$0")"

# Empty dist/ rather than delete it: the development Compose file bind-mounts
# the directory, and a mount does not follow a directory that is recreated.
mkdir -p dist
find dist -mindepth 1 -delete

elm make src/Main.elm --optimize --output=dist/elm.js

# Read the types of the vendored player out of the file itself, into
# ts/video-rtc.d.ts (gitignored). cam-player.ts is then checked against what
# video-rtc.js really contains, not against a description kept by hand.
./node_modules/.bin/tsc --ignoreConfig --allowJs --declaration --emitDeclarationOnly \
    --outDir ts static/video-rtc.js

# Compile ts/ as tsconfig.json says. Any type error stops the build.
./node_modules/.bin/tsc

cp -R static/. dist/
