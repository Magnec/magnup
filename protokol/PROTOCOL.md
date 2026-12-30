# Magnup Protocol — `magnup/1`

Status: implemented by `magnupd` 1.3.0 and the Magnup apps 1.3.0 (desktop, web, Android). Sections 17–22 are new in 1.3.

The Magnup protocol connects a client to one Magnup server. A server is independent
(anyone can run one); a user account belongs to one server. Clients may connect to
many servers at once.

## 1. Transport

| Purpose | Endpoint |
|---|---|
| Control and chat | `wss://HOST/ws` — JSON text frames |
| File and avatar upload | `POST https://HOST/api/upload`, `POST https://HOST/api/avatar` |
| Media download | `GET https://HOST/media/...` |
| Voice and video | WebRTC (Opus and VP8 over SRTP; UDP, or TCP on the same port) to the server's SFU; signalling over `/ws`. TURN on 3478. |
| Server info (unauthenticated) | `GET https://HOST/api/info` |
| Web app | `GET https://HOST/` (and `/invite/CODE`): the Magnup web client, served by the server itself |
| Phone notifications | `POST https://HOST/api/push/pending` (see §13) |

**Browsers (since 1.0).** A WebSocket or HTTP request that carries an `Origin` header is
accepted only from the server's own address or from an address in the server's
`web_origins` list (default `https://app.magnup.com`); others get `403`. Requests without
`Origin` (desktop and phone apps, bots) are not affected. Allowed origins get CORS headers
on `/api/*` and `/media/*`.

Plain `ws://` / `http://` are only for local development or behind a TLS-terminating
reverse proxy. Text frames are UTF-8 JSON, at most 64 KiB each. Binary frames are not used.

## 2. Frames

Client request:

```json
{"id": 12, "m": "msg.send", "p": {"target": "#general", "text": "hi"}}
```

Server reply (exactly one per request, same `id` in `re`):

```json
{"re": 12, "ok": true, "r": {"message": {"id": 991, "...": "..."}}}
{"re": 12, "ok": false, "err": {"code": "not_member", "msg": "You are not in #general"}}
```

Server event (pushed at any time):

```json
{"ev": "message.new", "d": {"message": {"...": "..."}}}
```

`id` is chosen by the client (positive integer, unique per connection). Unknown fields
must be ignored by both sides, so the protocol can grow without breaking older peers.

### 2.1 Error codes

`bad_request`, `unauthorized`, `forbidden`, `not_found`, `conflict`, `rate_limited`,
`invalid_code`, `expired`, `unverified`, `invite_required`, `banned`, `muted`,
`not_member`, `too_large`, `internal`; since 1.0 also `verification` (accept the rules or
wait out the new-member period first, §15) and `totp_required` (send the authenticator
code, §16); since 1.5 `suspended` (the account is suspended by the server's admins; `msg`
is a ready-to-show text with the reason and the end date, §23); since 4.1
`password_required` (the change needs the account password in `password`; its `msg` tells
users of older apps, which never send it, to update).

Since 4.0 (§34) `msg` is written in the connection's language, and an error whose text
comes from the server's catalogue also carries `key` (e.g. `error.no_channel_named`) and
`args` (`{"channel": "#yok"}`), so a client may show its own wording. Clients should keep
showing `msg` when they do not know the key:

```json
{"re": 7, "ok": false, "err": {"code": "not_found", "msg": "There is no channel called #yok",
 "key": "error.no_channel_named", "args": {"channel": "#yok"}}}
```

## 3. Session

### 3.1 Hello

The first frame from the client must be `hello`:

```json
{"id": 1, "m": "hello", "p": {"protocol": "magnup/1", "client": "Magnup Desktop 0.7.0", "locale": "tr"}}
```

`locale` (since 4.0, optional): the language the app shows, a BCP 47 tag (`tr`, `en`,
`en-GB`, `de`, `az`, `ar`…). The server writes every text it produces for this connection
in that language (§34). `auth.*` requests may carry `locale` too.

Reply `r`: `{"server": ServerInfo}`.

`ServerInfo`: `{"name", "version", "protocol": "magnup/1", "registration": "invite"|"open"|"closed",
"max_upload_bytes", "features": ["voice", "files", "reactions", ...]}`.

Since 1.5 (karar 0046) the server's identity, each field only when set: `"icon"` (address of
a 512×512 PNG logo), `"banner"` (address of a JPEG banner, at most 1920 px wide), `"color"`
(`#RRGGBB`), `"description"` (at most 160 characters), `"welcome"` (welcome text for new
people, at most 600). When the name or any of these change, everyone connected gets
`server.updated {server: ServerInfo}`; a field missing there has been removed.

Since 3.0 (karar 0049) also `"source_url"` (where users get this server's source code) and
`"license"` (SPDX id, `"AGPL-3.0-or-later"`); clients show them under About (AGPL-3.0 §13).

Since 4.2 (§38) also `"created"`: when the server was set up (ms since the epoch), for the
apps' connection log; and the `features` `public_channels`, `channel_hide`, `saved`, `media`
and `stats`.

### 3.2 Account

| Method | Params | Reply | Notes |
|---|---|---|---|
| `auth.register` | `username, email, password, invite, device?` | `{pending: true, mail?}` or `{token, user}` | Sends a 6-digit code to the e-mail. Since 4.1 the mail goes out in the background and is tried again after a temporary refusal; `mail: "retrying"` (turned away for now, tried again for about 20 minutes) or `"failed"` (not sent: ask the server's admin) is added when the first try did not succeed within a few seconds. Since 1.1, when the server has e-mail checks off (`server.safety email_verify: false`) no code is sent: the account is verified, joined to the default channels and logged in at once (`{token, user}`, then `ready`). |
| `auth.verify` | `username, code, device` | `{token, user}` | Completes registration; logs in. Since 4.1 `username` may also be the e-mail address. |
| `auth.resend` | `username` | `{mail?}` | New code; at most one per minute. `mail` as for `auth.register` (4.1). Since 4.1 `username` may also be the e-mail address (an app told `unverified` after a login with the address asks with what was typed). |
| `auth.login` | `login` (username or e-mail), `password`, `device`, `totp?` | `{token, user, deletion_cancelled?}` | `unverified` if the e-mail is not verified yet (with e-mail checks off, since 1.1, such an account is verified and welcomed on login instead). With two-step login on and no `totp`: `totp_required`; a wrong code: `invalid_code`. `totp` may also be a recovery code. Logging in during an account's 7-day deletion wait cancels the deletion (`deletion_cancelled: true`). |
| `auth.resume` | `token` | `{user}` | Reconnect with a stored token. |
| `auth.logout` | — | `{}` | Revokes this connection's token. |
| `auth.reset_request` | `email` | `{}` | Always succeeds (does not reveal accounts). |
| `auth.reset` | `email, code, password` | `{}` | Sets a new password, revokes all tokens. |
| `auth.sessions` | — | `{sessions: [{id, device, created, last_seen, current}]}` | |
| `auth.revoke` | `session` | `{}` | Log out another device. |
| `account.update` | `locale` (BCP 47 tag, or `null` to clear) | `{locale}` | Since 4.0: the account's language (e-mails, phone notifications) and this connection's. All of the user's connections get `account.updated {locale}`. |

Until `auth.verify`, `auth.login` or `auth.resume` succeeds only `hello`, `ping` and `auth.*`
are accepted.

`ping` (since 1.1, any time, no params) replies `{}` at once. Clients send it every 20 s:
browsers cannot see WebSocket ping frames, so without it the server's 75 s idle timer
closed quiet web connections. The round trip is the client's "signal quality" (Ping in the
status bar). After a successful login or resume the server sends the `ready` event.

`device` is a human label ("Ümit's laptop").

### 3.3 Ready

```json
{"ev": "ready", "d": {
  "user": User,             // since 4.0 with "locale": the account's language tag or null
  "server": ServerInfo,
  "channels": [ChannelState, ...],
  "dms": [DmState, ...],
  "presence": [Presence, ...],
  "users": [User, ...],
  "voice": [{"room", "participants": [{user, muted, speaking}]}, ...],
  "emoji": [Emoji, ...],
  "roles": [ServerRole, ...],
  "categories": [Category, ...],
  "perms": int,
  "perm_list": [{bit, key, label, group, channel: bool}, ...],
  "safety": Safety
}}
```

Since 4.0, `voice_active: {room, call_id?} | null`: the voice room (or call) this login
session is still in after a dropped connection; resume it with `voice.resume` (§10.3).

Since 4.2, `stats: {users, online, channels, public_channels}` (§38.1) and, in each
`ChannelState`, `hidden: true` when the member hid the channel (§38.2).

`perms` is your server-wide permission bits (§14); each `ChannelState` carries `perms`, the
bits that apply to you in that channel. `perm_list` describes every bit so clients can
draw permission editors without hard-coding them. `Safety` is described in §15.

`ChannelState`: `{"channel": Channel, "role": Role, "members": [Member], "unread": int,
"mentions": int, "last_read": msg_id|null, "last_message": msg_id|null, "perms": int,
"write": {"mode": "everyone"|"managers"|"roles", "roles": [role_id]}}` (`write` since 1.2).

`DmState`: `{"user": User, "unread": int, "last_read", "last_message"}`.

`users` holds the profile (display name, avatar) of everyone who shares a channel or a
private conversation with you.

**Ordering (since 3.2).** After a successful login or resume, `ready` is the first event the
connection receives; events that happen while it is being built are held and sent right
after it, in order. The snapshot is gathered in pieces, so some of those events may already
be reflected in it: clients apply them on top (they are idempotent), except that a
`message.new` whose id is not greater than the conversation's `last_message` in `ready` is
already counted in `unread` and must not be counted again. Older servers could send events
before `ready`.

## 4. Objects

```
User      {id, username, display_name, about, avatar: url|null, role: "owner"|"member",
           roles: [role_id], bot?: true, deleted?: true}
Channel   {id?, name, kind: "text"|"voice"|"forum"|"stage", topic, created, members_count,
           category: id|null, position, slowmode: seconds, private: bool, tags: [string]}
           (id: the channel's stable id, unchanged by a rename; since 4.2)
ServerRole{id, name, color|null, icon|null, position, perms: int, hoist, mentionable,
           builtin: "everyone"|"moderator"|"admin"|null}
Category  {id, name, position}
Member    {user: username, role: Role, muted_until: ts|null}
Role      "manager" | "member"            (channel role)
Message   {id, target, from, text, ts, edited: ts|null, deleted: bool,
           reply_to: msg_id|null, attachments: [Attachment], reactions: [Reaction],
           thread?: msg_id, replies?: int, last_reply?: ts, pinned?: true,
           extra?: {voice?, poll?, forward?, title?, tags?}, poll?: Poll}
Attachment{id, url, name, size, mime, width|null, height|null}
Reaction  {emoji, users: [username]}
Presence  {user, status: "online"|"away"|"dnd"|"offline", message|null}
Emoji     {name, url}
```

- `id` of a message is a server-wide increasing integer; it orders history.
- `ts` is milliseconds since the Unix epoch (UTC).
- `target` is a channel name (`#general`) or, for private messages, `@username` of the
  other person. In events delivered to the recipient the target is the sender's `@name`.
- Channel names: `#` followed by 1–32 of letters, digits, `_`, `-`, `.`; case-insensitive.
- **Roles and permissions (since 1.0, §14).** `User.role` is only `owner` or `member`;
  everything else comes from server roles (`User.roles`) and their permission bits, with
  per-category and per-channel overrides. A channel's `manager` (`Member.role`) gets the
  channel-management bits in that channel. Moderation acts only on people ranked below
  you (the owner is above everyone; otherwise the highest role's `position` counts, and in
  a channel a manager is one step above a member of the same rank).
  0.9.1 servers had fixed server roles `admin`/`moderator`; 1.0 turns them into the
  built-in roles of the same names.
- `deleted: true` marks an account that was deleted and anonymised; its messages stay
  with the name `silinmis-ID` unless the person chose to delete them too.
- `thread` is set on replies inside a thread (the root's id). `replies` and `last_reply`
  appear on thread roots that have replies. Optional fields are omitted when empty.

## 5. Channels

| Method | Params | Reply |
|---|---|---|
| `channel.list` | — | `{channels: [Channel]}` |
| `channel.join` | `name, kind?, private?, category?, add_everyone?, write?, write_roles?` | `{state: ChannelState, presence: [Presence], users: [User]}` — creates the channel if it does not exist (needs the `CREATE_CHANNELS` bit); the creator becomes its `manager`. Since 1.2, for a new channel: `add_everyone: true` makes everyone who can see it a member at once (each gets `channel.joined`); `write` sets who may write (see `channel.update`). `kind` is `text` (default), `voice`, `forum`, `stage` or `ptt` (telsiz, since 3.1, §33; with `ptt_ttl?`). Private channels cannot be joined without `VIEW`. `presence` lists members who are online, `users` their profiles. |
| `channel.part` | `name` | `{}` |
| `channel.topic` | `name, topic` | `{}` — manage. |
| `channel.role` | `name, user, role` | `{}` — `role` is `manager` or `member`. Anyone who can manage may make a member a manager; taking it away needs more power than theirs. Other values are `bad_request`. |
| `channel.vip` | `name, user, on` | `{}` — since 5.3 (feature `vip`): gives or takes the channel's VIP mark (`Member.vip`), like IRC's +v. Who can manage the channel gives it, to managers too, not to guests. It opens nothing; apps list VIPs above everyone else online. |
| `channel.kick` | `name, user, reason?` | `{}` — manage, on people with less power. |
| `channel.ban` | `name, user, reason?` | `{}` — manage, on people with less power; also kicks. |
| `channel.unban` | `name, user` | `{}` — manage. |
| `channel.bans` | `name` | `{bans: [{user, by, reason, ts}]}` — manage. |
| `channel.mute` | `name, user, minutes` (0 = unmute) | `{}` — manage, on people with less power. |
| `channel.purge.preview` | `name, mode, …` (as `channel.purge`) | `{count, channels: [{name, count}]}` — how many messages a bulk delete would remove. `PURGE` (since 3.0). |
| `channel.purge` | `name, mode: "all"\|"last"\|"user"\|"range"`, `count?` (1–1000000) or `hours?` (mode `last`), `user?` + `all_channels?` (mode `user`), `from?, to?` (ms, mode `range`), `include_pinned?` (default false), `confirm?` (mode `all`: the channel's name, required) | `{deleted, files, channels: [{name, count}]}` — **bulk delete** (karar 0050 §L), `PURGE` in each channel (bots: scope `moderation`); in every mode, unless you are an administrator or the owner, messages of the owner and of people whose highest role is at least as high as yours are left alone (`last` counts the last messages you may delete). Messages are deleted for good with their files, search entries and reactions, 200 at a time with the database released in between; one purge per channel at a time (`rate_limited`). Everyone who can read the channel gets `channel.purged {target, count, by, filter}` and should drop the window's messages and load the newest page again. The audit log gets `channel.purge`. When the server setting `privacy.purge_notice` is on (default), a system message (`extra.system.kind = "purge"`) says who deleted how many. |
| `channel.update` | `name, topic?, slowmode? (0–21600 s), tags? (forum), private?, rename?, category?, write?, write_roles?` | `{channel: name}` — `MANAGE_CHANNEL`. Since 1.2 `write` is who may write: `everyone`, `managers` (read-only for all but those who manage the channel) or `roles` with `write_roles: [id]` (at least one). It only sets the `SEND` and `THREADS` bits of the channel's role overrides (@everyone denied, the roles allowed); members get `channel.write {name, write}`. Whoever has `MANAGE_CHANNEL` in a channel may always write there. `private: true` denies `VIEW` to @everyone in this channel and keeps the members who can still see it. Since 1.1: `rename` gives the channel a new name (messages, members and permissions stay; `conflict` if the name is taken or a voice room is in use; scheduled messages follow); `category` (id or null) moves it and needs `MANAGE_SERVER`. |
| `channel.delete` | `name` | `{}` — `MANAGE_CHANNEL`; members get `channel.left {reason: "deleted"}`. Since 1.1 nothing of the channel stays on the server (karar 0041): messages, threads, search index, files on disk, reactions, polls, pins, read marks, reminders, scheduled messages, reports, permissions, bans, webhooks and the audit rows that name it (under any of its earlier names). The audit log keeps one `channel.delete` row with who did it and no name. Clients drop the window. |
| `channel.reorder` | `categories?: [id], channels?: [{name, category: id\|null, position}]` | `{}` — `MANAGE_SERVER`. |
| `category.create` | `name` | `{category}` — `MANAGE_SERVER`. |
| `category.update` | `id, name` | `{}` |
| `category.delete` | `id` | `{}` — its channels move out of it. |
| `channel.perms` | `name` | `{overrides: [Override], category_overrides: [Override]}` — `MANAGE_CHANNEL`. |
| `channel.perms.set` | `name, kind: "role"\|"user", target: id, allow: int, deny: int` | `{}` — both 0 removes the override. |
| `category.perms` / `category.perms.set` | `id` (+ as above) | as above, for a category |

`Override`: `{kind: "role"|"user", target: id, allow: int, deny: int}`.

**Slow mode.** With `slowmode` set, a member may send one main-timeline message per that
many seconds (thread replies are free); a faster one gets `rate_limited` with the wait in
the message. Those with `MANAGE_CHANNEL` or `MANAGE_MESSAGES` are exempt.

Events: `channel.joined {state}` (to your own sessions), `channel.left {name, reason}`,
`member.joined {channel, member, user}`, `member.left {channel, user, reason}`,
`member.updated {channel, member}`, `channel.updated {channel, by}`, `channel.write {name, write}`
(since 1.2), `channel.renamed {old,
name, by}` (since 1.1; clients move the window and its settings),
`kicked {channel, by, reason}`, `banned {channel, by, reason}`, `categories.changed
{categories}`, `channels.moved {channels: [{name, category, position}]}` (only channels you
can see), `perms.changed {perms, channels: [{name, perms, private}]}` (yours changed: a
role, an override or a channel became private). Losing `VIEW` sends `channel.left {name,
reason: "access"}`; gaining it on a private channel joins you to it.

## 6. Messages

| Method | Params | Reply |
|---|---|---|
| `msg.send` | `target, text, reply_to?, thread?: msg_id, attachments?: [attachment_id], nonce?`, and since 1.0 one of `voice`, `poll`, `forward`; `title`, `tags` in forums | `{message}` — see *Message kinds* below. |
| `msg.edit` | `id, text` | `{}` — own messages only. |
| `msg.delete` | `id` | `{}` — own messages; manage in channels. |
| `msg.react` | `id, emoji` | `{}` |
| `msg.unreact` | `id, emoji` | `{}` |
| `msg.history` | `target, thread?: msg_id, before?: msg_id, limit? (≤100, default 50)` | `{messages: [Message]}` newest last. Without `thread`: the main timeline only. With `thread`: that thread's replies, plus `root`. |
| `msg.pin` | `id` | `{}` — manage in channels; either person in a private conversation. At most 100 per conversation; thread replies cannot be pinned. |
| `msg.unpin` | `id` | `{}` |
| `msg.pins` | `target` | `{messages: [Message]}` most recently pinned first |
| `emoji.list` | — | `{emoji: [Emoji]}` |
| `msg.search` | `query, target?, from?: username, before?: msg_id, limit? (≤50, default 25)` | `{messages: [Message]}` newest first. Only channels you are in and your own private conversations are searched. Every word must appear as a word prefix; case and Turkish letters are folded (`kayit` finds `Kayıt`). 2/second. |
| `typing` | `target, state: "active"|"done"` | no reply needed (`id` may be omitted) |
| `fun.send` | `target: "@user", kind: "nudge"\|"wink", name?` | `{delivered: bool}` — since 1.0.1. Shakes the other person's window (`nudge`) or plays an animation (`wink`, `name`: `balloon`, `confetti`, `hearts`, `applause`). Private conversations only; not stored; the other person gets `fun {target, from, kind, name?}` if online. 1/second. |
| `read.mark` | `target, id` | `{last_read}` |
| `msg.vote` | `id, options: [index]` | `{poll: Poll}` — one option unless the poll is `multi`; `[]` takes the vote back; `forbidden` after `ends`. |
| `msg.schedule` | `target, text, at: ts` | `{scheduled}` — sent at `at` (1 minute to 1 year ahead) as a normal message. |
| `msg.scheduled` | — | `{scheduled: [{id, target, text, at, created}]}` |
| `msg.scheduled.edit` | `id, text?, at?` | `{}` |
| `msg.scheduled.cancel` | `id` | `{}` |
| `msg.remind` | `id: msg_id, at: ts, note?` | `{reminder}` — at `at` the server's system account (`Magnup`) sends you a private message linking to it. |
| `msg.reminders` | — | `{reminders: [{id, message, note, excerpt, target, at}]}` |
| `msg.reminder.cancel` | `id` | `{}` |

**Message kinds (since 1.0).** Stored in `Message.extra`:

- **Voice message** — `voice: {duration: ms (≤ 5 min), waveform: [0–255, …] (≤ 64)}` with
  exactly one audio attachment. Needs `VOICE_MESSAGES`.
- **Poll** — `poll: {question (≤ 300), options: [2–10 strings ≤ 100], multi?: bool,
  anonymous?: bool, hours?: 1–720 (default 24)}`. Needs `POLLS`. Messages carry the
  current state in `Message.poll`: `Poll {question, multi, anonymous, ends, closed, voters,
  mine: [index], options: [{text, votes, who: [username]|null}]}`. Changes arrive as
  `poll.updated {id, target, poll}`.
- **Forward** — `forward: msg_id` of a message you can see. `extra.forward` keeps a copy:
  `{id, from, channel, ts, text, attachments, voice}`.
- **Forum post** — in a `forum` channel every main-timeline message needs `title`
  (1–100 characters) and may have `tags` (from the channel's `tags`); replies are threads.

Events: `scheduled.changed {scheduled}` (to your own sessions).

`message.new` goes to every participant's connections except the one that sent the
message (that connection gets the message in the reply). `nonce` is only included for the
sender's other devices. Edits, deletions and reactions are sent to all connections,
including the one that made them.

Events: `message.new {message, nonce?}`, `message.edited {id, target, text, edited}`,
`message.deleted {id, target}`, `reaction.updated {id, target, reactions}`,
`typing {target, user, state}`, `read.updated {target, last_read}` (to your own sessions —
this is how devices stay in sync), `thread.updated {target, id, replies, last_reply}`,
`message.pinned {id, target, pinned, by}`, `emoji.updated {emoji}` (to everyone).

**Threads.** `msg.send` with `thread` posts a reply under a message of the main timeline;
threads do not nest. Replies arrive as `message.new` with `message.thread` set; clients
show them in the thread view, not in the main timeline. Thread replies do not count
towards `unread`/`last_message`. Each reply or deletion in a thread also sends
`thread.updated` with the new count.

**Custom emoji.** Server admins add them in the web admin panel. In text and reactions an
emoji is written `:name:` (2–32 of `a-z`, `0-9`, `_`); clients replace it with the
picture from `emoji` and leave unknown names as text.

Text: at most 4000 characters. Formatting uses the same codes as IRC (bold `\x02`,
italic `\x1D`, underline `\x1F`, strike `\x1E`, monospace `\x11`, colour `\x03`), so the
same renderer serves both worlds. Attachments must have been uploaded by the sender.

A message to `@user` creates the private conversation on first use.

## 7. Presence and profile

| Method | Params | Reply |
|---|---|---|
| `presence.set` | `status, message?` | `{}` |
| `profile.get` | `user` | `{user}` |
| `profile.set` | `display_name?, about?` | `{user}` |

Events: `presence {presence}`, `profile.updated {user}`. Presence is shared with users
who share a channel or a private conversation with you.

## 8. Invites (the `INVITE` permission)

| Method | Params | Reply |
|---|---|---|
| `invite.create` | `uses? (default 1), hours? (default 168)` | `{invite: {code, uses_left, expires}}` |
| `invite.list` | — | `{invites: [...]}` |
| `invite.revoke` | `code` | `{}` |

## 9. HTTP API

All upload endpoints need `Authorization: Bearer TOKEN`.

- `POST /api/upload` — body is the raw file; headers `Content-Type` and
  `X-Filename` (percent-encoded). Reply `{"attachment": Attachment}`. Larger than
  `max_upload_bytes` → `413`.
- `POST /api/avatar` — an image (PNG, JPEG, WebP, GIF); the server crops it to a square
  and stores 256×256 PNG. Reply `{"user": User}`; `profile.updated` is sent to others.
- `GET /media/f/ID/NAME` — uploaded file. Images may be shown inline.
- `GET /media/a/HASH.png` — avatar.
- `GET /media/e/HASH.png|gif` — custom emoji.
- `GET /media/b/HASH.png|jpg` — server logo and banner (since 1.5).
- `GET /api/info` — `ServerInfo` (no auth).
- `POST /api/hooks/ID/SECRET` — incoming webhook (no other auth; the secret is in the
  address). The message appears in the webhook's channel from its own account. Bodies
  (since 1.6, karar 0047): Magnup `{"text", "embeds"?}`; Discord `{"content"?, "embeds"?}`;
  Slack `{"text", "attachments"?, "blocks"?}` (attachments become cards, `<url|label>`
  links become markdown); AzuraCast's "now playing" web hook (a "🎵 Şimdi çalıyor" card
  with the cover; "🔴 Canlı yayın" when a live show starts; the same song is not posted
  twice, reply `{"skipped": "same song"}`). Cards go to `extra.embeds` (format and limits:
  karar 0047 §2); a card-only message gets the first card's title as its text. Reply
  `{"id": msg_id}`; unrecognised body `400` (the message lists the formats), unknown hook
  `404`, more than 5/second `429`.

### 9.1 Bots

A bot is an account of its own, created by a server admin in the web admin panel, with a
permanent token instead of a password. It connects exactly like an app: `hello`, then
`auth.resume {token}`, and receives `ready` and every event of the channels it is in.
Bots cannot log in with a password. In `User` objects bots and webhooks have `bot: true`;
clients show a BOT tag. Generating a new token closes the bot's open connections.

### 9.2 Server identity (since 1.5, karar 0046)

`/api/admin/brand` (owner or `ADMIN`): `GET` → `{name, color, description,
welcome, icon, banner}`; `POST` JSON `{color, description, welcome}` (empty clears);
`POST /api/admin/brand/icon` and `/api/admin/brand/banner` with the image (PNG, JPEG, WebP,
GIF; at most 10 MB) as the body, an empty body removes it. The logo is cut to its centre
square and stored as 512×512 PNG; the banner must be at least 600×200 and is stored as JPEG
at most 1920×1080. Each change is written to the audit log as `brand.update`.

## 10. Voice and video rooms

Voice rooms are channels with `kind: "voice"`. Media flows over WebRTC between the
client and the server's SFU; the server never decodes or mixes, it forwards each
participant's Opus and VP8 streams to the others.

| Method | Params | Reply |
|---|---|---|
| `voice.join` | `room, caps?` | `{ice_servers: [{urls, username, credential}], participants, trickle}` — `caps` and `trickle` since 4.0 (§10.3) |
| `voice.resume` | `room, caps?` | `{room, ice_servers, participants, trickle, call_id?}` — since 4.0: the same session takes its place back after a dropped connection (§10.3) |
| `voice.offer` | `room, sdp, tracks?: {mid: "audio"\|"camera"\|"screen"}` | `{sdp}` — the SFU's answer |
| `voice.answer` | `room, sdp` | `{}` — answer to a server-initiated offer |
| `voice.candidate` | `room, candidate` | `{}` — optional since 4.0 (the server is ICE-lite) |
| `voice.mute` | `room, muted` | `{}` |
| `voice.media` | `room, camera?: bool, screen?: bool` | `{}` — tells the others whether your camera / screen is on |
| `voice.leave` | `room` | `{}` |
| `voice.hand` | `room, up?: bool` | `{}` — stage rooms: raise or lower your hand. |
| `voice.diag` | `room` | Connection diagnostics (since 4.2.3, §10.6): what the server received from you and forwarded to you. |
| `voice.moderate` | `room, user, action` | `{}` — `VOICE_MODERATE`. `action`: `speaker` / `audience` (stage rooms), `mute`, `unmute`, `kick`. Mute and kick only on people ranked below you. The person removed gets `voice.kicked {room, by}`. |
| *event* `voice.moved` | `room` | Since 5.4, to the connection left behind when the same person goes into a room with another device or tab: its sound and microphone are over, and it must not join again by itself. |

**Flow.** `voice.join` → the client creates a peer connection with its microphone and two
send-only video transceivers (camera, screen; no track until switched on) and sends
`voice.offer` with `tracks` naming each line (the server corrects a label that does not fit
the line's kind or repeats one: the first audio line is `audio`, the second `screenaudio`,
the first video `camera`, the second `screen`) → the server answers. A camera or screen is
switched on and off with `replaceTrack` on the client and `voice.media`; no renegotiation
is needed. When others join, the server adds send-only lines and renegotiates with the
`voice.offer` event `{room, sdp, streams: {mid: username}, tracks: {mid: {user, kind}}}`;
the client answers with `voice.answer`. Events: `voice.state {room, participants: [{user,
muted, speaking, camera, screen, speaker, hand, forced, reconnecting?}]}`, and since 4.0
`voice.speaking {room, user, on}` (§10.3).

**Tracks.** `tracks` may also name `"screenaudio"`: the sound of a shared screen. It is
forwarded even while the microphone is muted.

**Permissions.** Joining needs `CONNECT`; talking `SPEAK`, camera `VIDEO`, screen `SCREEN`
(the server drops media you may not send). `forced: true` means a moderator muted you;
only a moderator can lift it.

**Stage rooms** (`kind: "stage"`). Only speakers talk; everyone else listens. Those with
`VOICE_MODERATE` join as speakers and can bring people up (`voice.moderate speaker`) or
send them back (`audience`); listeners ask with `voice.hand`.

**Transport.** The server is ICE-lite on one port: UDP, and the same port over TCP
(ICE-TCP, RFC 6544 passive candidates with RFC 4571 framing) for networks that block UDP.
`ice_servers` holds the server's own TURN server (UDP and TCP, port 3478 by default; since
4.2 also over TLS, §10.4) with short-lived credentials (HMAC-SHA1, valid 12 hours). It
relays only to the server's SFU. Video keyframe requests (PLI/FIR) are passed back to the
sender.

### 10.1 One-to-one calls

A call uses a private room named `call:ID` that only its two people may join.

| Method | Params | Reply |
|---|---|---|
| `call.start` | `user, video?: bool` | `{id, room, from, to, video, online}` — the other person must not be in a call; before 4.0 they also had to be online (since 4.0 their phones ring, §10.3; `online` since 4.0). Since 1.2 `forbidden` when they do not take calls from me (their `privacy.calls`, or a block either way). |
| `call.accept` | `id` | `{room, video}` |
| `call.decline` | `id` | `{}` |
| `call.end` | `id` | `{}` — hang up, or stop calling |

Events: `call.ringing {id, room, from, to, video}` (to the callee's devices),
`call.state {id, room, state: "ringing"|"active"|"answered_elsewhere"|"ended", reason?}`.
After `active` both sides use `voice.join`/`voice.offer` with `room` (since 4.0 the caller
may join while it rings, §10.3). A call that is not answered within 45 seconds (30 before
4.0) ends as `missed`; leaving the room ends it for both. When a
call ends the server writes a short record into the private conversation
(`📞 Sesli arama · 3:12`, `📞 Cevapsız sesli arama`, …).

### 10.2 Who may call, blocking (since 1.2)

| Method | Params | Reply |
|---|---|---|
| `privacy.set` | `calls?: "everyone"\|"contacts"\|"nobody"` | `{privacy: {calls}}` — `contacts`: people who wrote to me in private (call records do not count). |
| `user.block` | `user` | `{blocks: [username]}` |
| `user.unblock` | `user` | `{blocks: [username]}` |

`ready` carries `blocks: [username]` and `privacy: {calls}`; my other devices get
`blocks.changed {blocks}` and `privacy.changed {calls}`. Between two people where one
blocked the other: private `msg.send` is `forbidden` (the blocked one reads "could not be
delivered"), `call.start` is `forbidden`, `fun.send` replies `{delivered: false}` to the
blocked one, typing and phone notifications are not sent. Channel messages still arrive;
clients fold them. The blocked person is not told.

### 10.3 Calls and rooms in 4.0 (karar 0053 §B)

All of this is additive within `magnup/1`: 3.x clients keep working (see *Older clients*).

**Joining.** `voice.join` takes `caps?: [string]`, what the client can do. The Magnup apps
send `caps: ["queue"]`:

| Cap | Meaning |
|---|---|
| `"queue"` | The client queues signalling (it never applies a server `voice.offer` before the answer to its own offer, nor two offers at once). The server may then send its `voice.offer` for the others' lines as soon as the reply to the client's `voice.offer` has gone out, without waiting for ICE and DTLS. Without it the server waits until the connection is up, as before. |

Any cap marks a 4.0 client: it reads `voice.speaking` and the server stops sending it whole
`voice.state` frames for speaking changes. (`features: ["early", "speaking"]` is accepted
as a synonym: `early` = `queue`; `speaking` alone only switches to `voice.speaking`.) The
join reply adds `trickle: false`: the server does not need `voice.candidate` (below);
clients may stop sending candidates.

The server never sends a `voice.offer` event before the reply to the client's latest
`voice.offer`, whatever the caps.

**Speaking.** Event `voice.speaking {room, user, on: bool}`, sent only to the people in the
room (including the speaker), about 0.4 s after speech starts or stops. Speaking changes no
longer go to the channel's members as `voice.state`; `voice.state` is still sent to
everyone who sees the room on joins, leaves, mute, camera/screen, hand and moderation
changes, and its `speaking` field is kept up to date (it is the value at that moment).
Participants without caps get a `voice.state` (only they, only in the
room) on each speaking change, so 3.x apps in the room still show who talks; people who
see a room from outside no longer see its speaking rings.

**Pictures one does not show.** In `voice.layers` a level may be `"off"`:
`{room, caps: {"ayse|camera": "off"}}`. The server stops forwarding that picture to this
viewer and leaves it out of the viewer's bandwidth budget; any other level turns it on
again (it starts on the next keyframe, which the server asks for). Apps send `"off"` for
pictures that are scrolled away, minimised or in the background.

**Audio first.** The server chooses each viewer's video from its bandwidth estimate and
the measured bitrate of each incoming layer (no longer fixed guesses). Audio is taken off
the budget first; then every picture gets its lowest layer while the budget lasts,
screens before cameras; a picture that does not fit is **paused** for that viewer (nothing
is forwarded; the client keeps showing its last frame or a placeholder). A paused picture
comes back when the estimate has 15 % headroom for it, not sooner than 3 s later. Single
stream video (no simulcast) can be paused too.

**Opus DTX.** The server's answer carries `usedtx=1` in the Opus `fmtp`: senders that
honour it (browsers, libwebrtc) send about one packet every 400 ms during silence. A muted
client may also stop sending audio altogether (`replaceTrack(null)` or `enabled=false`
with DTX); the server needs no packets while muted.

**Candidates.** The server is ICE-lite and learns the client's addresses from its
connectivity checks, so `voice.candidate` is optional; it is still accepted (and checked
without the database).

**Network changes and dropped connections.** When a client's WebSocket closes, its place
in the room, its peer connection and its call are kept for 30 s (`voice.resume_seconds`
on the server). Meanwhile its entry in `voice.state` carries `reconnecting: true`, and the
server sends it no offers. On a new connection of the **same login session**:

- `ready` carries `voice_active: {room, call_id?}` (or `null`) when that session is in a
  room;
- `voice.resume {room, caps?}` takes the place back: reply `{room, ice_servers,
  participants, trickle, call_id?}` (read like a join reply); an error means the place is
  gone (expired): join again; `voice.state` follows for the others;
- then the client sends a full `voice.offer` on its existing peer connection with an ICE
  restart (new `ice-ufrag`/`ice-pwd`, same DTLS fingerprint). The server answers it on the
  same server-side connection: DTLS, the server's lines (and their mids) and the bandwidth
  estimate carry on, and any server offer the client did not answer is offered again
  afterwards. An offer with a different DTLS fingerprint is a new peer connection and
  replaces the old one, as before.

The same re-offer works without a dropped WebSocket (a client that sees ICE `disconnected`
or `failed`, or a Wi-Fi ↔ mobile switch, restarts ICE at once). The server drops a peer
connection whose ICE has been disconnected for 20 s (15 s before 4.0) unless its WebSocket
is gone and the 30 s are still running. A different session (another device) cannot
resume: `not_found`; it joins as usual. A client that does not resume within 30 s is
removed and its call ends (`ended`), as before.

**One-to-one calls.**

- The caller may `voice.join` the call's room (and offer, and connect) while it is still
  ringing; nothing is forwarded until the other person answers and joins. The callee may
  join only after `call.accept` (`not_found` before). Leaving the room while it rings
  cancels the call (`cancelled`).
- `call.start` no longer needs the other person online. Its reply adds `online: bool`
  (whether they have a connection right now). `not_found` only when they have neither a
  connection nor a registered phone. At most 5 `call.start` per minute per person
  (`rate_limited`).
- A call rings for 45 s (was 30) before it ends as `missed`.
- When a connection logs in while a call rings for that person, it gets `call.ringing`
  right after `ready` (and the caller's other connections `call.state ringing`), so an app
  opened from a notification can answer with `call.accept` / `call.decline`.
- After `call.accept` everyone in the room gets a fresh `voice.state` (the caller may
  already be in it).

**Call notifications.** When a call starts, every phone of the callee whose session has
no open connection (`push.register`, §13) gets a high-priority push, unless the callee is
on "do not disturb" on a connected device or muted the private conversation with the
caller in their inbox (blocks and `privacy.calls` are checked before). Payload, all values
strings:

```json
{"type": "call", "call_id": "12", "from": "ayse", "from_name": "Ayşe", "video": "true",
 "server": "https://chat.example.com", "server_name": "Example"}
```

When the call stops ringing (cancelled, missed, declined, or answered on another device:
`reason` is `cancelled`, `missed`, `declined`, `ended`, `answered_elsewhere`), the phones
that were rung get

```json
{"type": "call_end", "call_id": "12", "reason": "cancelled", "server": "https://chat.example.com"}
```

The phone that answered is not sent `call_end` (it is matched by its session).

Since 4.1 both carry `mac`, an HMAC under the phone's own call key, and 4.1 apps act only
on a push whose `mac` checks (§36).

- FCM: the server sends `POST {push_gateway}/v1/wake {"token", "call": {...}}`; the
  gateway passes the object as the FCM **data** message (`android.priority: HIGH`,
  `ttl: 60s`, `collapse_key: "call<ID>"`, so an undelivered ring is replaced by its end).
  The gateway accepts only the keys above, string values of at most 200 characters, and
  20 call messages per phone per minute. An older gateway ignores `call` and sends its
  content-free wake-up `{"w": "1"}`; the app then connects and gets `call.ringing` after
  `ready`.
- UnifiedPush: the JSON object is the body, encrypted (RFC 8291) when the phone gave Web
  Push keys, with `TTL: 60`, `Urgency: high` and `Topic: call<ID>`.
- WNS (4.2, §37): like FCM, through the gateway, with `"kind": "wns"` and the account's
  language; the gateway shows an incoming-call toast and removes it at `call_end`.

Unlike message wake-ups, a call notification carries who calls (the incoming-call screen
must show it before the app connects): the push service (Google, or the UnifiedPush
distributor when no keys were given) can see the caller's name and the server's address.

**Transport details.** TCP media (ICE-TCP) and TURN-over-TCP now have a bounded queue per
connection: a client that does not read fast enough loses packets (as on a congested UDP
path) instead of slowing the server. Audio packets are held at most 3 packets for
reordering (was 15, which turned one lost packet into a 300 ms gap); since 4.2 not at all
(§10.4).

**Older clients (3.x).** They send no `caps`: they get `voice.state` for speaking
changes while in a room, server offers only once connected, and everything else as
before. They do not know `voice.resume`: after a reconnect they join again with
`voice.join` (which replaces the kept place at once) or, if they do not, their place is
removed after 30 s instead of at once.

### 10.4 Call quality in 4.2 (karar 0061 §A)

All additive within `magnup/1`; 4.0 and 4.1 apps and servers work with it unchanged.

**Picture orientation.** The SFU negotiates the RTP header extension
`urn:3gpp:video-orientation` (CVO) on every video line, both directions, and forwards
each frame's value to the viewers. A phone's libwebrtc that sees CVO accepted does not
rotate its pictures itself, it tags them; before 4.2 the tag was dropped and a portrait
camera showed sideways. Viewers rotate as the tag says (browsers and libwebrtc do).

**Audio forwarding.** Audio frames are forwarded as they arrive, without waiting for a
missing one (they were held for up to 3 packets); a late packet is still forwarded. The
listener's jitter buffer orders by RTP timestamp.

**Connection quality.** The server measures each participant's peer connection (round
trip, packet loss in both directions, ICE) and tells the room:

- event `voice.quality {room, user, quality}`, `quality`: `"good"` | `"medium"` |
  `"poor"`, to everyone in the room (including the person) when it changes;
- `voice.state` participants carry `quality` once it is known.

Levels: poor at 8 % loss or 500 ms round trip (or ICE disconnected), medium at 2 % or
250 ms, good below; loss and round trip are smoothed over a few seconds, and a level
other than poor is reported only after two reports in a row (every 2 s). Apps show it
next to each participant; older apps ignore the event.

**TURN over TLS.** `ice_servers` from `voice.join` / `voice.resume` may also list
`turns:DOMAIN:PORT?transport=tcp` (only when the server has a domain): TURN (RFC 5766)
over TLS for networks that let only HTTPS through. With `tls.mode = "auto"` it is the
HTTPS port (443): the server tells TURN from HTTP by the first byte after the TLS
handshake (0x00/0x01 is STUN). Behind a proxy that holds 443 the operator may open
`voice.turn_tls_port` with the domain's certificate files. Clients use the URLs as given;
a client that does not know `turns:` ignores it.

**Calls to closed apps.** The `call.start` reply adds `push: bool`: false when the callee
has no phone that can be rung while the app is closed (none registered, or every one is
out of reach: see `call_push`, §13). The call still starts (their open apps ring); apps
tell the caller it may not reach them.

**Redundant audio (4.2.1).** The server offers RED (RFC 2198, `red/48000/2`, payload type 63)
on audio lines, with `a=fmtp:63 111/111` and first in the list, so libwebrtc senders send
redundant audio. Listeners that accept RED get every audio packet with the two frames before
it; listeners without RED get plain Opus. A muted microphone is still forwarded for 300 ms
(its closing silence). Nothing changes for clients: RED is negotiated by the SDP alone.

### 10.5 Calls on several devices (4.2.1)

All additive within `magnup/1`; older apps and servers work with it unchanged.

- **The call's devices.** Each side of a call talks on one device: the caller on the login
  session that sent `call.start`, the callee on the session that sent `call.accept`. Only
  those may use the call's room (`voice.join`, `voice.resume`, …); another device of the same
  person gets `not_found`. (Before, the caller's second device joined on `active` and the
  server's one-room-per-person rule pushed the device that called out of the call.)
- **`active` to the calling device only.** After `call.accept` the caller's device gets
  `call.state active`; the caller's other devices get `call.state answered_elsewhere`
  (meaning: the call goes on on another device; apps stop showing it).
- **`call.accept` again.** The device that answered gets the same reply `{room, video}` if it
  asks again: a second tap, or a reply lost with the connection (from a new connection of the
  same session, once the old one is closed). Another open connection of the same session (a
  second browser tab) still gets `conflict`.
- **Back after `ready`.** A connection of a call's device whose call was answered while it was
  away, and which is not in the call's room, gets `call.state {id, room, state: "active",
  video}` right after `ready` (it joins); a ringing call is repeated as before (§10.3).
- **Nobody came.** An answered call ends (`ended`, reason `ended`) when its two people are not
  both in its room `voice.resume_seconds` (30 s) after the answer.

### 10.6 Connection diagnostics (4.2.3)

Additive within `magnup/1`; servers before 4.2.3 answer `voice.diag` with `bad_request`
(unknown method) and apps then do without it.

`voice.diag {room}` may be sent only from the connection that is in `room` (anything else:
`bad_request`, like `voice.answer`). It answers what the server's SFU counted on the asker's
own peer connection, and counts only for the others in the room — never their addresses:

```json
{"room": "call:12", "server_version": "4.2.3", "peer": true,
 "you": {"age_ms": 41000, "ice_state": "connected", "ice_connected_ms": 310,
         "dtls": true, "dtls_connected_ms": 480,
         "candidate": {"protocol": "udp", "address": "203.0.113.x:40211", "scope": "public"},
         "packets": {"stun": 40, "dtls": 6, "rtp": 1830, "rtcp": 52, "other": 0},
         "rtp_streams": [{"ssrc": 305419896, "pt": 63, "packets": 1830, "bytes": 190000}],
         "audio": {"frames": 1828, "bytes": 170000, "dropped": 0},
         "video": {"frames": 0, "bytes": 0},
         "to_others": [{"user": "burak", "audio": 1820, "video": 0}],
         "to_you": {"audio": 1790, "video": 0},
         "sent": {"packets": 2100, "bytes": 260000},
         "red": true, "codecs": "audio: 63 red/48000/2, 111 opus/48000/2; video: 96 VP8/90000",
         "muted": false, "may_speak": true,
         "lines_in": [{"mid": "0", "label": "audio"}],
         "lines_out": [{"mid": "4", "user": "burak", "label": "audio", "state": "open"}],
         "pending_offer": false},
 "others": [{"user": "burak", "muted": false, "dtls": true, "audio_frames": 1795,
             "video_frames": 0, "to_you": {"audio": 1790, "video": 0}}]}
```

- `peer: false` (and no `you` / `others`): in the room, but no peer connection yet (no
  `voice.offer` answered, or it was closed).
- `packets`: datagrams the server accepted on this connection, told apart by their first
  byte (RFC 7983). `rtp_streams`: incoming RTP per SSRC and payload type (at most 16; header
  fields, readable before decryption). `audio` / `video`: media frames that came out of
  them after SRTP decryption; `audio.dropped`: not forwarded (muted, or no right to speak).
  RTP packets without frames mean the server cannot decrypt or does not know the line.
- `to_others`: your frames forwarded to each viewer; `to_you` (in `you`): frames forwarded to
  you from everyone; `to_you` (in an entry of `others`): that person's frames forwarded to you.
- `candidate`: the protocol and the address the latest packet came from (an ICE-lite server's
  view of the selected pair), with the last part of the address hidden (`x`); `scope`:
  `public`, `private`, `cgnat`, `loopback`, `link-local`.
- `codecs` / `red`: what the latest negotiation agreed on.
- Counters start with the peer connection and are not reset; apps compare two replies.

## 11. Limits

Defaults (configurable): 20 requests/second per connection with bursts of 40;
`msg.send` 5/second; `msg.search` 2/second; webhooks 5/second each; uploads 25 MB each,
1 GB per user; 10 connections per user.
Exceeding a limit returns `rate_limited`.

Since 3.2 (karar 0052 §C), failed logins are limited beyond the connection:
`auth.login` answers `rate_limited` for 15 minutes after 20 wrong passwords from one address
(the admin panel's login counts too, HTTP 429); a two-step code (`totp`, also in
`account.2fa.disable`, `account.2fa.recovery`, `account.delete`) answers `rate_limited` after
10 wrong codes for the account within 15 minutes; the password asked again by
`account.passkey.begin`, `account.2fa.*` and `account.delete` likewise after 10 wrong ones.
`auth.register` answers `rate_limited` when a code went to the same e-mail address less than a
minute ago. Since 4.1, wrong e-mailed codes (`auth.verify`, `auth.reset`) count per account
across new codes (10 in 15 minutes, 30 a day) and per address together with wrong passwords;
over the limit they answer `rate_limited` and no new code is sent. Per-address limits count an
IPv6 address by its /64. A two-step code is accepted once. `auth.logout` closes every
connection of the session; a game ticket (`auth.game`) ends with the session that asked for it
and its connection may use no other `auth.*` method. A connection that does not read its events is closed once 10 000 frames wait for
it; apps reconnect and resume as after any drop.

## 12. Versioning

The `protocol` string in `hello` is `magnup/1`. New methods, events and fields may be added
within `magnup/1`; removals or changed meanings need `magnup/2`. Servers list optional
capabilities in `features`.

## 13. Phone notifications (since 1.0)

A phone gives each server it is logged in to a **wake-up address**; the server sends a
wake-up **without content** when the person has no open connection and something
concerns them (a private message, a mention of `@name`, `@herkes`/`@everyone`/`@here` from
someone allowed to use them, or a reply to their message), unless the conversation is muted
in their inbox (§17.1, since 3.2). The phone then fetches the messages itself.

| Method | Params | Reply |
|---|---|---|
| `push.register` | `kind: "fcm"\|"unifiedpush"\|"wns"\|"webpush", target, p256dh?, auth?, device?, call_key?` | `{device: id, key, call_mac?}` — one address per session; logging out removes it. `call_key` (4.1, §36): the phone's key for authenticating call notifications; `call_mac: true` says the server will sign them. `target` is the FCM token, the UnifiedPush endpoint (`https://`) or (4.2, §37) the Windows app's WNS channel URI (`https://*.notify.windows.com/...`). With `p256dh` and `auth` (Web Push keys) UnifiedPush bodies are encrypted (RFC 8291, `aes128gcm`). |
| `push.unregister` | `device?` | `{}` — without `device`: this session's address. |
| `push.vapid` | — | `{key}` — since 4.2.3 (§40): the server's VAPID public key (uncompressed P-256 point, unpadded base64url), the `applicationServerKey` a browser subscribes to before `push.register {kind: "webpush"}`. |
| `push.status` | — | `{registered, call_push, gateway}` — since 4.2: what `push.register` would say now about this session's address (`call_push: "none"` when it has none); `gateway`: the server has a push gateway set. |

Since 4.2 the `push.register` reply adds `call_push`: whether a call can ring this
address while the app is closed. `"ok"`; `"no_gateway"` (no push gateway set; FCM and WNS
addresses cannot be reached); `"no_fcm"` / `"no_wns"` (the gateway has no Firebase key /
WNS credentials); `"unreachable"` (the server cannot reach its gateway); `"unknown"` (a
gateway before 4.2, or not checked yet). UnifiedPush addresses are always `"ok"` (the
server sends to them directly). Apps show the person when calls cannot ring their phone.
The server learns it from the gateway's `GET /v1/status` (4.2 gateways:
`{"fcm": bool, "wns": bool, "version"}`, asked every ten minutes) and from wake-up answers:
a 4.2 gateway answers `503 {"error": "fcm"}` when it has no Firebase key (before: `502`).

Delivery: at most one wake-up per phone in 10 seconds; messages wait in the phone's queue
for 24 hours. FCM wake-ups go to the server's push gateway (`push_gateway` setting,
default `https://push.magnup.com`) as `POST /v1/wake {"token"}`; the gateway passes a data
message `{"w": "1"}` to FCM. UnifiedPush wake-ups go straight to the endpoint (`TTL`,
`Urgency: high`). WNS wake-ups (4.2) go to the gateway too (§37). A `404`/`410` answer makes
the server forget the address.

Since 4.0 an incoming call is also sent to phones, with the caller's name (not content-free;
§10.3).

`POST /api/push/pending` with `Authorization: Push DEVICE.KEY` returns and empties the
queue: `{"server": name, "items": [{id, target, dm: bool, from, text (≤ 300, no
formatting), ts}]}`. Messages deleted or no longer visible are left out. Unknown device:
`404` (register again); wrong key: `401`.

## 14. Permissions (since 1.0)

Bits (`perm_list` in `ready` describes them):

| Bit | Key | Bit | Key | Bit | Key |
|---|---|---|---|---|---|
| 0 | `VIEW` | 9 | `MUTE` | 18 | `VOICE_MODERATE` |
| 1 | `SEND` | 10 | `KICK` | 19 | `INVITE` |
| 2 | `THREADS` | 11 | `BAN` | 20 | `AUDIT` |
| 3 | `ATTACH` | 12 | `MANAGE_CHANNEL` | 21 | `MANAGE_SERVER` |
| 4 | `EMBED` | 13 | `MANAGE_ROLES` | 22 | `CREATE_CHANNELS` |
| 5 | `REACT` | 14 | `CONNECT` | 23 | `POLLS` |
| 6 | `EMOJI` | 15 | `SPEAK` | 24 | `VOICE_MESSAGES` |
| 7 | `MENTION_ALL` | 16 | `VIDEO` | 25 | `REPORTS` |
| 8 | `MANAGE_MESSAGES` | 17 | `SCREEN` | 26 | `ADMIN` |
|  |  |  |  | 27 | `EVENTS` (1.3, in @everyone) |
|  |  |  |  | 28 | `MANAGE_EVENTS` (1.3, in Moderatör) |
|  |  |  |  | 29 | `GAMES` (1.4, in @everyone) |
|  |  |  |  | 30 | `MANAGE_GAMES` (1.4, in Moderatör) |
|  |  |  |  | 31 | `PURGE` (3.0, nobody by default; channel-scoped) |

Bit 31 needs care in JavaScript: `|` and `&` work on signed 32-bit numbers there. Add bits
with `+` (each bit once) and test them with `Math.floor(perms / bit) % 2`.

**Effective permissions in a channel**, in order: the `@everyone` role (id 1) ∪ the
person's roles → category overrides → channel overrides (@everyone, then roles: denies
before allows, then the person) → `manager` adds the channel-management bits. Without
`VIEW` the result is 0. `ADMIN` (and the owner) has every bit everywhere.

| Method | Params | Reply |
|---|---|---|
| `role.list` | — | `{roles: [ServerRole], perm_list}` |
| `role.create` | `name, color?, perms?, hoist?, mentionable?` | `{role}` — `MANAGE_ROLES`; only bits you have yourself; at most 100 roles. |
| `role.update` | `id, name?, color?, icon?, perms?, hoist?, mentionable?` | `{role}` — only roles below your highest; the bits you add or remove must be ones you have. |
| `role.delete` | `id` | `{}` — not @everyone. |
| `role.reorder` | `ids: [id]` (top first) | `{}` |
| `role.assign` | `id, user, on?: bool (default true)` | `{}` — on people ranked below you. |
| `audit.list` | `before?: id, actor?: username, action?, limit? (≤ 200, default 50)` | `{entries: [{id, ts, actor, action, target, data}]}` — `AUDIT`. |

Events: `roles.changed {roles}`, `profile.updated {user}` when someone's roles change.
Every moderation and administration act is written to the audit log (kept `audit_days`,
default 90).

## 15. Safety (since 1.0)

`Safety` in `ready` and `safety.changed`: `{verification: "none"|"rules"|"age"|"both",
verify_minutes, rules, rules_accepted: ts|null, joined: ts, exempt: bool,
require_2fa_admins: bool, email_verify: bool, default_channels: [name], open_reports: int}`
(`email_verify` and `default_channels` since 1.1).

- `rules`: until you accept the server rules, sending is refused with `verification`.
- `age`: new accounts wait `verify_minutes` before they can send. People with a role are
  exempt.

| Method | Params | Reply |
|---|---|---|
| `server.rules` | — | `Safety` |
| `server.rules.accept` | — | `Safety` |
| `server.safety` | `verification?, verify_minutes?, rules?, require_2fa_admins?, audit_days?, email_verify?, default_channels?` | `{}` — `MANAGE_SERVER`. `email_verify: false` lets new accounts in without a code; `default_channels` (at most 10) are joined by every new account and created if missing. `require_2fa_admins` can only be turned on by someone whose own two-step login is on. |
| `report.create` | `reason, note?` and `message: id` or `user` | `{report}` — `reason`: `spam`, `harassment`, `hate`, `nsfw`, `violence`, `impersonation`, `other`. |
| `report.list` | `status?: "open" (default)\|"resolved"\|"dismissed"\|"all"` | `{reports}` — `REPORTS`; newest 200. |
| `report.resolve` | `id, status: "resolved"\|"dismissed", outcome?` | `{}` |

Events: `reports.changed {open}` (to those with `REPORTS`), `safety.changed {safety}`.

## 16. Account security and data (since 1.0)

| Method | Params | Reply |
|---|---|---|
| `account.status` | — | `{two_factor: bool, recovery_left, delete_at: ts\|null}` |
| `account.2fa.setup` | — | `{secret, uri}` — `otpauth://` for an authenticator app (TOTP, SHA-1, 6 digits, 30 s). |
| `account.2fa.enable` | `code`, `password` (since 4.1) | `{recovery: [10 codes]}` — shown once. Since 4.1 without `password`: `password_required`; a wrong one: `unauthorized` (limited per account like other password checks). |
| `account.2fa.disable` | `password, code` | `{}` |
| `account.2fa.recovery` | `password, code` | `{recovery}` — new codes, old ones stop working. |
| `account.export` | — | `{url, size, expires}` — a ZIP of your profile, messages, private conversations, files and avatar, downloadable for 24 hours. Once a day. |
| `account.delete` | `password, code?, delete_messages?: bool` | `{…status}` — the account is removed after 7 days; logging in before then cancels it. By default messages stay, anonymised; `delete_messages: true` removes them too. The only owner cannot delete their account. |
| `account.delete.cancel` | — | `{…status}` |

When `require_2fa_admins` is on, people with administrative bits must turn on two-step
login before using them (`totp_required`).

## 17. Inbox (since 1.3)

Messages that mention me (`@me`, `@everyone`, `@here`), replies to my messages, replies in
threads I started, and private messages, from everything I can see, newest first.

| Method | Params | Reply |
|---|---|---|
| `inbox.list` | `before?: id, limit? (≤ 100)` | `{items: [{kind: "mention"\|"reply"\|"thread"\|"dm", message, target, read}], unread, more}` |
| `inbox.read` | `upto?: id` (default: everything) | `{unread}` |

`ready` carries `inbox_unread`. Events: `inbox.new {item}`, `inbox.unread {unread}`.

### 17.1 Since 3.2 (karar 0052 §A)

The inbox has two parts. **Activity**: mentions (`@name`; `@herkes`/`@everyone`/`@here`
only from someone with `MENTION_ALL`), replies to my messages and replies in threads I
started. The server stores an item per person when the message is sent and puts it in a
**group**: same kind, same channel, same target message (the message replied to / the
thread root; none for mentions), as long as the group's newest item is at most 24 hours old
and the group is not hidden. **Chats**: my private conversations, one row each, with the
conversation's own read mark (`read.mark`). Read state, hiding and muting are kept on the
server, so every device of a person agrees.

| Method | Params | Reply |
|---|---|---|
| `inbox.activity` | `before?: id` (a group's `last`), `limit? (≤ 50, default 30)` | `{groups: [Group], more}`, newest first |
| `inbox.chats` | `before?: id` (a chat's `last`), `limit? (≤ 100, default 50)` | `{chats: [Chat], more}`, newest first |
| `inbox.unread` | — | `Counts` |
| `inbox.read` | `groups?: [id]`, `targets?: ["@name"]`, `all?: "activity"\|"chats"\|"everything"` | `Counts`. Without any of these fields (as 1.3–3.1 apps send it, with `upto?`; an empty list counts as given), the activity items up to `upto` are read; private conversations are not touched. `targets` and `all: "chats"` move the conversations' read marks to their last message (`read.updated` to my sessions). |
| `inbox.hide` | `groups?: [id]`, `targets?: ["@name"]` | `Counts`. A hidden group is also read and new items start a new group; a hidden conversation comes back with its next message. |
| `inbox.mute` | `target: "#channel"\|"@name"`, `muted?: bool` (default true) | `{muted: [target]}`. A muted conversation makes no activity items, does not count as unread and sends no phone notification (§13); its messages are still delivered. |
| `inbox.search` | `query` (2–200 characters; longer: `bad_request`) | `{chats: [Chat], messages: [{target, message}], activity: [Group]}`: conversations whose person's name matches, private messages whose text matches (full-text index, ≤ 20), activity groups whose author or text matches (among the newest 2 000 items, ≤ 20; what people I blocked wrote does not match). Shares `msg.search`'s rate limit. |

- `Group`: `{id, kind: "mention"|"reply"|"thread", target: "#channel", ref: id|null, about:
  text|null (the first 120 characters of the message `ref`), people: [{name, display}] (up
  to 3, newest first), people_count, count, unread, last: id, message: Message (the newest)}`.
  Deleted messages and people I blocked are left out; groups of channels I left and groups
  with only people I blocked are not listed (nor counted against `limit`).
- `Chat`: `{target: "@name", user: User, message: Message (the last one, mine too), last:
  id, unread, muted, blocked}`.
- `Counts`: `{unread, activity, chats}`: unread activity items (≤ 99; muted channels and
  channels I left left out), private conversations with something unread (muted ones,
  people I blocked and conversations hidden since their last message left out), and
  their sum (≤ 99), the badge. `inbox_unread` in `ready` is this sum.

`ready` also carries `inbox_muted: [target]`. Events to the person's sessions: `inbox.new
{id, kind: "mention"|"reply"|"thread"|"dm", target}` (a new item; muted conversations send
none), `inbox.unread Counts` (after a read, hide, mute or a `read.mark` that read a private
message), `inbox.changed {}` (another session read or hid something: reload the lists),
`inbox.muted {muted}`. Apps from 1.3–3.1 read only `unread` of `inbox.unread`; their
`inbox.list` lists activity items and the other side's private messages, newest first, with
`read` from the stored state and the conversation's read mark.

Schema 32: `inbox_items (user_id, message_id, grp, read)`, `inbox_groups (user_id, grp,
kind, channel_id, ref, last_id, hidden)`, `inbox_prefs (user_id, conv, muted,
hidden_upto)`, with triggers that drop items of deleted messages and groups without items.
On upgrade the newest 20 000 channel messages fill the activity list (named mentions,
replies, thread replies); items up to the old `users.inbox_read` start read.

## 18. Events (since 1.3)

| Method | Params | Reply |
|---|---|---|
| `event.list` | — | `{events}` (not ended, plus the last week's) |
| `event.create` | `title, about?, starts, ends?, place?` (`#channel` or a voice room) | `{event}` — `EVENTS` |
| `event.update` | `id, …` | `{event}` — the creator or `MANAGE_EVENTS` |
| `event.cancel` / `event.delete` | `id` | `{}` |
| `event.rsvp` | `id, answer: "going"\|"maybe"\|"no"\|"none"` | `{event}` |

`Event`: `{id, title, about, starts, ends, place, by, cancelled, created, going: [name], maybe: [name], me}`.
`ready` carries `events`. Events: `event.changed {event}`, `event.removed {id}`,
`event.starting {event}`. 15 minutes before the start, those who answered going or maybe get
a private message from the system account and a phone notification. The creator is
"going" by default.

## 19. Radio (since 1.3)

| Method | Params | Reply |
|---|---|---|
| `radio.list` | — | `{stations: [{id, name, url}]}` |
| `radio.set` | `stations: [{name, url, info?}]` | `{stations}` — `MANAGE_SERVER`; `info` is guessed for AzuraCast streams |
| `radio.now` | `id` | `{title, artist, art, listeners}` (cached 15 s) |

`ready` carries `stations`; event `radio.changed {stations}`.

## 20. Games (since 1.3)

Tables in the lobby, a channel, a private chat or a voice room; the server referees
built-in games, a bot referees external ones. See `docs/OYUN-API.md` for the full
reference (move formats, external games, the page SDK).

| Method | Params | Reply |
|---|---|---|
| `game.kinds` | — | `{kinds, quiz_categories}` |
| `game.create` | `kind, place?, options?` | `{table}` — posts an invitation card (`extra.game`) |
| `game.list` / `game.get` | — / `id` | `{tables}` / `{table}` |
| `game.join` / `game.start` / `game.leave` / `game.watch` | `id` (`seat?` / `bots?` / — / `on`) | `{table}` |
| `game.move` | `id, move` | `{table}` or `{forwarded: true}`. Tavla (since 1.6): `move: {steps: [[from, to], …]}` plays a whole confirmed turn atomically (all steps legal in order and the turn over afterwards, else an error and no change); the view carries `turn_moves: true` when the server accepts it. Single steps `{from, to}` keep working. |
| `game.rematch` / `game.ticket` / `game.stats` | `id` / `id` / `kind?` | `{table}` / `{ticket, server, ws, id}` / `{top, mine}` |
| `game.register` / `game.state` / `game.reject` | bots only | see OYUN-API.md |

### 20.1 Since 1.4 (karar 0044)

| Method | Params | Reply |
|---|---|---|
| `game.kinds` | — | adds per kind `times` (allowed values) and `default_time`; top level `reactions`, `ranks` (`[[name, min_rating]]`). Disabled games are left out; external games only once approved. |
| `game.create` | `options.time` (chess: `"1+0"`…`"30+0"` or `"none"`), `options.move_time` (seconds: 0, 15, 20, 30, 45, 60, 90, 120), `options.category` (quiz) | needs `GAMES`; `forbidden` when the game is disabled; at most `max_tables` open tables per person. A table in a voice or stage channel gets that room as its `voice`. |
| `game.chat` | `id, text` (≤ 300) | `{}`; one line every 0.7 s; event `game.chat {id, line: {user, text, ts, role: player\|spectator}}` to everyone at the table |
| `game.react` | `id, key` (one of `reactions`) | `{}`; players only, one every 1.5 s; event `game.react {id, seat, user, key}` |
| `game.close` | `id` | the host while waiting, or `MANAGE_GAMES` at any time (audit log) |
| `game.kick` | `id, seat` | the host while waiting, or `MANAGE_GAMES`; event `game.kicked {id}` to the person |
| `game.history` | `user?, kind?, before?, limit?` (≤ 50) | `{games: [{id, kind, name, place, ts, duration, reason, players: [{name, seat, won, drawn, score, before, after, rank, bot}]}], more}` |
| `game.replay` | `id` (result id) | `{id, kind, name, ts, started, reason, players, options, frames: [{t, seat, view}]}` (at most 800 frames, spectator view) |
| `game.profile` | `user` | `{user, games: [{kind, played, won, drawn, rating, rank, best, streak}]}` |
| `game.stats` | `kind?` | `{top, week, week_start, mine}`; `top`/`mine` add `rating, rank, best, streak`; `week` is the league since Monday 00:00 UTC (win 3, draw 1) |

Table view adds `clock` (`{kind: "chess", left: [ms, ms], inc, running, since}` or
`{kind: "move", per, deadline}`), `timeouts`, `chat` (last 50), `started`, `now`, `voice`
(room for `voice.join`: the channel's room or `game:<id>`), `ratings` (after a rated game:
`[{seat, before, after}]`) and `watchers`. Summaries add `options`, `elo` (per seat) and
`time` (`"10+0"`, `"45 sn"`). When a move clock runs out the server plays for that seat;
after `max_timeouts` misses in a row the seat resigns. A chess clock at zero loses.

Ratings: Elo per game, everyone starts at 1200 (Gümüş), K = 32 for the first 30 rated games then 16;
a game is rated when at least two people (no computer) played. Ranks: Çaylak < 1000 ≤ Bronz
< 1150 ≤ Gümüş < 1300 ≤ Altın < 1450 ≤ Platin < 1600 ≤ Elmas < 1800 ≤ Usta.

Permissions: `GAMES` (1<<29, on @everyone) to open or join tables; `MANAGE_GAMES` (1<<30,
moderators) to close tables and remove players. Schema 14 adds `game_players`,
`quiz_questions`, rating columns and `game_external.approved`.

Admin (`POST /api/admin/games`, bearer token of the owner or an `ADMIN`): `{"m": …, "p": …}`
with `overview`, `settings.save {games}`, `tables`, `table.close {id}`, `table.kick {id, seat}`,
`quiz.list/add/update/delete/import {csv, replace?}/export`, `stats {days}`, `leaderboard
{kind?}`, `reset {kind?}`, `external.approve {key}` / `external.remove {key}`. Settings:
`games = {disabled, move_time, chess_clock, bots, max_tables, external: open|approve|off,
max_timeouts, cards}` (`cards` since 2.0: `{pisti_players, pisti_target, batak_mode,
batak_pairs, batak_hands}`).

### 20.2 Card games (since 2.0, karar 0048)

Built-in kinds now: `tavla`, `chess`, `okey`, `xox`, `rps`, `dice`, `quiz`, `pisti`, `batak`,
`king`. `game.kinds` adds per kind `options`: `[{key, label, default, choices: [{v, label,
sub}]}]` (null for games without choices). `game.create` accepts:

| Kind | Options |
|---|---|
| `pisti` | `players`: 2 or 4 (4 = partners 0+2 / 1+3; the table gets that many seats), `target`: 101 or 151 |
| `batak` | `mode`: `ihaleli` (auction, the winner names trump) or `koz` (spades always trump, everyone states a number of tricks), `pairs`: bool, `hands`: 4, 8 or 12 |
| `king` | — (20 hands) |

Missing or invalid values take the server's defaults (`games.cards` in the admin settings).
Moves: `{card: id}` (a card is `{id, s, r}`, `id = s*13 + r - 2`, suits 0 ♠ 1 ♥ 2 ♦ 3 ♣, ranks
2–14), batak `{bid: n}` / `{pass: true}` / `{trump: s}`, King `{contract: "el"|"kupa"|"erkek"|
"kiz"|"rifki"|"soniki"}` or `{contract: "koz", trump: s}`, and `{next: true}` between hands
(any seated player, not a turn). Views carry `legal` (card ids) for the seat to play and a
public `log` of numbered events (`n`, `seq`) for animation and replays; replay frames add
every hand (`hands`). Move times default to 20 s (pişti) and 30 s (batak, King). See
`docs/OYUN-API.md` §7 for the view fields.

Events: `game.table {table}`, `game.summary {table}`, `game.rejected {id, msg}`,
`game.chat`, `game.react`, `game.kicked`; to bots `game.started`, `game.move`. Game pages connect to `wss://HOST/ws/game` and log in with
`auth.game {ticket}` only; that connection may use `game.get`, `game.move`, `game.leave`
for its one table. `GET /sdk/magnup-oyun.js` serves the page SDK to any site.

### 20.1b Announcements (since 1.6, karar 0047)

`server.announce {text, by, ts}` goes to everyone connected when an admin sends an
announcement from the panel; apps show it as a banner until closed. Each person also gets
it as a private message from the system account (the record; for those not connected it is
the only copy, with a phone notification).

### 20.2 Game alerts (since 1.5, karar 0046)

`game.alert {id, kind, by?, minutes?, table}` goes to one person; `table` is the summary
(which since 1.5 carries `created`, ms). `kind`:

| kind | to | when |
|---|---|---|
| `joined` | the host | someone sat down at a waiting table (`by`: who) |
| `ready` | the host | every seat of a table with more than two is taken: start it |
| `started` | everyone seated | the game started (`by`: whoever sat down last, if that started it) |
| `turn` | the one to move | the turn passed to a person |
| `waiting` | the host | the table has waited 10 and 30 minutes (`minutes`) |
| `invited` | the person | a private table (`@name`) was opened for them (`by`: host) |

Clients show it unless that table is on screen. Someone with no open connection gets,
instead of `joined`, `ready`, `started` and (only in games without a clock) `turn`, a short
private message from the system account with `extra.game = {id, kind, name, alert}` and a
phone wake-up (section 13); at most one such message per table and person every
10 minutes. A waiting table is not closed while its host is connected; once they are gone,
after 30 idle minutes as before.

## 21. End-to-end encrypted private messages (since 1.3)

| Method | Params | Reply |
|---|---|---|
| `e2ee.setup` | `key, backup, replace?` | `{}` — `conflict` when replacing without `replace` |
| `e2ee.backup` | — | `{key, backup}` |
| `e2ee.keys` | `users: [name]` | `{keys: {name: key\|null}}` |

`msg.send` in a private chat accepts `e2ee: {v: 1, n, c, k, r}`; the message is stored with
empty `text` and `extra.e2ee`. `msg.edit` takes `e2ee` for such messages (plain text is
refused); `message.edited` then carries `extra`. Encrypted messages cannot be forwarded.
Event `e2ee.key {user, key}` to everyone when someone's key changes. Algorithms and the
backup format: `docs/SIFRELEME.md`. Since 1.6 the second stage (per-device keys, forward
secrecy, encrypted attachments, history backup) is described in the last section,
"End-to-end encryption, second stage".

## 22. Video quality and IRC pictures (since 1.3)

**Simulcast.** Clients may send a camera as three RTP encodings (`rid` `l` ¼, `m` ½, `h`
full) and a screen as two (`l` ½, `h`). The server forwards one layer to each viewer,
chosen from its TWCC bandwidth estimate and from `voice.layers {room, caps: {"user|camera":
"l"\|"m"\|"h", ...}}` (the largest layer the viewer needs for the size it shows the
picture at). Layer switches happen on keyframes; RTP timestamps stay continuous. Clients
without simulcast are unaffected.

**IRC profile pictures.** When the server setting `irc_avatars` is on (chat.magnup.com):
`POST /api/irc-avatar` (image body, no account; 20 an hour per address) → `{id, url}`;
`GET /api/irc-avatar/ID.png`; `POST /api/irc-avatar/ID/report {reason}` (to the audit
log). On IRC the id travels as the client tag `+magnup.com/avatar=ID` on PRIVMSG, or as the
answer to CTCP `MAGNUPPROFILE` (`MAGNUPPROFILE avatar=ID`) on networks without
message-tags.

Database schema: 13 (12: inbox, events, games; 13: e2ee keys).

## 23. Admin panel HTTP API (since 1.5)

The web admin panel (`/dashboard`, karar 0046) uses these endpoints. Every one needs
`Authorization: Bearer TOKEN` of the owner or of someone whose roles include `ADMIN`
(otherwise `401`/`403`). Errors are `{"error": "Turkish message"}` with a 4xx/5xx status.
Every change is written to the audit log. Older endpoints (`/api/admin/overview`,
`invites`, `channels`, `settings`, `mail`, `emoji`, `bots`, `webhooks`, `rpc`, `games`,
`restart`) are unchanged.

**Login.** `POST /api/admin/login {login, password, totp?}` → `{token, user}`. A
suspended account gets `403` with the suspension text.

**Users.**

| Endpoint | Body / query | Reply |
|---|---|---|
| `GET /api/admin/users` | `q, role (owner\|none\|ROLE_ID), status (active\|suspended\|unverified), online=1, sort (created\|seen\|name\|messages), dir (asc\|desc), page, per` | `{users: [AdminUser], total, page, pages, per, summary: {all, active, suspended, unverified, online}}` |
| `GET /api/admin/users/ID` | — | `{user: AdminUser + {about, invited_by, last_message, channels, uploads_bytes, two_factor}, sessions: [{id, device, ip, created, last_seen, live}], games: [{kind, played, won, drawn, rating, best, rank}], reports: [...], audit: [...]}` |
| `POST /api/admin/users/ID` | `{role?: owner\|member, verified?: true}` | `{}` |
| `DELETE /api/admin/users/ID` | — | `{}` |
| `POST /api/admin/users/ID/suspend` | `{until: ms\|null, reason}` (`null` = indefinite; reason ≤ 300) | `{}` |
| `POST /api/admin/users/ID/unsuspend` | — | `{}` |
| `POST /api/admin/users/ID/reset` | — | `{email, mail}` — e-mails a password reset code (`auth.reset`) |
| `DELETE /api/admin/users/ID/sessions` | — | `{closed}` — every session |
| `DELETE /api/admin/users/ID/sessions/SID` | — | `{closed: 1}` |
| `POST /api/admin/users/bulk` | `{ids, action: role_add\|role_remove\|suspend\|unsuspend\|verify\|delete, role?, until?, reason?}` | `{done, failed: [{user, error}]}` |

`AdminUser = {id, username, display_name, email, avatar, role, roles, verified, created,
last_seen, online, messages, suspended: null | {at, until, reason, by?}}`.

**Suspension.** The owner cannot be suspended; admins only suspend people below their own
rank. Suspending deletes all of the person's sessions and closes their open connections at
once. Until `until` passes (or the suspension is lifted) `auth.login`, `auth.resume`,
`auth.verify` and the panel login fail with `suspended`; HTTP uploads refuse the old
tokens. Schema 15 adds `users.suspended_at`, `suspended_until`, `suspend_reason`,
`suspended_by` and `sessions.ip` (the address a session was last used from; behind a
reverse proxy on the same machine or a private network, the rightmost `X-Forwarded-For` address
that is not local or private, else `X-Real-IP`).

**Overview and system.**

- `GET /api/admin/stats?days=7..365&tz=MINUTES_EAST` → `{days, daily: [{day, messages,
  active, new_users, games, upload_bytes}], kpi: {users, online, connections, new_7d,
  active_7d, messages_today, messages, channels, open_tables, playing_tables,
  uploads_bytes, storage_bytes, db_bytes, disk: {total, free}?, uptime_s, started, version,
  open_reports, upcoming_events, suspended, last_backup}, alerts: [{level: bad|warn|info,
  text, page}]}`. `day` is the start of the local day (`tz`) as milliseconds, to be read as
  UTC; `active` counts people who wrote that day.
- `GET /api/admin/system` → version, protocol, uptime, OS, PID, memory (RSS), threads,
  SQLite version, database and folder sizes, disk, connections, voice rooms, row counts.
- `GET /api/admin/logs?level=error|warn|info&q=` → `{lines: [{ts, level, text}], kept,
  max}` — the last 1000 log lines kept in memory since the start.
- `GET /api/admin/audit?q=&actor=&action=PREFIX&before=ID&limit=` → `{entries, actions,
  more, days}`; `POST /api/admin/audit/settings {days: 7..3650}`.

**Backups** (SQLite online backup into `DATA/backups/magnup-YYYYMMDD-HHMMSS.db`, UTC; the
newest `keep` are kept).

- `GET /api/admin/backups` → `{backups: [{name, bytes, created}], keep, every_hours, dir}`
- `POST /api/admin/backups` → the same plus `made` (the new file's name)
- `POST /api/admin/backups/settings {keep: 1..100, every_hours: 0|6|12|24|48|168}`
- `GET /api/admin/backups/NAME` (owner only) → the file; `DELETE` (owner only) → list.
  Restoring is not done over the API.

**Content.**

- Events: `GET /api/admin/events?scope=upcoming|past` → `{events, places, counts}`;
  `POST /api/admin/events {title, about, starts, ends?, place?}`; `POST
  /api/admin/events/ID {…, cancelled?}`; `DELETE /api/admin/events/ID`. The usual
  `event.changed` / `event.removed` events go to everyone online.
- Radio: `GET /api/admin/radio` → `{stations: [{id, name, url, info}]}`; `POST
  /api/admin/radio {stations}` (≤ 20) → the same; sends `radio.changed`.
- Announcements: `GET /api/admin/announce` → `{history, reach, online, system}`; `POST
  /api/admin/announce {text ≤ 2000, online_only?}` → `{sent}`. Each person gets a private
  message from the server's system account (`📢 Duyuru` + text, `extra.announcement:
  true`) and a phone notification.
- Server identity: `GET /api/admin/brand` → `{color, description, welcome, icon, banner,
  name}`; `POST /api/admin/brand {color, description, welcome}`; `POST
  /api/admin/brand/icon|banner` with the image as the body (empty body removes it).
- Storage: `GET /api/admin/storage` → `{folders: [{key, label, bytes, files}], disk,
  kinds: [{kind: image|video|audio|document|archive|other, files, bytes}], uploaders,
  orphans: {files, bytes}, max_upload}`; `GET /api/admin/uploads?q=&kind=&sort=size|new|old&page=`
  → `{uploads: [{id, name, bytes, mime, created, uploader, kind, message, place, url}], total,
  page, pages}`; `DELETE /api/admin/uploads/ID`; `POST /api/admin/uploads/cleanup` removes
  uploads older than a day that are in no message.

Database schema: 15.

## 24. Commands, interactions, embeds and components (since 1.6, karar 0047)

The developer guide with examples is `docs/BOT-API.en.md` (Turkish: `docs/BOT-API.md`,
on the web `/en/bots` and `/botlar`). This section is the reference.

### 24.1 Embeds and components

`Message.extra` may hold `embeds` (cards) and `components` (rows of buttons and select
menus). Only bot accounts (`msg.send`, `msg.edit`, `interaction.*`) and webhooks (§9) may
send them; people get `forbidden`. The server normalises both (Discord's shapes are
accepted) and refuses what breaks a limit with `bad_request` (an English `msg`).

```
Embed     {title? ≤256, url?, description? ≤4096 (markdown), color? "#RRGGBB",
           author?: {name ≤256, url?, icon?}, fields?: [{name ≤256, value ≤1024, inline}] ≤25,
           image?, thumbnail?, footer?: {text ≤2048, icon?}, ts?: ms}
           ≤10 per message, ≤6000 characters together; images https only
Row       {type: "row", items: [Button ≤5] | [Select]}            ≤5 rows
Button    {type: "button", id ≤100 (not for links), label? ≤80, emoji?, disabled?,
           style: "primary"|"secondary"|"success"|"danger"|"link", url (link only)}
Select    {type: "select", id ≤100, placeholder? ≤150, min, max, disabled?,
           options: [{label ≤100, value ≤100, description?, emoji?, default?}] 1–25}
```

Component ids are unique within a message. Webhooks may send link buttons only. A message
with embeds and no text gets the first embed's title as its `text`. `msg.send` and
`msg.edit` take `embeds` and `components` as parameters (or inside `extra`); in `msg.edit`
only the given ones change (`[]` removes, `text` may be left out), and `message.edited`
carries the new `extra`. Server-made messages may carry `extra.command = {name}` (a
built-in command's result) or `extra.interaction = {id, name?, user}` (a bot's answer).

### 24.2 Commands

| Method | Params | Reply |
|---|---|---|
| `command.list` | `channel` (`#name` or `@user`) | `{commands: [Command]}` — what this person may use there |
| `command.run` | `channel, name, options?: {name: value}, text?, bot?` | built-in: `{done: true, message?, table?, action?: "radio"\|"events"}`; bot command: `{interaction: {id, bot, name, state: "pending"}}` |
| `command.register` | `commands: [CommandSpec]` (bots only) | `{commands: [Command]}` — replaces all of the bot's commands |

```
Command     {name, display, description, description_key?, group, group_key: "general"|"moderation"|"bot",
             kind: "builtin"|"bot", usage, options: [Option], bot?, bot_display?, online?}
Option      {name, type, description, description_key?, required, choices?: [{name, value}], min?, max?,
             hint?, description_i18n?}
CommandSpec {name, description ≤100, description_i18n?: {tag: text ≤100}, options?: [Option] ≤25,
             permission?: "everyone"|"moderator"|"admin"|role name|role id, channels?: ["#name"]}
```

- Names: 1–32 lower-case letters (any script), digits, `-`, `_`; matching folds Turkish
  letters and case (`şans` = `sans`). `type`: `string`, `integer`, `number`, `boolean`,
  `user`, `channel`, `role`; built-ins also use `duration` (`10m`, `2h`, `1d`, `1w`, `30s`;
  the 3.x forms `30sn`, `10dk`, `2sa`, `1g`, `1hf` still work; a bare number is minutes),
  which bots cannot register.
- Since 4.0 (§34) `description`, `group` and option descriptions are in the connection's
  language. Built-ins add `description_key` (`cmd.<name>.description`) and, on options,
  `cmd.<name>.opt.<option>`; `group_key` is the stable group. A bot may give
  `description_i18n` (on the command and on options): the text for the reader's language
  is used when present, its `description` otherwise.
  Required options come first; `min`/`max` limit values (numbers) or lengths (text).
- Built-ins (English names since 4.0, the same in every language; karar 0053):
  `dice [sides]`, `coinflip`, `poll question options`, `game game [user]`, `radio`,
  `events`, `remind in text`, `status [text]`, `me action`, `shrug [text]`, `tableflip`,
  `rules`, `snippet [name]`, `help [command]`; moderation `kick user [reason]`,
  `ban user [duration] [reason]`, `mute user duration`, `slowmode seconds`, `clear count`,
  `topic text`, `announce text`. The 3.x Turkish names (`zar`, `yazıtura`, `anket`, `oyun`,
  `radyo`, `etkinlik`, `hatırlat`, `durum`, `kurallar`, `kalıp`, `yardım`, `at`, `yasakla`,
  `sustur`, `yavaşmod`, `temizle`, `konu`, `duyuru`) and option names are gone (no
  aliases): they answer `unknown_command`. The panel's settings for them moved to the new
  names (schema 33). Each needs the permission of the method it stands for (`kick` =
  `KICK`, `ban` = `BAN`, `mute` = `MUTE`, `slowmode` and `topic` = `MANAGE_CHANNEL`,
  `clear` = `MANAGE_MESSAGES`, `poll` = `POLLS`, `game` = `GAMES`, `announce` = `ADMIN`:
  the panel's announcement). The moderation ones work in channels only. `ban` with a
  duration sets `bans.until`; the minute job lifts it. `help word` finds a command by name
  or by a word of its description in the reader's language (`/help zar` → `/dice` for a
  Turkish reader).
- Since 4.0 a bot may register a built-in's name (before: `conflict`); it is listed as
  `name (Bot Name)` and runs with `bot`, while the plain name runs the built-in.
- A bot's commands appear in channels the bot is a member of and in private chats with it.
  When two visible commands share a name, `display` is `name (Bot Name)` and
  `command.run` takes `bot` (the bot's user name).
- `command.run`: `options` (from a menu) or `text` (the rest of a typed line: words in
  order, `"quoted words"`, a trailing text option takes the rest; `/poll q | a | b`).
  Values are checked against types, choices and limits before anything runs. Errors of
  `command.run` and `interaction.click` have a ready-to-show `msg` in the connection's
  language. Built-ins that post (`/dice`, `/coinflip`) store `extra.i18n` (§34), so each
  reader sees the result in their language.
- Built-ins that answer only the caller send `message.ephemeral`. Those that post do so as
  the caller (`extra.command`), and the reply carries the `message` (like `msg.send`).
- At most 50 commands per bot. `commands.changed {}` goes to everyone when a bot registers
  or the panel changes a command; clients refetch `command.list`.

### 24.3 Interactions

To the bot: `interaction.create`

```
{id, token, type: "command", name, options: {name: value}, resolved: {users: {name: User}},
 user: User, channel, target, ts}
{id, token, type: "component", component_id, component_type: "button"|"select", values?,
 message_id: id|null, message: Message|null, ephemeral_id?, user, channel, target, ts}
```

`channel`/`target` are as the bot sees the conversation (`@caller` in a private chat).
`token` is reserved (HTTP answers in a later version).

| Method (bots) | Params | When |
|---|---|---|
| `interaction.reply` | `id, text?, embeds?, components?, ephemeral?` | first answer, within 3 s → `{message}` or `{ephemeral: N}` |
| `interaction.defer` | `id, ephemeral?` | within 3 s; then `followup` within 15 min |
| `interaction.update` | `id, text?, embeds?, components?` | component interactions: edits the message the component is on |
| `interaction.followup` | `id, text?, embeds?, components?, ephemeral?` | after the first answer, within 15 min |

Errors: `unknown_interaction` (unknown, not yours, or past 3 s without an answer / 15 min),
`already_answered` (a second `reply`), `bad_request`. The server keeps interactions in
memory only.

People:

| Method | Params | Reply |
|---|---|---|
| `interaction.click` | `message: id` or `ephemeral: N`, `component`, `values?` | `{interaction: {id, bot, state: "pending"}}` — the message must be a bot's and visible to you; select values must be options, within `min`/`max`; `bot_offline` when the bot is not connected |

Events to the caller's connections:

- `interaction.state {id, target, bot, name?, message?, ephemeral_id?, state, ephemeral?, error?}`
  — `state`: `deferred` (show "… düşünüyor"), `done`, `failed` (`error: "Bot yanıt
  vermedi"`, after 3 s without an answer or 15 min after a `defer`).
- `message.ephemeral {message}` — `message` is a `Message` with `id: 0` and `ephemeral: N`;
  it is shown only to this person, not stored, and replaced by a later one with the same
  `N` (an `interaction.update` on it). Buttons on it work for 15 minutes.

Rate limits: `command.run` and `interaction.click` together 5 a second (bursts of 25) per
connection; at most 50 interactions waiting for one bot.

### 24.4 Admin panel: commands

`GET /api/admin/commands` → `{commands: [Command + {key, enabled, min_role: role id|null,
channels: ["#name"], custom, needs? (built-ins: the permission's label), dm?, online?,
default_min_role?, default_channels?}], roles: [{id, name, color, position, builtin}],
channels: ["#name"]}`. `key` is `b:NAME` for built-ins and `c:BOT_ID:NAME` for bot commands.
`POST /api/admin/commands {key, enabled?, min_role?: id|null, channels?: ["#name"],
reset?: true}` → the same list. `min_role` lets that role and those ranked above it use the
command (the owner always); `channels` empty means everywhere. The setting overrides the
bot's own `permission`/`channels` and survives re-registration; `reset` goes back to them.
Written to the audit log as `command.update`; sends `commands.changed`.

### 24.5 Libraries

`GET /sdk/magnup.py` and `GET /sdk/magnup.js` serve the bot libraries (any origin, cached
an hour).

Database schema: 17 (16: voice sessions; 17: `bot_commands`, `command_settings`,
`bans.until`).

## 25. End-to-end encryption, second stage (since 1.6, karar 0047)

Per-device keys with X3DH and the Double Ratchet (Signal's specifications), encrypted
attachments, an encrypted history backup and safety numbers. The server stores public keys
and ciphertext only; all cryptography happens in clients. Full description, formats and
limits: `docs/SIFRELEME.md` (Turkish). Keys below are base64 (32-byte keys: 44 characters;
Ed25519 signatures: 88); device ids are 16–32 characters of base64url.

| Method | Params | Reply |
|---|---|---|
| `e2ee.setup` | `key, backup, sign?, ksig?, replace?, password?` — `sign` is the account's Ed25519 signing key, `ksig` (4.1, §35) its signature over `key` | `{}`; changing `key` or an existing `sign` needs `replace` (else `conflict`) and drops all the account's devices; since 4.1 such a change also needs the account `password` (`password_required` without it, `unauthorized` when wrong) |
| `e2ee.backup` | `v?: 2` — `v: 2` marks this session as a 1.6+ client | `{key, backup}`, with `v: 2` also `sign, ksig (4.1), legacy, device?, otks?` |
| `e2ee.keys` | `users: [name]` | `{keys: {name: key\|null}, sign: {name: key\|null}, ksig: {name: sig\|null}}` (`ksig` since 4.1) |
| `e2ee.device.publish` | `id, ik, sk, cert, spk: {id, pub, sig}, otks?: [{id, pub}]` (≤ 100) | `{otks: count}` — one device per session; same id with other identity keys: `conflict` |
| `e2ee.device.remove` | `id` | `{}` |
| `e2ee.devices` | `users: [name]` (≤ 20) | `{users: {name: {sign, ksig (4.1), legacy, devices: [{id, ik, sk, cert, spk: {id, pub, sig}, updated}]}\|null}}` |
| `e2ee.claim` | `devices: [id]` (≤ 20) | `{otks: {id: {id, pub}\|null}}` — each one-time prekey is handed out once |
| `e2ee.history.put` | `id, data` (base64, ≤ 48 000 chars) | `{}` |
| `e2ee.history.list` | — | `{chunks: [{id, size, created}]}` (oldest first) |
| `e2ee.history.get` | `ids: [id]` (≤ 40) | `{chunks: [{id, data}]}` |
| `e2ee.history.clear` | — | `{}` |

`cert` is the account signing key's signature over `"magnup-device-v2" ‖ len(id) ‖ id ‖ ik ‖
sk`; `spk.sig` is the device key `sk`'s signature over `"magnup-spk-v2" ‖ id (u32 BE) ‖ pub`.
Clients must check both and ignore devices that fail. `legacy` is true while one of the
user's sessions used within 60 days called `e2ee.backup` without `v: 2` (an app from before
1.6); clients then keep using version 1 with that user.

A version-2 message: `msg.send`/`msg.edit` with

```json
"e2ee": {"v": 2, "d": "<sender device>", "n": "<body nonce>", "c": "<body>",
         "e": {"<device>": {"k": "<ratchet key>", "p": 0, "i": 0, "c": "<envelope>",
                            "x": {"ik": "...", "ek": "...", "s": 7, "o": 12}}}}
```

The body (AES-256-GCM under a fresh content key) holds `{t, a?, vo?}`; each envelope is
that content key under the Double Ratchet session with one device (`x`: the X3DH header,
present until the other side has answered). At most 20 envelopes; `d` must be one of the
sender's devices and every envelope one of the two people's. Version 1 payloads may carry
`a: {n, c}` (encrypted attachment details). Encrypted attachments are uploaded as
ciphertext (`application/octet-stream`); their key, name, type, size and thumbnail travel
inside the encrypted body.

Events: `e2ee.key {user, key, sign, ksig}` (`ksig` since 4.1); `e2ee.devices {user}` when someone's devices change;
`e2ee.otks {device}` to the owner when fewer than 10 one-time prekeys are left.

Limits: 10 devices per account (the least recently updated one is dropped), 100 one-time
prekeys per device, history backup 2000 chunks and 32 MiB per account (oldest dropped).

Database schema: 18 (`users.e2ee_sign`, `sessions.e2ee_v`, `e2ee_devices`, `e2ee_otks`,
`e2ee_history`).

## 26. Community (since 2.0, karar 0048 §D)

### 26.1 Recurring events

`event.create` accepts `recur: {freq, interval?, until?, count?}` and `tz` (the creator's
offset from UTC in minutes; days and months are counted in it). `freq` is `daily`,
`weekly` or `monthly` (the same day of the month, or its last day), `interval` 1–12, and
one of `until` (ms) or `count` (2–100) is required. Every occurrence is its own event
(answers and reminders are per occurrence); at most 100 occurrences and two years. The
reply carries `event` (the first) and `events` (all).

An occurrence has `series` (the id of the series), `recur` (the rule), `occurrence`
(1-based position), `occurrences` (count) and `detached` (changed on its own).
`event.update`, `event.cancel` and `event.delete` take `scope`: `one` (default),
`following` (this and later ones) or `all`. With `following`/`all` a new `starts` moves
the occurrences by the same amount, except detached ones; title, description and place
apply to all of them. Replies carry `events` (every changed occurrence); `event.delete`
answers `{removed: [ids]}`. `event.list` lists a series' occurrences of the next five
weeks (at least the next one). The rule itself cannot be edited: delete and recreate.

### 26.2 Message templates

| Method | Params | Result |
|---|---|---|
| `template.list` | — | `{personal: [T], server: [T], can_manage}` |
| `template.create` | `scope` (`personal` \| `server`), `name`, `text` | same as list, plus `template` |
| `template.update` | `id`, `name?`, `text?` | same |
| `template.delete` | `id` | same |

`T = {id, scope, name, text, updated, by}`. Names: 1–32 characters, no spaces, unique per
scope (Turkish-insensitive). Text: 1–2000 characters. 100 personal and 200 server
templates. Server templates need `MANAGE_SERVER`. Event `templates.changed {scope}` (server:
everyone; personal: the owner's other connections). The built-in command `/snippet [name]`
sends a template (mine first, then the server's; a unique prefix is enough) or, without a
name, shows the list as an ephemeral card.

### 26.3 Welcome flow

`safety` (in `ready` and `safety.changed`) gains `welcome: {enabled, pending, roles}`.
`pending` is true for accounts made after the flow was turned on, until `welcome.done`.

| Method | Params | Result |
|---|---|---|
| `welcome.get` | — | `{enabled, pending, server, welcome, rules, rules_required, rules_accepted, roles: [{id, name, color, emoji, description, selected}], max_roles, intro_channel}` |
| `welcome.roles` | `roles: [id]` | as `welcome.get` |
| `welcome.done` | — | as `welcome.get`; joins the intro channel |

`welcome.roles` sets exactly the chosen interest roles (others offered are taken away);
it fails with `verification` while the rules must still be accepted, and with
`bad_request` for roles not offered or above `max_roles`. Interest roles do not exempt
anyone from the verification gate (§15). When a new account is verified, the server joins
it to the intro channel and sends the welcome message (from the system account, in a
channel or privately; `extra.welcome` = the newcomer's name) after `ready`.

### 26.4 Auto-moderation

Off by default; set in the panel. Before a channel message from a person is stored it is
checked against the enabled rules: profanity (built-in Turkish list and the server's
words; letters folded, look-alike digits and symbols mapped, spaced or dotted letters
joined, repeated letters squeezed), invite links (Discord, Telegram, WhatsApp, Guilded and
other servers' `/invite/`), links in chosen channels, new-member wait (no links, files or
mentions), mass mentions, repeats and bursts, capital letters. The owner, people who manage
messages in the channel, bots, exempt roles and exempt channels are not checked; private
messages are never checked. On a hit the message is not stored and `msg.send` fails with
code `automod` and a Turkish `msg` ("Mesajın gönderilmedi: …"). Depending on the rule's
actions the sender gets a private warning (`extra.automod` = rule), is muted in every
channel for N minutes, and moderators online get

```
automod.alert {user, channel, rule, label, detail, excerpt, ts}
```

(people with `MANAGE_MESSAGES` or `REPORTS`), plus a line in the log channel. Every hit is
in the audit log (`automod.block`, actor 0 = the server).

### 26.5 Role rewards

The server gives a role when a person reaches a threshold of messages (not deleted),
game rating (highest rated `game_stats.rating`, one game or any), membership days or voice
minutes (`voice_sessions`), checked every ten minutes. A reward may take the role back
when the value falls below (only roles the reward gave). Roles with moderation or admin
permissions are never given. The person gets a private message (`extra.reward = {role,
kind}`); audit actions `reward.give`, `reward.take`.

### 26.6 Server discovery (directory)

A magnupd with `[directory] enabled = true` keeps the central list (chat.magnup.com).

| Endpoint | Body / query | Answer |
|---|---|---|
| `GET /api/directory` | `q`, `category`, `lang`, `sort` (`popular`\|`members`\|`new`), `page`, `per` (≤ 60) | `{servers: [E], total, page, per, categories: [{key, name, count}], languages: [{key, name}]}` |
| `POST /api/directory/challenge` | `{host}` | `{token, expires}` (10 minutes) |
| `POST /api/directory/announce` | `{host, token, listing}` | `{key, hidden, entry}` |
| `POST /api/directory/heartbeat` | `{host, listing}`, signed | `{ok, hidden, entry}` |
| `POST /api/directory/remove` | `{host}`, signed | `{ok}` |
| `POST /api/directory/report` | `{host, reason, note?}` (JSON, may be sent as `text/plain`) | `{ok}` |

`E = {host, name, description, category, category_name, languages, tags, icon, banner,
color, members, online, version, registration, listed_since, last_seen, featured}`;
`listing = {category, languages, tags, description, members, online}`. GET answers carry
`Access-Control-Allow-Origin: *`. Errors: `{error, code, key, args}` (since 4.0): `error` in the
asker's language (`Accept-Language`), `key`/`args` the catalogue key, so a Magnup server that
talks to the directory words the message in its own panel's language. The catalogue
endpoints (`/api/directory/bots`) answer errors the same way.

Registration: the listed server asks for a challenge, publishes the token at
`GET https://<host>/api/directory-proof` (`{proof}` = lowercase hex SHA-256 of the token, never the token itself; every server has this route), then
announces. The directory fetches the proof (no redirects) — whoever controls the address
is the server — reads `https://<host>/api/info` for name, images (only URLs under the same
host), colour, version and registration, and stores the entry with a new random key (an
existing entry is taken over). Heartbeats (hourly) and removal are signed:

```
X-Magnup-Signature: t=<unix ms>,s=<hex HMAC-SHA256(key, "<t>." + body)>
```

`t` must be within 10 minutes. Unknown host: 404 `unknown` (the server registers again);
bad signature: 401 `bad_signature`; banned: 403 `banned`. Entries without a heartbeat for
3 hours are not listed and after 30 days deleted. Reports: ten per hour per address;
reasons `spam`, `illegal`, `hate`, `nsfw`, `scam`, `other`. Categories: `genel`, `oyun`,
`teknoloji`, `muzik`, `egitim`, `bilim`, `sanat`, `film`, `kitap`, `anime`, `spor`,
`yerel`, `topluluk`, `diger`; languages `tr en de az ku ar ru fr es nl` (at most 5); at
most 8 tags of 24 characters; description 300 characters.

Config: `[directory] enabled`, `allow_http` (directory reads listed servers over HTTP;
development), `listing_allow_http` (a server without HTTPS may be listed; development).

### 26.7 Admin panel HTTP API

| Endpoint | |
|---|---|
| `GET/POST /api/admin/automod` | `{automod}`; GET also `log` (last 100), `week`, `roles`, `channels`, `rules` |
| `GET/POST /api/admin/welcome` | `{welcome}`; GET also `roles` (with `powerful`), `channels`, `picks`, `pending` |
| `GET/POST /api/admin/rewards`, `DELETE /api/admin/rewards/{id}`, `POST /api/admin/rewards/apply` | `{id?, kind, game, threshold, role_id, remove_below, notify}`; apply answers `given`, `taken` |
| `GET/POST /api/admin/discovery` | `{enabled, category, languages, tags, description, directory_url}`; POST reports to the directory at once and answers `sync_error` |
| `GET /api/admin/directory`, `POST /api/admin/directory/entry`, `POST /api/admin/directory/reports/{id}` | directory mode only: entries, reports; `{host, hidden?, banned?, featured?, note?, delete?}`; `{status}` |

`/api/admin/rpc` also allows `event.*` and `template.*`.

Database schema: 19 (`events.series`, `events.recur`, `events.detached`, `templates`,
`automod_log`, `role_rewards`, `reward_grants`, `users.welcome_done`, `directory_servers`,
`directory_challenges`, `directory_reports`; community settings in `settings` under the
key `community`).

## 27. Security and privacy (since 2.0, karar 0048 §G)

Karar 0048 §G; user-facing description in `docs/GUVENLIK.md`. Servers announce these with
the feature `privacy` in `server` info; `passkeys` is added only when passkeys work there
(the server has a domain name, or is `localhost`).

### 27.1 Disappearing messages

| Method | Params | Result |
|---|---|---|
| `conv.settings` | `target` (`#channel` or `@user`) | `{target, disappear, retention_days, retention_source}` |
| `conv.disappear` | `target, seconds` (0, 300, 3600, 86400, 604800) | as `conv.settings` |

`disappear` is the timer in seconds (0 off). In a private conversation either person may set
it; in a channel only people with the "manage channel" permission (`forbidden` otherwise).
A change writes a server-made line into the conversation (a normal `message.new`, from the
person who changed it, `extra.system = {kind: "disappear", seconds}`, Turkish text; it does
not expire) and sends `conv.settings {target, disappear, retention_days, retention_source,
by}` to everyone in it.

Messages written while a timer is on carry `expires` (ms since the epoch) in the `Message`
object. When it passes the server deletes the message for good (row, attachments and their
files, reactions, search entry) within a minute and sends `message.deleted {id, target,
by: "", expired: true}`; clients remove the line entirely and also drop it from local
storage on their own once `expires` has passed.

### 27.2 Retention

`retention_days` (0 = forever) is how long the server keeps messages in the conversation;
`retention_source` is `"channel"` (the channel's own setting) or `"server"`. Older messages
are deleted by the server (pinned messages are kept, and so is a thread's first message
while the thread has replies within the period) without events. Set by the owner in the
admin panel (`GET/POST /api/admin/retention` with `{days, dms, channels: {name: days|null}}`).

### 27.3 Session repair (encrypted private messages)

| Method | Params | Result |
|---|---|---|
| `e2ee.repair` | `id` (message), `device` (my device that could not open it) | `{}` |
| `e2ee.resend` | `id, device, e2ee` (version-2 payload with exactly one envelope, for `device`) | `{}` |

`e2ee.repair` is accepted only for a version-2 private message that has an envelope for
`device`, from a participant who owns `device`. The server sends `e2ee.repair {id, target,
device, user, sender}` (`sender` = the message's `d`) to the message's author. The author's
sending device seals the message again in a new X3DH session for that device and calls
`e2ee.resend`; only the author may, only for a device that had an envelope. The server keeps
it as `extra.e2ee.r[device]` (at most 20 per message) and sends `e2ee.resent {id, target,
device, e2ee}` to the device's owner. Rate limits: per message and device 3 a day (both
methods); per person 30 requests and 60 resends an hour (`rate_limited`).

`e2ee.history.put` takes an optional `expires` (ms): the server deletes the chunk then
(chunks of disappearing messages).

### 27.4 Passkeys (WebAuthn)

| Method | Params | Result |
|---|---|---|
| `auth.passkey.begin` | `login` (name or e-mail) | `{challenge, options}`; `not_found` when the account has none |
| `auth.login` | `login, passkey: {challenge, credential}` (no `password`) | as a password login |
| `auth.login` | `login, password, passkey: {challenge, credential}` | instead of `totp` when two-step login is on |
| `account.passkey.list` | — | `{passkeys: [{id, name, created, last_used}], available}` |
| `account.passkey.begin` | `password`, `code` (two-step code; required when two-step login is on, since 4.1: `totp_required` without it) | `{challenge, options}` |
| `account.passkey.finish` | `challenge, credential, name?` | `{passkey: {id, name, created, last_used}}` |
| `account.passkey.delete` | `id` | `{}` |

`options` is the standard WebAuthn JSON (`{publicKey: …}`, binary fields base64url) for
`navigator.credentials.create()` / `get()` or Android's Credential Manager; `credential` is
the answer in the same JSON form (`id, rawId, type, response{…}`, binary fields base64url).
User verification is always required, so a passkey counts as both factors. The relying
party id is the host of the server's public address; Android app origins
(`android:apk-key-hash:…`) are accepted for the signing certificates listed in
`/.well-known/assetlinks.json`, which the server serves. A challenge is valid once, for 5
minutes; a reused or unknown one gives `expired`. `account.status` adds `passkeys` (count).
At most 10 passkeys per account.

Database schema 23: `messages.expires`, `channel_privacy`, `dm_privacy`,
`e2ee_history.expires`, `users.webauthn_id`, `passkeys`.

#### 27.4.1 Login without a name (since 3.0, karar 0050 §F)

| Method | Params | Result |
|---|---|---|
| `auth.passkey.begin` | no `login` (or an empty one) | `{challenge, options}` with no `allowCredentials` |
| `auth.login` | `passkey: {challenge, credential}`, no `login`, no `password` | as a password login |

The authenticator offers the discoverable credentials ("passkeys" in the narrow sense) it
holds for the relying party; its answer must carry `response.userHandle`, the account's
WebAuthn user handle. The server looks up the passkey by credential id **and** user
handle (both must match one stored passkey) and then checks the signature with its public
key. A missing or mismatching handle gives `unauthorized`. If `login` is sent anyway, the
passkey must belong to that account, as before.

`options.mediation` is `"conditional"`: a client offering passkeys in a name field's
autofill list (`<input autocomplete="username webauthn">`) passes it on to
`navigator.credentials.get()`; a client with its own button leaves it out, and the
browser or phone shows its passkey window. Android's Credential Manager takes the same
`publicKey` options.

`account.passkey.begin` asks for a discoverable credential where the authenticator can
(`authenticatorSelection.residentKey: "preferred"`, `requireResidentKey: false`). Passkeys
made by phones and browsers' password managers are discoverable; a security key without
room for one still makes an ordinary credential, which keeps working with `login`.
Passkeys added before 3.0 are discoverable when the authenticator made them so anyway
(phones, password managers); the rest need the name.

Limits: at most 3 open nameless requests per IP address (a fourth drops the oldest) and
1000 on the whole server (the oldest goes first), apart from the per-account limit of 3
for named requests; `auth.passkey.begin` without `login` answers `rate_limited` after 30
requests from one address in 10 minutes. The admin panel's `POST /api/admin/passkey/begin`
with `{}` (or `login: ""`) starts a nameless login (20 requests per address in 10
minutes, as for named ones), and `POST /api/admin/login` accepts `{passkey}` without
`login` and `password`; panel rights and the admin two-step policy are checked as usual.

## 28. Tournaments, 101 okey, dama and spectator chat (since 2.0, karar 0048 §E)

### 28.1 New built-in games

`game.kinds` lists `okey101` ("101 Okey", 2–4 seats, computer players fill empty seats,
with `options: [{key: "hands", choices: 1/3/5/7, default: 3}]` in the same form as the card
games' options, §20.2) and `dama` ("Dama", Turkish draughts, 2 seats,
a computer player may take the empty seat). Both have a move clock (defaults 45 s and 30 s;
`games.move_time` in the admin settings). `game.create` accepts `options.hands` for
`okey101`.

- **okey101 moves:** `{draw: "pile"|"left"}`, `{meld: [[tile id, …], …]}` (open — runs and
  sets worth at least 101, or at least five pairs, all in one request — or lay more later;
  a pair opener lays only pairs, a run opener only runs/sets; at least one tile must stay in
  the hand), `{add: tile, to: meld index, end?: "low"|"high"}` (from the turn after opening),
  `{discard: tile}` (or `finish`). View: `hand` (own seat only), `counts`, `indicator`,
  `okey`, `pile`, `discards`, `turn`, `phase` (`draw`|`play`|`hand_end`), `melds: [{owner,
  kind: run|set|pair, tiles: [{id, c, n, as: {c, n}}], value}]` (`as` is the face a tile
  stands for; an okey in a set has `c: 4`), `opened: [null|"runs"|"pairs"]`, `opened_now`,
  `from_left`, `penalties`, `hand_no`, `hands`, `totals`, `past: [[score per seat]]`,
  `last_hand` (during the pause between hands and at the end: `{hand, winner, reason,
  scores, penalties, hands}`), `next_in` (ms of the pause), `rule: {open, pairs}`. The
  outcome's `scores` are the penalty totals (lower is better); ratings compare them that way.
- **dama moves:** `{path: ["c3", "c4", …]}` (every landing square of a capture), `{from, to}`
  when only one legal move goes there, `{draw: "offer"|"accept"|"decline"}`. View: `board`
  (64 entries `w`|`W`|`b`|`B`|null, a1 first), `white` (white to move), `moves` (for the side
  to move: `[{path, taken}]`, maximum capture applied), `must_capture`, `last`, `history`,
  `pieces: [[men, kings], [men, kings]]`, `quiet` (plies without capture or man move),
  `draw_offer`.

### 28.2 Spectator chat

`game.chat` from a spectator goes to the spectators' own chat: the event `game.chat {id,
line}` (`line.role: "spectator"`) reaches spectators and the players who turned it on.
Players' lines reach everyone at the table as before.

| Method | Params | Reply |
|---|---|---|
| `game.spectator_chat` | `id, on` | `{table}` — a seated player shows / hides the spectators' chat |

The table view adds `spectator_chat` (last 50 lines; `null` for a player who has not turned
it on) and `see_spectators`. `chat` now holds only players' lines.

### 28.3 Tournaments

Two-player built-in games only (`kind` with `min ≤ 2 = max`). Rules for people:
`docs/TURNUVA.md`.

| Method | Params | Reply |
|---|---|---|
| `tourney.list` | — | `{tournaments: [summary], can_create, kinds: [{key, name}]}` — open and running ones, and those ended in the last 14 days |
| `tourney.get` | `id` | `{tournament: detail}` |
| `tourney.create` | `name` (1–60), `kind`, `format: elim|league|swiss`, `starts?` (ms; at least 1 minute, at most 30 days ahead; default 15 minutes), `max_players?` (2–64, league ≤ 16; default 16), `options?: {time}` (chess) / `{move_time}`, `rounds?` (Swiss, 0 = automatic), `double?` (league), `forfeit?` (seconds, 60–1200, default 300), `prize_role?` (role id), `channel?` (announcements), `about?` (≤ 300) | `{tournament: detail}`. Allowed for the owner, `ADMIN` or `MANAGE_GAMES`; for anyone with `GAMES` when `games.tourney_members` is on. The prize role may not be `@everyone`, an admin role, or above the creator's rank. |
| `tourney.join` | `id` | `{tournament}` — while `open`; `conflict` when full or closed |
| `tourney.leave` | `id` | `{tournament}` — while `open` the place is freed; while `running` the player withdraws (a game in play is resigned, a waiting table is forfeited, later matches are lost) |
| `tourney.start` | `id` | creator or admins; starts now (at least two players) |
| `tourney.cancel` | `id` | creator or admins; open tables close without a result |
| `tourney.result` | `match, result: a|b|draw` | creator or admins, while the tournament runs; sets a stuck match (no `draw` in elimination, not for a bye); a creator without `ADMIN`/`MANAGE_GAMES` cannot set their own match (`forbidden`) |

**Summary:** `{id, name, kind, kind_name, format, format_name, options, time, about, by,
created, starts, max_players, players: [names], prize_role: {id, name, color}|null,
channel, forfeit, rounds, round, round_name, status: open|running|done|cancelled, winner,
ended}`. **Detail** adds `players_detail: [{user, seed, rating, withdrawn}]`, `standings:
[{user, seed, rating, withdrawn, points, played, won, drawn, lost, buchholz, sb,
reached}]` (points in whole units with halves), `rounds_detail: [{round, name, matches:
[{id, slot, a, b, result: a|b|draw|bye|none|null, reason, games, game, table: {id, status,
turn, watchers, ready, deadline}|null}]}]`, and for the caller `joined`, `my_table`,
`can_manage`. `game` is the `game_results` id for `game.replay`.

**Running:** at `starts` the players are seeded by their rating in that game (ties: earlier
registration). Elimination: a bracket of the next power of two, byes to the top seeds; a
drawn game is replayed with colours swapped, after three draws the higher seed goes on.
League: the circle method (one player rests per round when odd), optionally twice. Swiss:
score groups, top half against bottom half, no rematch when avoidable, a bye (a win's
points) to the lowest-ranked player without one; colour to whoever had white less often.
Points 1 / ½ / 0. Tie-breaks: league Sonneborn-Berger; Swiss Buchholz then
Sonneborn-Berger; then wins and seed. Elimination standings order by the round reached.

**Tables:** for every match the server opens a lobby table with both players seated and
the tournament's time rule; the summary carries `tourney: {id, match, name, round, ready:
[bool, bool], deadline}`. `game.join` by a seated player means ready; the game starts when
both are. At `deadline` the ready one wins without a game (`"<name> gelmedi, hükmen"`, not
rated and not recorded); neither ready: no points for either (league, Swiss) or the higher
seed goes on (elimination). `game.rematch` is refused; `game.close` / `game.kick` need
`MANAGE_GAMES`; a table closed without a result is opened again. Results are rated like
any game between two people.

**Events:** `tourney.updated {tournament: summary}` to everyone connected on every change.
`game.alert {id, kind: "tourney", by: <tournament name>, table}` to both players when their
table opens; someone not connected gets a private message from the system account instead.
Announcements go into `channel` from the system account (`extra.tourney = {id}`): created,
started / could not start, each new round, finished (winner and podium), cancelled. The
winner gets `prize_role`.

**Admin** (`POST /api/admin/games`): `tourney.list` (also `kinds`, `roles`, `channels`,
`clocks`, `move_times` for the form), `tourney.get {id}`, `tourney.create {…}`,
`tourney.cancel {id}`, `tourney.start {id}`, `tourney.result {match, result}`. Settings:
`games.tourney_members` (bool, default false). Audit actions: `tourney.create`,
`tourney.cancel`, `tourney.result`, `tourney.prize`.

Database schema: 25 (`tournaments`, `tournament_players`, `tournament_matches`).

## 29. Bots and developers (since 2.0, karar 0048 §F)

Guides: `docs/BOT-MAGAZASI.md` (store, catalog, scopes), `docs/LUA.md` / `docs/LUA.en.md`
(scripts), `docs/BOT-API.md` / `docs/BOT-API.en.md` (writing bots). Numbered after §28
(tournaments).

### 29.1 Bot token scopes

A bot account may carry scopes (`bot_scopes`). They limit what its token may do on top of its
roles' permissions; a method outside them answers `forbidden` with an English `msg` naming
the scope. Bots without a scopes row (made before 2.0) keep every scope; people have none.

| Scope | Methods |
|---|---|
| `messages.send` | `msg.send` to `#channel`, `msg.edit`, `msg.delete` (own), `typing`, `msg.schedule*` (to `@user` also `dm`) |
| `messages.read` | channel message events (see below), `msg.history`, `msg.search` (with `read_channels`: only with a `target`), `msg.pins`, `inbox.*` (with `read_channels`: not `inbox.list`, `inbox.activity`, `inbox.search`) |
| `messages.manage` | `msg.delete` (others'), `msg.pin`, `msg.unpin` |
| `reactions` | `msg.react`, `msg.unreact` |
| `dm` | `msg.send` and `msg.schedule` to `@user`, `fun.send` |
| `threads` | `msg.send` with `thread` |
| `commands` | `command.register`, `interaction.reply|defer|followup|update` |
| `roles` | `role.assign`, `channel.role`, `role.create|update|delete|reorder` |
| `channels` | `channel.join` of a channel that does not exist yet, `channel.update|delete|reorder|topic`, `channel.perms.set`, `category.*` |
| `moderation` | `channel.kick|ban|unban|mute` |
| `games` | `game.*` |

`read_channels` (channel ids) narrows `messages.read` to those channels (empty: every channel
the bot is in). A bot that may not read a channel gets none of its broadcast events
(`message.new`, `message.edited`, `message.deleted`, `reaction.updated`, …) and cannot ask for
its history; interactions and private messages still reach it. New bots made in the panel get
`messages.send`, `messages.read`, `reactions`, `dm`, `threads`, `commands` unless the request
says otherwise.

### 29.2 Internal bots (store bots and scripts)

Store bots and Lua scripts are bot accounts (`kind = "bot"`) run by the server. Their commands
are ordinary bot commands (§24.2), may use the `duration` option type, are visible in every
channel (the bot joins a channel when it answers there) and are always `online: true` in
`command.list`. Their interactions never time out for lack of a connection: the server answers
them itself. They have no token; `POST /api/admin/bots/{id}/token` and `DELETE
/api/admin/bots/{id}` refuse them (`400`).

### 29.3 Admin panel: store

All need an admin (§23); every change goes to the audit log.

| Endpoint | Body | Reply |
|---|---|---|
| `GET /api/admin/store` | — | `{bots: [StoreBot], channels: [{id, name}], roles: [{id, name, color, position, allowed}], already: [{name, description, page, icon}], directory}` |
| `POST /api/admin/store/{slug}` | `{enabled?: bool, config?: {…}}` | `StoreBot` |
| `POST /api/admin/store/{slug}/action` | `{action, id?}` | `StoreBot + {result}` |

```
StoreBot {slug, display, icon, color, summary, about, scopes: [{key, name, description}],
          commands: [{name, description, usage, who}], enabled, installed, bot: {id, username, display_name}|null,
          config, schema: [Field], stats}
Field    {key, type: "number"|"text"|"textarea"|"url"|"bool"|"select"|"channel"|"channels"|"role"|"time"|"date"|"days"|"list",
          label, hint?, min?, max?, options?: [[value, label]], half?, show_if?: [key, value], hide_if?: [key, value],
          fields?: [Field] (list), max_items?, add?}
```

Slugs: `seviye`, `besleme`, `zamanlayici`, `cekilis`, `uyari`, `istatistik`. `config` is checked
and cleaned (Turkish `error` on `400`), e.g. level roles may not be powerful roles or roles
above the admin. Actions: `besleme/check` (`result: {posted, errors}`), `seviye/seed`,
`seviye/reset` (`result: {people}`), `zamanlayici/send {id}`, `uyari/delete {id}`,
`cekilis/end {id}`. Audit: `store.enable`, `store.disable`, `store.settings`, `store.seed_xp`,
`store.reset_xp`, `store.announce`, `store.warn`, `store.warn_delete`, `store.mute`.

### 29.4 Admin panel: bots and scopes

`GET /api/admin/bots` adds to each bot `scopes` (sorted list, or `null` for an old bot),
`read_channels`, `legacy`, `origin: {kind: "own"|"store"|"script"|"catalog", …}` (catalog:
`slug, name, homepage, source, author, directory`), and to the reply `scopes` (all scopes with
Turkish names and descriptions) and `default_scopes`. `POST /api/admin/bots` takes `scopes?`.
`POST /api/admin/bots/{id}/scopes {scopes, read_channels}` sets them (`bot.scopes` in the audit
log); internal bots are refused.
`POST /api/admin/bots/{id}/name {username?, display_name?}` and `POST /api/admin/webhooks/{id}/name`
(5.1) rename one, store and script bots included; the token or address stays. With a new username its
connections are closed (it resumes with the same token) and everyone who shares a conversation with it
gets `user.renamed {old, name}`, then `profile.updated`. Audit: `bot.rename`, `webhook.rename`. Since 5.3 administrators can rename people too
(`user.edit`): the person's own apps get `user.renamed` as well, their connections close, and the same
session token comes back under the new name.

### 29.5 Community catalog

Directory side (`[directory] enabled = true`), CORS `*`:

| Endpoint | Body | Reply |
|---|---|---|
| `GET /api/directory/bots?q=&page=` | — | `{bots: [Entry], total, page, per}` (approved only, 24 a page) |
| `GET /api/directory/bots/{slug}` | — | `Entry` (approved only; else `404`) |
| `POST /api/directory/bots` | `Submission` | `{slug, status: "pending", edit_key, note}`; 5 an hour per address (`429`) |
| `POST /api/directory/bots/{slug}` | `Submission`, header `X-Magnup-Edit-Key` | `{slug, status: "pending"}`; wrong key `403` |

```
Submission {name 2–60, description 10–500, homepage (https), source? (https), author ≤60,
            permissions: [scope], slug?,
            manifest: {username (2–24), display_name?, commands?: [CommandSpec] ≤50,
                       endpoint? (https), setup? ≤1000, webhook?: bool}}
Entry      Submission (cleaned) + {slug, submitted, updated, third_party: true}
```

A manifest with commands always gets the `commands` scope. Errors: `{error (Turkish), code}`.

Listing side (every server; the directory is the discovery directory URL, §26):

| Endpoint | Body | Reply |
|---|---|---|
| `GET /api/admin/catalog?q=&page=` | — | `{directory, catalog: {bots, total}, error: string|null, installed: [{bot_id, slug, name, homepage, source, author, installed, username, online}], scopes, channels, review}` |
| `POST /api/admin/catalog/install` | `{slug, channels: ["#name"]}` | `{id, username, token, webhook: url|null, setup, endpoint, warning, url}` |

Install reads the entry from the directory (never from the browser), refuses one that is not
approved, creates the bot account (user name made unique), sets its scopes to the entry's
`permissions`, adds it to the channels, pre-registers the manifest's commands, creates a
webhook in the first channel when `webhook` is true, records `catalog_installs` and writes
`catalog.install`. Directory admins: `GET /api/admin/catalog/review` →
`{entries: [Entry + {status, note}], statuses, scopes}`; `POST /api/admin/catalog/review
{slug, status?: "pending"|"approved"|"rejected"|"hidden", note?, delete?}` (`catalog.review`).
Both `404` when the server is not a directory.

### 29.6 Lua scripts

Owner only (others get `403`; `GET /api/admin/scripts` answers `{owner: false}` to admins).

| Endpoint | Body | Reply |
|---|---|---|
| `GET /api/admin/scripts` | — | `{owner, scripts: [Script], roles, channels, limits}` |
| `POST /api/admin/scripts` | `{id?, name, code, roles: [role id], hosts: ["host"]}` | `Script (full) + {load_error: string|null}` |
| `GET /api/admin/scripts/{id}` | — | `Script (full)` |
| `POST /api/admin/scripts/{id}/enabled` | `{enabled}` | `Script (full)`; `400` when the script does not load |
| `POST /api/admin/scripts/{id}/test` | `{event: "message"|"command"|"join"|"button"|"timer", sample: {text?, command?, options?, user?, channel?, button?, timer?}, code?}` | `{ok, ran?, error?, actions: [{action, detail}], ms, registration}` |
| `DELETE /api/admin/scripts/{id}` | — | `{}` (also its bot account, store and log) |
| `DELETE /api/admin/scripts/{id}/logs` | — | `Script (full)` |

```
Script {id, name, enabled, bot, roles, hosts, meta: {events, commands, timers}, errors, last_error,
        last_run, runs, updated, updated_by, lines; full: + code, logs: [{ts, level, event, text}], keys}
```

Saving loads the script in the sandbox (`docs/LUA.md` §5) to learn its events, commands and
timers; a script that does not load is saved but switched off. A test run executes the given
or saved code with a made-up event and records actions instead of doing them. Audit:
`script.create`, `script.update`, `script.enable`, `script.disable`, `script.delete`,
`script.auto_disable` (after 10 failed runs in a row).

### 29.7 Configuration and schema

`magnupd.toml`: `[bots] allow_private_hosts = false` — when true, feeds and scripts may read
addresses on the local network (development and tests only).

Database schema 26 (one idempotent block, `CREATE TABLE IF NOT EXISTS`): `store_bots`,
`store_xp`, `store_warnings`, `store_giveaways`, `store_feed_items`, `bot_scopes`, `scripts`,
`script_kv`, `script_logs`, `catalog_bots` (directory), `catalog_installs`.

## 30. Four-player tournaments, dama clock and 101 okey table rules (since 3.0, karar 0050 §B–D)

### 30.1 Dama clock and premove

Dama is played with a chess clock (§18): `game.kinds` gives dama `times` (the chess clocks,
now including `"5+3"`, plus `"none"`) and `default_time` (the server's `games.dama_clock`,
default `"5+3"`). `game.create` takes `options.time` for dama as for chess; the table's
`clock` is `{kind: "chess", left, inc, running}`. When the clock runs out the player loses
(`"<name> için süre doldu"`). Against a computer, which answers within the same request, the
mover still gets the increment and the clock runs for them again. Dama no longer has a move
clock (`games.move_time.dama` is ignored and dropped on the next save).

Premove is a client feature, as in chess: while the opponent is to move the app queues one
move (from, to); when the turn comes it sends `{path}` of a legal move from `from` to `to`
(the server's `moves`), or drops the premove when none exists (for example a capture has
become compulsory).

Admin settings (`POST /api/admin/games` `settings.save`): `games.dama_clock` (a clock key or
`"none"`).

### 30.2 Okey with several hands

`game.kinds` gives `okey` `options: [{key: "hands", choices: 1/2/4/6/8, default: 1}]`;
`game.create` takes `options.hands`. With more than one hand the deal moves one seat each
hand, a hand's winner scores its points (1; 2 for pairs or an okey discard; 4 for both), a
hand with no winner scores 0, and after the last hand the highest total wins (the outcome's
`scores` are the totals). The view adds `hand_no`, `hands`, `totals`, `past`, `last_hand`
(`{hand, winner, reason, scores, hands}`, during the pause between hands and at the end),
`next_in`, and `phase: "hand_end"` during the pause (no moves; `turn` is null). One hand
works as before.

### 30.3 101 okey table rules

`game.kinds` lists for `okey101`, after `hands`, four options with choices `false`/`true`
(default `false`, which is pagat.com's rules): `team` (eşli 101), `swap` (okeyi gerçek taşla
değiştirme), `katlama` (katlamalı açma), `indicator` (göstergeyi gösterme). `game.create`
takes them in `options`; the table's `options` and the recorded game's options carry them.

- **swap:** move `{swap: tile, to: meld index}`. Allowed after the turn the player opened in,
  once a turn, for runs and sets: `tile` must be the real tile an okey in that meld stands
  for (in a set any missing colour of that number). The tile takes the okey's place, the
  okey goes to the hand and must be laid or added in the same turn: discarding it is refused,
  keeping it costs 101 at the discard (`notes`: "yerden aldığı okeyi kullanmadı").
- **katlama:** an opening must beat the best opening of the hand so far: runs/sets more points
  than the highest run opening (at least 101), pairs more pairs than the most pairs opened with
  (at least five). `rule: {open, pairs}` in the view gives the current bar.
- **team:** four seats only; seats 0+2 and 1+3 are partners. When one goes out the partner
  writes 0 for that hand (penalties still count). The game ends on the team totals: `winners`
  are both partners, the outcome's `scores` give each seat its team's total. View:
  `team_totals: [seats 0+2, seats 1+3]`.
- **indicator:** move `{show: tile}` during the player's first turn of the hand (before their
  first discard, also before drawing): a tile with the indicator's face; each copy once.
  −101 for that hand (`bonus` per seat in the view and in `last_hand`). View: `can_show`,
  `indicator_shown: [tile ids]`.

The view always has `rules: {swap, katlama, team, indicator}`, `bonus` and, for the seat to
move, `swapped` (the okey taken this turn, or null). Computer players use all four rules.

### 30.4 Four-player tournaments

`tourney.list` `kinds` now include `okey` and `okey101` with `group: true`. They use the same
methods and formats with a table of four as the match:

- `format: "elim"` is **masa elemesi**: tables of three or four people (computer players in
  the other seats), dealt round the tables by seed like a snake; the best two people of each
  table go on (place, then seed); four or fewer play the final table. Five players: seed 1
  goes through without playing (a bye). `rounds` is computed at the start.
- `format: "league"` is **puan ligi**: `rounds` (1–10, default 3); every round the players
  are seated again so that as few as possible sit with the same people twice.
- `format: "swiss"` is **İsviçre usulü masalar**: `rounds` (1–10, default 3); players with
  similar points sit together, a repeat table-mate only when it cannot be avoided.
- Tables per round: as few as possible, sizes as even as possible (e.g. 5 → 3 + 2, 6 → 3 + 3,
  13 → 4 + 3 + 3 + 3). `max_players` up to 64 in every format; `double` does not apply.
- `options`: `move_time`, `hands` (okey 2/4/6/8, default 4; 101 okey 1/3/5, default 1) and for
  101 okey `swap`, `katlama`, `indicator` (`team` is not offered: places are per person).
- **Places and points:** a table ranks its four seats by the game's scores (101 okey: lower
  is better); tied seats share a place; people who did not come or withdrew are last.
  Placement points 1st 3, 2nd 2, 3rd 1, 4th 0 (tied places share the points they cover,
  in halves). Standings: masa elemesi by round reached, place in it, game score, seed; puan
  ligi by points, firsts, game score, seed; İsviçre usulü by points, Buchholz (sum of
  table-mates' points), game score, seed. The game score is the sum of the table scores, with
  101 okey's penalty points turned round (higher is better).
- **Tables:** the table summary's `tourney.ready` has one entry per seat (computer seats are
  ready). The game starts when every person is ready. At `deadline`, with at least two people
  ready, it starts with computer players for those who did not come; with fewer, there is no
  game (the one who came is first, the others last). A person who withdraws or misses the
  turn `max_timeouts` times in a row is replaced by a computer player for the rest of the
  game and placed last. Tables with a computer seat are not rated.
- **Detail:** the summary adds `group`; `format_name` is "Masa elemesi" / "Puan ligi" /
  "İsviçre usulü masalar". `standings: [{user, seed, rating, withdrawn, points, played,
  firsts, score, buchholz, reached, place}]`; `rounds_detail[].matches: [{id, slot, players:
  [{user, place, points, score, through}], bots, result: "done"|"bye"|null, reason, games,
  game, table}]` (`through`: went on, masa elemesi).
- `tourney.result {match, places: [1–4 per person, in the order of players]}` enters a
  table's result by hand (creator or admins; not one's own table without `ADMIN`/
  `MANAGE_GAMES`); also in the admin API.

Database schema 29: `tournament_matches` gains `seats`, `places`, `scores` (JSON text,
empty for two-player matches; guarded `ALTER TABLE`).

## 31. Lua bot events and server smoothness (since 3.0, karar 0050 §G, §I)

See `docs/LUA.md` §3.1–3.2 and `docs/PERFORMANS.md`. Numbered after §30.

### 31.1 Events that follow `messages.read`

Bot tokens limited by scopes (§29) receive a channel's `typing` and `poll.updated` events, and
the `message.new` of system lines (disappearing-message notices) and the `message.edited`
that completes a game invitation, only when they may read that channel: the
`messages.read` scope and, if read channels are set, that channel among them — the same rule
as `message.new`, `message.edited`, `message.deleted`, `reaction.updated`, `message.pinned`
and `thread.updated` since 2.0. People and bots without a scope row (made before 2.0) are
unchanged. `typing` now goes only to accounts that are online.

### 31.2 Unread counts

`unread` in `ChannelState` and `DmState` (and the mention count in `ChannelState`) is
counted over the newest 1000 unread messages at most, so it is never above 1000. Apps show
"99+" anyway. `inbox_unread` in `ready` (at most 99, §17) looks at the server's newest 20 000
messages only.

`ready` is built on a blocking thread after the login reply; an event for the account can
arrive just before it (as before, `ready` describes the state when it was built).

### 31.3 Lua scripts (dashboard)

`Script.meta` gains `bots: [event]` — the events registered with `{bots = true}`
(`"message"`, `"dm"`). `meta.events` may contain `"dm"`.

| Endpoint | Change |
|---|---|
| `POST /api/admin/scripts/{id}/test` | `event` may be `"dm"` (a private message to the script's bot; the answer goes to `@user`); `sample.bot: bool` marks the made-up message as a bot's |

Scripts see bots' messages only with `{bots = true}`, never their own bot's, and not beyond
two bot hops from a person (20 bot messages a minute per script and conversation). The `dm`
event fires only for private messages to the script's own bot, never between people, never
for end-to-end encrypted messages.

### 31.4 Schema

Database schema 28 (one idempotent block, indexes only): `messages_channel_ts (channel_id,
ts)`, `messages_dm_ts (ts) WHERE dm_id IS NOT NULL`, `messages_from (from_id, deleted)`,
`members_user (user_id)`, `dms_b (b)`, `reports_message`, `reminders_message`,
`push_pending_message (message_id)`, `e2ee_history_expires (expires) WHERE expires IS NOT
NULL`.

## 32. Yakındakiler and Güvendeyim (since 3.1, karar 0051 §A)

See `docs/YAKINDAKILER.md`. Numbered after §31. Messages written without internet travel between
nearby devices of members of one server and reach the server when any device gets online;
Güvendeyim is a server-wide "are you safe?" poll.

### 32.1 Certificates and items

The server has an Ed25519 key; its public half (32 bytes, base64url without padding) is the
**server id** `srv`. Keys and signatures in this section are base64url without padding.

```json
"cert": {"srv": "…", "uid": 7, "name": "deniz", "key": "<device Ed25519 public key>", "e2ee": "<device id>", "exp": 1768900000000, "sig": "…"}
"item": {"id": "<16 random bytes>", "cert": {…}, "ts": 1766300000000, "ttl": 259200, "kind": "room", "to": 9,
         "body": "<JSON text>", "sig": "…", "hops": 2}
```

- `cert.sig` is the server's signature over the UTF-8 text
  `magnup-nearby-cert-v1\n{srv}\n{uid}\n{name}\n{key}\n{e2ee or empty}\n{exp}`.
- `item.sig` is the device key's (`cert.key`) signature over
  `magnup-nearby-item-v1\n{id}\n{srv}\n{uid}\n{key}\n{ts}\n{ttl}\n{kind}\n{to or empty}\n{body}`
  (`srv`, `uid`, `key` from the certificate).
- `hops` is not signed; every device that receives an item adds one. At most 16.
- `kind`: `room` (body `{"t": text}`, at most 1000 characters), `dm` (requires `to`; body
  `{"e2ee": <first-stage payload, §21>}` — never plaintext), `safe` (body `{"s": "ok"|"help",
  "note"?: ≤140 characters, "loc"?: {"lat", "lon", "acc"?}, "poll"?: id}`).
- Limits: `ttl` 60 s – 72 h; `body` at most 4096 bytes and a JSON object; `ts` at most one hour
  in the receiver's future; `cert.exp ≥ ts`. The reference implementation is
  `crates/magnup-proto/src/nearby.rs`.

### 32.2 Methods

| Method | Params | Returns |
|---|---|---|
| `nearby.cert` | `key` (Ed25519 public key), `e2ee?` (this account's end-to-end device id whose signing key `key` is) | `{cert, srv, name}`; valid 30 days. People only (not bots). Not verified → `unverified`; suspended → `suspended`. Wrong `e2ee` → `bad_request` |
| `nearby.roster` | — | `{srv, members: [{id, name, display, key, sign, ksig}]}`: verified, not suspended people; `key` is the first-stage end-to-end key or null; `sign` and `ksig` (4.1, §35) let the app check it |
| `nearby.upload` | `items: [item]` (≤ 100; larger → `too_large`) | `{results: [{id, status}]}`, `status`: `ok`, `dup` (already handed in), or a refusal: `server`, `format`, `cert`, `signature`, `future`, `expired` (older than 72 h + 1 day), `hops`, `user` (author not a member any more), `keys` (dm keys are not the two people's current keys), `blocked`, `banned` (a room message whose author is banned from `#yakındakiler`; a Güvendeyim answer still counts in the poll), `verification` (the author does not pass the server's verification level yet; not for `safe`), `muted` (a room message whose author is muted in `#yakındakiler`), `slow` (the channel's slow mode, measured between the items' `ts`), `limit` (the author wrote more than 30 `room` / 60 `dm` / 10 `safe` items within 5 minutes either side of this one), `error` (the server failed; apps retry with back-off). For `safe`, `banned`/`muted`/`slow`/`limit` only leave out the line in the channel: the answer counts and the status is `ok`. 30 calls a minute per person → `rate_limited` |
| `safety.start` | `title` (1–100), `note?` (≤ 300), `minutes?` (10–10080) | `{poll}`. Owner and `admin` only (`forbidden`); one running poll (`conflict`) |
| `safety.end` | `id` | `{poll}`. The starter or an administrator |
| `safety.answer` | `id, status: "ok"|"help", note? (≤ 140), loc? {lat, lon, acc?}` | `{answer, counts}`; `forbidden` once the poll ended |
| `safety.get` | `id` | `{poll, answers, unanswered: [name] (≤ 300), unanswered_count, mine, locations: bool}` |
| `safety.active` | — | `{poll | null, mine | null, can_start}` |
| `safety.list` | — | `{polls: [poll] (newest 20), can_start}` |

Any member may hand in anyone's items with `nearby.upload` (that is the point). Accepted items
are stored once per `id`: a `room` item becomes a message from its author in `#yakındakiler`
(made on first use; `@herkes` may not send or open threads there; author and uploader are made
members), a `dm` item a message in the two people's private chat (`extra.e2ee` as sent), a `safe`
item an answer (`via: "nearby"`) in the poll running when it was written (`poll` if it names one
running then, else the one running then) plus a line `✅ Güvendeyim: …` / `🆘 Yardım lazım: …`
in `#yakındakiler` with `extra.safe = {status, poll}`. These messages carry `extra.nearby = {id,
hops, created, received}` and `ts` = the item's `ts` (never later than the server's clock).

`poll`: `{id, title, note, by, created, ends, ended, active, counts: {ok, help, none, members}}`.
`answer`: `{user, status, note, ts, via: "online"|"nearby", hops, loc?}` — `loc` only for the
person, the poll's starter and administrators. A person's newer answer (by `ts`) replaces the
older. A poll whose `ends` passed is ended (checked when read).

### 32.3 Events

| Event | Payload | To |
|---|---|---|
| `safety.poll` | `{poll}` | everyone online, when a poll starts or ends |
| `safety.answer` | `{poll, answer (without loc), counts}` | everyone online |

### 32.4 Device to device

Between devices (same Wi-Fi: UDP beacons to port 47474, broadcast and group 239.255.42.99, then
TCP, port 47475 by default; Wi-Fi Direct: TCP to the group owner; Bluetooth LE: an insecure L2CAP
channel whose PSM is in the advertisement's service data under UUID
`6d61676e-7570-4e65-6172-627930303031`), each frame is a 4-byte big-endian length and a JSON
object (≤ 512 KiB):

| Frame | Meaning |
|---|---|
| `{"t": "hello", "v": 2, "node", "nonce", "tags": [tag]}` | First frame both ways: a random node id (≤ 32 characters), a fresh random nonce (16 bytes) and the day's tag of each server; no names. No tag of ours (or `v` ≠ 2) → `bye` |
| `{"t": "proof", "p": [hmac]}` | After the other's `hello`: for each of our servers whose tag it showed, HMAC-SHA-256(key = the full `srv`, `magnup-nearby-member-v1\n{my node}\n{its node}\n{its nonce}`). No valid proof → `bye` |
| `{"t": "auth", "certs": [cert], "sigs": [sig]}` | Only after a valid `proof`, and only for the servers it proved: each certificate with the device key's signature over `magnup-nearby-hello-v1\n{srv}\n{my node}\n{its node}\n{my nonce}\n{its nonce}`. Certificates whose signature fails are ignored; none left → `bye`. Only verified accounts are "nearby" and give the connection its node id |
| `{"t": "inv", "srv", "sum", "n"}` | Per shared server (after `auth`): first 16 bytes of SHA-256 over the sorted live item ids, each followed by `\n` |
| `{"t": "ids", "srv", "ids": [id]}` | When the sums differ (≤ 5000 ids) |
| `{"t": "items", "list": [item]}` | Items the other lacks (≤ 50 per frame); later every new item |
| `{"t": "ping"}` / `{"t": "bye"}` | Keep-alive every 30 s (90 s silence closes) / leaving |

Tag: the first 8 characters of base64url(HMAC-SHA-256(key = `srv` as text,
`magnup-nearby-tag-v1\n{floor(unix ms / 86400000)}`)); tags of the previous, current and next UTC
day are accepted.

Two verified connections to the same device (same node id and a certificate key that signed on
both): both ends keep the one with the smaller key, where a connection's key is the first 12 bytes
of SHA-256(`{smaller nonce}\n{larger nonce}`), base64url.

Beacon (UDP): `{"magnup-nearby": 2, "node", "port", "tags": [tag]}`.

Version 1 (certificates in `hello`, beacon with `srv` prefixes) existed only in 3.1 test builds and
is not accepted.

### 32.5 Schema

Database schema 30 (one idempotent block): `nearby_server (id = 1, seed, created)`,
`nearby_items (id PRIMARY KEY, from_id, kind, created, received, uploader, hops, message_id)` with
`nearby_items_received` and `nearby_items_from (from_id, kind, created)` (also created at every
start, for databases from 3.1 test builds), `safety_polls (id, title, note, by_id, created, ends, ended)` with
`safety_polls_by`, `safety_answers (poll_id, user_id, status, note, lat, lon, acc, ts, via, hops)`
with `safety_answers_user`. The dashboard calls `safety.*` through `POST /api/admin/rpc`.

## 33. Telsiz (push-to-talk) channels (since 3.1, karar 0051 §B)

A channel of kind `ptt` is a walkie-talkie: a person holds a button, talks, lets go, and the
recording (a *clip*) plays for everyone in the channel, one clip after another. One person
talks at a time; the server keeps the *floor*. Clips are short recordings posted when the
button is let go (not a live stream; see docs/TELSIZ.md for why). The floor itself is live.

### 33.1 Creating and settings

`channel.join {name, kind: "ptt", ptt_ttl?}` opens one. `ptt_ttl` is how long clips are kept
in seconds: one of `300` (default since 3.1: only people present hear it), `3600`, `21600`, `86400`, `259200`, `604800` or `0` (forever);
another value means the default. `Channel` gains `ptt_ttl` (present only for `ptt` channels).
`channel.update {name, ptt_ttl}` changes it (needs `MANAGE_CHANNEL`; `bad_request` for other
kinds or values); clips already in the channel (messages with `extra.ptt`; other messages keep
their own expiry) get the new expiry within moments.
`channel.updated` carries the new `ptt_ttl`.

`msg.send` to a `ptt` channel is refused (`bad_request`); clips come from `ptt.send`.

### 33.2 Methods

All take `target` (`#channel`). The caller must see the channel (`VIEW`) and be a member
(`not_member`); the channel must be `ptt` (`bad_request`).

| Method | Params | Result |
|---|---|---|
| `ptt.state` | `target` | `{ttl, ttls: [int], max_ms: 60000, grace_ms: 20000, speaker: Floor \| null, can_talk, can_cut}` |
| `ptt.talk` | `target` | `{since, max_ms}` — the floor is mine. `conflict` while someone else holds it (`msg` "Ece konuşuyor"), also when I hold it from another connection ("Başka bir cihazından konuşuyorsun" / "… ses gönderiliyor…") or my previous clip from this connection is still on its way ("Önceki sesin gönderiliyor…"); `forbidden` without `SPEAK`; `muted`; `verification`. Asking again from the same connection returns the same floor. |
| `ptt.release` | `target, sending?` | `{released}` — `sending: true`: I let go and my clip is on its way; the floor stays mine for `grace_ms` (state `sending`). Without it the floor is free at once. Releasing a floor I do not hold changes nothing (`released: false`). |
| `ptt.send` | `target, attachment, duration, waveform?` | `{message: Message}` — posts my clip and frees the floor. Needs the floor (from this connection; `conflict` otherwise, e.g. after a cut or a timeout), `SPEAK`, not muted. `attachment`: an unused upload of mine with an `audio/*` type; `duration` 1–61000 ms; `waveform` up to 64 values 0–255. |
| `ptt.cut` | `target` | `{cut: username \| null}` — frees the floor of whoever talks; their clip will be refused. Needs `VOICE_MODERATE`. Audit log `ptt.cut`. |

`Floor`: `{user, since (ms), state: "talking" | "sending", max_ms}`.

The clip is a channel message (`message.new` to the readers, the sender's other sessions
included) with `extra: {voice: {duration, waveform}, ptt: true}` and one audio attachment.
It counts for unread, history, search (empty text), deletion, bulk delete and phone
notifications ("📻 Telsiz sesi"). Its `expires` is set from the channel's `ptt_ttl` (none
when `0`); when due it is deleted with its file and `message.deleted {id, target, expired:
true}` goes out (§27).

### 33.3 Event

`ptt.floor {target, user, since, state, max_ms, reason?}` to the channel's members who can read
it, whenever the floor changes. `user: null` when it is free, then `reason` and `was` (who held
it): `done` (clip posted or let go), `cut` (with `by`), `left` (the speaker's connection
closed), `timeout` (no clip within `grace_ms`). `reason: "max"` comes with `state: "sending"`
when the speaker passed `max_ms` (+3 s): the server stops waiting for more talking; the app
should post what it recorded.

After a reconnect apps call `ptt.state`: the floor lives in the server's memory and is free
after a restart.

### 33.4 Permissions

Talking uses `SPEAK` (bit 15, the same as in voice rooms; label now "Konuşma (sesli oda,
sahne ve telsiz)"). It is in @herkes by default, so everyone who sees the channel may talk;
channel overrides restrict it. Cutting someone off uses `VOICE_MODERATE`; the clip lifetime
`MANAGE_CHANNEL`. No new bit.

### 33.5 Schema

Database schema 31 (idempotent): `ptt_channels (channel_id PRIMARY KEY REFERENCES
channels(id) ON DELETE CASCADE, ttl INTEGER NOT NULL DEFAULT 300)`. Channels of other kinds
have no row; a `ptt` channel without one keeps clips for a day.

### 33.6 Admin

`GET /api/admin/channels` gives `ptt_ttl` for `ptt` channels (`null` for others). The panel
creates channels with `POST /api/admin/rpc {m: "channel.join"}` (now allowed) and changes the
lifetime with `channel.update`.

## 34. Languages (since 4.0, karar 0053, docs/COK-DIL.md)

**Choosing.** A connection's language is the `locale` of its `auth.*` request, else of its
`hello`, else the account's (`users.locale`, schema 33), else the server's default
(Turkish); bot accounts default to English. A tag without a catalogue on the server falls
back to English (today the server has `en` and `tr`; the plural rules for `de`, `ru`, `uk`,
`az`, `ar`, `fa` are built in). The first tag an account logs in with becomes its own if it
has none; `account.update {locale}` changes it (and this connection's), and
`account.updated {locale}` goes to all of the user's connections. `ready.user.locale` is the
account's tag (or `null`). E-mails (codes) and phone notification texts use the account's
language.

**What is translated.** Every text the server writes for people comes in the reader's
language: error `msg` (with `key`/`args`, §2.1), system lines, command descriptions and
answers (§24.2), game texts (reasons, errors, game and rank names), tournament and event
notices, labels the server sends (permission names, store and panel texts). User content is
never translated: server name, rules, channel topics, messages.

**System lines.** A message the server writes (timer changes, bulk deletes, tournament
announcements, game and reminder notes, `/dice` results…) keeps its key in
`extra.i18n = {key, args}` (or `{text}` for a text made of several parts); its `text` column
holds the Turkish rendering (search, export). Whenever such a message is sent to a
connection (`message.new`, history, search, pins, edits) its `text` is rendered in that
connection's language, so two people in one channel each read their own language. Older
lines without `extra.i18n` stay as they were. A live event is rendered once per language,
not once per recipient.

**HTTP.** JSON answers of the HTTP API (admin panel, setup) are written in the language of
`X-Magnup-Locale`, else the `magnup_lang` cookie, else `Accept-Language`. The panel itself
takes its language from the cookie or the browser and has a language menu;
`GET /panel/locales/{lang}.json` serves its messages.

**Catalogues.** `crates/magnupd/locales/<lang>.json` (server) and
`crates/magnupd/web/locales/<lang>.json` (panel): flat `key → ICU MessageFormat` objects,
English being the source. A missing key falls back to English, then Turkish, then the key.
`tools/i18n-check.py` checks them.

## 35. End-to-end key signature and client checks (since 4.1)

The first-stage (version 1) X25519 account key is now signed by the account signing key,
so that the safety number (computed from the signing key) covers it as it covers devices:

- `ksig` = Ed25519 signature by the account signing key over `"magnup-key-v1" ‖ key`
  (the 32 raw bytes of the X25519 public key), base64 (88 characters).
- `e2ee.setup` takes `ksig?`. The server refuses one that does not verify against the
  account's (new) `sign` (`bad_request`). Without `ksig` it keeps the stored one only while
  `key` and `sign` stay the same; a new key or signing key drops it.
- It is reported wherever the key is: `e2ee.backup` (v: 2), `e2ee.keys`, `e2ee.devices`,
  the `e2ee.key` event and `nearby.roster` (with `sign`). Database: column `users.e2ee_ksig`
  (added when missing, no schema number of its own).
- 4.1 clients send `ksig` with `e2ee.setup` and add it once for accounts set up earlier
  (when `e2ee.backup` reports a different or null `ksig`). Servers before 4.1 ignore it.

Client rules (normative for 4.1 clients; details in `docs/SIFRELEME.md`):

1. A first-stage key is pinned per person. A different key replaces the pin only when it
   carries a valid `ksig` under the person's known signing key, or after the signing key
   itself changed (reported as an identity change). A key reported as null keeps the pin.
2. A key signed once must stay signed or unchanged; a key without `ksig` is accepted on
   first use only (as the signing key is).
3. Received version-1 messages whose other-party key (`k` from others, `r` from my other
   devices) was never accepted for that person are shown with a warning; a version-1
   message claimed to be from me must carry my key in `k`.
4. After a conversation has used version 2, a fall back to version 1 is not silent: under a
   signed key the client shows a notice; under an unsigned key it holds the message, tells
   the user and sends only when asked again.
5. Cached plaintext (opened messages) is bound to sender and conversation; a session-repair
   answer is sent only for a message this device itself sent in the conversation named.
6. Yakındakiler private messages use the same pinned or signed key, never a list key that
   contradicts it.

## 36. Authenticated call notifications (since 4.1)

A phone gives the same push address (FCM token or UnifiedPush endpoint) to every server
it uses, so the `server` field of a call notification (§10) is only a claim: any of those
servers could ring, or stop the ring of, a call "from" another. Since 4.1 each call
notification is authenticated for the phone it goes to:

- The app makes a **call key** per account: 32 random bytes, unpadded base64url (43
  characters), kept on the phone with the push keys. It sends it with every
  `push.register` as `call_key` (the same key for the account while it stays registered).
  A malformed key is refused (`bad_request`). The server keeps it with the phone's
  registration (database: column `push_devices.call_key`, added when missing) and answers
  `call_mac: true`; servers before 4.1 ignore the field and do not answer it.
- Every call notification to such a phone (`call` and `call_end`) carries `mac` =
  HMAC-SHA256 under the call key's 32 bytes over the UTF-8 string
  `magnup-call-v1|<type>|<call_id>|<from>|<video>|<server>`, with the values exactly as
  in the notification and `from` and `video` empty for `call_end`; unpadded base64url
  (43 characters). Phones without a call key get notifications without `mac`, as before.
- The push gateway passes `mac` on like the other call keys (`magnup-push` 4.1; an older
  gateway refuses the unknown key with 400, so the gateway is updated first).
- Test vector: key `AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA` (bytes 1..32),
  `{"type":"call","call_id":"42","from":"ayse","video":"true","server":"https://chat.example.org"}`
  → `fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew`; the `call_end` of the same call
  → `4aMDNuF_twM9lRJApA8Q2BtzxCz672gSwLeJfcxVlHU`.

Client rules (4.1 apps, Android natively and in the app):

1. A push rings, or takes a ring away, only when its `mac` checks under one of the phone's
   call keys; the key that checks names the account (`server` is not used to choose it).
2. A push without a valid `mac` does not ring. If its `server` matches the saved address
   of an account whose server never answered `call_mac` (a server before 4.1), the app,
   when it runs, connects to that account; a real call then arrives as `call.ringing`
   after `ready`. Otherwise the push is ignored.
3. A `call_end` takes away only a ringing notification shown for the same account.

## 37. Windows notifications (since 4.2, karar 0058)

The Windows app (Microsoft Store package) gets a **WNS channel URI** from Windows and
registers it like a phone address: `push.register {kind: "wns", target: <channel URI>,
device: "Windows", call_key}`. The server accepts only `https://` URIs whose host is a
name under `notify.windows.com` (no user info, no port); others are `bad_request`.

A closed Windows app cannot run code when a push arrives, so it never fetches
`/api/push/pending`; the server queues nothing for a `wns` device. Instead the push
gateway turns each wake-up into a **toast** that Windows shows by itself:

- Message wake-up: the server sends `POST {push_gateway}/v1/wake {"token": <channel URI>,
  "kind": "wns", "lang": <account language>, "server": <public URL>, "server_name"}`.
  The toast says only "New message" (in `lang`; the words are the gateway's own, not the
  server's) under the server's name, one per server (a later one replaces it).
  Clicking it starts the app with `magnup://open?server=<URL>`.
- Call (§10.3): `{"token", "kind": "wns", "lang", "call": {...}}` with the same call
  object as for FCM, `mac` included (§36). The toast is an incoming-call toast (caller,
  voice or video, server name) with **Answer** and **Decline**; the toast and both buttons
  start the app with `magnup://call?type=call&call_id&from&video&server&mac&action=` (`open`,
  `answer`, `decline`). `call_end` removes the call's toast (WNS `X-WNS-Match` by tag).
- While the app runs (also hidden in the system tray) it keeps its connections, so the
  server sends nothing to its channel.

App rules: a `magnup://call` link can be opened by anything on the computer, so the app
acts on `answer` / `decline` only when `mac` checks under one of its call keys (§36); the
key names the account. Otherwise the link just opens the app (a server before 4.1 is
connected to, as in §36 rule 2).

Gateway: `/v1/wake` takes `kind` (`"fcm"`, the default, or `"wns"`); for `wns` the token
must be a channel URI as above, `lang` at most 16 letters, digits, `-`/`_`, `server` an
`http(s)://` address and `server_name` at most 200 bytes. It answers `503` when it has no
WNS credentials, `410` when WNS says the channel is gone (the server forgets it) and `429`
when WNS throttles. An older gateway does not know `kind` and would pass the channel to
FCM, which refuses it (`410`): **the gateway is updated before the servers**.

## 38. Connection log, public channels, saved messages, media (since 4.2, karar 0061 §C–D)

All of it is additive: a 4.1 app ignores the new fields and events; a 4.2 app checks
`ServerInfo.features` and keeps the 4.1 behaviour on older servers.

### 38.1 Connection log

Apps write each step of a connection into the server window, the way IRC clients do:
connecting, connected (address, TLS version, key exchange group and cipher suite as the app's
TLS library reports them; a browser cannot tell them), signed in, the server's name and
`version` and `created` (`ServerInfo`), the counts below, and `ServerInfo.welcome` (or
`description`) as the message of the day. On failure the app says why (address not found,
timeout, refused, certificate, TLS, not a Magnup server, protocol version, sign-in refused,
closed by the server) and when it tries again.

`ready.stats`: `{"users": n, "online": n, "channels": n, "public_channels": n}`: verified
human accounts, accounts with an open connection, the channels this person can see (the
public ones and the private ones they are in), and the public ones. The counts are only
sent to signed-in people; `/api/info` and `hello` carry `created` but no counts.

### 38.2 Public channels for everyone

A channel is *public* when `@everyone` may see it (`Channel.private` is false). Since 4.2:

- Every person who can see a public channel is a member of it automatically (accounts of
  kind `user`; not bots, not people banned from it). Those online when it is created (or
  opened up to everyone) get `channel.joined` at once; the others are joined when they next
  sign in, before their `ready` is built. A channel joined this way at sign-in starts read
  (its `last_read` is its newest message), so an upgraded server does not light up years of
  history.
- `channel.part` on a public channel, and being kicked from it, are remembered: the server
  does not join that person again until they `channel.join` it themselves.
- `channel.join {add_everyone}` keeps working; for a public channel it only adds the people
  who are offline right away instead of at their next sign-in.
- Private channels are unchanged.

| Method | Params | Reply |
|---|---|---|
| `channel.hide` | `name, hidden: bool` | `{name, hidden}` — the member keeps (or brings back) the channel out of their own list. Membership, unread counts and mentions are unchanged; apps list hidden channels in a folded "Hidden channels" group. `not_member` if not in it. All of the user's connections get `channel.hidden {name, hidden}`. |

Muting stays `inbox.mute` (§17.1). `channel.list` lists every channel the person can see,
joined or not, so apps keep a channel browser one click away.

### 38.3 Saved messages

Saved messages ("Kaydedilenler") of a Magnup account are kept on its server, so every
device shows the same list. Only a reference is stored (account, message id, when saved):
the text shown is the message's own, read when listing.

| Method | Params | Reply |
|---|---|---|
| `saved.list` | `before?: created` (ms), `limit?` (1–100, default 100) | `{saved: [SavedItem], more: bool}` newest first; page with the last item's `created`. |
| `saved.add` | `id: msg_id, created?: ms` | `{item: SavedItem}` — the message must be readable by the caller (`not_found` otherwise) and not end-to-end encrypted (`bad_request`: those stay on the devices). Saving twice keeps the first date. `created` (not in the future) keeps the date of a message saved earlier on a device. At most 1000 per account (`too_large`). |
| `saved.remove` | `id: msg_id` | `{}` |
| `saved.clear` | — | `{}` — forgets all of the account's saved messages. |

`SavedItem`: `{message_id, created, message: Message}`, or `{message_id, created, gone: true}`
when the message was deleted or the caller can no longer read it.

Events to all of the user's connections: `saved.added {item}`, `saved.removed {message_id}`,
`saved.cleared {}`.

Apps (4.2) send what the device saved under 4.1 once (`saved.add` with `created`), then use
the server's list. A setting keeps saved messages on the device only (nothing is sent; the
app may `saved.clear`). IRC messages and encrypted private messages are always kept on the
device only.

### 38.4 Media and files

| Method | Params | Reply |
|---|---|---|
| `media.list` | `target` (`#channel` or `@user`), `kind: "media"\|"files"\|"links"`, `before?: msg_id`, `limit?` (1–100 messages, default 30) | `{items: [MediaItem], more: bool, before?: msg_id}` newest first. |

Who may read the conversation's history may list it (`not_member` otherwise, like
`msg.history`). `media`: attachments whose type is `image/*` or `video/*`; `files`: the other
attachments, without voice messages; `links`: the `http(s)://` addresses in message texts.
Threads count, deleted messages do not. A page holds up to `limit` messages (all the
attachments or links of each); pass `before` from the reply for the next page.

`MediaItem`: `{message_id, from, ts, attachment: Attachment}` or `{message_id, from, ts,
url}`.

End-to-end encrypted messages are left out: their attachments are ciphertext and their text
is not on the server. Apps add the files and links of encrypted messages they have
decrypted themselves (those loaded on the device) and say so.

### 38.5 Schema

Schema 35: `server_meta (k, v)` (`created`, from the first account's date when upgrading),
`channel_optout (channel_id, user_id, ts)`, `members.hidden`, `saved_messages (user_id,
message_id, created)` (rows go with the message or the account).

## 39. End-to-end encrypted channels (since 4.2, karar 0061 §B)

A manager of a **private** text channel may turn on end-to-end encryption for it. The server
then stores and relays only ciphertext; every message is encrypted on the sender's device
under that device's **sender key** for the channel, and sender keys travel between member
devices inside the pairwise Double Ratchet sessions of §25. Full description, threat model
and limits: `docs/SIFRELEME.md` ("Kanallarda uçtan uca şifreleme", Turkish). All of this is
additive: servers announce the feature `e2ee_channels`; 4.1 apps keep working (see 39.6).

### 39.1 The channel

`Channel.e2ee` (absent when off): `{id, epoch, since, by}`.

- `id`: the channel's encryption id, 16 random bytes in base64url (22 characters). Messages
  and sender keys are bound to it, not to the channel's name, so a rename changes nothing.
- `epoch`: starts at 1 and goes up by one whenever a member leaves the channel (part, kick,
  ban, losing `VIEW`, account deletion) or a device of a member is removed (`e2ee.device.remove`,
  sign-out, a key reset, the 10-device limit). The server does this in the database itself
  (triggers), so no code path can skip it. Joining and new devices do not change it.
- `since` (ms) and `by` (username): when and by whom it was turned on.

| Method | Params | Reply |
|---|---|---|
| `channel.e2ee.enable` | `name, confirm` (the channel's name again, any case) | `{channel: Channel}` — needs `MANAGE_CHANNEL` in the channel; the channel must be private (`bad_request`), of kind `text` (`bad_request`), have at most 500 members (`too_large`) and not be encrypted yet (`conflict`). The server pins the channel's own @everyone `VIEW` deny override (so no category change can make it public), writes a system line (`extra.system.kind = "e2ee"`) and sends `channel.updated` to the members. |

There is **no way to turn it off**. While it is on, `channel.update {private: false}` and a
`channel.perms.set` for the @everyone role that does not deny `VIEW` are refused
(`bad_request`). To have an unencrypted channel again, create a new one.

### 39.2 Sender keys

| Method | Params | Reply |
|---|---|---|
| `e2ee.channel` | `name` | `{id, epoch, members: {username: {sign, ksig, legacy, devices}}}` — one snapshot of the encryption id, the epoch and every member's devices (as in `e2ee.devices`). Members only (`not_member`). |
| `e2ee.skey.send` | `channel` (name), `device` (one of the caller's devices), `key` (sender key id, 8–32 base64url), `epoch`, `keys: {device: data}` (1–100; `data` base64, ≤ 4096) | `{sent}` — `epoch` must be the current one (`conflict` otherwise); every receiving device must belong to a current member (`bad_request`). One row per receiving device; the newest 4 per (sender device, receiving device) are kept. The owners of the receiving devices get `e2ee.skeys {channel}`. |
| `e2ee.skeys` | — | `{keys: [{id, channel, ch, from, device, key, epoch, data, created}], more}` — sender keys waiting for **this session's** device, oldest first, at most 500. `ch` is the channel's encryption id. |
| `e2ee.skeys.ack` | `ids: [id]` | `{deleted}` — the device stored them; only rows for the caller's own device are deleted. |

When a member leaves, rows waiting for that member in the channel are deleted. Rows go with
the channel, the sending or receiving device and the accounts.

`data` is `base64(JSON(envelope))`, where the envelope is a Double Ratchet message of §25
(`{k, p, i, c, x?}`) from the sending device to the receiving device, whose plaintext is the
JSON distribution message

```json
{"t": "skey", "v": 1, "ch": "<encryption id>", "u": "<sender, lower case>", "d": "<sender device>",
 "k": "<sender key id>", "ep": 1, "i": 0, "ck": "<chain key, 32 bytes>", "sp": "<Ed25519 public key>"}
```

`i` is the iteration the chain key `ck` is at: the receiver can derive the keys of message
`i` and later ones only. A receiver accepts it only if it opens in the session with the
sender's verified device (account-signed certificate, §25) and `ch`, `u`, `d`, `k` and `ep`
equal the row's `ch`, `from`, `device`, `key` and `epoch`.

### 39.3 Messages

`msg.send` and `msg.edit` in an encrypted channel take `e2ee` with `v: 3`:

```json
"e2ee": {"v": 3, "ch": "<encryption id>", "d": "<sender device>", "k": "<sender key id>",
         "ep": 1, "i": 7, "c": "<ciphertext>", "s": "<signature>"}
```

The construction (all primitives as in §25):

```
mk_i = HMAC-SHA256(ck_i, 0x01)          ck_{i+1} = HMAC-SHA256(ck_i, 0x02)
key ‖ nonce = HKDF-SHA256(mk_i, salt = 32 zero bytes, info = "MagnupChannelMessage", 44 bytes)
ad = "magnup-ch-v1" ‖ lp(ch) ‖ lp(sender, lower case) ‖ lp(d) ‖ lp(k) ‖ u32be(ep) ‖ u32be(i)
c  = AES-256-GCM(key, nonce, body, ad)          (tag appended)
s  = Ed25519(sender key's signing key, "magnup-ch-sig-v1" ‖ ad ‖ c)
```

`lp(x)` is one length byte followed by the UTF-8 bytes. Each message key is used once and its
nonce is derived from it. Receivers check `s` before anything else, keep keys of skipped
iterations (at most 1000 ahead, 2000 kept per sender key) and forget a message key once used.
The body is the same JSON as in private messages: `{t, a?, vo?}` (text, encrypted attachment
details, voice message details).

The server checks the shape, that `ch` is this channel's encryption id (`bad_request`), that
`d` is one of the sender's devices (`bad_request`) and that `ep` is the current epoch
(`conflict`: the app makes a new sender key and sends again). It stores the message with empty
`text` and the payload in **`extra.e2ee_ch`** (not `extra.e2ee`, which older apps take for a
private message). In an encrypted channel:

- a message without such a payload is refused with `forbidden` ("update the app");
- `poll`, `forward`, `voice` (voice details go inside the body), cards and components are
  refused (`bad_request`); attachments must be ciphertext uploads (the server cannot tell);
- `msg.schedule`, webhooks, server-side senders (store bots, Lua scripts, announcements,
  welcome lines) and bot commands (`command.run` of a bot: `forbidden`) are refused; built-in
  commands that do not post work. Server-written system lines (`extra.system`) are allowed;
- a payload with `v: 3` outside an encrypted channel is refused (`bad_request`).

Edits replace `extra.e2ee_ch` (a new iteration of the sender's current key) and need the
sender to still be a member (`not_member`); a plain-text edit is refused, also of a plain
message from before encryption was turned on (`forbidden`). Reactions, pins, deletion, threads, replies, read marks and typing work as
before and stay visible to the server.

`msg.history` (and thread pages) leave out channel-encrypted messages sent before the caller
joined the channel: they could not be decrypted. Plain messages from before encryption stay.

### 39.4 What the server cannot do

Search, server link previews, `media.list`, `saved.add` (`bad_request`), forwarding
(`bad_request`), Lua scripts and store bots see no content. Phone notifications say
"encrypted message". `report.create` takes `excerpt?` for an end-to-end encrypted message
(channel or private): the decrypted text the reporter chooses to share, stored with a 🔒 mark
(the server cannot verify it); without it the report has no excerpt.

### 39.5 Clients (normative for 4.2 apps)

1. Before sending, fetch `e2ee.channel` and verify every device (account-signed certificate;
   my own devices must carry my own signing key). Make a new sender key when there is none,
   its epoch is not the current one, a member left (`member.left`), a device that had it is no
   longer in the snapshot, it is 7 days old or it has encrypted 5000 messages.
2. Hand the current key (at its current iteration) to every member device that does not have
   it yet, then encrypt. State is written to storage before anything leaves.
3. On `e2ee.skeys`, and after connecting, fetch, open and store waiting sender keys, then
   acknowledge them. A line whose key has not arrived is shown as waiting and opened when it
   does; a line older than the key's starting iteration never opens ("sent before you joined").
4. A message opens only in the window of the channel whose encryption id is its `ch`: the
   server must not be able to show it in another channel or in a private chat.
5. Opened messages go into the device's encrypted cache and the encrypted history backup (§25)
   under the conversation `#<encryption id>`.
6. Remember, on the device and per account, every channel seen encrypted, by its `Channel.id`
   and encryption id (by name only when the server sends no `id`). Encryption cannot be
   turned off, so when the server later reports such a channel without `e2ee`, with another
   encryption id or with a lower epoch, keep it encrypted, send nothing there and warn.
7. Show a plain message (no `extra.e2ee_ch`, not a server system line) sent in an encrypted
   channel after its `since` with a visible "not encrypted" mark.

### 39.6 Older apps

4.1 apps do not know `extra.e2ee_ch`. For such messages the server sends, in `text`, a notice
in the connection's language ("This channel is end-to-end encrypted. Update Magnup to 4.2 or
later to read its messages."); 4.2 apps ignore `text` when `extra.e2ee_ch` is present. Their
plain-text messages are refused with a text asking them to update.

### 39.7 Schema

Schema 37: `channels.e2ee_id`, `channels.e2ee_epoch`, `channels.e2ee_since`, `channels.e2ee_by`;
`e2ee_skeys (id, channel_id, sender_id, sender_device, recipient_id, device, key_id, epoch, data,
created)`; triggers `members_e2ee_left` and `devices_e2ee_left` (epoch, and waiting keys of a
member who left). Schema 36 was reserved during 4.2 work and is unused (there is no
schema 36 change); the 37 block checks what it adds.

## 40. Browser notifications: Web Push (since 4.2.3)

The web app subscribes each account's service worker registration (scope
`magnup-sw/<account>/`) to the server's VAPID key (`push.vapid`) and registers the
subscription with `push.register {kind: "webpush", target: <endpoint>, p256dh, auth,
call_key}`. `p256dh` and `auth` are required; `target` follows the UnifiedPush rules
(`https://`, a public host). `call_push` is always `"ok"`.

A browser cannot fetch with its tab closed, so each push carries what the notification
shows, always encrypted for that browser (RFC 8291, `aes128gcm`) and sent with
`Authorization: vapid t=<JWT>, k=<key>` (RFC 8292; ES256, `aud` = the push service's origin,
`exp` 12 hours, `sub` = the server's https address), `TTL`, `Urgency: high` and a `Topic`:

- A message (the same rule as phones: private messages, mentions, replies, not muted,
  the user has no open connection): `{"type": "msg", "id", "target", "dm", "from", "text",
  "ts", "server", "server_name"}`, the fields of a `/api/push/pending` item. Every message
  is its own push (no queue, no 10-second gap); `Topic` is per conversation, so an
  undelivered push is replaced by the next one of the same conversation. TTL 24 hours.
- A call and its end: the bodies of §13 / §36 (with `mac` under the subscription's call
  key), plus `"l": {title, body, answer, decline, missed}` — the words of the notification
  in the account's language. TTL 60 seconds, `Topic: call<id>`.

A `404`/`410` answer forgets the subscription.


## 41. Support centre: workspaces, inboxes, contacts, conversations (since 5.0, karar 0062)

Off unless the server's configuration has `[support] enabled = true`; while off, every
`support.*` method answers `not_found`. When on, `hello.server.features` lists `"support"`. Only ordinary accounts take part: a bot or webhook
account gets `forbidden` from every method and cannot be invited. Design and plans:
`docs/OMNICHANNEL.md`.

**Isolation.** Every method except `support.ws.list`, `support.ws.create` and the
invitation answers takes `ws` (a workspace id). A caller who is not a member of `ws` gets
`not_found`, the same as for a workspace that does not exist. Row ids (`conversation`,
`contact`, `team`, `inbox`) of another workspace are `not_found` too. A member whose role
is too low gets `forbidden`.

**Roles**, lowest first: `viewer` (reads everything), `agent` (also writes to
conversations and contacts), `admin` (also members below admin, teams, inboxes, blocking and
deleting contacts, the audit log), `owner` (everything; deleting inboxes and the workspace).
A workspace always has at least one owner (`conflict` otherwise). Admins invite, change and
remove only agents and viewers, and only to those roles.

**Who opens a workspace:** `[support] create = "admins"` (default; Admin permission or the
server's owner) or `"everyone"` (any verified account, at most `max_owned` workspaces owned).

### Methods

| Method | Role | Params → result |
| --- | --- | --- |
| `support.ws.list` | — | → `{workspaces: [Workspace], invites: [{ws: {id, name}, role, by, created}]}` |
| `support.ws.create` | see above | `{name}` → `{workspace}` |
| `support.ws.get` | viewer | `{ws}` → `{workspace}`; admins also get `invites: [{user, role, by, created}]` |
| `support.ws.update` | admin | `{ws, name?, settings?: {timezone?, lang?: "" \| "tr" \| "en", hours?, sla?, csat?, fields?, keep_days?, away_release?}}` → `{workspace}`; each setting given replaces that one; unknown settings are refused (see **Business hours and SLA**, **Own fields**, **Keeping times**) |
| `support.ws.delete` | owner | `{ws, confirm: <exact name>}` |
| `support.member.list` | viewer | `{ws}` → `{members: [{user, display_name, role, availability, added}]}` |
| `support.member.invite` | admin | `{ws, user, role}`; the person gets `support.invited` and must accept |
| `support.invite.accept` / `.decline` | invitee | `{ws}` → accept: `{workspace}` |
| `support.invite.cancel` | admin | `{ws, user}` |
| `support.member.role` | admin | `{ws, user, role}`; a viewer loses their assignments |
| `support.member.remove` | anyone for themselves; admin | `{ws, user}` |
| `support.member.availability` | viewer | `{ws, availability: online \| busy \| away}` (own); with `settings.away_release`, `away` unassigns the caller's open and pending conversations |
| `support.member.notify` | viewer | `{ws, new?, reply?, mention?, sla?: bool}` (own) → `{notify}`: what the caller is told of; all on by default |
| `support.member.views` | viewer | `{ws, views?: [{name, filter: mine \| unassigned \| all, status, team?, inbox?, label?, priority?, mentioned?}]}` (own, ≤ 20, the whole list) → `{views}` |
| `support.team.list` | viewer | `{ws}` → `{teams: [{id, name, members: [user]}]}` |
| `support.team.create` / `.update` / `.delete` | admin | `{ws, name}` → `{id}` / `{ws, team, name}` / `{ws, team}` |
| `support.team.members` | admin | `{ws, team, users: [user]}` (the whole list; members only) |
| `support.inbox.list` | viewer | `{ws}` → `{inboxes: [{id, kind, name, team, enabled, created, config, status, has_secrets, templates}]}`; secrets are never sent; `templates` (WhatsApp): `[{name, language, body, params}]` |
| `support.inbox.create` | admin | `{ws, kind, name, team?, config?, secrets?}` → `{id}`; see **Inbox kinds** |
| `support.inbox.update` | admin | `{ws, inbox, name?, team?: id \| null, enabled?, config?, secrets?}`; `secrets` is merged into the current ones (one password can change alone) |
| `support.inbox.access` | admin | `{ws, inbox, restricted: bool, users?: [user], teams?: [id]}`: who sees a restricted inbox (see **Who sees an inbox**) |
| `support.identity.new` | admin | `{ws, inbox, off?: true}` → `{secret}` (a widget's; only now): see **Signed-in customers** |
| `support.inbox.delete` | owner | `{ws, inbox, confirm: <exact name>}`; its conversations go with it |
| `support.contact.list` | viewer | `{ws, q?, before?: [updated, id]}` → `{contacts, more}` |
| `support.contact.get` | viewer | `{ws, contact}` → `{contact}` with `identities: [{inbox, external_id}]` and `history: [Conversation]` (theirs, newest first, those the caller sees) |
| `support.contact.create` | agent | `{ws, name?, email?, phone?, lang?, attrs?}` (one of name/email/phone) → `{contact}` |
| `support.contact.update` | agent (admin for `blocked`) | `{ws, contact, …fields, blocked?}` → `{contact}` |
| `support.contact.delete` | admin | `{ws, contact}`: the contact, all their conversations and files |
| `support.contact.merge` | admin | `{ws, into, from}`: `from`'s conversations, channel ids and missing details move to `into`; replies still go to whom each conversation is with |
| `support.contact.export` | admin | `{ws, contact}` → `{url}`: a ZIP of everything kept about them (JSON and their files), for a day |
| `support.conv.list` | viewer | `{ws, status?: open (default) \| pending \| snoozed \| resolved \| all, assignee?: me \| none \| <user>, team?, inbox?, label?, priority?, mentioned?: true, q?, before?: [updated, id]}` → `{conversations, more, waiting?}`, latest activity first, 50 a page. `waiting` (first page only): whatever the filter, the open conversations with customer messages the caller has not read that are theirs or nobody's, `[{conversation, mine, unread}]`, at most 200 |
| `support.conv.typing` | agent | `{ws, conversation, note?: true}`: told to the others and (not for a note) to a visitor on the site |
| `support.conv.fields` | agent | `{ws, conversation, attrs}` (null removes) → `{conversation}` |
| `support.conv.bulk` | agent | `{ws, conversations: [id] (≤ 100), do: assign \| status \| priority \| labels \| read, …that method's fields}` → `{done: [id], failed: [{conversation, error}]}` |
| `support.labels` | viewer | `{ws}` → `{labels: [{label, count}]}` |
| `support.macro.list` / `.save` / `.delete` | viewer / admin | `{ws}` / `{ws, macro?, name, actions}` / `{ws, macro}` → `{macros: [{id, name, actions}]}` (see **Macros**) |
| `support.macro.run` | agent | `{ws, macro, conversation}` → `{conversation}` |
| `support.conv.get` | viewer | `{ws, conversation}` → `{conversation}` |
| `support.conv.messages` | viewer | `{ws, conversation, before?: id}` → `{messages, more}`, oldest first |
| `support.conv.assign` | agent | `{ws, conversation, user?: <agent or above> \| null, team?: id \| null}` |
| `support.conv.status` | agent | `{ws, conversation, status, snooze_until?}` (`snoozed` needs a time within a year) |
| `support.conv.priority` | agent | `{ws, conversation, priority: none \| low \| medium \| high \| urgent}` |
| `support.conv.labels` | agent | `{ws, conversation, add?: [label], remove?: [label]}`; at most 20, 1–40 characters, no commas |
| `support.msg.send` | agent | `{ws, conversation, kind: reply \| note, text, files?: [id] (≤ 10), seen?: message}` (`seen`: the last one on screen; `conflict` when a colleague has answered after it; `text` may be empty with files) or, on WhatsApp, `{…, kind: template, template: {name, language, params: [text]}}` → `{message}`; a template must be one of the inbox's approved `templates` with exactly its `params` (no new lines, ≤ 1024 each); shares the message rate limit |
| `support.conv.read` | viewer | `{ws, conversation, message?}`: own read mark (default: the latest message); only moves forward; own devices get `support.conv.read {ws, conversation, message}` |
| `support.conv.ask` (5.1) | agent | `{ws, conversation, channel: "#name", text, files?: [id] (≤ 4, of this conversation)}` → `{message, chat}` (see **Asking the team**); shares the message rate limit |
| `support.canned.list` | viewer | `{ws}` → `{canned: [{id, short, text}]}` |
| `support.canned.create` / `.update` / `.delete` | admin | `{ws, short, text}` → `{id}` / `{ws, canned, short?, text?}` / `{ws, canned}`; `short`: letters, digits, `-`, `_` (≤ 32), unique; `text` ≤ 4000 |
| `support.report` | admin | `{ws, from, to, inbox?, team?, agent?: username}` → a report (see **Reports**); range ≤ 366 days |
| `support.report.export` | admin | the same → `{csv, rows, truncated}`: the conversations started in the range (≤ 50 000) |
| `support.rule.list` | admin | `{ws}` → `{rules}` (see **Automation rules**) |
| `support.rule.create` / `.update` | admin | `{ws, name, trigger, match?: all \| any, conditions?: [...], actions: [...], enabled?, stop?}` → `{rule}` / `{ws, rule, …each optional}` → `{rule}`; at most 100 rules |
| `support.rule.delete` | admin | `{ws, rule}` |
| `support.rule.order` | admin | `{ws, rules: [id]}`: every rule once, in the new order → `{rules}` |
| `support.rule.runs` | admin | `{ws, rule}` → `{runs: [{conversation, at, result: {trigger, limited?, actions: [{type, skipped}]}}]}`, newest first (≤ 50 kept) |
| `support.webhook.list` | admin | `{ws}` → `{webhooks, events}` (see **Webhooks and API keys**) |
| `support.webhook.create` / `.update` | admin | `{ws, url, events}` / `{ws, webhook, url?, events?, enabled?, new_secret?: true}` → `{webhook, secret?}`; the secret only when it is new |
| `support.webhook.delete` / `.test` | admin | `{ws, webhook}`; `test` queues a `ping` |
| `support.webhook.deliveries` | admin | `{ws, webhook}` → the newest 50, without their contents |
| `support.webhook.resend` | admin | `{ws, webhook, delivery}`: again, now |
| `support.key.list` / `.create` / `.delete` | admin | `{ws}` / `{ws, name, access: read \| write, days?}` → `{keys, token}` (the token only now) / `{ws, key}` → `{keys}` |
| `support.ai.get` / `support.ai.set` | admin | see **Assistant** |
| `support.ai.models` / `support.ai.try` | admin | `{ws, url?, key?}` → `{models}` / `{ws, question}` → `{answer, articles: [{id, title}]}` or `{handoff}` |
| `support.ai.suggest` / `.summary` / `.rewrite` | agent | `{ws, conversation}` / `{ws, conversation, lang?: tr \| en}` / `{ws, text, how: fix \| polite \| short \| translate, to?: customer \| <language code>, conversation?}` → `{text}` |
| `support.article.list` | viewer | `{ws}` → `{articles: [{id, title, text, enabled, updated}]}` |
| `support.article.save` / `.delete` | admin | `{ws, article?, title (≤ 150), text (≤ 8000), enabled?}` / `{ws, article}` → `{articles}` (≤ 500) |
| `support.audit.list` | admin | `{ws, before?: id}` → `{entries: [{id, actor, action, detail, created}], more}` |

**Inbox kinds.** Fields not listed are refused.

| `kind` | `config` (public) | `secrets` (write-only) |
| --- | --- | --- |
| `api` | — | — (conversations come only through the internal API) |
| `telegram` | — | `token` (BotFather's `<digits>:<key>`) |
| `email` | `address` | `imap_host`, `imap_port`, `imap_user`, `imap_pass`, `smtp_host`, `smtp_port`, `smtp_user`, `smtp_pass` (all needed) |
| `whatsapp` | `phone_number_id` (digits; needed), `waba_id` (digits; to read approved templates); `hook_key`, `verify_token` made by the server | `access_token`, `app_secret` |
| `messenger` | `page_id` (digits; needed); `hook_key`, `verify_token` as above | `page_token`, `app_secret` |
| `instagram` | `ig_id` (digits; needed); `hook_key`, `verify_token` as above | `access_token`, `app_secret` |
| `widget` | `origins` (≤ 20, `https://host[:port]`), `color` (`#RRGGBB`), `greeting` (≤ 200), `position` (`right` \| `left`), `branding` (bool, default true), `calls` (bool), `form` (`off` \| `optional` \| `required`: name and e-mail before the first message), `articles` (bool: published articles can be searched), `reply_time` (bool, default true), `logo` (`data:image/png\|jpeg\|webp;base64,…`, ≤ 40 000); `key` is made by the server and read-only | — |

`config` on update changes only the fields given. The site widget's visitor protocol is
below (**Site widget**).

Secrets are sealed at rest (AES-256-GCM, a key of their own, bound to the inbox) and never
appear in answers, events or the audit log (it names which secrets changed). `status` is
what magnup-omni last reported: `{ok, error, info: {bot_username?, address?}, at}`. The
`telegram` and `email` kinds are run by magnup-omni (docs/OMNI-IC-PROTOKOL.md).

**Contact:** `{id, name, email, phone, lang, attrs, blocked, verified, created, updated}` (`verified`: the site signed who they are). `attrs` is a
flat object of short scalars (at most 8 KB).

**Conversation:** `{id, inbox, contact: {id, name, email, phone}, status, priority,
assignee, team, subject, snooze_until, created, updated, last_incoming, first_reply_at,
resolved_at, labels, last, sla, attrs, seen}`, `contact.verified`; `attrs`: its own fields; `seen`: the last reply the customer has read; in a search `hit: {message, kind, text}` is the line found; `sla` is `{first_due, next_due, resolve_due, breached}`
(times or null; `breached` is a bit set: 1 first response, 2 next response, 4 resolution);
`csat` is the customer's satisfaction rating (1–5) or null; `last` is `{kind: in | out, text (≤ 140 characters), created}`
of the latest message to or from the customer, or null. Answers to `support.conv.list` and `support.conv.get` also carry
`unread`: the caller's own count of customer messages after their read mark (events do not).

**Message:** `{id, conversation, kind: in | out | note | system, author, text, delivery,
error, template, auto, files, created}` (`files`: `[{id, name, mime, size, width, height, url}]`, see **Files**; `template`: a WhatsApp template's name; `auto`: true for
the out-of-hours reply, sent by the workspace with no `author`). `in` comes from the customer; `out` is a reply, with `delivery` `queued` →
`sending` → `sent` → `delivered` → `read` (or `failed`, with the channel's reason in `error`); `note` never leaves the server; `system` holds
machine-readable JSON (`{"event": "assigned" | "status", …}`) that apps turn into a sentence.

### Files

`POST /api/support/files/{ws}` (Bearer; the file is the body; `X-Filename`, percent-encoded) → `{file:
{id, name, mime, size, width, height}}`; its uploader puts the `id` in `support.msg.send`'s `files`. ≤
25 MB each, 10 a message; programs and scripts are refused; a workspace's total is its quota. An upload
no message takes goes after a day. `url` is a path of this server, `/support/files/{id}/{name}?e&s`,
signed for two days at most: anyone who has it can open it until then, nobody without. Only pictures
open in place, everything else downloads (`nosniff`, a sandboxed CSP). Files go with their message.

### Who sees an inbox

A `restricted` inbox (and its conversations, customers known only there, events, notifications,
mentions and reports' names) exists only for admins, the owner, the `users` and members of the `teams`
given. For the others every id in it is `not_found`. Nobody can be assigned what they cannot see.
Inboxes carry `restricted`; admins also get `access: {users, teams}`.

### Own fields

`settings.fields`: `[{key (a-z, 0-9, _), label, for: contact | conversation, type: text | number | date
| list | check, options? (list)}]`, ≤ 30. Values are in the contact's or conversation's `attrs`.

### Words filled in

In canned replies (by the app when picked), macros, rules' replies and notes and the out-of-hours
reply: `{{contact.name}}`, `.first_name`, `.email`, `.phone`, `{{conversation.id}}`, `{{agent.name}}`,
and `{{contact.KEY}}` / `{{conversation.KEY}}` for own fields; `{{contact.name|dear customer}}` says what
to write when there is none. Anything else in braces stays.

### Macros

`actions`: 1–10 of a rule's `assign` (`{me: true}`: whoever runs it), `team`, `label_add`,
`label_remove`, `priority`, `status`, `reply`, `note`, and `{type: text, text}` (a reply). They are done
in order as the caller, with the caller's rights, and stop at the first that fails.

### Keeping times

`settings.keep_days` (0: for good; 30–3650): resolved conversations untouched for longer are deleted
with their files, checked every hour, then customers left without any (blocked ones stay).

### Quotas

`[support.quota]` (`agents`, `inboxes`, `files_mb`, `conversations`, `ai_calls`; 0: no limit), or a
workspace's own from the server's panel. `conversations` (a month) only warns: a customer's message is
never refused; the workspace has `over: true`. A workspace the server's owner `suspended` is read-only.

### Business hours and SLA

`settings.timezone` is an IANA name (`Europe/Istanbul`; default UTC). `settings.hours`:
`{days: {mon…sun: [["HH:MM", "HH:MM"]] (≤ 4 ranges a day, start before end, "24:00"
allowed as an end; a day left out or empty is closed), holidays: ["YYYY-MM-DD"] (≤ 100),
auto_reply: text (≤ 1000)}`. With hours set and a customer writing outside them, the
non-empty `auto_reply` goes out as an `out` message with `auto: true`, at most once in 12
hours per conversation. It is not a reply: `first_reply_at` and the SLA do not move.

`settings.sla`: `{enabled, business_hours, default: {first, next, resolve}, urgent: {…},
high: {…}}`, minutes (1 to 525 600); a priority's value overrides `default`. With
`business_hours`, only open hours count. Deadlines: the first response from the
conversation's start, while no agent has replied; the next response from the customer's
first message after the latest agent reply; resolution from the start. Only `open`
conversations owe a reply (`pending` and `snoozed` pause both reply deadlines); `resolved`
has none. A deadline passing marks `breached` once and sends `support.sla.missed`. A
missed first response or resolution stays marked; a next-response mark clears with the
next round. Changing the settings recomputes the open conversations.

### Automation rules

`{id, name, enabled, trigger, match, conditions, actions, stop, position, runs, last_run,
created, updated, after}`. When `trigger` happens to a conversation and its `conditions` hold (all
of them, or `match: any`; none: always), the `actions` run in order. Rules run by `position`;
one with `stop` ends the round when it matched.

Triggers: `conv.created` (a customer's first message; `msg.in` follows it), `msg.in` (every
customer message), `conv.status` and `conv.assigned` (an agent's change), `sla.missed`,
`conv.waiting` (the customer has waited `after` minutes, 1–10080, for an answer; once for each wait).
**Only people trigger rules:** what a rule does never triggers another. A rule runs at most
3 times an hour on one conversation (the run is kept with `limited: true`).

Conditions `{field, op, value}`:

| `field` | `op` | `value` |
| --- | --- | --- |
| `text` (the customer's message), `subject` | `contains`, `not_contains` | words (≤ 50, any of them) |
| | `matches` | a regular expression (≤ 200 characters; linear time; case-insensitive) |
| `email` (the customer's) | `contains`, `not_contains`, `ends_with` | words |
| `inbox`, `team` | `in`, `not_in` | ids of this workspace |
| `channel` | `in`, `not_in` | inbox kinds |
| `priority`, `status` | `in`, `not_in` | their values |
| `team`, `assignee` | `is` | `none` \| `any` |
| `hours` | `is` | `open` \| `closed` |
| `label` | `has`, `not_has` | a label |
| `attr` with `on: contact \| conversation` and `key` | `is`, `is_not` | the own field's value |
| | `set`, `not_set` | — |

Text is compared folded: lower case, with Turkish İ and ı read as i.

Actions: `{type: assign, user: name | null}` or `{type: assign, auto: true, max?: n}` (the
least busy agent who is `online` and connected, of the conversation's team if it has one;
`max`: open conversations each may hold) · `{type: team, team: id | null}` ·
`{type: label_add | label_remove, labels}` · `{type: priority, priority}` ·
`{type: status, status: open | pending | resolved}` · `{type: reply, canned: id}` (sent with
`auto: true`: not an agent's reply) · `{type: note, text}` (≤ 2000) ·
`{type: webhook, webhook: id}` (event `rule`) · `{type: email, user, text?}` (a member, at their
account's address; ≤ 200 a day per workspace; the customer's words are not in it) ·
`{type: ai, options: [{label, about?, team?}]}` (2–12: the assistant picks one, later: its label is
added and its team set; skipped with `ai_off`). Everything named is
checked when the rule is saved and again when it runs; an action that cannot run is
skipped, and its run says why (`nobody_available`, `not_member`, `no_team`, `no_canned`,
`cannot_see`, `unchanged`, `too_many_labels`, `no_webhook`, `webhook_off`, `no_mail`, `mail_limit`). System lines written by a rule have `by: null` and `rule`
(its name).

### Assistant

A workspace connects any OpenAI-compatible service with an address and key of its own; `ws.ai` says it
is on. `support.ai.get` → `{url, model, has_key, enabled, mask, monthly, bot: {enabled, inboxes: [id],
handoff}, usage: {calls, tokens_in, tokens_out, resets}, last_error, last_at, allowed}`;
`support.ai.set` takes any of `url, model, key, enabled, mask, monthly, bot`. The key is sealed, never
sent back, and dropped when the address changes. Addresses are public `https` (or in the server's
`[support] ai_private_urls`); `[support] ai = false` turns it off for everyone. `monthly`: calls in 30
days. The calls that wait for the model (`models`, `try`, `suggest`, `summary`, `rewrite`) are answered
out of order: other requests of the connection go on; allow 75 s. `last_error`: `key`, `model`,
`quota`, `timeout`, `connect`, `address`, `secret`, `answer` or `server`.

What is sent: the conversation's messages and matching articles, never private notes or the contact's
fields; with `mask`, e-mail addresses and long numbers are replaced.

**The bot** answers in the inboxes of `bot.inboxes`, while the conversation is open and nobody has it.
A conversation's `bot` is `on` while it answers and `off` once a person took it, answered, or it
handed over (for good). Its messages have `auto: true, bot: true, articles: [id]`; they count as
answers for SLA deadlines, not as an agent's first reply. It hands over (system line and
`support.bot.handoff {ws, conversation, why}`; `why`: `asked`, `no_article`, `unsure`, `no_source`,
`long`, `limit`, `failed`) unless its answer names given articles and has no address that is not in
them. `support.msg.new` has `bot: true` while it is answering: no notification then. A conversation
only it answered is resolved after 24 quiet hours (system line `{event: status, status: resolved,
bot: true}`). Reports: `summary.bot {answered, alone}`.

### Webhooks and API keys

For integrators: [docs/DESTEK-API.md](../docs/DESTEK-API.md). A webhook is `{id, url, events, enabled,
created, last_at, last_status, last_error, failing_since, disabled: gone | failing | null, waiting}`;
`last_error` is `status`, `timeout`, `connect`, `address`, `secret` or `request`. Its secret is kept
sealed (support.key). Deliveries are queued in the database and sent by a background task: one at a
time per address, 10 s each, six retries over a day, off after three days of failures or a 410. The
address is `https`, resolved to public addresses only and connected to at exactly those; redirects are
not followed and the answer's body is not read. Private notes are never sent. Contents are kept 7 days
at most and go with their customer.

A key is `{id, name, access, hint, user, expires, last_used, created}`: only its SHA-256 is kept. It
acts as its maker with their role at the time of the call, and is deleted when they leave the
workspace. The HTTP API is `/api/support/v1/…`; what is written through it carries `via` (the key's
name) in messages. The admins get `support.webhooks {ws, webhooks}` when a webhook changes.

### Reports

Computed when asked (indexed ranges; nothing precomputed to go stale). Times are
milliseconds; days and hours are in the workspace's `timezone`. Filters narrow conversations
by their inbox, team and current assignee (surveys by those at survey time).

```
{range: {from, to, timezone},
 summary: {conversations (started in range), resolved (resolved in range), open_now,
           first_reply: {count, median, avg}, resolution: {count, median, avg},
           csat: {answered, avg}, csat_sent, csat_distribution: [n1..n5], csat_satisfied,
           csat_response_rate,
           sla: {first: {tracked, met}, resolve: {tracked, met}}},
 daily: [{day: "YYYY-MM-DD", created, resolved}]   (every day of the range),
 heatmap: [[24 counts] × 7]   (customer messages; Monday first),
 agents: [{user | null, …row}], teams: [{team | null, name, …row}],
 inboxes: [{inbox, name, kind, …row}], labels: [{label, conversations}] (top 30)}
```

A row is `{conversations, resolved, first_reply, resolution, csat: {answered, avg}}`. First
reply: from start to the first agent reply (automatic replies do not count). SLA counts only
decided deadlines of conversations started in the range: met (answered / resolved in time)
or missed; ones still running count in neither. The CSV has one line per conversation
(`conversation, created, resolved, inbox, channel, team, assignee, status, priority,
first_reply_minutes, resolution_minutes, first_reply_sla, resolution_sla, csat, labels`),
no contact details, every cell quoted, and cells starting with `= + - @` prefixed with `'`.

### Satisfaction survey

`settings.csat`: `{enabled, message?}` (`message`: the question, ≤ 500; empty: a default in
the workspace's `lang`, Turkish when unset). When an agent or a rule resolves a conversation
that has an agent's reply, the customer is asked once per conversation (never again when it
is reopened and resolved), as an `out` message with `auto: true`: in a widget inbox with
buttons (**Site widget**); elsewhere with a link `PUBLIC_URL/support/csat/{token}`, and a
message that is only a digit 1–5, sent within 24 hours with no open conversation, answers it
(it is kept in that conversation, which stays resolved). WhatsApp conversations whose 24-hour
window has closed and blocked customers are not asked.

The link: 32 random bytes, only its SHA-256 kept, valid 7 days. `GET` shows the form (no
script; CSP `default-src 'none'`; `Referrer-Policy: no-referrer`; `Cache-Control: no-store`;
not indexed) and answers nothing; `POST` (`application/x-www-form-urlencoded`: `rating`,
`comment` ≤ 1000; body ≤ 8 KB) stores the answer, which can change until the link expires.
An unknown or expired link answers 404.

An answer writes a system line `{event: "csat", rating, comment}` and the conversation's
`csat` (its rating, or null) changes.

### Events (to every member of the workspace unless noted)

`support.ws.updated {workspace}` (to each member with their own role) ·
`support.ws.removed {ws}` (to someone removed, or to all when it is deleted) ·
`support.invited {ws: {id, name}, role, by, created}` and `support.invite.cancelled {ws}`
(to the invitee) · `support.member.updated {ws, member}` · `support.member.removed {ws, user}` ·
`support.teams {ws, teams}` · `support.inboxes {ws, inboxes}` ·
`support.contact.updated {ws, contact}` · `support.contact.removed {ws, contact, conversations}` ·
`support.conv.updated {ws, conversation}` · `support.msg.new {ws, message, from?, assignee?}` (a customer's message also names who wrote
and who has the conversation, or null) ·
`support.canned {ws, canned}` · `support.msg.updated {ws, message}` (a reply's delivery) ·
`support.sla.missed {ws, conversation, kinds: ["first" | "next" | "resolve"]}` (apps alert
the assignee, or everyone when nobody is assigned). ·
`support.rules {ws, rules}` (to admins and owners) ·
`support.typing {ws, conversation, user | null (the customer), note}` (fades after 5 s) ·
`support.conv.seen {ws, conversation, message}` (the customer has read up to it) ·
`support.mentioned {ws, conversation, message, by, customer, text}` (to whom a note names as
`@username`) · `support.macros {ws, macros}` · `support.conv.removed {ws, conversations}` ·
`support.contact.removed` has `into` after a merge · `support.member.notify {ws, notify}` and
`support.member.views {ws, views}` (own devices) ·
`support.answered {ws, conversation, message, by, channel, text}` (5.1, see **Asking the team**).

**Asking the team (5.1, karar 0063).** `support.conv.ask` posts the question in a chat channel as an
ordinary message of the agent's (they must be able to write there; `bad_request` for an end-to-end
encrypted channel) with `extra.support_ask: {ws, conversation}`, and keeps it as a note. A message in
its thread, or with `reply_to` the question or one of its answers, becomes a note of whoever wrote it,
member of the workspace or not. Such notes have `ask: {channel, chat, root, answer, gone, files_left}`:
`chat` is the channel message and `root` the question there (null once the channel is gone);
`gone`: deleted in the channel (`text` is then empty); `files_left`: files too big to copy. An edit or
deletion in the channel changes the note (`support.msg.updated`). At most 50 questions a conversation,
200 answers a question. `support.answered` goes to the asker where the chat itself does not tell them
(a muted channel, a reply to somebody else), and to whoever has the conversation; phones likewise.

### Phones and browsers (§13)

A customer's message wakes, among those not connected, the conversation's assignee; with
nobody assigned, the agents (agent, admin, owner) of its team, or of the whole workspace,
whose availability is not `away`. Viewers never. Phones fetch it from `/api/push/pending`
among the chat items; a browser gets it in its Web Push. The item is checked again at
fetch time (still a member):

`{type: "support", id, dm: true, target: "~support", ws, conversation, from: "<customer> ·
<workspace>", text (≤ 300 characters), ts}`

`dm` and `target` let an app older than 5.0 show it like a private message opening the
Support page. A tap opens that conversation.

### Site widget

`GET /support/widget.js` is the widget; a site embeds
`<script src="https://HOST/support/widget.js" data-key="KEY" async></script>`.
`GET /support/widget/ws?key=KEY` is a visitor's WebSocket (8 KB frames). It answers 404 when
the support centre is off or the key is not an enabled widget's, and 403 unless the
browser's `Origin` is one of the inbox's `origins`. Frames (JSON):

- visitor → `{t: "hello", visitor?: token, name?, email?, identity?}`, first, within 10 s;
- server → `{t: "welcome", visitor?: token (only when newly made), config: {title, color,
  greeting, position, branding, calls, form, articles, open, reply_minutes, logo}, messages:
  [VisitorMsg], read, upload}` (their latest conversation; `form` is `off` once we can get back to
  them, and `optional` out of hours where it is off; `open`: in opening hours; `reply_minutes`: the
  median first reply of 30 days, once there are 5, under a day; `upload`: a ticket for files, for as
  long as the connection);
- visitor → `{t: "who", name, email}` → `{t: "who", ok}`: fills in what is not known; never `verified`;
- visitor → `{t: "articles", q}` → `{t: "articles", q, items: [{id, title, text}]}` (≤ 5, published ones);
- `POST /support/widget/files?key=KEY` (`X-Visitor: <upload ticket>`, `X-Filename`) → `{file: id}`,
  ≤ 10 MB; then `files: [id]` in `msg`;
- visitor → `{t: "typing"}`, `{t: "read", id}`; server → the same, about the agent;
- visitor → `{t: "msg", id, text}` (≤ 2000 characters; a burst of 5, then one every 3 s) →
  `{t: "ack", id, message}`;
- visitor → `{t: "survey", rating: 1–5, comment?}` (answers the satisfaction survey of their
  latest conversation; again to change it or add a comment) → `{t: "survey", rating}` or
  `{t: "error", code: "error"}`;
- server → `{t: "msg", message}` (an agent's reply, or their own from another tab) ·
  `{t: "error", code: too_long | too_fast | busy | closed | who | email | identity | error}` (`who`:
  the required form is missing).

VisitorMsg is `{id, from: me | agent, name, text, ts, survey?: {rating}}` (`survey` marks a
satisfaction survey: `rating` is null until answered); `name` is the agent's display name
(or the inbox's name), never a username. Notes, system lines, labels and assignment never
reach a visitor. The visitor token is 32 random bytes; the server keeps only its SHA-256 as
the contact's id on the inbox (`v:<hex>`). Limits: 10 visitor connections per address,
5000 on the server, 30 new conversations per inbox per minute. Replies in a widget inbox
are `sent` at once (no connector).

**Signed-in customers.** `identity: {id, email?, name?, exp, hash}`: `hash` is the HMAC-SHA256 (hex) of
`id\nemail\nname\nexp` under the secret `support.identity.new` gave; `exp` in seconds, at most 30 days
ahead. A right one is the same `verified` contact on every device; a wrong one is an unknown visitor and
an `identity` error for the page's developer. Examples: docs/DESTEK-API.md §3.

### Calls with a site's visitor (K3e)

Where the widget inbox has `config.calls: true` and voice is on.

- `call.start {ws, conversation, video?}` (agents): §10.5's reply with `to: "visitor~ID"` and
  `guest: {name, ws, conversation}`. The rest of the call is §10.5 as usual; the visitor's
  participant in `voice.state` and `voice.offer` is `visitor~ID`. `guest` also comes with
  `call.state ringing`. Errors: `not_found` (the visitor is not on the site), `conflict` (someone
  else is calling them), `bad_request` (calls are off for this inbox).
- Event `support.call.asked {ws, conversation, name, video}`: a visitor asks to be called (to the
  assignee, or the agents who are here); `{…, over: true, by?}` when nobody needs to answer any more.
  `call.start` then begins a call that is answered already.
- System lines: `{"event": "call_asked", video, nobody}`, `{"event": "call", state: ended | missed |
  declined | cancelled, secs, video, by}`.
- The widget's own frames are listed in `widget.rs`.

### Meta's webhooks

WhatsApp, Messenger and Instagram inboxes receive at `GET/POST /support/hooks/meta/{hook_key}`
(the address to enter in the Meta app's Webhooks settings, with `verify_token`). GET answers
Meta's subscription check (`hub.mode=subscribe`, `hub.verify_token`) with `hub.challenge`;
POST needs `X-Hub-Signature-256: sha256=<hex>`, the HMAC-SHA256 of the raw body under the
inbox's `app_secret` (401 otherwise). Only events for the inbox's own phone number, Page or
Instagram account are taken; echoes of our own messages are skipped. WhatsApp statuses move
replies forward (`sent` → `delivered` → `read`, or `failed`); a reply refused outside
WhatsApp's 24-hour window fails with `error: "window_closed"`. Replies are sent by
magnup-omni (docs/OMNI-IC-PROTOKOL.md).

### Customer messages

Connectors (the coming `magnup-omni` service, docs/OMNICHANNEL.md §3) hand a customer's
message to the server, which finds or creates the contact by their id on the channel and
continues their open conversation in that inbox. A resolved conversation stays closed and a
new one opens; a snoozed or pending one becomes open. A message whose channel id was seen
before is dropped, and so is anything for a turned-off inbox or a blocked contact. Text from
outside is never refused: control characters become spaces and it is cut to 20 000
characters.

## 42. Bridges: other networks (since 5.0, karar 0062, docs/KOPRULER.md)

Servers with `bridges` in `features` (the owner named networks in `[bridges] networks`; otherwise
every `bridge.*` answers `not_found`). People only, not bots. Everything belongs to the account that
made it: somebody else's id answers `not_found`.

### Accounts

- `bridge.list` → `{networks: {accounts: [..], bots: [..]}, accounts, bots}`
- account: `{id, network, name, state, step?, error?, created}`; `state`: `connecting`, `login` (a step
  waits), `on`, `error`, `signed_out`. `step`: `{kind: code | password | qr, hint?, qr?, wrong}`.
- `error` starting with `@` is one of ours (`@timeout`, `@bad_token`, …), else the network's words.
- `bridge.account.add {network, …}`: telegram `{phone}`; whatsapp `{accept: true}`; matrix
  `{homeserver, user, password}`; slack `{token: xoxp-…, app_token: xapp-…}` → `{account}`
- `bridge.account.answer {account, answer}`; `bridge.account.retry {account}`;
  `bridge.account.remove {account}` (signs out there, deletes everything of it here)

### Chats

- `bridge.rooms` → `{rooms: [{id, account, name, kind: dm | group, muted, locked, unread, last_at?,
  last?: {author, mine, text}}]}`; `locked`: encrypted on its network, not bridged
- `bridge.messages {room, before?: [ts, id]}` → `{messages, more}`, oldest first; message: `{id, room,
  author, mine, text, delivery?: queued | sending | sent | failed, error?, ts, edited, deleted}`
- `bridge.send {room, text}` → `{message}`; `bridge.read {room}`; `bridge.room.mute {room, muted}`

### Linked channels

- `bridge.bot.add {network: discord | slack, token, app_token?}` (for who manages a channel) →
  `{id, bots}`; `bridge.bot.remove {bot}`
- bot: `{id, network, name, state, error?, url?, channels: [{id, name, group?}], links: [{id, channel,
  external, name}]}`; `url`: where the bot is invited to a server
- `bridge.link.add {bot, channel, external}` (`manage_channel`; text channels, not end-to-end
  encrypted); `bridge.link.remove {link}` (the bot's owner, or who manages the channel)
- `bridge.links {channel}` → `{links: [{id, network, name, by, mine}]}` for who manages it
- What is said there arrives as a message of the link's own account with `extra.bridge = {network,
  name}`: apps show that name, with the network beside it and no local picture.

### Events (to the owner only)

`bridge.account {account}`, `bridge.account.removed {account}`, `bridge.bots {bots}`, `bridge.rooms
{account}` (ask again), `bridge.room {room}`, `bridge.msg {message, room, notify?}` (new or changed),
`bridge.msg.gone {room, id}`.

## 43. Guests: people without an account (since 5.2, kararlar 0064 and 0066, docs/MISAFIR.md)

Someone types a name and is let into one place: a channel, a voice room or a game table. Servers that
allow it list `guests` in `features`; `guest_button` too when the login screen may offer "Come in as a
guest". Off by default. Otherwise every `guest.*` and `auth.guest*` answers `forbidden`.

A guest is a user of kind `guest`: `User.guest: true`, username `Ayşe_Yılmaz~4821` (the typed name with
`_` for spaces, `~` and a number; no account can have a `~`), `display_name` as typed. Apps show the
display name, or the part before the `~` with spaces, **always with a "guest" mark**, also after the guest
has left.

### 43.1 Coming in (before login)

- An invitation or link is `https://SERVER/guest#KEY`. The key is after `#`, so no proxy or access log
  sees it; apps take it out of the address bar at once.
- `auth.guest.info {key?}` → with a key `{via: invite | link, name, by, place: {kind, name, id?, game?}, approve, rules?, can, expires}`
  (`kind`: the channel's kind, or `table`); without one, for the button, `{via: "open", rules?, can,
  puzzle}`. A wrong, used or expired key answers `not_found`; repeated wrong keys are slowed down by
  address.
- `auth.guest {key?, name, rules?: true, puzzle?, device?}` → `{token, user}` and `ready`, or `{token,
  user, waiting: true}`: someone has to let them in first. `verification`: the rules must be accepted;
  `conflict`: the name belongs to (or looks like) someone here; `banned`; `rate_limited`.
- While waiting, the connection is not logged in. It gets `guest.admitted {}` or `guest.refused {reason}`.
  `auth.guest {token}` goes back into the line on a new connection, and logs in once let in. Someone who
  waits 30 minutes, or whose connection is gone, is no longer waiting.
- Afterwards the token is an ordinary session token (`auth.resume`).

### 43.2 The button's puzzle

`puzzle: {salt, bits}`: find an integer `n` so that SHA-256 of the UTF-8 text `salt:n` starts with `bits`
zero bits, and send `puzzle: {salt, n}`. Each puzzle counts once, for 10 minutes. It slows mass entries
down; the limits (how many inside at once, new ones by address and hour) stop them.

### 43.3 Inside

- `ready.guest: {via, by?, table?, can, expires, since}`. `can`: `write, voice, speak, video, screen, files,
  links, play, watch, tables, history` and, since 5.4, `home, shop, read, people, cards, events` (§43.7), each
  true or false; `table`: called to this table only; `since`:
  the last message id they do **not** see.
- `ready` has only what is theirs: their channels with themselves as the only member, no people, private
  conversations, roles or categories.
- Allowed methods: `msg.send` (channels only; no polls, forwards, embeds or cards), `msg.edit`,
  `msg.delete`, `msg.react`, `msg.unreact`, `msg.history`, `typing`, `read.mark`, `channel.part`,
  `profile.get` (name and picture of someone they can see), `emoji.list`, `account.update {locale}`,
  `voice.*` of rooms they are in (no calls), `game.kinds`, `game.list`, `game.create` and the table methods for
  tables open to guests, `auth.logout` (ends the visit). **Everything else answers `forbidden`.**
- Events they may get are a list too; anything added to the protocol later stays away from guests until
  it is put on both lists.
- `guest.perms {can, perms, since, channels?}`: the panel changed what guests may do; it holds at once.
  `channels` (since 5.4): what is left to them in each of their channels, by name.
- `channel.joined {guest: true, state, presence: [], users: []}` (since 5.4): a channel to read was added while
  they are inside.
- `guest.ended {reason}`, then the connection closes: `removed`, `banned`, `revoked`, `expired`, `closed`,
  `table`, `encrypted`, `place`, `left`, `member`.
- Private messages, calls, end-to-end encrypted channels, the full member list, search, pins, tournaments and
  rankings are not open to guests by any setting.

### 43.4 An account of one's own

`auth.register` and `auth.verify` on the guest's own connection. The server's registration rule holds as for
anyone. Once the account is ready, the connection is the account's (a new `ready`), messages, files and
reactions follow, and people who can see them get `user.renamed {old, name}`.

### 43.5 For members

- `ready.guests: {invite}`: may this person call guests in (administrators and the roles chosen in the
  panel). `guest.options` → `{enabled, may, invites, links, can, approve, hours, uses, games_off, mail}`,
  the panel's limits.
- `guest.link.create {kind: invite | link, channel | table, name?, email?, can?, approve?, hours?, uses?}`
  → `{url, id, expires, mailed?}`. An invitation works once. `can`, `hours` and `uses` can only be less than
  the panel allows. The address is told once; the server keeps a hash. With `table`, the caller must be the
  host of a waiting table.
- `guest.links` → `{links: [{id, kind, name, channel?, table?, can, approve, by, created, expires, uses,
  max_uses, inside, live}]}`, one's own. `guest.link.revoke {id}`: those who came by it leave at once.
- `guest.list` → `{waiting, inside}`: guests this person may decide about (they called them, may remove
  people from the channel, or are an administrator): `{id, user, name, via, by?, places, table?, state,
  since, expires?, online}`.
- `guest.admit {id}`, `guest.refuse {id}`, `guest.remove {id, ban?}` (`ban`: nobody comes in as a guest from
  that address for 24 hours).
- Events: `guest.waiting {guest}` to those who may decide; `guest.changed {may?}`: ask for the list again.

### 43.6 Games

`game.create {…, guests: true}` or `guest.table {id, on}` (the host, while it waits) opens a table to
guests. Such a table has `guests: true`, no ratings, and does not count for statistics, leagues or
achievements. `game.kick` works on guests as on anyone.

### 43.7 The community around them (since 5.4, karar 0066)

What a guest sees besides the place they were let into. Each is a permission of the panel, false on older
servers; none of them is a permission in a channel. A guest called to one table has none of this.

- `home`: `guest.home` → `{online, channels, people, events}`. `online`: how many members are online, always a
  number. The other three are empty lists without the permission below; without `home` the method answers
  `forbidden`.
- `shop`: `channels: [{name, kind, topic}]` (at most 60), channels open to everyone that the guest is not in.
  They open with an account: apps show them locked. Private and encrypted channels are never named.
- `events`: `events: [{id, title, starts, ends?, place?}]`, the next five. One in a channel the guest may not
  know of is left out.
- `people`: `people: [User]` (at most 60) of the members online: name and picture. `profile.get` answers for
  them too.
- `cards`: `profile.get` has `about`, for the people a guest may ask about.
- `read`: channels chosen in the panel that every guest reads along. They are in `ready.channels` with the role
  `reader` and only `VIEW`; `msg.history` gives what was written before they came. Leaving their own place ends
  the visit even if such channels are left.

## 44. A game table's link (since 5.3, karar 0065)

Servers that have it list `table_links` in `features`. A table has one address, `https://SERVER/table#KEY`;
as with guests, the key is after `#` and apps take it out of the address bar. It works until the table closes.

- `game.link {id, guests?}` → `{url, guests, may_guests}`: for whoever sits at the table (not guests, not at
  tournament tables; otherwise `forbidden`). `guests: true` from the host opens a waiting table to guests
  (§43.6) and lets people without an account in with the same key. `guests` says whether it does now;
  `may_guests` whether this person could still turn it on.
- `game.open {key}` → `{table}`: from now on this member sees the table, wherever it is. If its channel is not
  theirs, `place` is empty and `voice` is the table's own room. `not_found`: no such table any more;
  `forbidden`: removed from this table, or blocked by (or blocking) its host.
- Then `game.join {id}` as usual. For someone who came by the link (or a guest called to this table) it also
  works while the game is on: they take a computer's seat and its hand. `conflict`: no seat is free; watch
  with `game.watch`. Such a game changes nobody's rating and is not in the late-comer's statistics.
- `auth.table {key}`, before login → `{name, game, by, status, filled, seats, guests}`: who calls, to what.
  With `guests: true`, `auth.guest.info` and `auth.guest` (§43.1) take the same key. Wrong keys are slowed
  down by address, together with guest keys.
