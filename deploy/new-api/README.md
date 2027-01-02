# New API isolated deployment

This compose file runs New API beside the Quick Ask Relay without changing the
existing public website or Relay routes. The default bind address is loopback
on port `13000`, and all New API data is stored in the local `data` directory.

```bash
cp .env.example .env
openssl rand -hex 32 # put the result in SESSION_SECRET
docker compose up -d
curl http://127.0.0.1:13000/api/status
```

For a host that cannot reach Docker Hub directly, set `NEW_API_IMAGE` to an
approved mirror before starting the stack. Do not expose port `3000` or `13000`
to the public network until authentication, HTTPS, proxy trust, and the
administrative account have been configured.

## Shared website sessions

The production Caddyfile serves the main page from `/var/www/quickask/index.html`.
Install `quickask-session.html` and `quickask-session.js` in
`/var/www/quickask-session/` on the same host. Keep the example Caddyfile's
existing Relay routes only where those services are available. Set
`SESSION_COOKIE_SECURE=true` and
`SESSION_COOKIE_TRUSTED_URL=https://api.quickask.app` in the container environment.

The hidden frame runs on the console origin. It uses the console's host-only
refresh cookie and returns only the display identity to the main site. Both
ends check the exact origin and window. The frame uses the New API v1 session
endpoints, refresh lock and BroadcastChannel event format. Check these when
upgrading New API. Legacy main-site local storage sessions require a fresh
login if the browser has no console session.

To test an existing dedicated account, install Python Playwright and its
Chromium browser, supply `QA_USERNAME` and `QA_PASSWORD` from the environment,
and run `python3 tests/website_session.py` from the repository root. Set
`QA_DISPLAY_EMAIL` for a verified email and `QA_BROWSER=firefox` for Firefox.
This test signs in and out on the live sites using an isolated browser context.

The New API proxy replaces forwarded IP headers with one address. It accepts
`CF-Connecting-IP` only from a Cloudflare edge peer and uses the socket peer
for direct requests. Keep the Caddyfile ranges aligned with
[Cloudflare's published ranges](https://www.cloudflare.com/ips/). After a
change, compare the New API log address for a status request with the client
address from the same connection's `/cdn-cgi/trace`. Do not log credentials.

## Desktop browser sign-in

The Linux client opens the main site in the default browser with a random
loopback port, state and S256 challenge. The API frame reuses the console
session after explicit consent. The URL returning to 127.0.0.1 contains
only state and a single-use grant, valid for 60 seconds. The original verifier
is required to redeem it. The local listener closes on completion, cancellation
or a five-minute timeout.

Install the broker on the New API host using Python 3.10+ and systemd.
Keep New API on 127.0.0.1:13000 and the broker on 127.0.0.1:13001. Caddy
overwrites the visitor address for both services. The broker keeps the user's
short-lived dashboard authorization in memory during the grant, checks the
identity again at exchange and returns only the profile and desktop inference
key. It needs no admin credential. Restarting it invalidates outstanding grants.

From this directory on the host, install the broker before activating the
Caddyfile, session frame and website changes.

```bash
sudo install -Dm644 desktop_auth.py /opt/quickask-desktop-auth/desktop_auth.py
sudo install -m644 quickask-desktop-auth.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now quickask-desktop-auth
sudo caddy validate --config "$PWD/Caddyfile" --adapter caddyfile
```

Run `python3 tests/desktop_auth_test.py` from the repository root for offline
grant tests. Do not enable request-body logging for either desktop endpoint.
