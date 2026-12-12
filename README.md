<p align="center">
  <img src="packaging/icons/fenix.png" width="128" height="128" alt="Fenix">
</p>

<h1 align="center">Fenix</h1>

<p align="center">
  <b>Your own Discord-like server, at home.</b><br>
  A self-hostable chat server and a native desktop client written in Rust.<br>
  Servers, channels, messages, friends and calls, the way you already know them, on a machine you own.
</p>

<p align="center">
  <a href="https://github.com/clem-pnt/fenix/releases"><img src="https://img.shields.io/github/v/release/clem-pnt/fenix?include_prereleases&label=release" alt="Latest release"></a>
  <a href="https://github.com/clem-pnt/fenix/actions/workflows/ci.yml"><img src="https://github.com/clem-pnt/fenix/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <img src="https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-blue" alt="License: Apache-2.0 OR MIT">
  <img src="https://img.shields.io/badge/status-beta-orange" alt="Status: beta">
</p>

<p align="center">
  <img src="docs/fenix/instance-live.png" alt="The Fenix client connected to a self-hosted instance named aragonite: a server, its channels and a live conversation" width="900">
</p>

## What Fenix is

Fenix has two halves that speak the same language:

- **`fenix-server`**: one small binary and one SQLite file. Run it on a VPS, a home server or a Raspberry Pi
  and you have an *instance*: your community, your data, your rules.
- **The Fenix client**: a native desktop app for Linux (`.deb` for now) rendered on the GPU with
  [GPUI]. No Electron, no Chromium, no JavaScript runtime. It feels like Discord because it was built,
  screen by screen, to match it.

Every account belongs to an instance and is written like an address: **`clem@aragonite`**. Instance names
are unique and bound to a key generated at install time, so a name cannot be impersonated. The goal is a
network of instances that talk to each other (federation), like e-mail or Matrix, while keeping the
Discord experience people already know.

## Status

Fenix is in **beta** and moving fast. What an instance does today:

- [x] Accounts: sign up, log in with `clem@aragonite`, `clem` or an e-mail, hashed passwords (Argon2)
- [x] Servers with categories, text and voice channels; real-time gateway; history; typing indicators
- [x] Invites (`https://your.instance/invite/CODE`), joining, leaving, join messages
- [x] Editing and deleting messages, reactions
- [x] Friends (requests, accept, block) and direct messages, one-to-one and in groups
- [x] Online status (online, idle, do not disturb, invisible)
- [ ] Member list sidebar, attachments and avatars
- [ ] Roles and permissions beyond the owner
- [ ] Voice and video on your own instance
- [ ] One-command install (package, Docker image, TLS)
- [ ] Federation between instances, with a public directory of instance names

Each ticked item is covered by tests that run the real client code against a real instance
([`crates/fenix-server/tests`](crates/fenix-server/tests)). The protocol is described in
[docs/SERVER_PROTOCOL.md](docs/SERVER_PROTOCOL.md).

## Run an instance

```sh
cargo build --release -p fenix-server
./target/release/fenix-server init --data /srv/fenix --name aragonite --public-url https://chat.example.org
./target/release/fenix-server run --data /srv/fenix
```

`init` creates `fenix.toml`, the instance key (`instance.key`: keep it safe, it *is* the instance's
identity) and the database. The server listens on `127.0.0.1:8080` unless `--listen` says otherwise; put a
reverse proxy with TLS in front of it and forward WebSocket upgrades on `/gateway`. Registration can be
closed with `open_registration = false` in `fenix.toml`.

## Connect the client

Download the `.deb` from the [releases page](https://github.com/clem-pnt/fenix/releases), install it with
`sudo apt install ./fenix-desktop_*_amd64.deb`, then point it at your instance:

```sh
FENIX_INSTANCE=https://chat.example.org fenix
```

Create your account from the login screen, create a server and share an invite. A "server address" field
on the login screen is coming, so the variable will not be needed.

Started without `FENIX_INSTANCE`, the client is a regular third-party Discord client.

> [!WARNING]
> Fenix is **not affiliated with, endorsed by or sponsored by Discord Inc.** "Discord" is a trademark of
> Discord Inc. Third-party clients are against Discord's Terms of Service and using one with a Discord
> account can get that account limited or banned: do it at your own risk. Instance accounts are not
> concerned, and their tokens are never sent to Discord.

## Build from source

Requires a recent stable Rust toolchain (`rustup`).

```sh
git clone https://github.com/clem-pnt/fenix
cd fenix
cargo run -p phoenix-app --release   # the client
cargo run -p fenix-server            # the server (prints its usage)
```

**Linux** also needs these development packages (Debian/Ubuntu names):

```sh
sudo apt install pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libvulkan-dev libxcb1-dev libfontconfig-dev libssl-dev libasound2-dev
```

Fenix targets Linux for now. The code still carries the Windows, macOS and FreeBSD support inherited from
Discord Phoenix, but it is not built or tested at the moment.
`scripts/dev-run.sh` gives a much faster edit-build-run loop, see [docs/DEV_LOOP.md](docs/DEV_LOOP.md).

## Project layout

A Cargo workspace under [`crates/`](crates):

- [`fenix-server`](crates/fenix-server): the instance (axum, SQLite, Ed25519 identity).
- [`phoenix-api`](crates/phoenix-api) and [`phoenix-voice`](crates/phoenix-voice): REST, gateway, voice and
  video transport. [`instance.rs`](crates/phoenix-api/src/instance.rs) decides whether the client talks to an
  instance or to Discord.
- [`phoenix-backend`](crates/phoenix-backend) and [`phoenix-discord`](crates/phoenix-discord): the app's
  backend contract and its implementation.
- `phoenix-*-ui`: one crate per area of the interface, on top of [`phoenix-ui-kit`](crates/phoenix-ui-kit).
- [`phoenix-app`](crates/phoenix-app): the client binary that wires everything together.

More in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and the [documentation index](docs/README.md).

## Privacy

No telemetry, no analytics. On an instance, everything stays on the instance. See [SECURITY.md](SECURITY.md)
to report a vulnerability.

## Contributing

Issues and pull requests are welcome on [GitHub](https://github.com/clem-pnt/fenix/issues). Read
[CONTRIBUTING.md](CONTRIBUTING.md) first: visible changes need before and after screenshots taken on demo
data (`PHOENIX_MOCK=1 PHOENIX_MOCK_AUTOLOGIN=1 cargo run -p phoenix-app`), never on a real account.

## Credits

The client started as **Discord Phoenix** by [RoxasYTB](https://github.com/RoxasYTB)
([RoxasYTB/project-phoenix](https://github.com/RoxasYTB/project-phoenix)), now paused by its author. Most of
the client code comes from Discord Phoenix and its contributors: thank you. Fenix continues it as a separate
project, with its own server.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT), at your option.

[GPUI]: https://gpui.rs
