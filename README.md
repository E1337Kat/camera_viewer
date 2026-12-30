# Private Webcam

Watch your home cameras from outside the house, through one HTTPS page that needs a password and an authenticator-app code. Built for a household: a handful of users, two cameras, one small server.

**Status:** early development. Nothing is runnable yet. See [PLAN.md](PLAN.md) for the design and the step-by-step build plan.

## How it fits together

```
browser ──TLS──▶ Caddy ──▶ app (Rust) ──▶ go2rtc ──RTSP──▶ cameras
```

- **go2rtc** reads the cameras and repackages the video for browsers.
- **app** handles login, two-factor codes and sessions, serves the Elm UI, and passes video only to logged-in users.
- **Caddy** provides HTTPS and is the only part reachable from outside.

It runs either on a public hostname or only on a LAN or VPN address.

## Configuration and secrets

Real settings live in three files that git ignores. Copy each example and fill it in:

| Copy this | To this | Holds |
|---|---|---|
| `.env.example` | `.env` | Access mode and host addresses |
| `config/app.example.toml` | `config/app.toml` | Users (password hash, 2FA secret) and camera names |
| `config/go2rtc.example.yaml` | `config/go2rtc.yaml` | Camera stream URLs with the camera password |

Never commit the real files.

## Setup, usage and upkeep

To be written as the build reaches each part (plan steps 5.3 and 5.4).
