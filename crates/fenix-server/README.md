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

Tests in [`tests/`](tests) run the real client crates against an in-memory instance.
