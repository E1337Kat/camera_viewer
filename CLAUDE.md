# Private Webcam

A small web app that lets logged-in users watch two Tapo C113 cameras from outside the house. Rust (axum) backend, Elm frontend (with a little TypeScript where Elm needs JavaScript), go2rtc as the media relay, Caddy for TLS, all in Docker Compose. The cameras are inside a home, so a leak is a serious privacy failure. Each instance has a handful of users (here: two), and the project may be shared for others to self-host.

## Working from the plan

`PLAN.md` is the source of truth. Its §1 says how to use it: one step per session, finish only when the step's "Done when" checks pass, tick the box, build nothing extra.

## Security invariants

Do not weaken any of these without the user's explicit approval. If a task seems to require it, stop and ask.

1. Only Caddy publishes a host port. go2rtc and the app never get a `ports:` entry.
2. The app never forwards a client-supplied path or stream name to go2rtc. It builds the upstream URL itself from a camera id that is in the configured list. go2rtc's API can run commands on the server.
3. Every route except `/healthz`, `POST /api/login`, and the static UI files requires a valid session. Stream sockets close when their session ends.
4. Login always needs both the password and a TOTP code. No config option, flag or code path skips the second factor, and the app refuses to start if any user lacks a TOTP secret.
5. Session cookies are `Secure; HttpOnly; SameSite=Strict`. There is no option to turn `Secure` off; test over HTTPS or in-process.
6. Passwords are stored only as argon2id hashes. Nothing logs a password, a one-time code, a TOTP secret, a session token, or an RTSP URL.
7. No secret in git: `config/app.toml`, `config/go2rtc.yaml` and `.env` are gitignored. The public hostname and VPN address also stay out of committed files; they come from `.env`.

## Conventions

- Verify, don't recall: several pinned versions are newer than model training data (`PLAN.md` §3). Read the docs for the pinned version before using an API from memory.
- Well engineered, not over-engineered: no new dependency, service, config option or abstraction unless the current step needs it.
- Human-readable code. The user reads and reviews all of it, so write for a person, not for brevity:
  - One job per module and per function. Split a function that needs a comment to mark its sections.
  - Plain functions and concrete types first. Add a trait, generic or macro only when a second real use exists.
  - Names say what a thing is (`failed_logins_by_address`, not `map2`). No single-letter names outside tiny closures.
  - Comments explain why, above all for security decisions; they do not restate the code.
  - Prefer the obvious version over the clever one, even when it is a few lines longer.
  - A source file growing past about 300 lines is a sign it holds two jobs.
- Tests accompany backend logic. Handler tests run in-process and need no network.
- Do not edit the vendored `frontend/static/video-rtc.js`; it moves together with the go2rtc image tag.
- Browser script that Elm needs is written in TypeScript, in `frontend/ts/`, never in plain JavaScript. Keep `tsconfig.json` strict, and do not write type declarations for `video-rtc.js` by hand: `build.sh` generates them from the file.

## Commands

- Toolchains: `cargo`/`rustc` live in `~/.cargo/bin`, `elm` in `~/.local/bin`. If `cargo` is not found in a tool shell, call `~/.cargo/bin/cargo` or prefix the command with `PATH="$HOME/.cargo/bin:$PATH"`.
- Check that secret files are ignored: `git check-ignore -v config/app.toml config/go2rtc.yaml .env`
- Start or update the stack: `docker compose up -d`. After editing `config/go2rtc.yaml`: `docker compose up -d --force-recreate go2rtc`.
- Logs: `docker compose logs -f go2rtc`.
- Ask go2rtc something (it has no host port, so run the request inside its container): `docker compose exec go2rtc curl -s http://localhost:1984/api/streams`
- Check that nothing is published: `docker compose ps` must show no `->` in the PORTS column, and `ss -tln | grep -E ':(1984|8554|8555)\b'` on the host must print nothing.
- Backend, run from `backend/`: `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt`. All three must be clean before a backend step is finished.
- Run the backend outside Docker: `APP_UI_DIR=../frontend/dist cargo run -- path/to/app.toml` from `backend/` (or set `APP_CONFIG`). Build the UI first; the app refuses to start when `APP_UI_DIR` has no `index.html`. Use a scratch config that listens on `127.0.0.1` and a spare port; the real `config/app.toml` is for the container.

- End-to-end test against the real go2rtc, from `backend/` (the address is the container's on the Compose network; do not write it into a committed file): `E2E_GO2RTC_URL="ws://$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "$(docker compose ps -q go2rtc)"):1984" cargo test --test e2e -- --ignored`
- Add a user: `cargo run -- add-user` from `backend/`, in a real terminal (it asks for a name and a hidden password). It writes no file; it prints the `[[users]]` block for `config/app.toml` and a QR code. Its output is secret.

- Build the UI: `PATH="$HOME/.nvm/versions/node/v20.19.6/bin:$HOME/.local/bin:$PATH" ./frontend/build.sh` (run `npm ci` in `frontend/` once first, with the same PATH; the default Node 16.14 is too old for the TypeScript compiler). It compiles `frontend/src/Main.elm` with `--optimize` to `elm.js`, compiles `frontend/ts/` to `main.js` and `cam-player.js`, and copies `frontend/static/`, all into `frontend/dist/` (gitignored). An Elm or TypeScript error stops the script.
