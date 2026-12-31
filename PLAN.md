# Private Webcam — Implementation Plan

View two Tapo C113 cameras from outside the house through one authenticated HTTPS endpoint on the home server. Nothing about the cameras is reachable without logging in with a password and a one-time code.

Status: plan written 2026-12-30, revised the same day (2FA required in the MVP, VPN-only mode, readability rule). M0, M1, M2, M3 and M4 are done (M4's browser and phone checks were run by the user, on 2026-12-30 and 2026-12-31). In M5, steps 5.1 (the login throttle) and 5.2 (the public certificate) are done, and the instance runs in public mode; step 5.3 (the check from outside and the README runbook) is done too, which completes the MVP in public mode (§6). Step 5.4 (VPN-only) is open and optional: its README section is written, but nothing in it has been tried yet, because the user chose to keep the site in public mode for now. What is left of it is listed in the step. The login throttle was moved from M2 to step 5.1 on 2026-12-30, so M2's later steps and M5's steps were renumbered. Tick a step's box when its "Done when" checks have passed. M6 (a redesign of the UI, chosen by the user from mock-ups on 2026-12-31) was added the same day; none of its steps has been started.

## 1. How to use this plan (for Claude)

- Work on **one step per session** (for example `2.3`) unless the user says otherwise. Steps are in dependency order.
- Before coding, read `CLAUDE.md` (invariants) and the step. Read §2–§4 only as far as the step cites them.
- A step is finished only when every "Done when" check has been run and has passed. Report the evidence, then tick the box here.
- Build only what the step asks for. Ideas for later go in §7, not into the code.
- **Keep the code human-readable.** The user reviews every step's diff. Follow the readability rules in `CLAUDE.md`, and end each step's report with a short walkthrough: which files changed and what each new function is for.
- **Verify, don't recall.** The versions in §3 were checked on 2026-12-30 and several are newer than model training data (Elm 0.19.2–0.19.4, axum 0.8, argon2 0.6, totp-rs 6, rand 0.10, tower-http 0.7, tokio-tungstenite 0.30, go2rtc 1.10+ player rewrite). Read the docs for the pinned version before using an API from memory. When a step confirms or corrects a fact, update §3.
- Lines starting with **USER:** are things only the user can do (camera app, router, phone, choosing passwords). Ask; do not work around them.
- If a step is wrong or blocked, stop and say so, then fix the plan. Do not silently substitute a different design.

## 2. Architecture

```
browser ──TLS──▶ caddy ──HTTP──▶ app (Rust) ──WebSocket──▶ go2rtc ──RTSP/TCP──▶ cameras (LAN)
                 only published     login + 2FA, sessions,     media relay,
                 port               static Elm UI,             no published ports
                                    authenticated WS proxy
```

Three containers on one private Docker Compose network. Only Caddy publishes a host port.

| Decision | Choice | Reason |
|---|---|---|
| Media relay | go2rtc, pinned `1.11.0` | Mature RTSP client and MP4 muxer. We write no media code. |
| Browser transport | MSE: fragmented MP4 over a WebSocket | One TCP connection inside TLS, easy to put behind our auth. About 1 s latency. WebRTC would need an extra exposed UDP port and would bypass the proxy. |
| Backend | Rust, axum 0.8 on tokio | Small and efficient. It does four things: login, sessions, static files, authenticated WebSocket proxy. |
| Frontend | Elm 0.19.4, one `Browser.element` | Two screens (login, viewer). The video player is a custom element wrapping go2rtc's `video-rtc.js`; Elm sets its `src`. |
| Browser scripts | TypeScript 7.1.2, strict | The little JavaScript that Elm cannot replace (starting the app, defining the player element) is written in TypeScript, decided by the user on 2026-12-31: the compiler covers some of what Elm's types cover on the other side. The vendored `video-rtc.js` stays as shipped by go2rtc. |
| Second factor | TOTP (authenticator app), **required for every user** | Works with any authenticator app and needs no extra service. There is no switch to turn it off. |
| Users | Listed in the config file, created with an `add-user` command | An instance has a handful of users. No database, no sign-up page, no admin UI. |
| Access modes | **public** (Let's Encrypt certificate on the DDNS name) or **private** (LAN or VPN address, Caddy's own certificate) | Private mode is the LAN test stage and also the VPN-only deployment. Login and 2FA apply in both. |
| TLS in public mode | Caddy 2.11 with Let's Encrypt (TLS-ALPN-01) | Automatic issue and renewal. Needs WAN port 443 forwarded to it; see §8. |
| Secrets | Two gitignored files in `config/` with committed `*.example.*` twins | Avoids `.env` mangling the `$` in password hashes. |
| Sessions | Opaque random token in a cookie, stored in memory | Simple. A restart means logging in again, which is acceptable. |

**What "encrypted with those credentials" means here.** Every byte of video that leaves the server travels inside TLS, and the stream endpoint opens only for a logged-in session. The password is not used as the cipher key: a password-derived key would be static, have no forward secrecy, and need hand-written crypto in the browser. TLS plus a session gives the stated goal (nobody without the credentials can view a stream) with standard parts.

**Known limit.** The camera-to-server hop is plain RTSP on the home LAN; Tapo offers nothing else. It is protected only by Wi-Fi encryption.

**Not in the MVP:** audio, recording, grid view, a user-management UI, passkeys, WebRTC, fallback for browsers without MSE (iOS older than 17.1).

## 3. Verified facts (2026-12-30)

Cameras
- Tapo C113: mains powered, 2.4 GHz Wi-Fi only, H.264 only, 2304×1296 at 15–30 fps, microphone and speaker. ([specs](https://www.tapo.com/en/product/tapo-c113-security-camera/specs))
- The C113 is in the applies-to list of TP-Link's RTSP guide. URLs are `rtsp://USER:PASS@IP:554/stream1` (high quality) and `/stream2` (standard quality). ONVIF is on port 2020. ([FAQ 2680](https://www.tp-link.com/us/support/faq/2680/))
- RTSP needs a **Camera Account** made in the Tapo app: camera Live View → Device Settings → Advanced Settings → Camera Account. Username and password are each 6–32 characters and separate from the Tapo login.
- Only two of {Tapo Care cloud, microSD recording, RTSP/ONVIF} work at once. With all three on, RTSP is switched off automatically. ([FAQ 4465](https://www.tp-link.com/us/support/faq/4465/))
- Measured on both cameras with `ffprobe` in step 1.2. `stream1`: H.264 High profile, level 5.0, 2304×1296, 15 fps, yuv420p. `stream2`: H.264 High profile, level 3.1, 1280×720, 15 fps. Both carry one audio track: PCM A-law (PCMA), 8 kHz, mono, 64 kbit/s. `stream1` of an indoor, mostly still scene ran at about 1.1 Mbit/s.
- Until RTSP is switched on in the Tapo app, ports 554 and 2020 refuse connections; ports 443 and 8800 (the Tapo app's own protocol) are open either way. The cameras burn the date, time and a "tapo" logo into the picture.

go2rtc (checked against the repo at tag `v1.11.0`, released 2026-12-16)
- Docker image `alexxit/go2rtc:1.11.0`. The `-slim` tag has no FFmpeg.
- Player WebSocket: `/api/ws?src=<stream>`. The client sends `{"type":"mse","value":"<codec list>"}`; the server answers with a `video/mp4; codecs=…` text message, then binary MP4 fragments.
- `www/video-rtc.js` exports `class VideoRTC extends HTMLElement` and registers nothing itself. Defaults: `mode = 'webrtc,mse,hls,mjpeg'`, `media = 'video,audio'`. A `src` that starts with `/` becomes `ws(s)://<page origin><src>`. It reconnects at most every 15 s, and closes the socket 5 s after the tab is hidden or the element is removed. It uses `ManagedMediaSource` when present (Safari 17+), otherwise `MediaSource`. The MSE player was rewritten in 1.10.0, so read the vendored file rather than older examples.
- Vendored in step 4.2 as `frontend/static/video-rtc.js`, 29599 bytes, SHA-256 `67d7921b820c28caff5d8b0efd807b8e22b317085325b42cc8b357fc50ab4d56`; its header says `VideoRTC v1.6.0`. It was taken out of the pinned image, which serves it at `/video-rtc.js` when run with its default config: `docker run -d --rm --network none --entrypoint go2rtc alexxit/go2rtc:1.11.0`, then `docker exec <id> curl -s -o /tmp/video-rtc.js http://localhost:1984/video-rtc.js` and `docker cp`. Read in the file: `mode` and `media` are plain fields set in the constructor, so a subclass overrides them after `super()`. `src` is a JavaScript setter, not an attribute, so Elm sets it with `Html.Attributes.property`; the element must already be defined when Elm creates it, which is why `main.ts` imports `cam-player.js` before starting Elm. The setter only stores the address while a connection is open, so switching camera needs a new element. With `webrtc` in `mode` the player contacts `stun.cloudflare.com` and `stun.l.google.com`; `mode = 'mse'` never does. It styles the `<video>` through `element.style`, and MSE plays from a `blob:` URL (or `srcObject` with `ManagedMediaSource`), both allowed by the CSP from step 2.6.
- Seen in the app log in step 4.2 on the real cameras: after a camera switch the old stream closes 5 seconds later (the player's disconnect timeout), so two streams are open for that long; after logout every stream of the session closed within about a second.
- Step 4.3 hooks into three methods of `VideoRTC`, read in the vendored file: `oninit()` runs once and creates the `<video>`; `onconnect()` returns true when it opens a WebSocket (at the start, and for each retry); `onclose()` returns true when the socket closed without being asked to and a retry is scheduled, at most one every 15 seconds. A closed tab or a removed element closes the socket through `ondisconnect()` instead, which `onclose()` does not count. `<cam-player>` reports `connecting`, `playing` (the video's own `playing` event) and `lost` in a `status` event; a retry after a loss is not reported as `connecting`, and every failed retry reports `lost` again. Elm asks `/api/session` on each `lost`, so a viewer whose session ended (expiry, or an app restart, which forgets all sessions) is back at the login screen within about 15 seconds.
- Checked by the user in step 4.3 (2026-12-31): with go2rtc stopped the viewer shows the lost status, and the picture returns after go2rtc starts again; the page works on the user's phone over the LAN; the browser console reports no Content-Security-Policy violation.
- Config: `api.listen`, `api.allow_paths` (path allow-list), `app.modules` (module allow-list), `${ENV_VAR}` substitution, `#media=video` on an RTSP source to drop audio, and a test source `ffmpeg:virtual?video#video=h264`.
- `app.modules`, tested in step 1.1 by removing one module at a time. Test pictures need `[api, ws, mp4, mjpeg, ffmpeg, exec]`: `mp4` serves the MSE messages on `/api/ws`, `mjpeg` serves `frame.jpeg`, and an `ffmpeg:` source runs through `exec`. RTSP sources need `[api, ws, rtsp, mp4, mjpeg]` with `rtsp.listen: ""` to keep the RTSP server off; this was confirmed on the real cameras in step 1.2. `frame.jpeg` works without the `ffmpeg` module because it calls the FFmpeg binary directly. With either list go2rtc listens on port 1984 only.
- `api.allow_paths`: a path that is not listed answers `404 page not found`. That covers `/api/config`, `/api/exit`, `/api/restart`, `/api/log` and the web UI at `/`.
- `/api/streams` stays on the allow-list and accepts `PUT`, so a peer on the Compose network could try to add a stream. An `exec:` source sent that way is refused with 400 (`source not supported`), and the read-only config mount stops go2rtc saving changes. Invariant 2 remains the real protection.
- `frame.jpeg` answers 200 with an empty body when the source cannot be opened, so check the bytes, not the status.
- go2rtc connects to a camera on demand (step 1.2): no connection to port 554 after start-up, one while a viewer or a `frame.jpeg` request is attached, and none again within a second of the last one leaving. In `/api/streams` an idle stream has an empty `consumers` list.
- For the cameras' level 5.0 video the MSE answer is still `video/mp4; codecs="avc1.640029"` (level 4.1). The user's browser played both real cameras with it in step 4.2, and the user's phone did in step 4.3.
- `/api/ws` accepts a request with no `Origin` header; when one is sent, its host must equal the `Host` header (read in `internal/api/ws/ws.go`). The proxy therefore does not pass the browser's `Origin` upstream: it opens its own connection, which carries no `Origin` and no cookie, and the real go2rtc accepts that (step 2.5).
- In `docker compose ps`, the PORTS column shows `1984/tcp, 8554-8555/tcp, 8555/udp` for go2rtc. Those are ports the image declares, not published ones. A published port is written `0.0.0.0:1984->1984/tcp`, and `docker port <container>` prints nothing when there is none.
- The go2rtc API is dangerous if exposed: its README says API access can lead to full server access through `exec`/`echo` sources. Hence invariant 2 in `CLAUDE.md`.
- PCMA camera audio is repackaged to FLAC for MSE automatically; no transcoding config is needed (relevant to §7 only).

TLS
- Let's Encrypt validates HTTP-01 on port 80 only and TLS-ALPN-01 on port 443 only. ([challenge types](https://letsencrypt.org/docs/challenge-types/))
- Caddy 2.11.9 enables both challenges by default and accepts those ports being forwarded to other internal ports. `tls { issuer acme { disable_http_challenge } }` leaves TLS-ALPN only. ([automatic HTTPS](https://caddyserver.com/docs/automatic-https), [tls directive](https://caddyserver.com/docs/caddyfile/directives/tls))
- Public mode (step 5.2). The global option `https_port 8443` makes Caddy listen on 8443 for a site that browsers reach on 443; the docs describe it for exactly a forwarded port ("if within your internal network, you needed to port forward 443 to a different port (e.g. 8443) before it reaches Caddy"). The adapted config then shows the TLS-ALPN challenge with `alternate_port: 8443`. This keeps one `ports:` line for both modes, which is why the step no longer publishes `8443:443`.
- A `tls { issuer acme { … } }` block leaves exactly one issuer in the adapted config (Caddy's default is Let's Encrypt and ZeroSSL). Its `dir` subdirective picks the directory; staging is `https://acme-staging-v02.api.letsencrypt.org/directory`. Compose passes `ACME_CA`, defaulting to production.
- A `{$VAR}` that is empty makes Caddy refuse the file, checked with `caddy adapt` in an offline container: an empty `PUBLIC_HOST` ("server block without any key"), an empty `PRIVATE_HOST` and an empty `dir` or `email` value ("wrong argument count"). So a missing host name stops Caddy instead of serving something unintended, and an optional contact address cannot be written as `email {$ACME_EMAIL}`. `ACME_EMAIL` was dropped: Let's Encrypt works without a contact address, and it would send an address to an outside service.
- To check a Caddyfile without touching the running stack or the network: `docker run --rm --network none -e PUBLIC_HOST=cameras.example.net -e ACME_CA=<directory> -v "$PWD/caddy:/etc/caddy:ro" caddy:2.11.9 caddy validate --config /etc/caddy/public.Caddyfile --adapter caddyfile`.
- Certificate issued in step 5.2 with only WAN 443 forwarded to the server's 8443. Staging first: Let's Encrypt connected from seven addresses for the `tls-alpn-01` challenge and the certificate arrived 8 seconds after Caddy started. Then production: the authorization passed, but downloading the certificate answered `404 Certificate not found`; Caddy retried by itself 60 seconds later (staging first, then production, as its docs describe) and got it. Do not restart Caddy to hurry a retry: each attempt is a new order, and Let's Encrypt limits how many certificates one name gets per week. The certificate is valid 90 days, and Caddy renews it unasked. Certificates and account keys of the two services are kept apart under `/data/caddy/` in the `caddy-data` volume, in folders named after the directory address.
- Checked afterwards from the server: `curl https://$PUBLIC_HOST/healthz` answers `ok` with certificate verification on, both through the router (it sends a request for its own WAN address back in) and with `--connect-to "$PUBLIC_HOST:443:<server LAN address>:8443"`, which skips the router. The page comes over HTTP/2 with the HSTS header and a policy naming `wss://<the public name>`; a wrong login sent with the public `Origin` gets 401, `/api/session` without a cookie gets 401. A request to the bare address `https://<server LAN address>:8443` now fails in the TLS handshake, because public mode has no certificate for it: the LAN address is no longer a way in.
- Compose prefers a variable from the shell over the same one in `.env`. A shell that has run `. ./.env` and then edits the file keeps starting containers with the old values (this recreated Caddy in the old mode once in step 5.2). Run `docker compose` from a shell that has not loaded `.env`.
- Switching mode takes three edits and one command: `MODE` in `.env`, `public_origin` in `config/app.toml`, then `docker compose up -d --force-recreate app caddy`. The app must be recreated or restarted because it reads its config once, at start.
- Step 5.3, checks run from the server against the live public site. Through the router, on the public name, with no cookie: `GET /api/session` 401; `GET /api/stream/cam1` 401, as a plain request, as a WebSocket request carrying our `Origin`, and with a made-up cookie; `POST /api/logout` 401. Ports 1984, 8554 and 8555 refuse connections on the public name and on the LAN address; 443 on the public name is the only one open. Failed logins sent straight to Caddy (`--connect-to`, so the caller is the server's own address and no user's address gets locked): four more 401 after the one from step 5.2, then 429 with `Retry-After: 371`, which is when that first failure turns 15 minutes old. The app log shows `login refused` and `login refused unexamined: too many failed logins` with no name and no address. These are not a substitute for the phone checks: a request from the server does come back in through the router, but it does not cross the internet.
- Step 5.3, checks run by the user from a phone on mobile data, all passed: login with a code and both cameras playing; the right password with a wrong code refused; `/api/session` and `/api/stream/cam1` without a cookie answer 401; nothing answers on ports 1984, 8554 and 8555 of the public name; repeated bad logins under a made-up username end in the "Too many failed attempts" message.
- Checked for the runbook: `docker restart` gives a container the current file behind a single-file bind mount, even when an editor replaced the file (new inode) while it ran, so `docker compose restart app` is enough after editing `config/app.toml`. The player taken out of `alexxit/go2rtc:1.11.0` with the README's four commands has the same SHA-256 as the vendored file. Caddy's root certificate for private mode is at `/data/caddy/pki/authorities/local/root.crt`.
- Private mode on a bare IP needs `default_sni` (found in step 3.2). Clients send no server name for an IP address; Caddy then looks for a certificate for the address the connection arrived on, which inside Docker is the container's own, and ends the handshake with `tlsv1 alert internal error`. `default_sni {$PRIVATE_HOST}` fixes it.
- Client addresses survive Docker's port publishing (step 3.2): a request made on the host to its LAN address reached the upstream with `X-Forwarded-For: <server LAN address>`, and a forged `X-Forwarded-For` was discarded. Host networking is not needed. A second device on the LAN also reached Caddy with its own address, not the Docker bridge's. The app itself logs no addresses; these were read from the forwarded header and from Caddy's open connections.
- Caddy also listens on port 80 inside its container, to redirect to HTTPS. That port is not published.
- DNS-01 is not an option: the DDNS provider in use documents no way to set TXT records for its hostnames.

Two-factor
- `totp-rs` 6.0.0. Its RFC 6238 default is a 30-second step with a skew of one step; feature `otpauth` builds the `otpauth://` URL and `gen_secret` generates secrets. The 6.x API (a `Builder` and a `Totp` type) differs from older examples.
- `qrcode` 0.15.0 can draw a QR code as terminal text. `rpassword` 8.0.0 reads a password without echo.
- Enrolment URL format: `otpauth://totp/<Issuer>:<account>?secret=<base32>&issuer=<Issuer>`, with the issuer given in both places. ([Key URI format](https://github.com/google/google-authenticator/wiki/Key-Uri-Format))
- The server clock is NTP-synchronised, which TOTP depends on.
- Resolved in step 2.3 and read in the crate sources: totp-rs 6.0.0 (features `otpauth`, `gen_secret`), qrcode 0.15.0 with `default-features = false` (the text renderer needs none of them, which leaves out the `image` crate), rpassword 8.0.0.
- totp-rs 6: `Builder::new()` defaults to SHA-1, 6 digits, a 30-second step and a skew of 1; `totp.rs` sets all four anyway. `build()` refuses a secret under 128 bits. `Totp::check(code, time)` returns the matched step as `Option<u64>`, the lowest one in the window, and its docs say that accepting a step only once is the caller's job. A code must be exactly six ASCII digits; spaces and signs are refused. Codes are compared in constant time. `Secret::generate()` gives 160 bits from the `rand` CSPRNG, and `Secret`'s `Debug` prints `REDACTED`. `to_url()` gives `otpauth://totp/Private%20Webcam:<name>?secret=<base32>&issuer=Private%20Webcam`.
- The RFC 6238 test vectors are eight digits long. A six-digit code is the last six of them (`tests/totp.rs`).
- rpassword reads from `/dev/tty`, not from standard input, so `add-user` fails with a clear message when there is no terminal. To run it from a script for a test, give it a pseudo-terminal: `script -qec "<binary> add-user" /dev/null`.
- Checked in step 2.3 with an independent TOTP written in Python (standard library only): its code for a secret printed by `add-user` was accepted by `totp::verify`, and refused the second time. The user then scanned the QR code from `add-user` with an authenticator app, and the app's code matched the server's.

Toolchain versions
- Rust stable 1.101.0. Crates: axum 0.8.9 (feature `ws`, MSRV 1.80), tokio 1.55, tokio-tungstenite 0.30.0 (the app uses 0.29; see the stream proxy note below), argon2 0.6.0, tower-http 0.7.1, toml 1.2, rand 0.10.
- Resolved in step 2.1 and pinned by `backend/Cargo.lock`: axum 0.8.9, tokio 1.55.1, toml 1.2.3, serde 1.0.230, tracing 0.1.45, tracing-subscriber 0.3.24, and tower 0.5.3 for tests. `tracing_subscriber::fmt()` logs at INFO and above unless told otherwise, and writes to stdout unless given a writer.
- The toml crate's error text prints the source line where the mistake is, and for a value of the wrong type it quotes the value. In `app.toml` that line can be a password hash or a TOTP secret, so `config.rs` reports only the line and column (`toml::de::Error::span`).
- argon2 0.6.0 (resolved in step 2.2 with password-hash 0.6.1 and phc 0.6.1; read in the crate source). The 0.6 API differs from 0.5 examples: `Argon2::default().hash_password(bytes)` makes the random salt itself (default feature `getrandom`), and there is no `SaltString` or `OsRng` to pass. The parsed hash type is `argon2::password_hash::phc::PasswordHash`. `Argon2::default()` is argon2id, version 19, `m=19456` (19 MiB), `t=2`, `p=1`. `verify_password` takes the cost settings from the stored hash, not from the `Argon2` value, and compares outputs in constant time.
- One password check takes about 20 ms in a release build on the deployment host and about 430 ms in a debug build. A check for an unknown user (against the dummy hash in `password.rs`) took the same time over 100 runs each: median 20.0 ms for both.
- Resolved in step 2.4 and read in the crate sources: rand 0.10.5 and sha2 0.11.3. `rand::fill(&mut bytes[..])` fills from the thread-local generator, a ChaCha12 stream seeded from the operating system and reseeded every 64 kB. `Sha256::digest(bytes).into()` gives a `[u8; 32]`.
- axum 0.8: an extractor implements `FromRequestParts<S>` with a plain `async fn` (no `#[async_trait]`). Middleware is `axum::middleware::from_fn` / `from_fn_with_state`. `Router::layer` also wraps the 404 fallback, so `/api/` paths that do not exist get `no-store` too. axum logs a rejected extractor's message at TRACE under the target `axum::rejection`, and for JSON that message can quote the body; `auth::login` takes the body as a `Result` and drops the rejection unread, and logging must stay at INFO or above.
- The session cookie as sent: `__Host-session=<64 hex characters>; Max-Age=<session seconds>; Path=/; Secure; HttpOnly; SameSite=Strict`. Logout sends the same with an empty value and `Max-Age=0`.
- Stream proxy (step 2.5). axum 0.8.9 itself depends on tokio-tungstenite 0.29.0, so the app uses 0.29 as well and the build holds one copy (0.30.0 exists; move when axum does). Also added: futures-util 0.3.34, serde_json 1.0.158, and the `ws` feature of axum. axum's and tungstenite's `Message` types are separate; text is copied across and binary `Bytes` are handed over without copying.
- go2rtc reads a player message as `{type, value}` only, and for `mse` the value is a codec list (`internal/api/ws/ws.go`, `internal/mp4/ws.go`). It picks the stream from the `src` in the URL, which the app builds. `stream.rs` rebuilds the message from those two fields.
- An open stream asks every 2 seconds whether its session is still live, which is how logout and expiry close it. Measured against the real go2rtc with both cameras open: SIGTERM stopped the app in 0.01 s with exit code 0 (an upgraded WebSocket does not hold up axum's graceful shutdown), both streams closed, and go2rtc's connections to the cameras went from 2 back to 0.
- The go2rtc container has no host port, but on Linux its address on the Compose network is reachable from the host. That is how the end-to-end test (`backend/tests/e2e.rs`) reaches it; the test runs the app in-process, so it does not go through Caddy.
- Static files (step 2.6). tower-http 0.7.1 with `default-features = false` and only the `fs` feature; it brought in mime_guess 2.0.5, http-range-header 0.4.2, tokio-util 0.7.20, bitflags and unicase. Read in `services/fs/serve_dir/mod.rs` and confirmed by tests: `ServeDir::new(dir)` serves `index.html` for `/`, answers only GET and HEAD (anything else gets 405), and answers 404 for a path with a `..` segment, plain or percent-encoded. It sets `Content-Type` from the file extension (`text/html`, `text/javascript`, `text/css`, seen with `curl`), which matters because `nosniff` makes a browser refuse a script or stylesheet sent with the wrong type. It sets no `Cache-Control`.
- The three security headers are added by one layer in `web.rs`, outermost, so they are also on 401, 403 and 404 answers. For `public_origin = "https://cameras.example.net"` the policy is `default-src 'self'; connect-src 'self' wss://cameras.example.net; media-src 'self' blob:; frame-ancestors 'none'`. Because `public_origin` is written into that header, `config.rs` now allows only letters, digits and `. - _ : [ ]` after its scheme (and after `go2rtc_url`'s).
- Login throttle (step 5.1). `throttle.rs` counts an attempt as a failure before the password is checked and takes that back when the login succeeds. Counting afterwards would let any number of requests sent at the same moment all be checked, since a password check takes 20 ms or more and none would have failed yet. A refused attempt (429) is not counted and its password is not checked. A successful login removes only its own entry, not the earlier failures. Usernames that belong to nobody are counted like real ones, so a 429 does not show that a name exists.
- The client address is the last entry of `X-Forwarded-For`, the one Caddy writes. The http crate (1.6.0) has no constant for that header, so `web.rs` names it as text. A login with no header, or one that is not an address, did not come through Caddy (tests, or a request made inside the Compose network); all of those share one count.
- The login route reads at most 4096 bytes (`DefaultBodyLimit::max` on that route, read in axum-core 0.5.6; axum's default is 2 MB). A larger body is a rejected extractor, which `auth::login` answers with the usual 400. The limit is there because the throttle keeps the usernames of failed logins for 15 minutes: one address can add 5 names per window, so now at most about 20 kB.
- Known limit of the per-address count: it is per single address. Over IPv6 one caller can hold a whole /64 of addresses, and a network of computers has many addresses either way; the per-username count is what still caps guessing then. Today callers arrive over IPv4 (the router forwards an IPv4 port and Docker's bridge is IPv4).
- Elm compiler 0.19.4 (2026-12-03), binary `elm-0.19.4-linux-x64.gz` on the `elm/compiler` GitHub releases. The npm wrapper is still at 0.19.3. Read the 0.19.2–0.19.4 release notes before writing Elm.
- TypeScript 7.1.2 (npm `latest` on 2026-12-31), pinned in `frontend/package.json` and `package-lock.json`. It is the native compiler: the `typescript` package pulls one platform package (`@typescript/typescript-linux-x64`) and neither has an install script, so the image runs `npm ci --ignore-scripts`. It needs Node 16.20 or newer. The host's default Node is 16.14.0, which is too old; Node 20.19.6 is also installed under `~/.nvm/versions/node/` and is the one to put on the PATH. The image builds the UI on `node:26.15.1-trixie-slim` (26 is the active LTS line). Both produce byte-identical `main.js` and `cam-player.js`.
- TypeScript reads types out of plain JavaScript: `tsc --ignoreConfig --allowJs --declaration --emitDeclarationOnly --outDir ts static/video-rtc.js` writes `ts/video-rtc.d.ts` from the vendored player, with its fields typed from the file's own JSDoc. `build.sh` does this on every build, so `cam-player.ts` is checked against the real file; a misspelt field (`this.modes`) or a wrong type fails the build. That declaration file has one error of its own (`onclose` is a method in `VideoRTC` and a property in `HTMLElement`), which is why `tsconfig.json` sets `skipLibCheck`. `tsc --init` in 7.x suggests `strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, `verbatimModuleSyntax`, `noUncheckedSideEffectImports` and `moduleDetection: force`; all are on.
- Release notes read in step 4.1: 0.19.2 and 0.19.3 both state "no language changes" (faster builds, compiler infrastructure). 0.19.4 is published as **0.19.4-beta**, marked pre-release, with 0.19.3 still marked "Latest"; its notes list better record type inference and error messages and faster builds, and say it "should work just like any other 0.19.x release". None of the three mentions a change to `elm.json`, the `elm make` flags, or the generated JavaScript.
- Resolved by `elm init` and `elm install` under 0.19.4, pinned in `frontend/elm.json`: elm/browser 1.0.2, elm/core 1.0.5, elm/html 1.0.1, elm/http 2.0.0, elm/json 1.1.4 (indirect: elm/bytes 1.0.8, elm/file 1.0.5, elm/time 1.0.0, elm/url 1.0.0, elm/virtual-dom 1.0.6). `elm make` downloads them from `package.elm-lang.org` into `~/.elm` on the first build, so the image build in step 3.1 needs network access in its Elm stage. The optimised `elm.js` is about 150 kB before compression.

Deployment host
- Linux on x86_64 with Docker and Docker Compose. `ffprobe` is available for the camera checks in step 1.2. Facts that identify this one server (its addresses, its operating system release, what else runs on it) are kept out of this file; the address Caddy listens on is `BIND_ADDR` in `.env`.
- Installed in step 0.2: Rust 1.101.0 with clippy and rustfmt (rustup, in `~/.cargo/bin`), Elm 0.19.4 (`~/.local/bin/elm`, checksum matched the GitHub release). Images must build with Docker's classic builder, without the buildx plugin: the `Dockerfile` must not use BuildKit features (`RUN --mount`, `ADD --checksum`, heredocs).
- Host port 80 is not available to this project, so HTTP-01 is not used.

VPN-only mode (step 5.4, written 2026-12-31, not yet tried)
- ZeroTier is installed on the server. `zerotier-cli` needs root (it reads `/var/lib/zerotier-one/authtoken.secret`), so the network's status and the peers could not be read; `ip -4 -brief addr show | grep '^zt'` shows the address without root.
- Docker and a bind address that is not there, tested: `docker run -p 192.0.2.1:18443:80 --restart unless-stopped …` fails with "Error starting userland proxy: listen tcp4", and the container stays in state `created` with no restarts. `docker.service` is not ordered after `zerotier-one` on this host and `net.ipv4.ip_nonlocal_bind` is 0. So in VPN-only mode Caddy can stay down after a reboot until `docker compose up -d` is run; the README says so. Not tried with a real reboot.
- From ZeroTier's docs, read 2026-12-31 (`docs.zerotier.com`: start, cli, networks, new-central, routertips, faq/connectionissues): the console is `central.zerotier.com` (New Central; the old one is `my.zerotier.com`); a member is authorised from the network's Member Devices tab, or with the Auth checkbox in the old console; `zerotier-cli listnetworks` statuses are `OK`, `ACCESS_DENIED`, `NOT_FOUND`, `REQUESTING_CONFIGURATION`, `PORT_ERROR`; `zerotier-cli peers` shows `DIRECT` or `RELAY`; it uses UDP 9993 plus two random high ports, wants outgoing UDP unrestricted and no port forwarded. The docs' Android and iOS pages are stubs, so the README's phone steps are a guess until the user has done them.
- ZeroTier's docs carry an incident notice dated 2026-12-29: its hosted controllers were rebuilt with new keys, and a network created before 2026-12-24 has to be replaced by a new one with a new ID. Check `sudo zerotier-cli listnetworks` before relying on it.
- From Caddy's docs: the local authority's root certificate is valid 3600 days, its intermediate 7 days, a site certificate 12 hours; the files are in `pki/authorities/local` under the data directory, and the root's name is `Caddy Local Authority - <year> ECC Root`.
- Certificate steps in the README, by source. Read in the maker's documentation: iPhone (Apple 102390 and 102400), Mac (Keychain Access guide), Windows (the "Trusted Root Certification Authorities" wizard), Chrome on Linux (Chromium's `cert_management.md`). Written from memory, because Google's help page covers only Wi-Fi certificates and Mozilla's page would not load: Android and Firefox. The Android and Windows rows are the ones still to confirm on a real device.

**Not yet verified — check at the step named**
- That Figtree's licence allows shipping the font file with the app, and which file to ship → step 6.1.
- The current version of `elm/svg` and that it builds under Elm 0.19.4 → step 6.1.
- Whether hyper-util, as already locked, can make a plain HTTP request with the features axum turns on → step 6.4.
- How long `frame.jpeg` takes on the real cameras and how large its picture is (it sets the snapshot route's time and size limits) → step 6.4.
- Whether full screen may be started from an Elm command or only from inside the click, and whether the phone's browser grants the landscape lock → step 6.6.
- Whether the Android and Windows steps in the README work as written, and whether a phone's browser plays the video (a WebSocket) when the certificate warning is only clicked past → step 5.4.
- That the phone steps of the ZeroTier checklist match the app → step 5.4.

## 4. Repository layout (target)

```
PLAN.md  CLAUDE.md  README.md  compose.yaml  compose.dev.yaml  Dockerfile  .dockerignore  .env.example
caddy/     private.Caddyfile  public.Caddyfile
config/    app.example.toml  go2rtc.example.yaml      (real app.toml, go2rtc.yaml are gitignored)
backend/   Cargo.toml  Cargo.lock  src/{main,lib,auth,cli,config,password,totp,session,throttle,stream,web}.rs  tests/
frontend/  elm.json  package.json  package-lock.json  tsconfig.json  build.sh
           src/{Main,Login,Viewer,Api,ErrorText}.elm  ts/{main,cam-player}.ts  static/{index.html,video-rtc.js,style.css}
```

`frontend/build.sh` compiles the Elm app to `frontend/dist/elm.js`, compiles `ts/` to `main.js` and `cam-player.js` beside it, and copies `static/` next to them; `frontend/dist` is the directory the app serves. The app takes the directory from the environment variable `APP_UI_DIR` (the image sets it to `/app/ui`) and refuses to start when the variable is unset or the directory has no `index.html`. `Main.elm` decides which screen is shown; `Login.elm` and `Viewer.elm` each hold one screen's state, messages and view; `Api.elm` holds the requests to the backend; `ErrorText.elm` is how both screens show a problem.

`main.rs` only starts the server. Everything else is in the library (`lib.rs` lists the modules) so that the tests in `backend/tests/` can call it in-process. `web.rs` holds the router, the shared state and the rules for every request (the `Origin` check, `no-store`, the security headers); `auth.rs` holds login, logout, the session route, the cookie and the logged-in check. Handler tests share `tests/common/mod.rs`; the stream tests also use the stand-in go2rtc in `tests/common/fake_go2rtc.rs`, and `tests/ui/index.html` stands in for the built UI.

`.env` (gitignored) selects the access mode: `MODE` (`private` or `public`), `BIND_ADDR`, `PRIVATE_HOST`, `PUBLIC_HOST`, and optionally `ACME_CA` (the Let's Encrypt staging address, for trying a setup out).

`config/app.toml` holds: `public_origin`, `listen`, `go2rtc_url`, `session_ttl_hours` (default 168, one week; decided by the user), `[[users]]` (name, argon2 hash, TOTP secret), `[[cameras]]` (id, label). Camera ids must match the stream names in `config/go2rtc.yaml`, which holds the RTSP URLs.

HTTP surface of the app, complete:

| Route | Auth | Purpose |
|---|---|---|
| `GET /healthz` | none | Liveness. Returns `ok` and nothing else. |
| `POST /api/login` | none, throttled | JSON `{username, password, code}` → 204 and cookie, or 401, or 429 with `Retry-After` after 5 failed logins in 15 minutes from one address or for one username. A body that is not that JSON, or is larger than 4096 bytes, gets 400. |
| `POST /api/logout` | session | Ends the session and its open streams. |
| `GET /api/session` | session | `{username, cameras: [{id, label}]}` or 401. Elm calls this on load. |
| `GET /api/stream/{id}` | session | WebSocket, proxied to go2rtc. 403 without our `Origin`, 404 for an id not in the config, 502 if go2rtc cannot be reached. |
| `GET /*` | none | Static UI files. The UI shell is public; it contains no secrets. |

Every POST needs an `Origin` header equal to `public_origin`, or it gets 403 before anything else is looked at. Every 401, 403, 400 and 429 has an empty body.

## 5. Steps

M0 to M5 are the MVP (§6). M6 came after it.

### M0 — Scaffold

- [x] **0.1 Repo skeleton and secret hygiene.**
  Do: `.gitignore` (`config/app.toml`, `config/go2rtc.yaml`, `.env`, `target/`, `elm-stuff/`, `frontend/dist/`, Caddy data), the two example config files, `.env.example` with the variables in §4, a short `README.md`.
  Done when: `git check-ignore -v config/app.toml config/go2rtc.yaml .env` prints a matching rule for all three, the same command prints nothing for the three example files, and `git status --short` lists only intended files.
- [x] **0.2 Toolchains.** USER: approve the installs first.
  Do: rustup with stable Rust (user-level, no sudo); the Elm 0.19.4 binary into `~/.local/bin`; confirm `docker compose version` works.
  Done when: `cargo --version`, `elm --version`, and `docker compose version` all print.

### M1 — Media relay

- [x] **1.1 go2rtc with test streams.** Needs 0.1.
  Do: `compose.yaml` with a `go2rtc` service (`alexxit/go2rtc:1.11.0`, config mounted read-only, **no `ports:`**, `restart: unless-stopped`). In `config/go2rtc.yaml` define `cam1` and `cam2` as `ffmpeg:virtual` test sources that look different. Restrict `api.allow_paths` to `/api/ws`, `/api/streams`, `/api/frame.jpeg`, and set `app.modules` to the smallest list that works.
  Done when: from inside the Compose network, `/api/streams` lists both streams and `/api/frame.jpeg?src=cam1` returns a JPEG; a path outside the allow-list (try `/api/config`) is refused; `docker compose ps` shows no published ports; `ss -tln` on the host shows nothing on 1984, 8554 or 8555.
- [x] **1.2 Real cameras.** Needs 1.1. Not a blocker: every later step works on the test streams, so do this whenever the cameras are ready.
  USER: for each camera, create the Camera Account (§3), avoid password characters that need URL-encoding, give the camera a DHCP reservation, and keep at most one of Tapo Care and microSD recording switched on.
  Do: run `ffprobe -rtsp_transport tcp` against `stream1` and `stream2` on each camera and record codec, resolution, frame rate and audio codec in §3. Put `rtsp://…/stream1#media=video` in `config/go2rtc.yaml` and switch `app.modules` to the RTSP list (§3).
  Done when: `frame.jpeg` for each camera is a real picture; with no viewer attached, go2rtc holds no connection to the cameras (check its log or `/api/streams`).

### M2 — Backend (`backend/`)

Every step here ends with `cargo test` and `cargo clippy -- -D warnings` clean. Handler tests call the router in-process; they need no network.

- [x] **2.1 Skeleton and config.** Needs 0.2.
  Do: axum app, `config.rs` that loads and validates `app.toml` (path from an argument or `APP_CONFIG`), `GET /healthz`, `tracing` logs, graceful shutdown on SIGTERM. Refuse to start on an invalid config, with a message that names the field. A user without a password hash or without a TOTP secret is an invalid config.
  Done when: tests cover a good config and three bad ones (one being a user with no TOTP secret); `cargo run` serves `/healthz`.
- [x] **2.2 Password hashing.** Needs 2.1.
  Do: `password.rs` with two functions, hash and verify, using argon2id with the crate defaults. Verification runs on `spawn_blocking`. Verify against a dummy hash when the username is unknown so timing does not reveal valid names.
  Done when: tests cover the right password, a wrong one, and an unknown user.
- [x] **2.3 TOTP and the `add-user` command.** Needs 2.2.
  Do: `totp.rs` with generate-secret, build-enrolment-URL, and verify. Parameters: SHA-1, 6 digits, 30-second step, one step of skew either way (what every authenticator app supports). Verify also takes the user's last accepted time step and rejects that step or any earlier one, so a code cannot be replayed. `cli.rs` with `add-user`: prompt for a username and a no-echo password (reject fewer than 12 characters), generate a secret, then print the `[[users]]` block to paste into `app.toml`, the enrolment URL, and a QR code drawn in the terminal.
  Done when: tests pass the RFC 6238 SHA-1 test vectors, accept the adjacent steps, reject two steps away, and reject a replayed code. USER: scan the QR with an authenticator app and confirm that the app's code matches a code printed by a throwaway check.
- [x] **2.4 Sessions and auth routes.** Needs 2.3.
  Do: keep each user's last accepted TOTP step in memory and pass it to `totp::verify`, which returns the new one (a restart forgets it, so a code seen in the last 90 seconds could be used once more; accepted). `session.rs` with a 32-byte random token, an in-memory store keyed by the token's SHA-256, and absolute expiry from `session_ttl_hours`. Cookie `__Host-session` with `Secure; HttpOnly; SameSite=Strict; Path=/`. Routes `login`, `logout`, `session`. Login takes username, password and code in one request, checks both factors every time without stopping at the first failure, and answers every kind of failure with the same 401. A session extractor that returns 401. Reject any POST whose `Origin` header is missing or differs from `public_origin`. Send `Cache-Control: no-store` on `/api/*`.
  Done when: tests cover login → session → logout → 401; right password with wrong code → 401; right code with wrong password → 401; the two 401 bodies are identical; the exact cookie attributes; an expired session; a wrong `Origin`.
- [x] **2.5 Stream proxy.** Needs 2.4 and 1.1.
  Do: `stream.rs`: `GET /api/stream/{id}` upgrades only with a valid session, a matching `Origin`, and an `id` found in the configured cameras. The app builds the upstream URL `…/api/ws?src=<id>` itself. Upstream → client: forward frames unchanged. Client → upstream: forward only text frames whose JSON `type` is `mse`; drop everything else. Close both sides when either closes, and within a few seconds of the session's logout or expiry.
  Done when: tests with an in-process fake upstream cover no cookie → 401, unknown id → 404, wrong `Origin` → 403, frame pass-through, filtering of a `webrtc/offer` message, and close on logout. An ignored-by-default end-to-end test (`cargo test -- --ignored`, target from `E2E_*` variables) logs in, opens `cam1`, and receives the MP4 header message followed by binary frames from the real go2rtc.
- [x] **2.6 Static files and security headers.** Needs 2.1.
  Do: serve the UI directory; add `Content-Security-Policy` (`default-src 'self'`, `connect-src 'self'` plus the `wss://` form of `public_origin`, `media-src 'self' blob:`, `frame-ancestors 'none'`, no inline script), `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`.
  Done when: a test asserts the headers on `/` and on an API route; a placeholder `index.html` is served.

### M3 — Local HTTPS stack (private mode)

- [x] **3.1 Image and Compose service.** Needs M2.
  Do: a multi-stage `Dockerfile` (Elm build, Rust release build, slim runtime running as a non-root user); an `app` service in `compose.yaml` with `config/app.toml` mounted read-only, no `ports:`, and `depends_on: go2rtc`. A `compose.dev.yaml` that bind-mounts `frontend/dist` so UI edits need no image rebuild. `docker compose run --rm app add-user` must work, since that is how users are created on a deployed instance.
  Done when: `docker compose up -d --build` leaves both services healthy, `/healthz` answers from inside the network, and `add-user` runs in the container.
- [x] **3.2 Caddy in private mode.** Needs 3.1.
  Do: a `caddy` service, the only one with `ports:`, published as `${BIND_ADDR}:8443:8443` and loading `caddy/${MODE}.Caddyfile`. `caddy/private.Caddyfile` serves `https://{$PRIVATE_HOST}:8443` with `tls internal`, an HSTS header, and `reverse_proxy app:8080`. Persist Caddy's data volume. For this step set `PRIVATE_HOST` and `BIND_ADDR` to the LAN address.
  USER: if `ufw` is active, allow 8443/tcp.
  Done when: `curl -k https://$PRIVATE_HOST:8443/healthz` works from the host; a login and a camera stream work through Caddy (the end-to-end test from 2.5 runs the app in-process and cannot check this; use a throwaway user, or give that test a base URL to aim at); the app log shows the caller's real LAN address rather than a Docker bridge address (if not, run Caddy with host networking and note it in §3); Caddy's is the only new listening port on the host, and only on `BIND_ADDR`.

### M4 — Elm frontend (`frontend/`)

- [x] **4.1 Skeleton and login.** Needs 3.2.
  Do: `elm.json`, `Main.elm` as `Browser.element`, started from `static/main.js` (no inline script). Model states: `Checking`, `LoggedOut` (form, error text), `LoggedIn` (username, cameras, selected). On load call `/api/session`. The login form has username, password and a 6-digit code field (`inputmode="numeric"`, `autocomplete="one-time-code"`), posts JSON, and shows distinct messages for 401 and 429. A build script runs `elm make --optimize` into `frontend/dist` and copies `static/`.
  Done when: the build has no errors; in a browser at the private URL, a wrong password or wrong code shows the same error, correct details show a placeholder viewer, and a reload stays logged in.
- [x] **4.2 Player and camera switcher.** Needs 4.1.
  Do: vendor `video-rtc.js` from go2rtc tag `v1.11.0` unmodified, with a comment naming the tag. `ts/cam-player.ts` (TypeScript, like all browser script from this step on; `static/main.js` from 4.1 becomes `ts/main.ts`) defines `<cam-player>` extending `VideoRTC` with `mode = 'mse'` and `media = 'video'`. Elm renders it keyed by camera id with `src` set to `/api/stream/<id>`, one button per camera, and a logout button.
  Done when: in a browser both test streams play, switching swaps the picture within a couple of seconds, and after logout the stream stops and the socket is closed (check the app log).
- [x] **4.3 States and layout.** Needs 4.2.
  Do: have `<cam-player>` emit a `status` event (connecting, playing, lost) and show it in Elm; when `/api/session` returns 401, go back to the login screen; make the layout usable on a phone, with the video filling the width. Keep the CSS in one small file with no framework.
  Done when: stopping the go2rtc container shows "lost" and the picture recovers on restart; the page works on the user's phone over LAN (USER check); the CSP reports no violations in the browser console.

### M5 — Remote access

Public exposure is 5.1, 5.2, then 5.3. A VPN-only instance can skip 5.1 and 5.2 and does 5.4, then the 5.3 checks that still apply. Both can be set up; `MODE` in `.env` picks which one runs.

- [x] **5.1 Login throttle.** Needs 2.4 and 3.2. Moved here from M2 on the user's decision (2026-12-30): it is not needed to get a working viewer on the LAN. It must be done before 5.2, because until it exists nothing limits how often a password or a code can be guessed.
  Do: `throttle.rs` counting failed logins in two ways: 5 per client address in 15 minutes, and 5 per username in 15 minutes. Either limit gives 429 with `Retry-After`. Take the address from the `X-Forwarded-For` entry that Caddy sets. Keep counts in memory and prune old entries. Put a comment on the per-username limit explaining the trade: it caps guessing of the 6-digit code even from many addresses, at the cost that someone who knows a username can block new logins for that user (open sessions keep working).
  Done when: tests show the 6th failure from one address gets 429, the 6th failure for one username from six different addresses gets 429, one address's count does not affect another's, and the window expires.
- [x] **5.2 Public certificate.** Needs M4, 1.2 and 5.1.
  USER: forward WAN TCP 443 to <server LAN address>:8443 on the router (or pick the alternative in §8).
  Do: `caddy/public.Caddyfile` serving `{$PUBLIC_HOST}` with `disable_http_challenge` and `https_port 8443`, so the published port stays `8443:8443` in both modes (changed in this step from publishing `8443:443`; see §3); set `public_origin` to match.
  USER: put `PUBLIC_HOST` in `.env`. Use the Let's Encrypt **staging** CA first; switch to production once staging issues a certificate.
  Done when: `curl https://$PUBLIC_HOST/healthz` succeeds with a trusted certificate and no `-k`.
- [x] **5.3 Outside check and runbook.** Needs 5.2 or 5.4.
  Do, from outside the LAN (phone on mobile data): confirm that login with a code works and both cameras play; a correct password with a wrong code is refused; `/api/session` and `/api/stream/cam1` without a cookie give 401; ports 1984, 8554 and 8555 on the public host are closed; six bad logins give 429. Write the runbook in `README.md`: first-time setup, adding a user and scanning their QR code, replacing a lost phone (re-run `add-user`), rotating a password, switching between public and private mode, updating pinned versions (go2rtc image and vendored `video-rtc.js` move together), reading logs.
  Done when: every check above is recorded as passed, and a new reader could deploy from the README alone.
- [ ] **5.4 VPN-only mode.** Needs M4. Does not need 5.1 or 5.2.
  Do: write a "Using it over a VPN" section in `README.md`. App side: `MODE=private`, with `PRIVATE_HOST` and `BIND_ADDR` set to the server's VPN address, so Caddy listens on the VPN interface only and the router forwards nothing. Certificate: how to install Caddy's root certificate on a phone and a laptop so the browser trusts the site, and what happens without it. ZeroTier checklist, written from the current ZeroTier docs and tried on the user's devices: join the network, authorise each member, confirm a direct or relayed path, the firewall port it needs, and the usual reasons a peer stays unreachable. Keep the section VPN-neutral where it can be; the app only needs an address to bind to.
  USER: join a phone to the VPN and try it on mobile data.
  State on 2026-12-31: the README section "Using it over a VPN" is written from the docs (§3). Still to do, in order: the user checks that the ZeroTier network survived the incident in §3 and that the phone is a member; switch the live site to private mode on the ZeroTier address (this takes the public address offline until it is switched back); the checks below; the user installs the root certificate on a phone and a computer and says where the README's steps were wrong; correct the README; decide which mode runs day to day (§8).
  Done when: from a device on the VPN and off the home Wi-Fi, login and both cameras work at the VPN address; with the VPN switched off the address is unreachable; `ss -tln` shows Caddy listening only on the VPN address.

### M6 — Redesign

Not part of the MVP (§6). The user chose this design on 2026-12-31 from mock-ups: a friendly home-app look, with a bottom bar on phones. The design is written out below so that a step needs nothing but this file. Every step also updates §4 (files and routes) and §3 (facts it confirmed or corrected), and no step may touch a security invariant: the login keeps its three fields in one form, and nothing new is reachable without a session.

**The design**

- Look. Rounded cards on a soft background, in a light and a dark theme. Font: Figtree (weights 400 to 700), served from this site; see §8.3. Card corners 20px, buttons and fields 12 to 14px, round-ended theme button, thumbnails 10px. Every button and field is at least 44px tall. Colours, light then dark: page `#F3F5F7` / `#12161B`; card `#FFFFFF` / `#1C222A`; text `#17202A` / `#EEF1F4`; quiet text `#525D6A` / `#A3ADB8`; lines `#DCE1E7` / `#2E3742` (around form fields `#C9D0D8` / `#3A4552`); the chosen item in a switch `#E4E8EC` / `#303A46`; accent `#0B6E69` / `#5EC9C1` with text on it `#FFFFFF` / `#06201E`; error text `#B3261E` / `#FFB4AB`. Labels laid over the picture are white on `rgba(0,0,0,0.65)` in both themes, with a `#4ADE80` dot beside the word "Live".
- Theme button. Shows the theme that is on: a sun and "Light", or a moon and "Dark". Pressing it switches. The first visit follows the device's setting; after that the choice is remembered on that device.
- Login. The theme button top right. Below it a camera icon on an accent square, the heading "Private Webcam" and "Log in to see the cameras." Then one card with the error line (when there is one), Username, Password, "Code from your authenticator app" with the hint "Six digits. It changes every 30 seconds.", and an accent "Log in" button.
- Viewer, shared. Heading "Cameras" with the number of cameras under it, and "Logged in as <name>". Four controls: "One camera", "All cameras", the theme button, "Log out". On a narrow screen they are a bar fixed to the bottom, four equal buttons with an icon above the label, the chosen view highlighted. On a wide screen they sit in the header instead: the two views as a two-part switch, then the theme button, the name and "Log out". There is no bottom bar on a wide screen.
- One camera. A card with the live picture (16:9), a status label top left ("Connecting…", "Live", "Connection lost. Trying again…"), a full-screen button bottom right, and under the picture the camera's name and "Watching live". Then "Other cameras" with the line "Showing the last image. Tap one to watch it live.": one card per other camera with a dimmed still picture, the name and "Last image N min ago". Choosing one makes it the live camera. On a narrow screen the list is under the live card, each card a row with a small picture; on a wide screen it is a column on the right, each card with the picture above the name.
- All cameras. Every camera live, each in a card with its status label, a full-screen button, its name and "Watch alone" (which goes to One camera with it chosen). One column on a narrow screen, two on a wide one.
- Full screen. The picture alone on black with the camera's name, its status, and a button to leave. On a phone it turns sideways when the browser allows it.

Out of scope, still in §7: lower-quality video for the tiles of "All cameras" (every tile plays the same stream as today, so two cameras use about twice the upload), sound, recording.

- [ ] **6.1 Themes, font, icons, and the login screen.** Needs M4.
  USER: decide §8.3 (the font) before this step starts.
  Do: rewrite `static/style.css` around CSS custom properties for the colours above, one set per theme, chosen by a `data-theme` attribute on `<html>`. Add the Figtree font file to `static/` with its licence, loaded by `@font-face` (no request to another site; the CSP stays as it is). `Theme.elm`: the two themes, the button, and what the button says. The initial theme reaches Elm as a flag that `ts/main.ts` works out (the remembered choice, else the device's `prefers-color-scheme`); a port tells `main.ts` when it changes, and `main.ts` sets the attribute and remembers the choice in `localStorage` (it holds the word `light` or `dark`, nothing else). `Icon.elm`: the icons as inline SVG, which needs the `elm/svg` package (the one new dependency of this step; plain `Html.node "svg"` does not draw). Restyle `Login.elm` and the "Loading…" state to the design. The form's fields, messages and behaviour do not change.
  Done when: the build has no errors; in a browser the login screen matches the design in both themes; the choice survives a reload, and with no remembered choice the page follows the device's setting; a wrong login and a throttled one still show their messages; logging in still works; the browser console reports no CSP violation and the network tab shows no request to another site.
- [ ] **6.2 Viewer layout and the one-camera view.** Needs 6.1.
  Do: the shared viewer parts and "One camera" from the design, with the controls as one element that CSS lays out as a bottom bar under about 40rem and as part of the header above it. The status label takes over from today's status line and keeps its three states and `role="status"`. The "Other cameras" cards show the name on a plain tinted box for now (stills come in 6.5). "All cameras" and the full-screen button are not shown until their steps. If `Viewer.elm` passes about 300 lines, split the view from the state.
  Done when: on the user's phone and computer the screen matches the design in both themes; choosing another camera swaps the live picture; stopping go2rtc shows the lost label and the picture recovers; logout works and a failed logout still shows its message; a config with one camera shows no "Other cameras" section.
- [ ] **6.3 All-cameras view.** Needs 6.2.
  Do: the view switch and "All cameras". One `<cam-player>` per camera, keyed by camera id, each with its own status (the viewer now keeps a status per camera, not one). "Watch alone" goes to "One camera". Leaving "All cameras" removes the other players, which is what closes their streams.
  Done when: both cameras play at once on the phone and the computer; after going back to "One camera" the app log shows the other stream closed within a few seconds; after logout every stream is closed; a lost connection on one camera shows on that card only.
- [ ] **6.4 Snapshot route.** Needs 2.5. Independent of 6.1 to 6.3.
  USER: decide §8.4 (where stills come from) before this step starts; the other answer removes this step and changes 6.5.
  Do: `GET /api/snapshot/{id}` in a new `snapshot.rs`: needs a session, 404 for an id not in the config, and builds the upstream address itself as `http://<go2rtc host>/api/frame.jpeg?src=<id>` from the configured id (invariant 2), never from anything else in the request. It answers `image/jpeg` with go2rtc's bytes, 502 when go2rtc cannot be reached, takes longer than a few seconds, or sends an empty body (§3: `frame.jpeg` answers 200 with nothing when the camera cannot be opened), and refuses a body over a fixed size. `no-store` already applies under `/api/`. For the request, use an HTTP client that is already in `Cargo.lock` through axum (hyper-util) if its features allow; if a new crate would be needed, stop and ask. Extend the stand-in go2rtc in `tests/common/` to serve a frame.
  Done when: tests cover no cookie → 401, unknown id → 404, the picture passed through with its content type, an empty upstream body → 502, an unreachable upstream → 502; an ignored-by-default end-to-end test gets a real JPEG (it starts with the bytes `FF D8`) from the real go2rtc; `cargo test`, `clippy` and `fmt` are clean; the README's route list and §4's table have the new route.
- [ ] **6.5 Still pictures for the other cameras.** Needs 6.2 and 6.4.
  Do: in "One camera", each other camera's card shows a still from `/api/snapshot/<id>`, dimmed, with "Last image N min ago" (elm/time becomes a direct dependency; "just now" under a minute). A still is fetched when the viewer opens and when a camera stops being the live one, not on a timer: the point of the still is that the camera is not being streamed. While it loads, or if it fails, the card keeps the tinted box from 6.2 and says "No image yet". A 401 from the route is handled like any other 401: back to the login screen.
  Done when: opening the viewer shows a still of the other camera within a few seconds; switching cameras refreshes the still of the one just left; the age counts up; a few seconds after a switch, with the viewer in "One camera", go2rtc holds a connection to the live camera only (check `/api/streams`); after logout a request for a snapshot gets 401.
- [ ] **6.6 Full screen.** Needs 6.3.
  Do: the full-screen button on each live picture. The click is handled in TypeScript, inside the click itself, because browsers only allow full screen from a user's action and an Elm command may arrive too late; check this against the browsers' documentation before choosing where the handler lives. The element made full screen is the picture's container, so the name, status and leave button over it stay visible; CSS (`:fullscreen`) shows the leave button. On a phone, ask for landscape with `screen.orientation.lock` and carry on if the browser refuses. Where the browser cannot make an element full screen (iPhone), hide the button.
  Done when: on the user's phone and computer, full screen opens from both views, shows the name and status, and closes with the button, with Escape, and with the phone's back gesture; the stream keeps playing through the change; the console reports no CSP violation.
- [ ] **6.7 Deploy and check.** Needs 6.1 to 6.6.
  Do: rebuild the image and restart the stack. Bring `README.md` up to date where it describes the viewer.
  USER: from the phone on mobile data and from the computer, go through login, both views, switching, stills, full screen, both themes and logout.
  Done when: every check is recorded as passed in §3, and the checks of step 5.3 that touch the new route pass from outside (`/api/snapshot/cam1` without a cookie gives 401).

## 6. Definition of MVP done

A user with a password and an authenticator app can log in from a phone outside the house, watch either camera, and switch between them. A visitor without both factors can reach the login page and nothing else. The instance runs either publicly or VPN-only from documented instructions. No secret is in git, and the user has been able to read and follow every step's diff.

## 7. Future milestones

Roughly in order of value. Each is independent of the others unless noted.

1. **Quality switch.** Add `stream2` per camera as a low-bandwidth option; default to it on small screens. Home upload speed is the likely bottleneck for 2K video.
2. **Audio toggle.** Remove `#media=video`, request audio in the player, start muted. Check Safari, which lacks Opus in MSE.
3. **Both cameras at once.** The view itself is now M6 (step 6.3). Left here: using `stream2` for its tiles, which needs item 1.
4. **Login visibility and passkeys.** A log line and optional notification for each new login and each lockout; a "remember this device" option; passkeys (WebAuthn) as a phishing-resistant alternative to typed codes.
5. **Wider device support.** A proxied HLS or MJPEG fallback for browsers without MSE; snapshot poster frames from `frame.jpeg` while connecting (M6 adds the snapshot route in step 6.4, for the cameras that are not live).
6. **Permissions.** Persistent sessions and per-user camera access.
7. **Recording.** Motion clips or continuous recording to disk with retention. This is a large step; consider adopting Frigate instead of building it.
8. **Operations.** CI that runs `cargo test`, `clippy` and `elm make`; a routine for bumping pinned versions; putting the cameras on a network segment with no internet access.

Decided against unless needs change: WebRTC (extra exposed UDP port for about half a second less latency), password-derived stream encryption (§2), and SMS or email codes (they need an outside service).

## 8. Open decisions for the user

1. **WAN port (public mode).** Let's Encrypt can only validate on WAN port 443 or 80. Recommended: forward WAN 443 → server 8443, giving the URL `https://<PUBLIC_HOST>/`. Alternative if 443 is not available: forward WAN 80 → Caddy's HTTP port for validation only, and serve the site on any other WAN port. A self-signed certificate on an arbitrary port is possible but trains you to click through browser warnings, so it is not recommended.
2. **Public, VPN-only, or both.** The plan builds both modes. Which one this instance runs day to day can wait until 5.4 shows whether the VPN is reliable on your devices.
3. **Font (M6).** The design uses Figtree. Recommended: ship the font file with the app, so every device shows the same letters and no request leaves this site. Alternative: keep the device's own font, which adds nothing to the repository and looks a little different on each device. Decide before step 6.1.
4. **Where the still pictures come from (M6).** Planned: the server fetches one from go2rtc when asked (step 6.4), so a still is there as soon as the viewer opens. Alternative: the browser keeps the last frame it showed. That needs no backend change, but a camera has no picture until it has been watched, and none again after a reload. Decide before step 6.4.
