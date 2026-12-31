# Private Webcam

Watch your home cameras from outside the house, through one HTTPS page that needs a password and an authenticator-app code. Built for a household: a handful of users, two cameras, one small server.

[PLAN.md](PLAN.md) holds the design, the reasons behind it, and every fact that was checked while building it.

## How it fits together

```
browser ──TLS──▶ Caddy ──▶ app (Rust) ──▶ go2rtc ──RTSP──▶ cameras
```

- **go2rtc** reads the cameras and repackages the video for browsers.
- **app** handles login, two-factor codes and sessions, serves the Elm UI, and passes video only to logged-in users.
- **Caddy** provides HTTPS and is the only part reachable from outside.

It runs in one of two modes:

| Mode | Address | Certificate | Reachable from |
|---|---|---|---|
| `public` | A hostname that points at your router, such as a DDNS name | Let's Encrypt, trusted by every browser | The internet |
| `private` | The server's LAN or VPN address, port 8443 | Caddy's own, which each device must be told to trust | That network only |

Login with a password and a code is required in both.

## What you need

- A Linux server on the same network as the cameras, with Docker and the Docker Compose plugin. The first build compiles the app and takes several minutes.
- Cameras that offer an RTSP stream in H.264. For Tapo cameras, create a **Camera Account** in the Tapo app (camera → Device Settings → Advanced Settings → Camera Account), give each camera a fixed address in your router, and keep at most one of Tapo Care and microSD recording switched on: with both on, the camera turns RTSP off.
- An authenticator app on each user's phone. Any app that scans a QR code and shows six-digit codes works.
- For public mode: a hostname that resolves to your router's public address, and the router's TCP port 443 forwarded to port 8443 of the server. No other port is forwarded.

## First-time setup

Run every command from the repository folder.

### 1. Copy the three settings files

The real files hold secrets and host-specific values, and git ignores them. Never commit them.

```bash
cp .env.example .env
```

```bash
cp config/app.example.toml config/app.toml
```

```bash
cp config/go2rtc.example.yaml config/go2rtc.yaml
```

| File | Holds |
|---|---|
| `.env` | The mode and the host addresses |
| `config/app.toml` | Users (password hash, two-factor secret) and camera names |
| `config/go2rtc.yaml` | Camera stream URLs with the camera password |

The app runs as user id 1000 inside its container. If that is your id too (`id -u`), you can close `config/app.toml` to everyone else with `chmod 600 config/app.toml`.

### 2. Choose the mode in `.env`

Private mode, on the LAN:

```
MODE=private
BIND_ADDR=192.168.0.10
PRIVATE_HOST=192.168.0.10
```

Public mode:

```
MODE=public
BIND_ADDR=192.168.0.10
PUBLIC_HOST=cameras.example.net
ACME_CA=https://acme-staging-v02.api.letsencrypt.org/directory
```

`BIND_ADDR` is the server's own address in both modes. The `ACME_CA` line asks Let's Encrypt's staging service for a test certificate; step 7 removes it. Start with it, because a mistake made against the real service can lock your hostname out for a week.

### 3. Connect the cameras

In `config/go2rtc.yaml`, put each camera's address and its Camera Account name and password into the `streams` lines. Avoid characters in the password that need escaping in a URL. Then start go2rtc alone and ask it for a snapshot of each camera:

```bash
docker compose up -d go2rtc
```

```bash
docker compose exec go2rtc curl -s -o /dev/null -w '%{size_download} bytes\n' 'http://localhost:1984/api/frame.jpeg?src=cam1'
```

A real picture is tens of thousands of bytes. `0 bytes` means go2rtc could not open the camera: read `docker compose logs go2rtc`, and check the address, the account, and that RTSP is still switched on.

To try the rest without cameras, use the test streams described at the bottom of the example file.

### 4. Fill in `config/app.toml`

- `public_origin` is exactly what users type into the browser. Private mode: `"https://192.168.0.10:8443"`. Public mode: `"https://cameras.example.net"`, with no port.
- Each `[[cameras]]` block has an `id` that matches a stream name in `config/go2rtc.yaml`, and a `label` that the page shows.
- Leave the example `[[users]]` block for the next step.

### 5. Create the first user

```bash
docker compose build
```

```bash
docker compose run --rm app add-user
```

The command asks for a username and a password of at least 12 characters, and writes no file. It prints:

1. A `[[users]]` block. Paste it into `config/app.toml` in place of the example block.
2. A QR code. The new user scans it with their authenticator app. If it cannot be scanned, the address printed under it can be typed in instead.

Everything it prints is secret. Clear the terminal afterwards.

The app refuses to start while any user lacks a password hash or a two-factor secret. There is no way to switch the second factor off.

### 6. Start it

```bash
docker compose up -d
```

```bash
docker compose ps
```

`app` and `go2rtc` should show `healthy`. Only `caddy` may show a published port, written with an arrow: `192.168.0.10:8443->8443/tcp`. If the server runs a firewall such as `ufw`, allow TCP port 8443 in it.

**Private mode:** open `https://192.168.0.10:8443`. The browser warns about the certificate, because it comes from Caddy's own certificate authority, until the device is told to trust that authority. [Trusting the certificate](#trusting-the-certificate) says how.

**Public mode:** watch Caddy fetch the test certificate.

```bash
docker compose logs caddy | grep -E 'certificate obtained|"level":"error"'
```

`certificate obtained successfully` should appear within a minute. If it does not, the hostname does not resolve to your router, or port 443 is not forwarded to port 8443 of `BIND_ADDR`.

### 7. Public mode: switch to the real certificate

Once the test certificate has arrived, delete the `ACME_CA` line from `.env` and recreate Caddy:

```bash
docker compose up -d
```

Run the log command from step 6 again. An error followed by `will retry` is no reason to act: Caddy tries again by itself after a minute. Do not restart it to hurry things, because every attempt counts towards Let's Encrypt's weekly limit. Then check from any computer:

```bash
curl https://cameras.example.net/healthz
```

It answers `ok`, with no certificate warning. Open the same address without `/healthz` in a browser and log in. Caddy renews the certificate by itself.

Every publicly trusted certificate is listed in public logs, hostname included. Expect strangers' scanners to find the login page; the two factors and the login limit are what keep them out.

In public mode the LAN address stops working as a way in. Use the public name at home too.

## Users

Every change to `config/app.toml` takes effect when the app restarts:

```bash
docker compose restart app
```

A restart logs everyone out, because sessions are kept in memory.

| Task | What to do |
|---|---|
| Add a user | Run `docker compose run --rm app add-user`, paste the block as a new `[[users]]` block, restart the app, and have them scan the QR code. |
| Replace a lost or new phone | Run `add-user` again with the same username, and replace that user's whole block with the new one. The old phone's codes stop working, and the restart ends any session that was open on it. |
| Change a password | Run `add-user` again with the same username, and replace only the `password_hash` line. Keep the old `totp_secret` line, so the authenticator app keeps working, and ignore the QR code. |
| Remove a user | Delete their block. |

A login stays valid for `session_ttl_hours` (one week unless changed), then the user logs in again.

After 5 failed logins in 15 minutes from one address, or for one username, further attempts are refused for up to 15 minutes, right password or not. Someone who knows a username can therefore block new logins for it by failing on purpose; sessions that are already open keep working. Restarting the app clears the counts.

A code that is refused although the password is right usually means a wrong clock. The codes depend on the time, so both the phone and the server must have it right.

## Switching between public and private mode

1. Set `MODE` in `.env`, and make sure that mode's host line is filled in.
2. Set `public_origin` in `config/app.toml` to the new address (see step 4 of the setup).
3. Recreate the two containers that read those files:

```bash
docker compose up -d --force-recreate app caddy
```

Run `docker compose` from a shell that has not loaded `.env` with `source` or `.`: Compose prefers a variable from the shell over the same one in the file, and would start the old mode.

Certificates for both modes are kept in the `caddy-data` volume, so switching back does not ask Let's Encrypt for a new one.

## Using it over a VPN

In private mode on a VPN address, nothing of this is reachable from the internet. The router forwards no port, and only devices that have joined your VPN can so much as load the login page. The password and the code are still required.

The app does not care which VPN it is. It needs one thing: an address of the server that only VPN members can reach.

### Settings

1. Find the server's VPN address. With ZeroTier the interface name starts with `zt`:

```bash
ip -4 -brief addr show | grep '^zt'
```

2. In `.env`, set `MODE=private`, and set both `BIND_ADDR` and `PRIVATE_HOST` to that address.
3. In `config/app.toml`, set `public_origin` to `"https://VPN_ADDRESS:8443"`.
4. Recreate the two containers, as in [Switching between public and private mode](#switching-between-public-and-private-mode).
5. If the router forwarded port 443 for public mode, remove that rule.

Then check that Caddy listens on the VPN address and nowhere else:

```bash
ss -tln | grep ':8443'
```

It must print one line, with the VPN address in front of `:8443`. If the server runs a firewall, allow TCP port 8443 on the VPN interface.

### Trusting the certificate

In private mode the certificate comes from a certificate authority that Caddy made for itself on first start. No device knows it, so every device that uses the site has to be given its root certificate once. Copy it out of the container:

```bash
docker compose cp caddy:/data/caddy/pki/authorities/local/root.crt ~/caddy-root.crt
```

The file is not secret, and can be sent to a device by any means: AirDrop, email, a USB cable. On the device it shows up under the name `Caddy Local Authority`. Never copy `root.key`, which lies next to it: whoever holds that key can make certificates these devices will trust.

| Device | Steps |
|---|---|
| iPhone, iPad | Open the file. The phone says "Profile Downloaded". In Settings, tap **Profile Downloaded**, then **Install**. Then, as a separate step, go to Settings → General → About → Certificate Trust Settings and switch the certificate on under "Enable full trust for root certificates". Without that second step Safari still refuses it. |
| Android | Settings → Security & privacy → More security settings → Encryption & credentials → Install a certificate → **CA certificate**, then pick the file. The names of these menus differ between makers and versions. Chrome uses the certificate; Firefox has its own setting for it. |
| Mac | Open Keychain Access, select the **login** keychain, and drag the file onto it. Double-click the new entry, open **Trust**, and choose **Always Trust**. Safari and Chrome use it. |
| Windows | Open the file, choose **Install Certificate…**, then "Place all certificates in the following store", and select **Trusted Root Certification Authorities**. Edge and Chrome use it. |
| Linux, Chrome or Chromium | `certutil -d sql:$HOME/.local/share/pki/nssdb -A -t "C,," -n "Caddy Local Authority" -i ~/caddy-root.crt` (the tool is in the package `libnss3-tools`; older installs keep the database in `$HOME/.pki/nssdb`). |
| Firefox on a computer | Settings → Privacy & Security → Certificates → View Certificates → Authorities → Import, and tick "Trust this CA to identify websites". Firefox keeps its own list and ignores the system's. |

The root certificate is valid for ten years and stays the same as long as the `caddy-data` volume is kept. The certificate of the site itself is replaced every few hours, which devices that trust the root never notice.

**Without it,** the browser shows a certificate warning. Clicking past the warning is a poor substitute. The exception a browser makes covers one certificate, and Caddy replaces the site's certificate several times a day, so the warning keeps coming back. The warning that appears when someone is truly intercepting the connection looks the same, and a habit of clicking past it removes the protection that HTTPS gives the password and the video.

### ZeroTier checklist

Written from ZeroTier's documentation as of December 2026. Other VPNs need the same things under other names: every device joined, every device allowed in, and a path between them.

1. **Create a network** at `central.zerotier.com` with **New Network**. Keep it private: a public network lets in anyone who knows its ID.
2. **Join the server.** Install ZeroTier on it, then:

```bash
sudo zerotier-cli join NETWORK_ID
```

3. **Join the phone.** Install the ZeroTier One app, add the same network ID, and switch the network on. The app sets itself up as the phone's VPN.
4. **Authorise each device.** A private network admits nobody by itself. In the console, open the network's **Member Devices**, find the device marked "Not Authorized", and choose **Authorize** from its menu. In the older console at `my.zerotier.com`, tick the device's **Auth** checkbox.
5. **Check the server's membership.**

```bash
sudo zerotier-cli listnetworks
```

   The status must be `OK`, and the last column is the server's VPN address. `ACCESS_DENIED` means the device is not authorised yet, `NOT_FOUND` means the network ID is wrong, and `REQUESTING_CONFIGURATION` should pass within a minute.

6. **Check the path to the phone**, with the phone connected:

```bash
sudo zerotier-cli peers
```

   The phone's line should say `DIRECT`. `RELAY` means the two could not reach each other and the traffic goes through ZeroTier's servers; it works, but video may be slow or stutter.

7. **Firewall.** ZeroTier talks over UDP port 9993. Allow it in the server's own firewall, and do not block outgoing UDP. Nothing is forwarded in the router. A router with UPnP or NAT-PMP switched on makes a direct path more likely.

### When a device cannot reach the page

- The VPN is switched off on the phone, or the phone has just changed between Wi-Fi and mobile data. ZeroTier can take about a minute to find its way again.
- The device is not authorised in the console, or it joined another network ID.
- The server's firewall allows UDP 9993 but not TCP 8443 on the VPN interface. A VPN interface is subject to the firewall like any other.
- The path is `RELAY` because a network on the way blocks UDP or rewrites addresses in a way ZeroTier cannot get through. Try another network on the phone's side to tell which end it is.
- The VPN's address range overlaps the range of the Wi-Fi the phone is on. Give the VPN a range that no network you use has.
- The page loads but the login is refused with no message about the password: `public_origin` in `config/app.toml` is not exactly the address in the browser, port included.
- After a restart of the server, Caddy is not running. Docker will not start a container whose address does not exist yet, and does not try again later, so Caddy stays down if Docker started before the VPN had its address. Run `docker compose up -d` once the VPN is up.

A lost phone needs two things: take it out of the VPN in the console (**Deauthorize**), and replace its owner's block as described under [Users](#users).

## Logs

```bash
docker compose logs -f app
```

| Line | Meaning |
|---|---|
| `started` | The app is up, with the number of users and cameras it read. |
| `refusing to start, config file …` | A setting is wrong. The message names it. |
| `login` / `logout`, with `user=` | Someone logged in or out. |
| `login refused` | A wrong password, a wrong code, or an unknown name. The log does not say which, and does not record the name. |
| `login refused unexamined: too many failed logins` | The limit described under Users was reached. Many of these mean someone is guessing. |
| `stream opened` / `stream closed`, with `user=` and `camera=` | Someone started or stopped watching. |
| `cannot reach go2rtc` | The app could not connect to go2rtc. Check `docker compose ps`. |

The app never logs a password, a code, a secret, a session cookie, a camera URL, or a caller's address.

`docker compose logs caddy` shows certificate requests and renewals. `docker compose logs go2rtc` shows trouble with a camera connection.

## Updating

After pulling a new version of this repository, rebuild and restart:

```bash
docker compose up -d --build
```

The versions of everything it is built from are pinned, and move only when you change them:

| What | Where it is pinned | When you change it |
|---|---|---|
| go2rtc | The image tag in `compose.yaml`, and the vendored player `frontend/static/video-rtc.js` | These two move together; see below. |
| Caddy | The image tag in `compose.yaml` | Check both Caddyfiles with the new image first; see below. |
| Rust crates | `backend/Cargo.toml` and `backend/Cargo.lock` | Run `cargo test` and `cargo clippy --all-targets -- -D warnings` in `backend/`. |
| Rust, Node, Elm, Debian | The image tags and the Elm checksum in `Dockerfile` | Rebuild; the build stops if something no longer fits. |
| TypeScript | `frontend/package.json` and `frontend/package-lock.json` | Rebuild. |

**go2rtc and its player.** The player file is go2rtc's own and must come from the same version as the image. Take it out of the new image, replace the old file without editing it, and rebuild:

```bash
docker run -d --rm --name go2rtc-player --network none --entrypoint go2rtc alexxit/go2rtc:NEW_TAG
```

```bash
docker exec go2rtc-player curl -s -o /tmp/video-rtc.js http://localhost:1984/video-rtc.js
```

```bash
docker cp go2rtc-player:/tmp/video-rtc.js frontend/static/video-rtc.js
```

```bash
docker stop go2rtc-player
```

Then set the same tag in `compose.yaml` and run `docker compose up -d --build`. The build checks `frontend/ts/cam-player.ts` against the new file and stops if a field or method that the page uses is gone or has changed type. Watch both cameras afterwards.

**Caddy.** Check a Caddyfile with the new image before using it. This touches neither the running site nor the network:

```bash
docker run --rm --network none -e PUBLIC_HOST=cameras.example.net -e ACME_CA=https://acme-v02.api.letsencrypt.org/directory -v "$PWD/caddy:/etc/caddy:ro" caddy:NEW_TAG caddy validate --config /etc/caddy/public.Caddyfile --adapter caddyfile
```

For private mode, pass `-e PRIVATE_HOST=192.168.0.10` and name `private.Caddyfile`. It should end with `Valid configuration`.

## Keeping it closed

Only Caddy may be reachable from outside the server. After any change to `compose.yaml` or the router, check:

```bash
docker compose ps
```

No line except `caddy` may contain `->`.

```bash
ss -tln | grep -E ':(1984|8554|8555)\b'
```

This must print nothing. Those are go2rtc's ports, and go2rtc has no login: anyone who reaches it can watch the cameras and run commands on the server.

From outside your network, with no login, `https://cameras.example.net/api/session` must answer 401, and nothing must answer on ports 1984, 8554 and 8555 of the hostname.

## What to back up

- The three settings files from step 1. Without `config/app.toml`, every user has to be enrolled again.
- The `caddy-data` volume. Without it, public mode asks for a new certificate, and private mode makes a new certificate authority that every device has to trust again.
