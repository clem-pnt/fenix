# Fenix server: protocol surface used by the client

Spec for `crates/fenix-server`, mapped from the client code on 2026-12-11. The server speaks the
subset of Discord API v9 the Fenix client already uses, so the client only needs the instance URL.
Paths are relative to `crates/`.

## Identity

- An instance has a unique short name (`aragonite`) bound to an Ed25519 key generated at `init`
  (`<data>/instance.key`). Accounts are `user@instance` (`clem@aragonite`); the domain is only an address.
- `GET /.well-known/fenix` returns `{name, public_key, fingerprint, software, version, api}`.
- Ids are snowflakes on the Discord epoch (1420070400000): the client shows message times from the id.

## Client changes needed (none of these hosts is configurable today)

- REST base `API_BASE` (`phoenix-api/src/rest/mod.rs:51`), `ORIGIN`/`REFERER` (52-53). `RestClient::with_base`
  exists but the app uses `new`/`unauthenticated`: `phoenix-discord/src/lib.rs:285, 764, 791`,
  `phoenix-discord/src/account.rs:112, 131, 140, 149, 172, 180, 195`.
- Gateway `GATEWAY_URL` (`phoenix-api/src/gateway/mod.rs:27`); `GatewayConfig.url` is never set in
  `phoenix-discord/src/lib.rs:293-298`. `resume_gateway_url` from READY is honoured.
- CDN `CDN_BASE` (`phoenix-api/src/models/user.rs:5`) and the image host allowlist (`phoenix-discord/src/http.rs:4-24`,
  https only).
- QR login (`phoenix-api/src/remote_auth.rs`) targets Discord: hide it for instances.
- Registration: the UI exists (`phoenix-login-ui/src/register.rs`) but `DiscordBackend` does not implement
  `register`; to add.
- The keyring entry is not isolated by `PHOENIX_DATA_DIR`: a token for an instance must never be sent to discord.com.
- TLS: webpki roots only, self-signed certificates are rejected; plain `http://` and `ws://` work.

## REST

- `GET /experiments?with_guild_experiments=true`: optional `fingerprint`; errors ignored.
- `POST /auth/login` `{login, password, undelete, login_source, gift_code_sku_id}` → `{token, user_id}`.
  Errors: `400 {"code":50035,"errors":{"login":{"_errors":[{"message"}]},"password":{...}}}`, 401 `{message}`.
  Never put `captcha_key` in an error (it starts hCaptcha).
- `GET /users/@me` → User (`id` required). Failure aborts the login (401 = invalid token).
- After READY, non-fatal: `GET /users/@me/relationships`, `/users/@me/settings-proto/1` (`{"settings":""}`),
  `/users/@me/settings`, `/users/@me/consent`, `/users/@me/email-settings`, `/experiments`.
- `GET /channels/{id}/messages?limit=50[&before|&after|&around=id]` → array of Message.
- `POST /channels/{id}/typing` → any 2xx.
- `POST /channels/{id}/messages` `{mobile_network_type, content, nonce, tts, flags, message_reference?, ...}`
  → Message (`id`, `channel_id`, `author`, `timestamp`, `nonce` echoed), then MESSAGE_CREATE.
- `POST /channels/{c}/messages/{m}/ack` `{token, last_viewed}` → `{token:null}`.
- `POST /guilds` `{name, icon, channels:[{id,parent_id,name,type}], system_channel_id, ...}` → `{"id":"<string>"}`
  plus GUILD_CREATE. 403 code 10008 makes the client retry with `{name}`.
- `POST /guilds/{gid}/channels` `{name, type, parent_id?, permission_overwrites?}` → `{"id":"<string>"}` plus CHANNEL_CREATE.
- Messages: `PATCH /channels/{c}/messages/{m}` `{content}` (author only) → Message + MESSAGE_UPDATE;
  `DELETE` (author or guild owner) → 204 + MESSAGE_DELETE `{id, channel_id, guild_id?}`.
- Reactions: `PUT .../reactions/{emoji}/@me`, `DELETE .../reactions/{emoji}/{type}/{@me|user}`, `GET .../reactions/{emoji}`
  → MESSAGE_REACTION_ADD/REMOVE. `emoji` is the unicode text or `name:id` (`_:id` too). Messages carry `reactions` with `me` per viewer.
  A custom emoji must exist on the instance (else 400 code 10014); events and messages carry its current name and `animated`.
- Custom emojis: `GET /guilds/{g}/emojis[/{id}]` (members, with `user` = uploader), `POST /guilds/{g}/emojis`
  `{name, image}` (data URI, PNG/WebP static or GIF animated, ≤ 256 KiB, name 2–32 `[A-Za-z0-9_]` unique per guild,
  100 per guild → 30008), `PATCH .../{id}` `{name}`, `DELETE .../{id}`; writes need MANAGE_GUILD_EXPRESSIONS (bit 30).
  Each change sends GUILD_EMOJIS_UPDATE `{guild_id, emojis}` (full list); GUILD_CREATE/READY guilds carry `emojis`.
  Image: `GET /emojis/{id}.{png|gif|webp}` (stored bytes whatever the extension, query ignored).
  Also `GET /guilds/{g}/top-emojis` (`{items:[{emoji_id, emoji_rank}]}`, by reaction use) and
  `GET /emojis/{id}/source` (`{type:"GUILD", guild:{id,name,icon,emojis}}`).
- Invites: `POST /channels/{id}/invites` `{max_age, max_uses, temporary}`, `GET /invites/{code}`, `POST /invites/{code}`
  (join: GUILD_CREATE to the joiner, GUILD_MEMBER_ADD + a type 7 join message to members), `DELETE /invites/{code}`,
  `GET /guilds/{id}/invites`, `GET /channels/{id}/invites`. Links are `<instance>/invite/CODE`.
- `DELETE /users/@me/guilds/{id}` leaves (not the owner): GUILD_DELETE to the leaver, GUILD_MEMBER_REMOVE to the others.
- Friends: `GET|POST /users/@me/relationships` (`{username}` = `name` or `name@instance`), `PUT|DELETE /users/@me/relationships/{id}`
  (`{}` sends or accepts, `{type:2}` blocks) → RELATIONSHIP_ADD/REMOVE to both sides. Other instances answer 80004 until federation.
- DMs: `GET|POST /users/@me/channels` `{recipients:[id]}`: one DM per pair, group DM for 2–9 others. Allowed with friends
  and guild co-members, never when blocked (50007). The others get CHANNEL_CREATE with the first message.
- Push (UnifiedPush / Web Push, mobile app): `GET /users/@me/push` → `{vapid_public_key, endpoints}` (this token's),
  `POST /users/@me/push` `{endpoint, p256dh, auth}` (base64url keys, HTTPS endpoint) registers this device,
  `DELETE /users/@me/push` `{endpoint}` (or no body: all of this token's). A new message is sent (RFC 8291 aes128gcm,
  VAPID RFC 8292, key in `<data>/vapid.key`) to the devices of the others who can see it, unless that token has a live
  gateway session not in the background (op 3 `{afk: true}`), per notification settings (DMs always; guilds:
  muted / mobile_push / channel then category then guild level, default mentions). Payload JSON
  `{type:"message", message_id, channel_id, guild_id, author, author_id, channel, guild, body, attachments, mentioned, url}`.
  404/410 drop the endpoint; signing out drops this token's endpoints.
- Authorization header is the raw token (no `Bearer`). Other headers (super properties, locale, cookies) can be ignored.
- 429 with `retry_after` is retried; 502/504/507/522-524/598/599 too.

## Gateway

- URL `{base}/?encoding=json&v=9&compress=zstd-stream`. Plain JSON Text frames are accepted: ignore `compress`.
  Do not accept `permessage-deflate` (the client then reconnects without it).
- Server: op 10 HELLO `{heartbeat_interval}` first (within 30 s), op 11 HEARTBEAT_ACK for every heartbeat,
  op 0 DISPATCH `{t, s, d}`, op 9 INVALID_SESSION `false` to force IDENTIFY, close 4004 = bad token (fatal).
- Client: op 2 IDENTIFY `{token, capabilities, properties, presence, compress:false, client_state}` (no intents),
  **heartbeat op 40** `{seq, qos}` (not op 1), op 6 RESUME, op 3 presence, op 37 subscriptions, op 43, op 8
  request members (reply GUILD_MEMBERS_CHUNK `{guild_id, members, not_found}`). Unknown ops can be ignored.
- READY must parse entirely within 45 s or login fails: required `user` (`id`), `session_id`; useful `guilds`
  (full objects with `channels`, `roles`, `members`, `owner_id`), `merged_members` (per guild), `private_channels`,
  `users`, `relationships`, `read_state`, `user_guild_settings`, `resume_gateway_url`.
- Field types must match: `discriminator` string, `position` i32, `flags` u64, `color` u32, levels u8, `v` u8.
  Snowflakes as strings or numbers, permissions as string or number.
- `@everyone` role id = guild id. No member entry for me = all permissions. Give `@everyone` VIEW_CHANNEL + SEND_MESSAGES.
- MESSAGE_CREATE: Message with `guild_id`, `author.username` (empty names are not cached), `nonce` (dedupe).
- Presence: IDENTIFY `presence.status` and op 3 set the session status; the best status over a user's sessions is
  public (`invisible` shows `offline`). PRESENCE_UPDATE goes to guild co-members and friends; READY_SUPPLEMENTAL
  `merged_presences` lists who is online, per guild (READY order) and among friends.
- CHANNEL_CREATE must carry `guild_id`. GUILD_CREATE: full guild with channels, roles, members (incl. me).

## Running an instance (milestone 1)

```sh
cargo run -p fenix-server -- init --data ./instance --name aragonite --public-url http://127.0.0.1:8080
cargo run -p fenix-server -- run --data ./instance
FENIX_INSTANCE=http://127.0.0.1:8080 cargo run -p phoenix-app
```

`FENIX_INSTANCE` points the whole app at the instance (`phoenix-api/src/instance.rs`): REST base,
gateway, `Origin`/`Referer`, a separate keyring service (`fenix@<host>`), no QR login, and account
creation through `POST /auth/register`. Tests: `cargo test -p fenix-server` runs the real client
crates (`tests/client_contract.rs`) and the app backend (`tests/app_backend.rs`) against an instance.
