# fenix-server

A Fenix instance: the self-hostable server the Fenix client connects to instead of Discord.

- HTTP API under `/api/v9` and a real-time gateway on `/gateway`, shaped like the protocol the client
  already speaks ([docs/SERVER_PROTOCOL.md](../../docs/SERVER_PROTOCOL.md)).
- One SQLite database (`fenix.db`), migrated in place on start.
- An Ed25519 key (`instance.key`) that is the instance's identity; `/.well-known/fenix` publishes its
  name and public key. Accounts are `name@instance`.

```sh
fenix-server init --data DIR --name NAME --public-url URL [--listen ADDR]
fenix-server run --data DIR
```

## Install on Debian/Ubuntu

Download `fenix-server_*_amd64.deb` from the [releases](https://github.com/clem-pnt/fenix/releases), then:

```sh
sudo apt install ./fenix-server_*_amd64.deb
sudo -u fenix fenix-server init --data /var/lib/fenix-server \
    --name exemple --public-url https://chat.example.org
sudo systemctl enable --now fenix-server
```

`--name` is the short instance name that appears in accounts (`you@exemple`): 2 to 32 lowercase
letters, digits or hyphens. `--public-url` is the HTTPS address clients type on the login screen.

The service listens on `127.0.0.1:8080` (change `listen` in `/var/lib/fenix-server/fenix.toml`).
Put it behind a TLS reverse proxy that forwards WebSockets; an nginx example ships in
`/usr/share/doc/fenix-server/examples/nginx.conf` ([source](../../packaging/server/nginx.conf)).
With Caddy, `chat.example.org { reverse_proxy 127.0.0.1:8080 }` is enough.

Voice channels need UDP port `50000` open in the firewall (`voice_udp` in `fenix.toml`); clients
send audio to the host of `public_url`, or to `voice_host` if set (useful when the domain points to
a proxy that does not forward UDP). The voice WebSocket is `/voice` on the main port, so the reverse
proxy above already covers it. Audio is encrypted between each client and the server (no DAVE
end-to-end encryption yet); video and screen sharing are not relayed yet.

Data lives in `/var/lib/fenix-server`: back up `fenix.db`, `instance.key` and `media/`.
Logs: `journalctl -u fenix-server`.

Tests in [`tests/`](tests) run the real client crates against an in-memory instance.
