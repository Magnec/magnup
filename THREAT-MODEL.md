# Threat model: Magnup
<!-- threat-model-format: 1 -->

<!-- First draft 2026-12-23; Wanted W1–W8, P11 and V3 confirmed by the owner (karar 0056). -->

## System
Magnup is a self-hosted chat system: text, voice/video rooms, 1:1 calls, games, bots, Lua scripts, E2EE DMs.
`magnupd` (Rust, `crates/magnupd`) is a single-tenant, multi-user server exposed to the internet: WebSocket API
(`magnup/1`), HTTP (uploads, media, webhooks, web app, admin panel), a WebRTC SFU and a TURN server. Anyone can
install a server; servers can list themselves in a public directory run by chat.magnup.com (Debian, behind Caddy,
which terminates TLS and sets X-Forwarded-For). The default install lets `magnupd` do TLS itself, no proxy.
`magnup-push` is the FCM gateway at push.magnup.com. Clients: Flutter app (`app/`: Android, Linux, web) on the
Rust core (`magnup-core`, `magnup-irc`, `magnup-proto`, `magnup-ffi`), which can also connect to IRC networks.
Does not ship: `crates/magnup-cli` (dev terminal client), `crates/*/tests`, `crates/magnupd/examples`,
`sdk/*/examples`, `oyun-sdk/ornek`, `tools/`, `app/test`. `site/` is the static magnup.com site.

## Principals
- P1 Anonymous internet client: anyone reaching a server's HTTP/WS/UDP ports. Controls: every request and header (incl.
  X-Forwarded-For from a local/private peer), WS frames before login, STUN/TURN packets, directory challenge/announce/
  report bodies, webhook URL guesses. Trusted for: registering when registration is open; reading public info/directory.
- P2 Remote party the server fetches from: website, RSS feed, radio stream, UnifiedPush endpoint, mail MX, a server being
  listed in or syncing with the directory, the bot catalog. Controls: responses, DNS answers, redirects. Trusted for: nothing.
- P3 Remote server or network the client connects to: any Magnup server a user adds (the app holds several), IRC
  networks, link-preview targets. Controls: every frame/event the app receives, message text, embeds, game page URLs,
  branding. Trusted for: its own server's data in the app only.
- P4 Nearby peer (Yakındakiler, Bluetooth/LAN). Controls: signed nearby items, hop counts. Trusted for: items signed by a
  device holding a valid certificate from that server.
- P5 Registered member (verified account on one server). Controls: all WS method params, uploads (bytes, name, type),
  message text/embeds, E2EE envelopes and device keys, SDP/RTP/RTCP, call targets, push registrations (FCM token,
  UnifiedPush URL), nearby uploads. Trusted for: what roles and channel permissions grant; channels they view; own DMs.
- P6 Bot, webhook, or game-page token holder (bot token with optional scopes; `/api/hooks/{id}/{token}`; game ticket
  on `/ws/game`). Controls: P5 inputs within scopes, webhook bodies, game state. Trusted for: granted scopes/channels.
- P7 Moderator / role holder (`MANAGE_*`, `PURGE`, `VOICE_MODERATE`, ...). Controls: moderation actions. Trusted for:
  acting on lower-ranked members where they hold the permission.
- P8 Server admin (`ADMIN` permission, panel). Controls: panel API except owner-only parts. Trusted for: users,
  channels, bots, webhooks below their rank; not the owner's account, mail, retention, backups, Lua scripts.
- P9 Server owner (`users.role = 'owner'`). Controls: all settings, Lua scripts, backups, mail, directory listing,
  installed bots. Trusted for: everything on their own server; nothing on other servers or the directory.
- P10 Directory operator (chat.magnup.com admins) and app publisher (Firebase key, push gateway). Trusted for:
  hiding/banning directory entries, relaying wake-ups; not for reading message content.
- P11 Host operator (root, reverse proxy, systemd). Trusted for: everything.

## Assets
- A1 Accounts and sessions: passwords (Argon2), session/bot/webhook/push keys (stored as SHA-256), TOTP, passkeys.
- A2 Control of a server: owner/admin rank, roles, settings, Lua scripts, installed bots.
- A3 Confidential content: private channels, DMs, attachments, inbox, data exports, backups, audit log.
- A4 E2EE: DM plaintext, account/device private keys, recovery-passphrase-locked key backup, history backup.
- A5 The host and its secrets: data dir, TURN secret, DKIM key, setup token, directory keys, Firebase key.
- A6 The network around a server (SSRF target) and the TURN relay.
- A7 Call and voice-room media; who is in a room.
- A8 Directory integrity: which host owns a listing, listing keys, bot catalog entries.
- A9 The user's device: app storage, keyring secrets, Android components, notifications/ringing.
- A10 Availability of a server, its SFU, and the push gateway.

## Wanted
- W1 A member, bot, or admin acts above their rank/permission: reads a private channel or another's DM, moderates a
  higher rank, an admin takes over the owner, a scoped bot calls an unscoped method. Where: S2, S3, S4. Why: A2, A3.
- W2 Login without the password/second factor/valid passkey, token disclosure, or defeat of the per-address and
  per-account failure limits. Where: S1, S3. Why: A1.
- W3 The server or a member reads or forges E2EE DM content, or a client accepts an unsigned device. Where: S2, S9.
  Why: E2EE is promised against the server.
- W4 Server-side request to a private/internal address through any outbound fetch. Where: S4, S6. Why: A6.
- W5 Joining, hearing, or seeing a call/voice room without being a party or having `CONNECT`; TURN relaying anywhere
  but the own SFU. Where: S5. Why: A7.
- W6 A malicious server, IRC network, or message compromises the app or another server's data in it: script/HTML
  injection in web app or panel, dangerous URL schemes, deep-link or push abuse. Where: S3, S7, S9. Why: A9.
- W7 Lua sandbox escape or limit bypass; webhook/bot content forging server-rendered text. Where: S4. Why: A5.
- W8 Taking over or forging a directory listing or catalog entry for a host one does not control. Where: S6. Why: A8.

## Not wanted
- N1 File links `/media/f/<id>/<name>` open without a session (128-bit id is the key). Reason: accepted risk. Source: docs/GUVENLIK.md 3.2.
- N2 App sessions and bot tokens never expire (revocable). Reason: accepted risk. Source: docs/GUVENLIK.md 3.2.
- N3 No per-account password lockout, only per-address. Reason: accepted risk. Source: docs/GUVENLIK.md 3.2.
- N4 Codes in the server log when mail is off (admins see them masked). Reason: accepted risk. Source: docs/GUVENLIK.md 3.2.
- N5 Game replays readable by id, even for private tables. Reason: accepted risk. Source: docs/GUVENLIK.md 3.2.
- N6 `e2ee.claim` consumes any device's one-time prekeys. Reason: accepted risk (as Signal). Source: docs/GUVENLIK.md 3.2.
- N7 Account existence via named `auth.passkey.begin`. Reason: usernames are public. Source: docs/GUVENLIK.md §3.
- N8 Disappearing messages do not stop screenshots/copying. Reason: stated behaviour. Source: docs/GUVENLIK.md §1.
- N9 Per-address limits wrong behind a proxy that does not forward the client address, or a CDN + proxy chain.
  Reason: operator configuration. Source: docs/GUVENLIK.md 3.0 note and "Kalanlar".
- N10 Calls and voice rooms are not end-to-end encrypted. Reason: out of scope for 4.0. Source: docs/kararlar/0053 §B.
- N11 RUSTSEC advisories the `cargo audit` table marks as not affecting. Reason: not reachable. Source: docs/GUVENLIK.md.
- N12 Harm the owner does to their own server via Lua scripts, settings, or bots. Reason: trusted principal (P9).
  Source: crates/magnupd/src/scripts.rs module doc; docs/GUVENLIK.md 3.2.
- N13 Defects in magnup-cli, tests, examples, tools. Reason: does not ship. Source: README.md.

## Validation
- V1 A finding names the principal, the WS method or HTTP route, its parameters, and the handler path from `api.rs`
  `dispatch` / the router in `crates/magnupd/src/lib.rs` to the harmful operation, with why each check on it passes.
- V2 An authorization finding shows the missing or wrong permission bit or rank comparison (`perms.rs`, `api.rs`
  `need_server`/`outranks`, `admin.rs` `admin_user`, `owner_only`), not only that a method exists.
- V3 A denial of service counts if one unauthenticated client or one ordinary member causes it with modest traffic
  despite the frame, rate, queue, and hashing limits; admin/owner-only DoS does not.
- V4 An SSRF finding shows the URL and DNS answer that pass `public_addrs`/`public_client` in `api_store.rs` (or a
  fetch that bypasses them) with `[bots] allow_private_hosts` off.
- V5 A client finding shows the server/IRC input and the path in `app/lib` or the Rust core to the effect.
- V6 Checks: `cargo test -p magnupd --test server security_`, `cargo test -p magnupd --test voice`,
  `cargo test --workspace`, `cd app && flutter test` (E2EE: `app/test/e2ee_devices_test.dart`).

## Surfaces
### S1 Authentication and account
- paths: `crates/magnupd/src/api.rs`, `crates/magnupd/src/api_account.rs`, `crates/magnupd/src/passkeys.rs`, `crates/magnupd/src/totp.rs`, `crates/magnupd/src/mail.rs`, `crates/magnupd/src/util.rs`
- reached by: P1, P5, P6
- input: `hello`, `auth.*` (register, login, passkey, game ticket, token), reset/verify codes, invite codes,
  `account.*`, the client address (peer or X-Forwarded-For from a local/private peer)
- invariants:
  - I1 Every method except `hello`, `ping`, `auth.*` requires a logged-in user (`conn.me()`) before dispatch. Enforced: `crates/magnupd/src/api.rs` `dispatch`.
  - I2 Session tokens are looked up by SHA-256 and resolve only to verified, non-suspended users. Enforced: `crates/magnupd/src/api.rs` `user_for_token`.
  - I3 Wrong passwords are limited per address (20 / 15 min, app and panel together) and wrong codes per account
    (10 / 15 min). Enforced: `crates/magnupd/src/api.rs` `login_ip_blocked`, `PW_FAILS_PER_IP`, `CODE_FAILS_PER_ACCOUNT`.
  - I4 Concurrent Argon2 work is bounded. Enforced: `crates/magnupd/src/api.rs` `hashing`, `slow_hash`.
  - I5 X-Forwarded-For is honoured only from a loopback/private peer and read from the right. Enforced: `crates/magnupd/src/util.rs` `client_ip`.
  - I6 Passkeys require user verification; challenges are single-use, 5 minutes, with pending-request caps. Enforced: `crates/magnupd/src/passkeys.rs`.
  - I7 A game-page connection may only use `auth.game` and then only its own table. Enforced: `crates/magnupd/src/api.rs` `dispatch` (`game_page`, `game_only`).
- sinks: session creation, password/TOTP/passkey changes, account deletion, outgoing mail

### S2 Member WebSocket API
- paths: `crates/magnupd/src/api_*.rs`, `crates/magnupd/src/ws.rs`, `crates/magnupd/src/hub.rs`, `crates/magnupd/src/perms.rs`, `crates/magnupd/src/db.rs`, `crates/magnupd/src/community.rs`, `crates/magnupd/src/games/**`, `crates/magnupd/src/i18n.rs`, `crates/magnupd/src/jobs.rs`, `crates/magnupd/src/audit.rs`
- reached by: P5, P6, P7
- input: method name and JSON params for channels, messages, DMs, inbox, roles, moderation, purge, E2EE, games,
  tournaments, events, nearby, safety, PTT, radio
- invariants:
  - I8 WS messages are at most 64 KiB (16 KiB on `/ws/game`), requests and sends are rate-limited per connection. Enforced: `crates/magnupd/src/ws.rs` `handler`; `crates/magnupd/src/api.rs` `handle_frame`, `dispatch`.
  - I9 Reading or acting in a channel requires the channel permission (`VIEW`, `SEND`, `MANAGE_*`, `PURGE`) from
    roles plus channel/category overrides. Enforced: `crates/magnupd/src/perms.rs` `channel`; `crates/magnupd/src/api.rs` `ch_perms`.
  - I10 Moderation of a person requires a strictly higher rank. Enforced: `crates/magnupd/src/api.rs` `outranks`; `crates/magnupd/src/perms.rs` `rank`, `channel_rank`.
  - I11 Role and channel-structure changes pass the admin policy check. Enforced: `crates/magnupd/src/api.rs` `dispatch` (`account::check_admin_policy`).
  - I12 Client-supplied text cannot carry deferred-text markers. Enforced: `crates/magnupd/src/api.rs` `handle_frame`; `crates/magnupd/src/i18n.rs` `sanitize_value`.
  - I13 A connection's outgoing queue is bounded; overflow closes it. Enforced: `crates/magnupd/src/hub.rs` `MAX_QUEUED`.
- sinks: SQLite writes (parameterised), broadcasts to other members, file deletion, push to phones

### S3 Admin panel and setup HTTP API
- paths: `crates/magnupd/src/admin.rs`, `crates/magnupd/src/admin_*.rs`, `crates/magnupd/web/**`
- reached by: P1 (setup, login), P8, P9
- input: JSON bodies, path ids, Bearer token, `X-Setup-Token`, uploaded brand/emoji images, backup names
- invariants:
  - I14 Every `/api/admin/*` handler other than login and passkey begin calls `admin_user`, which requires a valid
    session of the owner or a holder of `ADMIN`. Enforced: `crates/magnupd/src/admin.rs` `admin_user`, `panel_allowed`.
  - I15 Owner-only actions (backup download/delete, retention, Android passkey certs, Lua scripts, mail settings, owner
    transfer) check `role == "owner"`. Enforced: `owner_only` in `crates/magnupd/src/admin_backup.rs`, `admin_privacy.rs`, `admin_store.rs`; `crates/magnupd/src/admin.rs`.
  - I16 The panel RPC forwards only an allowlist of app methods, run as the panel user with the same checks. Enforced: `crates/magnupd/src/admin.rs` `admin_rpc`.
  - I17 Setup endpoints work only before setup is done and with the setup token compared in constant time. Enforced: `crates/magnupd/src/admin.rs` `check_setup`; `crates/magnupd/src/util.rs` `ct_eq`.
  - I18 Backup file names match `magnup-*.db` with a restricted charset. Enforced: `crates/magnupd/src/admin_backup.rs` `valid_name`.
  - I19 User data put into panel HTML goes through `esc`. Enforced: `crates/magnupd/web/panel.html` `esc`.
- sinks: account changes, password reset codes, bot/webhook token issue, settings, backup download, restart

### S4 Bots, webhooks, store, Lua scripts
- paths: `crates/magnupd/src/api_store.rs`, `crates/magnupd/src/api_commands.rs`, `crates/magnupd/src/api_scripts.rs`, `crates/magnupd/src/scripts.rs`, `crates/magnupd/src/hooks.rs`, `crates/magnupd/src/components.rs`, `crates/magnupd/src/embeds.rs`, `crates/magnupd/src/catalog.rs`, `crates/magnupd/src/http.rs`, `sdk/**`, `oyun-sdk/**`
- reached by: P6, P9, P2 (fetched URLs, catalog)
- input: bot WS calls, webhook bodies (JSON, components, embeds), Lua source (owner), script `http_get` targets
- invariants:
  - I20 Scoped bot tokens are checked against the method before dispatch. Enforced: `crates/magnupd/src/api_store.rs` `check_scope`.
  - I21 Webhooks authenticate by SHA-256 of the token, are rate-limited, and strip i18n markers from bodies. Enforced: `crates/magnupd/src/http.rs` `webhook`.
  - I22 Lua runs with only string/table/math/utf8 and safe base functions, text chunks only, memory, instruction
    and wall-clock limits, pattern-cost limits, no `__gc`. Enforced: `crates/magnupd/src/scripts.rs` (`StdLib`, `set_memory_limit`, `set_hook`, `load`).
  - I23 Card/embed URLs are https (http for links only), bounded length. Enforced: `crates/magnupd/src/embeds.rs`; `crates/magnupd/src/components.rs` `sanitize`.
- sinks: posting as a bot, role changes, outbound HTTP, owner-visible script logs

### S5 Voice, video, calls, TURN
- paths: `crates/magnupd/src/voice.rs`, `crates/magnupd/src/turn.rs`, `crates/magnupd/src/api_ptt.rs`
- reached by: P1 (UDP/TCP media and TURN ports), P5, P7
- input: `voice.*`, `call.*` params, SDP, ICE, RTP/RTCP, STUN/TURN messages
- invariants:
  - I24 A channel room requires membership and `CONNECT`; speaking needs `SPEAK`; stage speakers need
    `VOICE_MODERATE`. Enforced: `crates/magnupd/src/voice.rs` `room_arg`, `handle` (`voice.join`).
  - I25 A `call:<id>` room admits the caller, and the callee only after answering. Enforced: `crates/magnupd/src/voice.rs` `room_arg`.
  - I26 `call.start` respects blocks, the callee's call policy, busy state, and a per-minute limit. Enforced: `crates/magnupd/src/voice.rs` `call`.
  - I27 Signalling for a peer connection is accepted only from the connection that is in that room. Enforced: `crates/magnupd/src/voice.rs` `handle` (`voice.candidate`/`answer`/`layers`).
  - I28 TURN credentials are short-lived HMACs and relaying goes only to the server's own SFU. Enforced: `crates/magnupd/src/turn.rs` `credentials`, module doc.
- sinks: media forwarding to other participants, call push notifications, TURN relay sockets

### S6 Outbound fetches and directory federation
- paths: `crates/magnupd/src/directory.rs`, `crates/magnupd/src/catalog.rs`, `crates/magnupd/src/api_push.rs`, `crates/magnupd/src/webpush.rs`, `crates/magnupd/src/api_radio.rs`, `crates/magnupd/src/dns.rs`, `crates/magnupd/src/mail.rs`, `crates/magnupd/src/api_store.rs`
- reached by: P1, P2, P5 (push URLs, radio), P9
- input: directory challenge/announce/heartbeat/remove/report bodies, proof pages and `/api/info` of listed hosts,
  catalog records, UnifiedPush endpoints, RSS/radio/script URLs
- invariants:
  - I29 Outbound HTTP resolves the host, refuses private/loopback/link-local/NAT64-mapped addresses, connects to the
    checked addresses, and follows no unchecked redirect. Enforced: `crates/magnupd/src/api_store.rs` `public_addrs`, `public_client`, `fetch_text_hosts`.
  - I30 A listing is created only when the host serves sha256 of a fresh one-time challenge token. Enforced: `crates/magnupd/src/directory.rs` `announce`.
  - I31 Heartbeat/remove require an HMAC over time and body with the listing key, within 10 minutes, compared in
    constant time. Enforced: `crates/magnupd/src/directory.rs` `verify`.
  - I32 `/api/push/pending` requires the device id and a key whose SHA-256 matches. Enforced: `crates/magnupd/src/api_push.rs` `pending`.
- sinks: server-side HTTP requests, directory DB rows, push delivery

### S7 Uploads, media, web app files
- paths: `crates/magnupd/src/http.rs`, `crates/magnupd/src/webapp.rs`, `crates/magnupd/src/lib.rs`
- reached by: P1, P5
- input: upload bodies and `X-Filename`/Content-Type, media path ids, Origin/Host headers, web app paths
- invariants:
  - I33 Uploads require a session, respect max size and per-user quota, get a random id; images are re-typed from
    their bytes. Enforced: `crates/magnupd/src/http.rs` `upload`.
  - I34 Media ids are length/charset checked and served with `nosniff`, a sandbox CSP, and inline only for
    image/audio/video. Enforced: `crates/magnupd/src/http.rs` `media_file`, `inline_ok`.
  - I35 `/ws` rejects foreign Origins; CORS is granted only to own/configured origins on a few routes. Enforced: `crates/magnupd/src/webapp.rs` `cors`, `origin_allowed`.
  - I36 HTML responses carry `X-Frame-Options: DENY` and `frame-ancestors 'none'`; web app paths reject `..`/dot segments. Enforced: `crates/magnupd/src/webapp.rs` `security_headers`, `serve`.
- sinks: files on disk, content served from the server origin

### S8 Push gateway
- paths: `crates/magnup-push/**`
- reached by: P1 (any server or client)
- input: `POST /v1/wake {token, call}`
- invariants:
  - I37 A wake-up carries no content; a call message has only allowlisted short string keys and an alphanumeric id. Enforced: `crates/magnup-push/src/main.rs` `wake`, `call_data`.
  - I38 Wake-ups are rate-limited per token, per call, and per address. Enforced: `crates/magnup-push/src/main.rs` `wake`.
- sinks: FCM sends with the publisher's key

### S9 Client apps and core
- paths: `app/lib/**`, `app/android/app/src/main/**`, `crates/magnup-core/**`, `crates/magnup-irc/**`, `crates/magnup-ffi/**`, `crates/magnup-proto/**`
- reached by: P3, P4, P5 (as message authors), P10 (push)
- input: frames from each connected server, IRC lines, link previews, game page URLs, `magnup:` deep links,
  FCM/UnifiedPush messages, nearby items
- invariants:
  - I39 Passwords and client-certificate keys live in the OS keyring, never in the account file. Enforced: `app/lib/core/secrets.dart`.
  - I40 Link detection and previews accept only http(s). Enforced: `app/lib/core/links.dart` `urlPattern`, `previewFor`.
  - I41 In the app's own manifest only `MainActivity` and the FCM receiver are exported; the receiver requires the c2dm SEND permission. Enforced: `app/android/app/src/main/AndroidManifest.xml`. The merged manifest (checked for 4.1 with the debug APK) also exports library components: the firebase_messaging and Firebase IID receivers (c2dm SEND permission), Google sign-in's RevocationBoundService (signature permission), androidx ProfileInstallReceiver (DUMP permission), and UnifiedPush connector 3.3.6's `MessagingReceiverImpl` and `RaiseToForegroundService` with no permission (distributors are other apps by design). The connector acts only on intents carrying a registered instance token and delivers bodies it cannot Web Push-decrypt with `decrypted = false`; the app rings only on decrypted bodies and treats every other body as a wake-up.
  - I42 E2EE devices are verified with the account signing key; encryption/decryption happens on the device. Enforced: `app/lib/core/e2ee.dart`, `app/lib/core/e2ee_protocol.dart`.
- sinks: rendering, URL launching, native call UI, local stores, outgoing frames to the right server

### S10 Nearby items
- paths: `crates/magnupd/src/api_nearby.rs`, `crates/magnup-proto/src/nearby.rs`, `crates/magnup-core/src/nearby/**`
- reached by: P4, P5
- input: signed items with server certificates, uploaded by a member who carried them
- invariants:
  - I43 An item counts only for its own server id, with a valid device signature and server certificate, bounded
    age and clock skew, no duplicate id, from an active verified user. Enforced: `crates/magnupd/src/api_nearby.rs` `take`; `crates/magnup-proto/src/nearby.rs` `verify`, `check`.
- sinks: posting messages and DMs on behalf of the item's author

### S11 Packaging and install
- paths: `packaging/**`, `*.sh`, `site/**`
- reached by: P11, P2 (download host)
- input: downloaded binaries and web bundles, config files
- invariants:
  - I44 The systemd unit runs with `NoNewPrivileges`, `ProtectSystem=strict`, `UMask=0027`; config is mode 640. Enforced: `packaging/server/install.sh`.
- sinks: root shell during install, service files

## Global invariants
- G1 All SQL is parameterised; only constants are formatted into SQL. Enforced: `crates/magnupd/src/db.rs` (and every `api_*.rs`).
- G2 Secrets (sessions, bot/webhook/push keys) are stored only as SHA-256 hashes. Enforced: `crates/magnupd/src/util.rs` `sha256_hex`; `crates/magnupd/src/api.rs` `user_for_token`.
- G3 Key files are created mode 0600. Enforced: `crates/magnupd/src/lib.rs` `load_or_create_secret`.
- G4 Every server-rendered text comes from deferred markers that only the server can create. Enforced: `crates/magnupd/src/i18n.rs` `sanitize`, `may_hold_marker`.
