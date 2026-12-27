# Magnup Bot API

Version: magnupd 2.0 · Türkçe: [BOT-API.md](BOT-API.md)

On Magnup servers bots connect like people do, write messages and listen to events; on
top of that they can use **slash commands** (`/hello`), **embeds** (rich cards), **buttons**
and **select menus**, much like on Discord. Webhooks post to a channel with a single HTTP
request (GitHub, AzuraCast, monitoring tools). This document covers everything you need to
write a bot or a webhook. The example bots below run against a real server in automated
tests on every release: the code you see here works.

Built-in command names are English and the same in every language (since 4.0: `/dice`,
`/poll`, `/help`…); the texts people see (descriptions, answers, errors) come in each
reader's language. Your bot's command and option names may use any letters (`/şarkı`); give
`description_i18n` to describe them in several languages (§7.2).

> **No code needed (2.0).** For common needs the dashboard's **Mağaza** (store) page has
> ready-made bots (levels, news feeds, scheduled announcements, giveaways, warnings,
> statistics; [BOT-MAGAZASI.md](BOT-MAGAZASI.md), Turkish). For small jobs the server owner can
> write a **Lua script** in the dashboard ([LUA.en.md](LUA.en.md)). This document is for
> writing a bot that runs on its own.

1. [Quick start](#1-quick-start)
2. [Connecting and logging in](#2-connecting-and-logging-in)
3. [Events](#3-events)
4. [Sending messages](#4-sending-messages)
5. [Embeds](#5-embeds)
6. [Buttons and select menus](#6-buttons-and-select-menus)
7. [Commands](#7-commands)
8. [Interactions](#8-interactions)
9. [Webhooks](#9-webhooks)
10. [Permissions](#10-permissions)
11. [Rate limits](#11-rate-limits)
12. [Error codes](#12-error-codes)
13. [Libraries](#13-libraries)
14. [Example bots](#14-example-bots)
15. [FAQ](#15-faq)
16. [Submitting to the community catalog](#16-submitting-to-the-community-catalog)

---

## 1. Quick start

1. **Create the bot.** The server's admin opens the web admin panel
   (`https://SERVER/dashboard`) and clicks **Botlar ve webhook'lar → Bot oluştur** (Bots and
   webhooks → Create bot), then enters a user name (e.g. `hello-bot`), a display name and
   the channels the bot should join; under **Yetkiler** (scopes) they choose what the bot's
   token may do ([§10.1](#101-scopes-20)).
2. **Get the token.** The panel shows the bot's **token** once. Treat it like a password:
   keep it in an environment variable, not in your code. If it is lost, the panel issues a
   new one and the old one stops working at once.
3. **Download the library.** Every Magnup server serves two small libraries:
   `https://SERVER/sdk/magnup.py` (Python 3.8+, only `pip install websockets`) and
   `https://SERVER/sdk/magnup.js` (Node 18+ and browsers). The same files are at
   `https://magnup.com/sdk/` too.
4. **Write it and run it.**

```python
# hello.py  —  pip install websockets ; curl -O https://SERVER/sdk/magnup.py
import os
import magnup

bot = magnup.Bot(os.environ["MAGNUP_URL"], os.environ["MAGNUP_TOKEN"])

@bot.command("hello", "Say hello", options=[magnup.option("who", "user", "To whom")])
async def hello(i):
    await i.reply(f"Hello @{i.options.get('who') or i.username}! 👋")

bot.run()
```

```sh
MAGNUP_URL=https://chat.example.com MAGNUP_TOKEN=... python3 hello.py
```

Type `/` in a channel in the app and `/hello` shows up in the menu. The same in JavaScript:

```js
// hello.mjs  —  curl -o magnup.mjs https://SERVER/sdk/magnup.js
import { Bot, option } from "./magnup.mjs";

const bot = new Bot(process.env.MAGNUP_URL, process.env.MAGNUP_TOKEN);
bot.command("hello", "Say hello", [option("who", "user", "To whom")], i =>
  i.reply(`Hello @${i.options.who || i.username}! 👋`));
bot.start();
```

You do not have to use a library: the protocol is plain JSON that any language can speak
(see [§2](#2-connecting-and-logging-in)). Full specification: [PROTOCOL.md](../protokol/PROTOCOL.md).

## 2. Connecting and logging in

The bot opens a WebSocket to `wss://SERVER/ws`. Frames are UTF-8 JSON text (at most
64 KiB). There are three kinds:

```json
→ {"id": 1, "m": "hello", "p": {"protocol": "magnup/1", "client": "my-bot 1.0"}}
← {"re": 1, "ok": true, "r": {"server": {"name": "…", "version": "1.6.0", …}}}
→ {"id": 2, "m": "auth.resume", "p": {"token": "THE_BOT_TOKEN"}}
← {"re": 2, "ok": true, "r": {"user": {"username": "hello-bot", "bot": true, …}}}
← {"ev": "ready", "d": {"user": …, "channels": […], "users": […], …}}
```

- **Request** (`id`, `m`, `p`): `id` is a positive number you choose, unique per connection.
- **Reply** (`re`, `ok`, `r` or `err: {code, msg}`): exactly one per request.
- **Event** (`ev`, `d`): the server may send one at any time.

`ready` carries the bot's channels, their members, the roles and permissions. After it the
bot receives every event of the channels it is a member of and of its private chats.

- Keep the connection alive with `{"id": N, "m": "ping"}` every 20–30 seconds (reply `{}`).
  The server sends WebSocket pings too.
- When the connection drops, reconnect (waiting 1, 2, 4 … up to 60 seconds). The
  libraries do this for you.
- Bots cannot log in with a password, only with the token (`auth.resume`). A new token from
  the panel closes the bot's open connections.
- An account may have at most 10 connections at a time.

## 3. Events

The most useful ones (full list: [PROTOCOL.md](../protokol/PROTOCOL.md)):

| Event | When | `d` |
|---|---|---|
| `ready` | right after logging in | `{user, channels, users, roles, …}` |
| `message.new` | a message in a channel or a private message to the bot | `{message: Message}` |
| `message.edited` | a message changed | `{id, target, text, edited, extra?}` |
| `message.deleted` | a message was deleted | `{id, target}` |
| `reaction.updated` | a reaction was added or removed | `{id, target, reactions}` |
| `member.joined` / `member.left` | someone joined or left a channel | `{channel, member/user, …}` |
| `interaction.create` | someone ran the bot's command or pressed its button | [§8](#8-interactions) |
| `commands.changed` | a bot's commands or the panel's command settings changed | `{}` |
| `channel.joined` | the bot was added to a channel | `{state}` |

`Message`: `{id, target, from, text, ts, edited, reply_to, attachments, reactions, extra?}`.
`target` is the channel name (`#general`) or, in a private chat, the other person's name
(`@deniz`). The bot's own messages also arrive as `message.new` (on its other
connections): check `from` to ignore yourself.

## 4. Sending messages

| Method | Params | Reply |
|---|---|---|
| `msg.send` | `target` (`#channel` or `@person`), `text`, `reply_to?`, `thread?`, `embeds?`, `components?` | `{message}` |
| `msg.edit` | `id`, `text?`, `embeds?`, `components?` | `{}` — own messages only |
| `msg.delete` | `id` | `{}` |
| `msg.react` / `msg.unreact` | `id`, `emoji` | `{}` |
| `typing` | `target`, `state: "active"\|"done"` | no reply |

- Text is at most 4000 characters. Formatting uses IRC codes: bold `\x02`, italic `\x1D`,
  underline `\x1F`, strike `\x1E`, monospace `\x11`. Text inside embeds is markdown
  ([§5](#5-embeds)).
- `@name` notifies that person. `@herkes`/`@everyone` needs the bot to have `MENTION_ALL`.
- With `embeds` or `components`, `msg.edit` changes only what you give; an empty list (`[]`)
  removes them.
- For a message with embeds but no text, the server uses the first embed's title as the
  text (for notifications, search and IRC); apps do not show it again under the card.

## 5. Embeds

Only **bots and webhooks** can send embeds. A message holds at most 10.

```json
{"target": "#news", "text": "A new release is out", "embeds": [{
  "title": "Magnup 1.6.0", "url": "https://magnup.com",
  "description": "**Commands** and *bots* are here. [Notes](https://magnup.com/notes)",
  "color": "#FF643D",
  "author": {"name": "Magnup", "url": "https://magnup.com", "icon": "https://magnup.com/mascot.png"},
  "fields": [{"name": "Server", "value": "1.6.0", "inline": true}, {"name": "App", "value": "1.6.0", "inline": true}],
  "thumbnail": "https://magnup.com/img/logo.png",
  "image": "https://magnup.com/img/screen.png",
  "footer": {"text": "magnup.com", "icon": "https://magnup.com/mascot.png"},
  "ts": 1797791338000
}]}
```

| Field | Limit | Note |
|---|---|---|
| `title` | 256 | with `url` the title is a link |
| `description` | 4096 | markdown: `**bold**`, `*italic*`, `` `code` ``, `~~strike~~`, `[name](https://…)` |
| `fields` | 25 fields; name 256, value 1024 | fields with `inline: true` sit side by side |
| `author.name` | 256 | |
| `footer.text` | 2048 | |
| everything together | 6000 characters | |
| `color` | `#RRGGBB` | Discord's integers (`16737341`) are accepted |
| `image`, `thumbnail`, `icon` | `https://` only | links (`url`) may also be `http://` |
| `ts` | ms since 1970 | ISO text (`"2026-12-20T18:30:00Z"`) works too; apps show local time |

Discord's shape is understood as well (`timestamp`, `icon_url`, `image: {"url": …}`), so code
written for Discord mostly works unchanged. An embed with nothing to show (colour only) is
dropped. A wrong embed gets `bad_request`, with a `msg` saying what is wrong (e.g. `embed
title is too long (300 characters, at most 256)`).

## 6. Buttons and select menus

Components sit in rows under the message. Only **bots** can send them (webhooks: link
buttons only).

```json
"components": [
  {"type": "row", "items": [
    {"type": "button", "id": "yes", "label": "Yes", "style": "success", "emoji": "👍"},
    {"type": "button", "id": "no", "label": "No", "style": "danger"},
    {"type": "button", "label": "Docs", "style": "link", "url": "https://magnup.com/en/bots"}
  ]},
  {"type": "row", "items": [
    {"type": "select", "id": "colour", "placeholder": "Pick a colour…", "min": 1, "max": 1, "options": [
      {"label": "Red", "value": "r", "emoji": "🔴", "description": "Warm"},
      {"label": "Blue", "value": "b", "emoji": "🔵"}
    ]}
  ]}
]
```

- At most **5 rows**; a row holds up to **5 buttons** or **1 select menu**.
- Button: `id` (1–100 characters, unique in the message) comes back to the bot; `label`
  (≤ 80) or `emoji` is required; `style`: `primary` (orange), `secondary` (grey), `success`
  (green), `danger` (red), `link` (opens an address: `url` instead of `id`, nothing reaches
  the bot); `disabled: true` greys it out.
- Select menu: `id`, 1–25 options (`label` ≤ 100, `value` ≤ 100 and unique, `description?`,
  `emoji?`, `default?`), `min`/`max` (how many may be picked; default 1/1), `placeholder?`.
- Discord's numeric shape (`type: 1/2/3`, `style: 1…5`, `custom_id`, `components`) works too.
- A click or a choice sends the bot an `interaction.create` ([§8](#8-interactions)). To
  disable the buttons or show a result, the bot changes the message with `interaction.update`.

## 7. Commands

### 7.1 Built-in commands

The server runs these itself; they are the same in every app and every language (karar
0053; the 3.x Turkish names such as `/zar` and `/yasakla` were removed in 4.0).

| Command | What it does | Who sees it |
|---|---|---|
| `/dice [sides]` | rolls a die (2–1000 sides, default 6) | everyone |
| `/coinflip` | heads or tails | everyone |
| `/poll question options` | starts a poll: `/poll Lunch? \| Pizza \| Kebab` | those who may start polls |
| `/game game [user]` | opens a game table (backgammon, chess, okey, tic-tac-toe, rock-paper-scissors, dice, quiz) | those who may play |
| `/radio` | radio stations (only you see it) | everyone |
| `/events` | upcoming events (only you) | everyone |
| `/remind in text` | reminder: `/remind 2h meeting` — durations `30s`, `10m`, `2h`, `1d`, `1w` (the 3.x `30sn`, `10dk`, `2sa`, `1g`, `1hf` still work) | everyone |
| `/status [text]` | sets your status message | everyone |
| `/me action`, `/shrug [text]`, `/tableflip` | actions and faces | everyone |
| `/rules`, `/snippet [name]`, `/help [command]` | server rules, message snippets, command list (only you) | everyone |
| `/kick user [reason]` | kicks from the channel | those who may kick |
| `/ban user [duration] [reason]` | bans from the channel; with a duration the ban ends by itself | those who may ban |
| `/mute user duration` | mutes in the channel | those who may mute |
| `/slowmode seconds` | slow mode (0 turns it off) | channel managers |
| `/clear count` | deletes the last 1–100 messages | message managers |
| `/topic text` | sets the channel topic | channel managers |
| `/announce text` | announcement to everyone (private message and phone notification) | server admins |

Typed names ignore case and Turkish letters. `/help word` also finds a command by a word of
its description in your language. IRC habits (`/join`, `/part`, `/msg`, `/nick`, `/away`
…) keep working in the app. A bot may register a built-in's name (it shows as
`name (Bot)`; the plain name runs the built-in).

### 7.2 Registering bot commands

When it connects, the bot registers its commands with `command.register`. Each call
replaces **all** of the bot's commands (an empty list removes them); calling it on every
connection is safe. The libraries do it for you.

```json
→ {"id": 3, "m": "command.register", "p": {"commands": [
    {"name": "weather", "description": "Tells the weather", "description_i18n": {"tr": "Hava durumunu söyler"},
     "options": [
       {"name": "city", "type": "string", "description": "Which city", "required": true, "hint": "Istanbul"},
       {"name": "day", "type": "integer", "description": "Days from now", "min": 0, "max": 6},
       {"name": "unit", "type": "string", "choices": [{"name": "Celsius", "value": "c"}, {"name": "Fahrenheit", "value": "f"}]}
     ]},
    {"name": "cleanup", "description": "For moderators", "permission": "moderator", "channels": ["#staff"]}
  ]}}
← {"re": 3, "ok": true, "r": {"commands": […]}}
```

| Field | Rule |
|---|---|
| `name` | 1–32 characters: lower-case letters (Turkish letters too), digits, `-`, `_`. Not a built-in command's name (`conflict`). |
| `description` | 1–100 characters; shown in the menu |
| `options` | at most 25; required ones first |
| `options[].type` | `string`, `integer`, `number`, `boolean`, `user` (a person is picked; the bot gets the user name), `channel` (`#name`), `role` (role name) |
| `options[].required` | default `false` |
| `options[].choices` | at most 25 `{name, value}`, listed in the menu (`string`, `integer`, `number`) |
| `options[].min` / `max` | value limits for numbers, length limits for text |
| `options[].hint` | sample text shown in the empty field (≤ 50) |
| `permission` | who sees it: `"everyone"` (default), `"moderator"`, `"admin"`, a role name or a role id (that rank and above) |
| `channels` | only in these channels (empty: every channel the bot is in) |

- A bot registers at most 50 commands. A bot's commands show only **in channels the bot
  is a member of** and in private chats with the bot.
- When two bots use the same name, the menu shows `/weather (WeatherBot)`; the app sends
  `bot` with `command.run` to pick one.
- The server's admin can turn any command off and change its lowest rank and channels on
  the panel's **Komutlar** (Commands) page; that setting wins over what the bot registered
  and survives re-registration.
- On every change everyone gets `commands.changed`; apps refresh their menus.

`description_i18n` (since 4.0, optional, on commands and options): the description by
language tag, each 1–100 characters (at most 30 languages). People whose app speaks one of
them see that text; everyone else sees `description`.

### 7.3 What the menu shows

Apps get the menu with `command.list {channel}`. Bots may call it too:

```json
← {"commands": [{"name": "dice", "display": "dice", "description": "Roll a die", "description_key": "cmd.dice.description",
    "group": "General", "group_key": "general", "kind": "builtin", "usage": "/dice [sides]",
    "options": [{"name": "sides", "type": "integer", "description": "How many sides (default 6)", "description_key": "cmd.dice.opt.sides", "required": false, "min": 2, "max": 1000, "hint": "6"}]},
   {"name": "weather", "display": "weather", "kind": "bot", "bot": "weather-bot", "bot_display": "Weather Bot", "online": true, "group": "Bots", "group_key": "bot", …}]}
```

The list holds only the commands this person can use in this channel (permissions, rank,
channel, the panel's on/off). Duration parameters of built-ins appear as
`type: "duration"` (`10m`, `2h` …); bots cannot register this type. Descriptions are in
the language of the connection that asks (bots: English unless they send `locale`).

An app runs a command with `command.run {channel, name, options?, text?, bot?}`: `options`
holds the values filled in from the menu (`{"city": "Izmir"}`), `text` the rest of a typed
line (`"Izmir 2"`; quotes group words: `"\"New York\" 2"`; the last text parameter takes
the rest of the line). The server checks values against types, choices and limits; a wrong
value never reaches the bot, and the person sees an explanation in Turkish.

## 8. Interactions

### 8.1 What the bot receives

When someone runs the bot's command:

```json
← {"ev": "interaction.create", "d": {
    "id": 4182734, "token": "…", "type": "command", "name": "weather",
    "options": {"city": "Izmir", "day": 2},
    "resolved": {"users": {}},
    "user": {"username": "deniz", "display_name": "Deniz", …},
    "channel": "#general", "target": "#general", "ts": 1797791338000}}
```

When someone presses a button or picks from a menu:

```json
← {"ev": "interaction.create", "d": {
    "id": 4182735, "token": "…", "type": "component",
    "component_id": "colour", "component_type": "select", "values": ["b"],
    "message_id": 991, "message": {…the message with the component…},
    "user": {…}, "channel": "#general", "target": "#general", "ts": …}}
```

- `options` maps names to values: numbers for `integer`/`number`, `true/false` for
  `boolean`, the user name for `user` (details in `resolved.users`), `#name` for `channel`,
  the role name for `role`. Optional parameters that were left out are absent.
- `channel`/`target`: where the answer goes. In a private chat it is the caller's name
  (`@deniz`).
- For a button on an ephemeral message (one only a single person sees) `message_id` is
  `null` and `ephemeral_id` is set.
- `token` is reserved for answering over HTTP later; it is not needed on the WebSocket.

### 8.2 Answering

The bot answers **within 3 seconds** with one of:

| Method | When | Params | Result |
|---|---|---|---|
| `interaction.reply` | first answer | `id`, `text?`, `embeds?`, `components?`, `ephemeral?` | a message in the channel (or one only the caller sees) |
| `interaction.defer` | the work takes longer | `id`, `ephemeral?` | the person sees "**… düşünüyor**" ("… is thinking"); `followup` within 15 minutes |
| `interaction.update` | buttons and menus only | `id`, `text?`, `embeds?`, `components?` | the message with the component changes (left-out parts stay, `[]` removes) |
| `interaction.followup` | after the first answer, 15 minutes | `id`, `text?`, `embeds?`, `components?`, `ephemeral?` | a new message |

```json
→ {"id": 9, "m": "interaction.reply", "p": {"id": 4182734, "text": "Izmir: 24°C, sunny ☀️"}}
← {"re": 9, "ok": true, "r": {"message": {"id": 992, "extra": {"interaction": {"id": 4182734, "name": "weather", "user": "deniz"}}, …}}}
```

- Without an answer within 3 seconds the person sees "**Bot yanıt vermedi**" ("The bot did
  not respond") and the interaction closes (a late answer gets `unknown_interaction`). For
  long work, `defer` first, then `followup`.
- `ephemeral: true`: only the caller sees the message ("Yalnızca sen görüyorsun · Kapat",
  "Only you can see this · Dismiss"); it is not stored and does not reach other devices or
  the history. After an ephemeral `defer`, the `followup` is ephemeral too. Buttons on an
  ephemeral message work for 15 minutes.
- An answer in the channel is a normal message carrying `extra.interaction = {id, name,
  user}`; apps show "deniz used /weather" above it.
- A second `reply` to the same interaction: `already_answered` (use `followup`).
- When the bot is not connected, running its command gives `bot_offline`.

### 8.3 What the person's app receives

For app developers, not bots: the person who ran the command gets (on all their devices):

| Event | Meaning |
|---|---|
| `interaction.state {id, target, bot, name?, message?, state, ephemeral?, error?}` | `state`: `deferred` ("… is thinking"), `done` (answered), `failed` (`error: "Bot yanıt vermedi"`) |
| `message.ephemeral {message}` | a message only this person sees: `id: 0`, `ephemeral: N` (a newer one with the same `N` replaces it), `from`, `text`, `extra.embeds?`, `extra.components?` |

Pressing a button is `interaction.click {message, component, values?}` (`ephemeral: N`
instead of `message` on an ephemeral message).

## 9. Webhooks

A webhook is an address that posts to one channel; no connection needed. The panel creates
one with **Botlar ve webhook'lar → Webhook oluştur** and shows the address once:

```
https://SERVER/api/hooks/ID/SECRET
```

Anyone who knows the address can post to the channel: keep it secret. A webhook
understands these bodies (`Content-Type: application/json`):

| Format | Body | What the channel gets |
|---|---|---|
| Magnup | `{"text": "…", "embeds"?: […], "components"?: […]}` | text, embeds, link buttons |
| Discord | `{"content"?: "…", "embeds"?: […]}` | text and embeds (tools that expect a Discord webhook work as they are) |
| Slack | `{"text": "…", "attachments"?: […], "blocks"?: […]}` | text; attachments become embeds, `<https://x\|name>` becomes a link |
| AzuraCast | its "now playing" JSON | a "🎵 Şimdi çalıyor" (now playing) card with cover, station and listeners; "🔴 Canlı yayın" when a live show starts |

```sh
curl -X POST https://SERVER/api/hooks/ID/SECRET \
  -H 'Content-Type: application/json' \
  -d '{"text": "Build passed ✅", "embeds": [{"title": "main · 1.6.0", "color": "#2ECC71", "url": "https://ci.example.com/42"}],
       "components": [{"type": "row", "items": [{"type": "button", "style": "link", "label": "Logs", "url": "https://ci.example.com/42"}]}]}'
```

- Reply: `{"id": MESSAGE_ID}`. The same AzuraCast song twice is not posted again; the reply
  is `{"skipped": "same song"}`.
- An unknown body gets `400`, and the message lists the supported formats. Unknown webhook
  `404`, more than 5 requests a second `429`.
- Webhooks can only send **link buttons**: no connection is there to answer a click. Use a
  bot for buttons.

**AzuraCast setup.** In AzuraCast open the station → **Web Hooks → Add Web Hook → Generic
Web Hook**; enter the webhook address; pick **Song changed** as the trigger (and **Live
streamer connected** if you like). Magnup recognises the format by itself.

## 10. Permissions

Two things decide what a bot may do: its token's **scopes** (2.0, §10.1) and its account's
**roles** (permissions). An action needs both.

- A bot is an account: its permissions come from the `@everyone` role and the roles given
  on the panel, and channel and category overrides apply to it. To write in a channel it
  must be a member (choose channels when creating the bot, or add it later).
- Moderation (kick, ban, deleting messages) follows the same rules as for people: only on
  those ranked below the bot.
- Only bot accounts may send embeds and components; people get `forbidden`.
- `command.register` and the `interaction.*` answers are for bot accounts only.
- A bot's command acts with the bot's own permissions, not the caller's; who sees a command
  is decided by `permission`, `channels` and the panel's settings. For anything critical,
  check the `user` yourself too.

### 10.1 Scopes (2.0)

Every bot token has a list of scopes; admins change it under **Botlar → (shield) Yetkiler**.
A method outside the list answers `forbidden`, and `msg` names the missing scope:

```json
← {"re": 7, "ok": false, "err": {"code": "forbidden", "msg": "This bot token lacks the `reactions` scope (Tepki ekleme); the server's admins can grant it in Dashboard → Bots"}}
```

| Scope | On the dashboard | Methods |
|---|---|---|
| `messages.send` | Mesaj gönderme | `msg.send` (to channels), `msg.edit`, `msg.delete` of own messages, `typing` |
| `messages.read` | Mesajları okuma | channel message events (`message.new`, `message.edited`, `message.deleted`, `reaction.updated`, `poll.updated`, `typing`…), `msg.history`, `msg.search` (with read channels set: only with a `target`), `msg.pins`, `msg.remind`, `msg.reminders`, `inbox.*` |
| `messages.manage` | Mesajları yönetme | `msg.delete` of others' messages, `msg.pin`, `msg.unpin` |
| `reactions` | Tepki ekleme | `msg.react`, `msg.unreact`, `msg.vote` |
| `dm` | Özel mesaj gönderme | `msg.send` and `msg.schedule` to `@user`, `fun.send` |
| `threads` | Alt başlık açma | `msg.send` with `thread` |
| `commands` | Eğik çizgi komutları | `command.register`, `command.list`, `command.run`, `interaction.*` |
| `roles` | Rol verme ve alma | `role.assign`, `channel.role`, `channel.vip`, `role.create/update/delete/reorder` |
| `channels` | Kanal açma ve düzenleme | `channel.join` that creates a channel, `channel.update/delete/reorder/topic`, overrides, categories |
| `moderation` | Moderasyon | `channel.kick`, `channel.ban`, `channel.unban`, `channel.mute`, `channel.purge`, `channel.purge.preview` |
| `games` | Oyun daveti | `game.*` (opening tables, inviting people), `tourney.*` |

- Without any scope: `channel.list`, `channel.part`, joining an existing channel, `channel.perms`,
  `category.perms`, `role.list`, `emoji.list`, `profile.get`, `profile.set`, `presence.set`,
  `read.mark`, `server.rules`, `server.rules.accept`, `server.safety`, `event.list`,
  `radio.list`, `radio.now`. Every other method (invites, events, voice…) needs a token
  with every scope and no read-channel limit (4.1). Bot tokens never open the dashboard.

- New bots start with `messages.send`, `messages.read`, `reactions`, `dm`, `threads`,
  `commands`. Bots made before 2.0 (no scopes stored) keep every scope.
- **Read channels:** `messages.read` can be limited to chosen channels. The bot gets no events
  from a channel it may not read and cannot fetch its history. Commands, clicks and private
  messages always arrive: a bot that only answers commands needs no `messages.read`.
- A scope does not grant a permission by itself: giving roles also needs **Rolleri yönet**
  (manage roles) on one of the bot's roles and a role below the bot's highest one; kicking
  needs **At** (kick) and a target ranked below the bot…
- The libraries do not know about scopes; catch `MagnupError("forbidden", …)` and tell the
  user something useful.

## 11. Rate limits

| What | Limit |
|---|---|
| requests per connection | 20 a second (bursts of 40) |
| `msg.send` | 5 a second |
| `command.run` + `interaction.click` (people) | 5 a second (bursts of 25) |
| interactions waiting for one bot's answer | 50 |
| webhook | 5 a second per webhook |
| connections | 10 per account |

Going over gives `rate_limited`; wait a little and try again.

## 12. Error codes

An error reply: `{"re": N, "ok": false, "err": {"code": "…", "msg": "…"}}`. For the bots'
methods `msg` is an explanatory English text; for `command.run` and `interaction.click` it
is a Turkish text to show to the person.

| Code | Meaning |
|---|---|
| `bad_request` | a parameter is missing or wrong (embed/component limits included); `msg` says which |
| `unauthorized` | not logged in, or the token is not valid |
| `forbidden` | not allowed (e.g. a person tried to send an embed, the command is off on the panel) |
| `not_found` | no such channel, person or message |
| `not_member` | the bot is not a member of that channel |
| `conflict` | the command name belongs to a built-in command |
| `rate_limited` | rate limit |
| `too_large` | text too long |
| `muted` / `banned` | the bot is muted or banned in that channel |
| `unknown_command` | no such command |
| `bot_offline` | the command's bot is not connected |
| `unknown_interaction` | no such interaction, or it expired (3 seconds / 15 minutes) |
| `already_answered` | the interaction was already answered; use `followup` |
| `expired` | the ephemeral message expired |
| `internal` | server error |

## 13. Libraries

Both libraries have the same shape. Source: `sdk/python/magnup.py` and `sdk/js/magnup.js`
in the repository; every server serves them at `/sdk/magnup.py` and `/sdk/magnup.js`.

| Python | JavaScript | What it does |
|---|---|---|
| `Bot(url, token)` | `new Bot(url, token)` | `url`: `https://SERVER` (or `wss://SERVER/ws`) |
| `@bot.command(name, description, options=[…], permission=, channels=)` | `bot.command(name, description, options, handler, {permission, channels})` | a command; registered on connect |
| `@bot.component("vote")` | `bot.component("vote", handler)` | clicks on components whose `id` is `vote` or starts with `vote:` |
| `@bot.on("message.new")` | `bot.on("message.new", handler)` | any event (`"*"`: all) |
| `await bot.send(target, text=, embeds=, components=, reply_to=)` | `await bot.send(target, {text, embeds, components}, {replyTo})` | sends a message, returns it |
| `await bot.edit(id, …)`, `await bot.react(id, emoji)` | `bot.edit(id, …)`, `bot.react(id, emoji)` | |
| `await bot.request(method, p)` | `bot.request(method, p)` | any method; errors raise `MagnupError(code, msg)` |
| `bot.run()` / `await bot.start()` | `await bot.start()` | connects; reconnects when the connection drops |
| `bot.me`, `bot.ready` | `bot.me`, `bot.ready` | the bot itself, the last `ready` |

`Interaction`: `id`, `type`, `name`, `options`, `user`, `username`, `channel`,
`component_id`/`componentId`, `values`, `message`; `reply()`, `defer()`, `followup()`,
`update()`. In Python `reply(text, embeds=, components=, ephemeral=)`, in JavaScript
`reply("text")` or `reply({text, embeds, components, ephemeral})`.

Helpers: `option(name, type, description, …)`, `choice(name, value)`, `button(id, label, …)`,
`link_button`/`linkButton(label, url)`, `select(id, options, …)`,
`select_option`/`selectOption`, `row(…)`, `embed(…)`. They all return plain
dicts/objects; you can write the JSON by hand as well.

**JavaScript notes.** The file is an ES module: in Node save it as `magnup.mjs`, or put a
`package.json` with `{"type": "module"}` next to it. Node 22 and later have WebSocket built
in; on Node 18–21 run `npm install ws`. In browsers it works with `<script type="module">`
(a token in a browser is visible to everyone who opens the page: only for your own tools).

## 14. Example bots

Three example bots, in both languages, live in `sdk/python/examples/` and
`sdk/js/examples/` in the repository. They read `MAGNUP_URL` and `MAGNUP_TOKEN` from the
environment. All of them are tested against a real server on every release
(`crates/magnupd/tests/server.rs`, `example_bots_*`). Their texts are Turkish, like the
apps.

### 14.1 Greeting bot: a command, an embed, a button, listening to messages

`/selam [kişi]` (hello), `/şans [yüz]` (a die with a "roll again" button) and `!ping` → `pong 🏓`.

<!-- example: sdk/python/examples/selam_bot.py -->
```python
# selam_bot.py
"""Selam botu: /selam, /şans (düğmeli zar) ve !ping.

    MAGNUP_URL=https://chat.example.com MAGNUP_TOKEN=... python3 selam_bot.py
"""

import os
import random
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import magnup  # noqa: E402

bot = magnup.Bot(os.environ["MAGNUP_URL"], os.environ["MAGNUP_TOKEN"])


@bot.command("selam", "Selam ver", options=[magnup.option("kişi", "user", "Kime")])
async def selam(i):
    who = i.options.get("kişi") or i.username
    await i.reply(f"Selam @{who}! 👋")


def roll(sides):
    n = random.randint(1, sides)
    card = magnup.embed(title=f"🎲 {n}", description=f"{sides} yüzlü zar", color="#FF643D")
    buttons = magnup.row(magnup.button(f"zar:{sides}", "Tekrar at", emoji="🎲"))
    return card, buttons


@bot.command("şans", "Zar at (düğmeyle tekrar)", options=[magnup.option("yüz", "integer", "Kaç yüzlü", min=2, max=100)])
async def sans(i):
    card, buttons = roll(i.options.get("yüz", 6))
    await i.reply(embeds=[card], components=[buttons])


@bot.component("zar")
async def tekrar(i):
    card, buttons = roll(int(i.component_id.split(":")[1]))
    card["footer"] = {"text": f"{i.username} attı"}
    await i.update(embeds=[card], components=[buttons])


@bot.on("message.new")
async def ping(d):
    m = d["message"]
    if m["text"] == "!ping" and m["from"] != bot.me["username"]:
        await bot.send(m["target"], "pong 🏓", reply_to=m["id"])


bot.run()
```
<!-- /example -->

<!-- example: sdk/js/examples/selam-bot.js -->
```js
// selam-bot.js
// Selam botu: /selam, /şans (düğmeli zar) ve !ping.
//   MAGNUP_URL=https://chat.example.com MAGNUP_TOKEN=... node selam-bot.js
import { Bot, option, embed, row, button } from "../magnup.js";

const bot = new Bot(process.env.MAGNUP_URL, process.env.MAGNUP_TOKEN);

bot.command("selam", "Selam ver", [option("kişi", "user", "Kime")], async i => {
  await i.reply(`Selam @${i.options["kişi"] || i.username}! 👋`);
});

function roll(sides) {
  const n = 1 + Math.floor(Math.random() * sides);
  return {
    embeds: [embed({ title: `🎲 ${n}`, description: `${sides} yüzlü zar`, color: "#FF643D" })],
    components: [row(button(`zar:${sides}`, "Tekrar at", { emoji: "🎲" }))],
  };
}

bot.command("şans", "Zar at (düğmeyle tekrar)", [option("yüz", "integer", "Kaç yüzlü", { min: 2, max: 100 })], async i => {
  await i.reply(roll(i.options["yüz"] || 6));
});

bot.component("zar", async i => {
  const r = roll(Number(i.componentId.split(":")[1]));
  r.embeds[0].footer = { text: `${i.username} attı` };
  await i.update(r);
});

bot.on("message.new", async d => {
  const m = d.message;
  if (m.text === "!ping" && m.from !== bot.me.username) await bot.send(m.target, "pong 🏓", { replyTo: m.id });
});

bot.start();
```
<!-- /example -->

### 14.2 Poll bot: buttons, updating the message, an ephemeral answer

`/oylama soru seçenekler` (question, options) puts a button under the card for each
option; a vote updates the card, and only the voter sees "Oyun kaydedildi" (vote saved).

<!-- example: sdk/python/examples/anket_bot.py -->
```python
# anket_bot.py
"""Anket botu: /oylama soru seçenekler — her seçenek bir düğme, sonuçlar kartta.

    MAGNUP_URL=https://chat.example.com MAGNUP_TOKEN=... python3 anket_bot.py
"""

import os
import secrets
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import magnup  # noqa: E402

bot = magnup.Bot(os.environ["MAGNUP_URL"], os.environ["MAGNUP_TOKEN"])
polls = {}  # key -> {"question", "options", "votes": {username: index}}


def view(key):
    p = polls[key]
    total = len(p["votes"])
    fields = []
    for n, opt in enumerate(p["options"]):
        count = sum(1 for v in p["votes"].values() if v == n)
        bar = "█" * round(10 * count / total) if total else ""
        fields.append((opt, f"{bar} {count} oy", False))
    card = magnup.embed(title=f"📊 {p['question']}", fields=fields, color="#4C8DF6", footer=f"{total} kişi oy verdi")
    buttons = magnup.row(*[magnup.button(f"oy:{key}:{n}", opt, style="secondary") for n, opt in enumerate(p["options"][:5])])
    return [card], [buttons]


@bot.command("oylama", "Düğmeli anket aç", options=[
    magnup.option("soru", "string", "Soru", required=True),
    magnup.option("seçenekler", "string", "Aralarına | koy (en çok 5)", required=True, hint="Evet | Hayır"),
])
async def oylama(i):
    options = [x.strip() for x in i.options["seçenekler"].split("|") if x.strip()][:5]
    if len(options) < 2:
        return await i.reply("En az iki seçenek yaz: Evet | Hayır", ephemeral=True)
    key = secrets.token_hex(4)
    polls[key] = {"question": i.options["soru"], "options": options, "votes": {}}
    embeds, components = view(key)
    await i.reply(embeds=embeds, components=components)


@bot.component("oy")
async def oy(i):
    _, key, n = i.component_id.split(":")
    if key not in polls:
        return await i.reply("Bu anket artık yok.", ephemeral=True)
    polls[key]["votes"][i.username] = int(n)
    embeds, components = view(key)
    await i.update(embeds=embeds, components=components)
    await i.followup(f"Oyun kaydedildi: {polls[key]['options'][int(n)]}", ephemeral=True)


bot.run()
```
<!-- /example -->

<!-- example: sdk/js/examples/anket-bot.js -->
```js
// anket-bot.js
// Anket botu: /oylama soru seçenekler — her seçenek bir düğme, sonuçlar kartta.
//   MAGNUP_URL=https://chat.example.com MAGNUP_TOKEN=... node anket-bot.js
import { Bot, option, embed, row, button } from "../magnup.js";

const bot = new Bot(process.env.MAGNUP_URL, process.env.MAGNUP_TOKEN);
const polls = new Map(); // key -> {question, options, votes: Map(username -> index)}

function view(key) {
  const p = polls.get(key);
  const total = p.votes.size;
  const fields = p.options.map((opt, n) => {
    const count = [...p.votes.values()].filter(v => v === n).length;
    return { name: opt, value: `${total ? "█".repeat(Math.round((10 * count) / total)) : ""} ${count} oy`, inline: false };
  });
  return {
    embeds: [embed({ title: `📊 ${p.question}`, fields, color: "#4C8DF6", footer: `${total} kişi oy verdi` })],
    components: [row(...p.options.slice(0, 5).map((opt, n) => button(`oy:${key}:${n}`, opt, { style: "secondary" })))],
  };
}

bot.command(
  "oylama",
  "Düğmeli anket aç",
  [option("soru", "string", "Soru", { required: true }), option("seçenekler", "string", "Aralarına | koy (en çok 5)", { required: true, hint: "Evet | Hayır" })],
  async i => {
    const options = i.options["seçenekler"].split("|").map(x => x.trim()).filter(Boolean).slice(0, 5);
    if (options.length < 2) return i.reply({ text: "En az iki seçenek yaz: Evet | Hayır", ephemeral: true });
    const key = Math.random().toString(16).slice(2, 10);
    polls.set(key, { question: i.options.soru, options, votes: new Map() });
    await i.reply(view(key));
  },
);

bot.component("oy", async i => {
  const [, key, n] = i.componentId.split(":");
  const p = polls.get(key);
  if (!p) return i.reply({ text: "Bu anket artık yok.", ephemeral: true });
  p.votes.set(i.username, Number(n));
  await i.update(view(key));
  await i.followup({ text: `Oyun kaydedildi: ${p.options[Number(n)]}`, ephemeral: true });
});

bot.start();
```
<!-- /example -->

### 14.3 Radio announcer: background work

When the song on one of the server's radio stations changes, it posts a card to a channel
(`MAGNUP_CHANNEL`, default `#radyo`; it checks every `MAGNUP_POLL` seconds); `/çalan`
("what's playing") shows it only to the person who asked.

<!-- example: sdk/python/examples/radyo_bot.py -->
```python
# radyo_bot.py
"""Radyo duyuru botu: çalan şarkı değişince kanala kart bırakır; /çalan ne çaldığını söyler.

    MAGNUP_URL=https://chat.example.com MAGNUP_TOKEN=... MAGNUP_CHANNEL=#radyo python3 radyo_bot.py
"""

import asyncio
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import magnup  # noqa: E402

bot = magnup.Bot(os.environ["MAGNUP_URL"], os.environ["MAGNUP_TOKEN"])
CHANNEL = os.environ.get("MAGNUP_CHANNEL", "#radyo")
EVERY = float(os.environ.get("MAGNUP_POLL", "30"))
last = {}


async def now_playing():
    """(station, song) pairs for every station the server has."""
    out = []
    for st in (await bot.request("radio.list"))["stations"]:
        try:
            out.append((st, await bot.request("radio.now", {"id": st["id"]})))
        except magnup.MagnupError:
            pass
    return out


def card(st, now):
    title = now.get("title") or "?"
    e = magnup.embed(title=title, description=now.get("artist") or None, color="#FF643D",
                     author="🎵 Şimdi çalıyor", footer=st["name"])
    if (now.get("art") or "").startswith("https://"):
        e["thumbnail"] = now["art"]
    return e


@bot.command("çalan", "Radyoda şu an ne çalıyor?")
async def calan(i):
    found = await now_playing()
    if not found:
        return await i.reply("Bu sunucuda radyo yok.", ephemeral=True)
    await i.reply(embeds=[card(st, now) for st, now in found[:10]], ephemeral=True)


async def watch(_ready):
    while True:
        try:
            for st, now in await now_playing():
                song = (now.get("artist"), now.get("title"))
                if now.get("title") and last.get(st["id"]) != song:
                    last[st["id"]] = song
                    await bot.send(CHANNEL, f"🎵 Şimdi çalıyor: {now['title']}", embeds=[card(st, now)])
        except magnup.MagnupError as e:
            print("radyo:", e, file=sys.stderr)
        await asyncio.sleep(EVERY)


started = False


@bot.on("ready")
def on_ready(d):
    global started
    if not started:
        started = True
        return watch(d)


bot.run()
```
<!-- /example -->

<!-- example: sdk/js/examples/radyo-bot.js -->
```js
// radyo-bot.js
// Radyo duyuru botu: çalan şarkı değişince kanala kart bırakır; /çalan ne çaldığını söyler.
//   MAGNUP_URL=https://chat.example.com MAGNUP_TOKEN=... MAGNUP_CHANNEL=#radyo node radyo-bot.js
import { Bot, embed, MagnupError } from "../magnup.js";

const bot = new Bot(process.env.MAGNUP_URL, process.env.MAGNUP_TOKEN);
const CHANNEL = process.env.MAGNUP_CHANNEL || "#radyo";
const EVERY = Number(process.env.MAGNUP_POLL || 30) * 1000;
const last = new Map();

async function nowPlaying() {
  const out = [];
  for (const st of (await bot.request("radio.list")).stations) {
    try {
      out.push([st, await bot.request("radio.now", { id: st.id })]);
    } catch (e) {
      if (!(e instanceof MagnupError)) throw e;
    }
  }
  return out;
}

function card(st, now) {
  const e = embed({ title: now.title || "?", description: now.artist || undefined, color: "#FF643D", author: "🎵 Şimdi çalıyor", footer: st.name });
  if ((now.art || "").startsWith("https://")) e.thumbnail = now.art;
  return e;
}

bot.command("çalan", "Radyoda şu an ne çalıyor?", async i => {
  const found = await nowPlaying();
  if (!found.length) return i.reply({ text: "Bu sunucuda radyo yok.", ephemeral: true });
  await i.reply({ embeds: found.slice(0, 10).map(([st, now]) => card(st, now)), ephemeral: true });
});

async function watch() {
  try {
    for (const [st, now] of await nowPlaying()) {
      const song = `${now.artist}|${now.title}`;
      if (now.title && last.get(st.id) !== song) {
        last.set(st.id, song);
        await bot.send(CHANNEL, { text: `🎵 Şimdi çalıyor: ${now.title}`, embeds: [card(st, now)] });
      }
    }
  } catch (e) {
    console.error("radyo:", e.message);
  }
  setTimeout(watch, EVERY);
}

bot.start().then(watch);
```
<!-- /example -->

## 15. FAQ

**How do I add my bot to a server?** Bots belong to one server: each server's admin creates
a bot account on their panel and gives you the token. You can run the same code on several
servers, each with its own token.

**Can my bot read messages?** Only those of channels it is a member of and private messages
sent to it. It cannot read end-to-end encrypted private messages.

**Can I port my Discord bot?** Embeds and components understand Discord's shapes; the
command and interaction flow is the same (3 seconds, `defer`, `followup` for 15 minutes,
`ephemeral`). Differences: one WebSocket instead of the Gateway, answers on the same
connection instead of HTTP, and `options` is a name → value map rather than a list.

**My command does not show in the menu.** Is the bot a member of that channel and
connected (`command.register` runs on connect)? Is it off or rank-limited on the panel's
**Komutlar** page? Are `permission`/`channels` right? The bot can look for itself with
`command.list {channel}`.

**Can command names be Turkish?** Yes: `/şarkı`, `/çalan`. Typing `/sarki` finds it too.

**My bot gets `forbidden` although its role is right.** Check the token's scopes (§10.1):
reactions need `reactions`, private messages `dm`, and so on.

**My bot does not receive channel messages.** `messages.read` is off, or reading is limited to
other channels (§10.1).

## 16. Submitting to the community catalog

To let other servers use your bot, submit it to the **community catalog** on magnup.com.
Server owners see it under **Mağaza → Topluluk kataloğu** on their dashboard, read the scopes
it asks for, confirm and press **Ekle** (add): a bot account is created on their server with
the scopes you asked for, your commands are pre-registered in the menu, and the token is shown
to the owner once. They hand it to you (or paste it into your bot's settings page).

```sh
curl -X POST https://chat.magnup.com/api/directory/bots -H 'Content-Type: application/json' -d '{
  "name": "Weather",
  "description": "Tells the weather of a city with /weather.",
  "homepage": "https://example.com/weather",
  "source": "https://github.com/example/weather-bot",
  "author": "Ece Yılmaz",
  "permissions": ["messages.send", "commands"],
  "manifest": {
    "username": "weather-bot",
    "display_name": "Weather",
    "commands": [{"name": "weather", "description": "Weather",
                  "options": [{"name": "city", "type": "string", "required": true}]}],
    "endpoint": "https://example.com/weather/setup",
    "setup": "Paste the token into the settings page.",
    "webhook": false
  }
}'
```

- The answer is `{"slug": "weather", "status": "pending", "edit_key": "…"}`. The entry is
  listed once the directory's admins approve it. To change it, send the same body to
  `POST /api/directory/bots/weather` with the `X-Magnup-Edit-Key` header; it goes back to
  review. At most 5 submissions an hour.
- `permissions`: the scopes of §10.1. Do not ask for more than you need: owners see the list.
  `commands` is added when the manifest has commands.
- `manifest.commands`: the `command.register` shape; the bot still registers them itself when
  it connects (pre-registration only makes them show at once).
- `manifest.webhook: true`: installing also creates a webhook for the first chosen channel and
  shows its URL to the owner.
- `manifest.endpoint` and `setup` are shown to the owner after installing (where to put the
  token).
- All rules and endpoints: [BOT-MAGAZASI.md §2](BOT-MAGAZASI.md) (Turkish),
  [PROTOCOL.md §29.5](../protokol/PROTOCOL.md).
- Catalog bots are marked as **third-party**. Open source code builds trust; the dashboard
  shows the source link on the card.
