# Lua scripts

Version: magnupd 3.0 · Decision: [0048 §F](kararlar/0048-surum-2-0-kapsami.md), [0050 §G](kararlar/0050-surum-3-0-kapsami.md) · Türkçe: [LUA.md](LUA.md) · Dashboard: **Betikler** (`/dashboard#scripts`)

Lua scripts are small programs that run **inside** the server, in a sandbox. No separate
computer, token or library is needed: write the code in the dashboard, **Save**, switch it
**on**. A script reacts to messages, new members, commands, buttons and timers; it sends
messages, adds reactions, gives the roles you allow and keeps data in a small store.

1. [Who can write scripts](#1-who-can-write-scripts)
2. [Quick start](#2-quick-start)
3. [Events](#3-events)
4. [API](#4-api)
5. [Limits and the sandbox](#5-limits-and-the-sandbox)
6. [Dashboard: editor, test run, log](#6-dashboard-editor-test-run-log)
7. [Examples](#7-examples)
8. [FAQ](#8-faq)

---

## 1. Who can write scripts

- **Only the server owner.** Admins can open the Scripts page but cannot see or change
  scripts; the server checks this on every request (`403`).
- Each script has its own **bot account** (`betik-name`); its messages, reactions and
  commands come from that account and carry the **BOT** label in the apps.
- Creating, changing, enabling, disabling and deleting are written to the **audit log**
  (`script.create`, `script.update`, `script.enable`, `script.disable`, `script.delete`;
  switching off after repeated errors is `script.auto_disable`, by the Server). Roles a
  script gives are logged as `role.give`/`role.take` with the script's name.

## 2. Quick start

Dashboard → **Betikler → Yeni betik**. Example code comes ready:

```lua
-- Answer a message
magnup.on("message", function(m)
  if m.text == "!zar" then
    m:reply("🎲 " .. math.random(1, 6))
  end
end)

-- A command: runs when someone types /merhaba in a channel
magnup.command("merhaba", "Says hello", function(ctx)
  local n = (magnup.store.get("count") or 0) + 1
  magnup.store.set("count", n)
  ctx:reply("Hello @" .. ctx.user .. "! This command ran " .. n .. " times.")
end)
```

**Save**, then switch it on. The command appears in everyone's `/` menu at once; the
**Commands** page limits who may use it and where.

**How it runs:** for every event the script is loaded again into a **fresh Lua state**: the
top-level code runs (registering events, commands and timers), then the event's handler is
called. A global variable therefore does **not** survive between events; use
`magnup.store` for lasting data. Actions such as sending a message are refused at the top
level.

## 3. Events

| Registration | When | Handler gets |
|---|---|---|
| `magnup.on("message", f)` | A person writes in a channel | `m` |
| `magnup.on("message", f, {bots = true})` | A person **or a bot** writes in a channel ([3.1](#31-bots-messages-and-loop-protection)) | `m` |
| `magnup.on("dm", f)` | Someone writes privately **to the script's own bot** ([3.2](#32-private-messages)); with `{bots = true}` bots too | `m` |
| `magnup.on("join", f)` | A new member joins the server | `{name, display}` |
| `magnup.command(…)` | Someone runs one of the script's commands | `ctx` |
| `magnup.on("button", f)` | Someone presses a button or picks from a select menu on one of the script's messages | `ctx` |
| `magnup.every(minutes, f)` | Every N minutes (1–10080) | — |

**Message `m`:** `m.id`, `m.channel` (`"#genel"`; in a private message the writer,
`"@ali"`), `m.author` (user name), `m.text`, `m.ts` (ms), `m.thread` (the root's id in a
thread), `m.bot` (written by a bot) and methods `m:reply(message)` (same channel or same
private conversation, as a reply), `m:react("👍")`.

**Command `ctx`:** `ctx.name`, `ctx.options` (`{option = value}`), `ctx.user`,
`ctx.channel`, `ctx:reply(message)` (in the channel), `ctx:reply_private(message)` (only the
caller sees it). The first answer is the interaction's reply, later ones are follow-ups. A
handler that never answers leaves the caller a private “✓” (no “did not respond”).

**Button `ctx`:** `ctx.id` (the component's `id`), `ctx.values` (select menus), `ctx.user`,
`ctx.channel`, `ctx.message_id`, and `ctx:reply(…)`, `ctx:reply_private(…)`,
`ctx:update(…)` (changes the message the button is on).

### 3.1 Bots' messages and loop protection

A script that wants the messages of bots in a channel (Bot API bots, store bots, other
scripts) says so:

```lua
magnup.on("message", function(m)
  if m.bot and m.author == "haber" then m:react("📰") end
end, {bots = true})
```

A handler without `{bots = true}` gets no bot messages (as in 2.0). One script may have both
kinds of handler. To keep bots from answering each other for ever:

- A script **never** sees its own bot's messages.
- **Chain limit:** a script's answer to a person is link 1; a script's answer to that is
  link 2; an answer to link 2 (link 3) **reaches no script**. A message from an outside bot
  counts as the next link after a script that wrote in the same conversation within the
  last 10 seconds, so ping-pong between an outside bot and a script stops too.
- A script sees at most **20** bot messages a minute per conversation; more are skipped.
- The per-script limits of 120 runs and 30 messages a minute ([5](#5-limits-and-the-sandbox))
  apply as well.

### 3.2 Private messages

```lua
magnup.on("dm", function(m)
  if m.text == "help" then m:reply("My commands: /dice, /kur") end
end)
```

- Only private messages **to the script's own bot** arrive. Private messages between two
  people **never** reach any script.
- **End-to-end encrypted** private messages cannot be read by the server; they never reach a
  script.
- `m:reply(…)` writes in the same private conversation; `magnup.send("@person", …)` also
  writes privately (since 2.0).
- Bots' private messages arrive only with `magnup.on("dm", f, {bots = true})`; the chain
  limit applies here too.

### 3.3 Defining commands

Three ways:

```lua
magnup.command("name", "Description", function(ctx) … end)
magnup.command("name", "Description", {{name = "who", type = "user", required = true}}, function(ctx) … end)
magnup.command{name = "name", description = "Description", options = {…}, permission = "moderator", run = function(ctx) … end}
```

Options are those of the Bot API ([BOT-API.en.md §7.2](BOT-API.en.md)): `string`,
`integer`, `number`, `boolean`, `user`, `channel`, `role`, plus `duration` for scripts
(`10dk`, `2sa`, `1g`; the value is milliseconds). At most 25 commands and 10 timers per
script.

## 4. API

A **message** is a string or a table in the Bot API's shape:
`{text = "…", embeds = {{title = "…", description = "…", color = "#FF643D"}}, components = {…}}`.

| Function | Does | Per run at most |
|---|---|---|
| `magnup.send(target, message)` | Writes to `#channel` or `@user`; returns `{id, channel}`. The bot joins the channel first if needed. | 10 (with replies) |
| `magnup.react(message_id, emoji)` | Adds a reaction | 20 |
| `magnup.role_add(user, role)` / `magnup.role_remove(user, role)` | Gives/takes a role (name or id); only roles on the dashboard's **Roles it may give** list | 5 |
| `magnup.user(name)` | `{name, display, bot, owner, roles, joined, online}` or `nil` | store limit |
| `magnup.store.get(key)` | The stored value or `nil` | 200 (store operations) |
| `magnup.store.set(key, value)` | Stores a string, number, boolean or table (`nil` deletes) | 〃 |
| `magnup.store.delete(key)`, `magnup.store.keys([prefix])` | Deletes; lists keys | 〃 |
| `magnup.http_get(url)` | `{status, body}`; only **Allowed sites** | 3 |
| `magnup.json.encode(t)`, `magnup.json.decode(text)` | JSON | — |
| `magnup.time()` | Now (ms) | — |
| `magnup.log(…)`, `print(…)`, `magnup.warn(…)` | Writes to the log | 50 lines |
| `os.time()`, `os.clock()` | Seconds; seconds since the run started | — |

On failure a function raises a Lua error (catchable with `pcall`) with a Turkish message:
“izin yok” (no permission), “dakikada en çok 30 kez (send)” (30 a minute) …

**Role limits:** roles with management permissions (admin, manage messages, kick, ban, mute,
manage roles/channels/server…), `@herkes` and the owner's roles cannot be changed by a
script; only roles you can give yourself can be put on the list.

**HTTP:** `GET` only, only the listed domains and their subdomains, 10 seconds, at most
256 KiB, at most 3 redirects (each redirect must also be to a listed domain). Local network addresses (127.0.0.1, 10.x, 192.168.x,
169.254.x, ::1 …) are always refused. Time spent waiting does not count against the run's
time limit.

**Store:** at most 1000 keys per script, 16 KiB per value (as JSON). Deleting a script
deletes its store.

## 5. Limits and the sandbox

| Limit | Value |
|---|---|
| Code | 64 KiB; at most 20 scripts |
| Memory | 8 MiB per run |
| Time | 1 second per run (HTTP waits excluded) |
| Instructions | 2 million Lua instructions per run |
| Runs | 120 a minute per script (more are skipped and logged once) |
| Bot messages | 20 a minute per script and conversation; at most 2 links in a chain ([3.1](#31-bots-messages-and-loop-protection)) |
| Messages | 30 a minute per script; reactions 60; roles 20; HTTP 30 |
| Errors | 10 failed runs in a row switch the script off |

**The sandbox:**
- Lua 5.4 with only `string`, `table`, `math`, `utf8` and the safe base functions.
  **Missing:** `io`, `os` (only `os.time`, `os.clock`), `package`, `require`, `debug`,
  `coroutine`, `load`, `loadstring`, `dofile`, `loadfile`, `string.dump`;
  `collectgarbage` only with `"count"`. Code is loaded as text only (no bytecode).
- A run over a limit is stopped; `pcall`/`xpcall` cannot catch that.
- Lua patterns (`find`, `match`, `gmatch`, `gsub`) take at most 10 000 bytes of text;
  patterns whose backtracking could run away (e.g. `.-.-.-` on a long text) are refused.
- Metatables with `__gc` (finalisers) are refused.
- A script error never stops the server; every run is also guarded on the Rust side. The
  error goes to the log and the caller sees “⚠️ Betik bir hata verdi.”
- The script's bot account is an account like any other: channel and role permissions
  apply to it.

## 6. Dashboard: editor, test run, log

- **Editor:** line numbers, Tab inserts two spaces, **Ctrl+S** saves. Saving loads the
  script; when it does not load the error (with its line) is shown and an enabled script
  is switched off.
- Under the editor: what the script **registers** (events, commands, timers).
- **Permissions:** roles it may give and allowed sites.
- **Test run:** pick an event type (message, private message, command, new member, button, timer) and a sample
  value, then **Run**. The code in the editor (saved or not) runs with a made-up event;
  nothing is sent, no role or stored value changes; what the script would do and how long
  it took are listed. Store reads see real values; HTTP requests are real.
- **Log:** the last 300 lines (info, warning, error, with the event). **Clear** deletes them.

## 7. Examples

**Message counter and a badge role** (Roles it may give: “Sohbetçi”):

```lua
magnup.on("message", function(m)
  local k = "count:" .. m.author
  local n = (magnup.store.get(k) or 0) + 1
  magnup.store.set(k, n)
  if n == 100 then
    magnup.role_add(m.author, "Sohbetçi")
    m:reply("🏅 @" .. m.author .. " wrote their 100th message!")
  end
end)
```

**Vote buttons:**

```lua
magnup.command("vote", "Yes/no vote", {{name = "question", type = "string", required = true}}, function(ctx)
  ctx:reply({text = ctx.options["question"], components = {{type = "row", items = {
    {type = "button", id = "yes", label = "Yes", style = "success"},
    {type = "button", id = "no", label = "No", style = "danger"}}}}})
end)

magnup.on("button", function(ctx)
  magnup.store.set("vote:" .. ctx.message_id .. ":" .. ctx.user, ctx.id)
  ctx:reply_private("Vote saved: " .. ctx.id)
end)
```

**Welcome and an hourly reminder:**

```lua
magnup.on("join", function(u)
  magnup.send("#genel", "👋 Welcome @" .. u.name .. "! Have a look at #kurallar.")
end)

magnup.every(60, function()
  magnup.send("#oyun-gecesi", "⏰ An hour has passed, drink some water 💧")
end)
```

**Data from a web service** (Allowed sites: `api.example.com`):

```lua
magnup.command("rate", "Exchange rate", function(ctx)
  local r = magnup.http_get("https://api.example.com/rate?cur=USD")
  if r.status ~= 200 then return ctx:reply_private("Not available now.") end
  local d = magnup.json.decode(r.body)
  ctx:reply("💵 1 USD = " .. d.try .. " TRY")
end)
```

## 8. FAQ

- **Why is my global variable reset?** Every event runs in a fresh state; use `magnup.store`.
- **Does a script see bots' messages?** With `magnup.on("message", f, {bots = true})`, yes:
  not its own bot's, and with a chain limit ([3.1](#31-bots-messages-and-loop-protection)).
- **Private messages?** Only those to its own bot (`magnup.on("dm", f)`); never those between
  people, never encrypted ones ([3.2](#32-private-messages)).
- **Script or bot?** For long-running work, large data, files or network access to any site,
  write a bot: [BOT-API.en.md](BOT-API.en.md). For common needs look at the
  [store](BOT-MAGAZASI.md) first.

Code: `crates/magnupd/src/scripts.rs` (sandbox, unit tests), `api_scripts.rs` (server side),
`admin_store.rs` (dashboard endpoints). Endpoints: [PROTOCOL.md §29](../protokol/PROTOCOL.md).
