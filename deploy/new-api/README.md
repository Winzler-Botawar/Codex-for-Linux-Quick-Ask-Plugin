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
