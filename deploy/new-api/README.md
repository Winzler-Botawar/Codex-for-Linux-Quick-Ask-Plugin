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
