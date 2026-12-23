"""Magnup bot library for Python (magnup/1, docs: https://magnup.com/bots).

One file, one dependency: ``pip install websockets``. Python 3.8+.

SPDX-License-Identifier: MIT (see LICENSE next to this file). Your bot can use any license.

    import magnup

    bot = magnup.Bot("https://chat.example.com", "BOT_TOKEN")

    @bot.command("selam", "Selam ver", options=[magnup.option("kişi", "user", "Kime", required=True)])
    async def selam(i):
        await i.reply(f"Selam @{i.options['kişi']}! 👋")

    bot.run()

The server is the reference: protokol/PROTOCOL.md and docs/BOT-API.md in the Magnup
repository. This file is served by every Magnup server at /sdk/magnup.py.
"""

import asyncio
import inspect
import itertools
import json
import logging
import random

import websockets

__version__ = "1.6.0"
__all__ = [
    "Bot", "Interaction", "MagnupError", "option", "choice", "button", "link_button",
    "select", "select_option", "row", "embed",
]

log = logging.getLogger("magnup")

PROTOCOL = "magnup/1"


class MagnupError(Exception):
    """A request the server refused. ``code`` is one of the error codes in BOT-API.md."""

    def __init__(self, code, msg):
        super().__init__(f"{code}: {msg}")
        self.code = code
        self.msg = msg


# ---------------------------------------------------------------- builders

def option(name, type="string", description="", required=False, choices=None, min=None, max=None, hint=None):
    """A command option. ``type``: string, integer, number, boolean, user, channel, role."""
    o = {"name": name, "type": type, "description": description, "required": required}
    if choices:
        o["choices"] = [c if isinstance(c, dict) else choice(c, c) for c in choices]
    if min is not None:
        o["min"] = min
    if max is not None:
        o["max"] = max
    if hint:
        o["hint"] = hint
    return o


def choice(name, value):
    return {"name": name, "value": value}


def button(id, label=None, style="primary", emoji=None, disabled=False):
    """A button that sends a click to the bot. ``style``: primary, secondary, success, danger."""
    b = {"type": "button", "id": id, "style": style}
    if label:
        b["label"] = label
    if emoji:
        b["emoji"] = emoji
    if disabled:
        b["disabled"] = True
    return b


def link_button(label, url, emoji=None):
    """A button that opens an address; the bot hears nothing."""
    b = {"type": "button", "style": "link", "label": label, "url": url}
    if emoji:
        b["emoji"] = emoji
    return b


def select_option(label, value, description=None, emoji=None, default=False):
    o = {"label": label, "value": value}
    if description:
        o["description"] = description
    if emoji:
        o["emoji"] = emoji
    if default:
        o["default"] = True
    return o


def select(id, options, placeholder=None, min=1, max=1, disabled=False):
    s = {"type": "select", "id": id, "options": [o if isinstance(o, dict) else select_option(o, o) for o in options], "min": min, "max": max}
    if placeholder:
        s["placeholder"] = placeholder
    if disabled:
        s["disabled"] = True
    return s


def row(*items):
    """One row: up to 5 buttons, or one select menu."""
    return {"type": "row", "items": list(items)}


def embed(title=None, description=None, color=None, url=None, fields=None, image=None, thumbnail=None,
          footer=None, author=None, ts=None):
    """A card. ``fields``: list of (name, value) or (name, value, inline); ``color``: "#RRGGBB"."""
    e = {}
    for k, v in (("title", title), ("description", description), ("color", color), ("url", url),
                 ("image", image), ("thumbnail", thumbnail), ("ts", ts)):
        if v is not None:
            e[k] = v
    if fields:
        e["fields"] = [f if isinstance(f, dict) else {"name": f[0], "value": f[1], "inline": bool(f[2]) if len(f) > 2 else False} for f in fields]
    if footer:
        e["footer"] = footer if isinstance(footer, dict) else {"text": footer}
    if author:
        e["author"] = author if isinstance(author, dict) else {"name": author}
    return e


def _rich(text=None, embeds=None, components=None, **extra):
    p = dict(extra)
    if text is not None:
        p["text"] = text
    if embeds is not None:
        p["embeds"] = embeds
    if components is not None:
        p["components"] = components
    return p


# ---------------------------------------------------------------- interactions

class Interaction:
    """A slash command or a click, sent to the bot. Answer within 3 seconds with
    :meth:`reply`, :meth:`defer` or (clicks) :meth:`update`; follow up for 15 minutes."""

    def __init__(self, bot, d):
        self.bot = bot
        self.raw = d
        self.id = d["id"]
        self.type = d.get("type")  # "command" or "component"
        self.name = d.get("name")
        self.options = d.get("options") or {}
        self.user = d.get("user") or {}
        self.channel = d.get("channel")
        self.component_id = d.get("component_id")
        self.values = d.get("values") or []
        self.message = d.get("message")
        self.message_id = d.get("message_id")
        self.answered = False

    @property
    def username(self):
        return self.user.get("username", "")

    async def reply(self, text=None, embeds=None, components=None, ephemeral=False):
        """A message in the channel (or, with ``ephemeral=True``, one only the user sees)."""
        self.answered = True
        return await self.bot.request("interaction.reply", _rich(text, embeds, components, id=self.id, ephemeral=ephemeral))

    async def defer(self, ephemeral=False):
        """"Bot düşünüyor…" — answer later with :meth:`followup` (15 minutes)."""
        self.answered = True
        return await self.bot.request("interaction.defer", {"id": self.id, "ephemeral": ephemeral})

    async def followup(self, text=None, embeds=None, components=None, ephemeral=None):
        p = _rich(text, embeds, components, id=self.id)
        if ephemeral is not None:
            p["ephemeral"] = ephemeral
        return await self.bot.request("interaction.followup", p)

    async def update(self, text=None, embeds=None, components=None):
        """Changes the message whose button was pressed (omitted parts stay)."""
        self.answered = True
        return await self.bot.request("interaction.update", _rich(text, embeds, components, id=self.id))


# ---------------------------------------------------------------- the bot

class Bot:
    """A Magnup bot. ``url``: the server's address (``https://…``, ``wss://…/ws``)."""

    def __init__(self, url, token, client="magnup.py"):
        url = url.rstrip("/")
        if url.startswith("http"):
            url = "ws" + url[4:]
        if not url.endswith("/ws"):
            url += "/ws"
        self.url = url
        self.token = token
        self.client = f"{client} {__version__}"
        self.me = None
        self.ready = None
        self._ws = None
        self._ids = itertools.count(1)
        self._waiting = {}
        self._events = {}
        self._commands = {}
        self._components = []
        self._tasks = set()
        self._stop = False

    # -- registration (decorators)

    def command(self, name, description, options=None, permission=None, channels=None):
        """Registers a slash command; the decorated coroutine gets an :class:`Interaction`."""
        def deco(fn):
            spec = {"name": name, "description": description, "options": options or []}
            if permission:
                spec["permission"] = permission
            if channels:
                spec["channels"] = channels
            self._commands[name] = (spec, fn)
            return fn
        return deco

    def component(self, id_or_prefix):
        """Handles clicks on components whose id is ``id_or_prefix`` or starts with it plus ":"."""
        def deco(fn):
            self._components.append((id_or_prefix, fn))
            return fn
        return deco

    def on(self, event):
        """Handles a server event (``message.new``, ``member.joined``, ``ready`` …)."""
        def deco(fn):
            self._events.setdefault(event, []).append(fn)
            return fn
        return deco

    # -- requests

    async def request(self, m, p=None):
        if self._ws is None:
            raise MagnupError("offline", "not connected")
        rid = next(self._ids)
        fut = asyncio.get_running_loop().create_future()
        self._waiting[rid] = fut
        await self._ws.send(json.dumps({"id": rid, "m": m, "p": p or {}}))
        return await asyncio.wait_for(fut, 30)

    async def send(self, target, text=None, embeds=None, components=None, reply_to=None):
        """Sends a message to ``#channel`` or ``@user``; returns the stored message."""
        p = _rich(text, embeds, components, target=target)
        if reply_to:
            p["reply_to"] = reply_to
        return (await self.request("msg.send", p))["message"]

    async def edit(self, id, text=None, embeds=None, components=None):
        return await self.request("msg.edit", _rich(text, embeds, components, id=id))

    async def react(self, id, emoji):
        return await self.request("msg.react", {"id": id, "emoji": emoji})

    async def register_commands(self):
        specs = [spec for spec, _ in self._commands.values()]
        return await self.request("command.register", {"commands": specs})

    # -- running

    def run(self):
        """Connects and runs until stopped (reconnects when the connection drops)."""
        try:
            asyncio.run(self.start())
        except KeyboardInterrupt:
            pass

    def stop(self):
        self._stop = True
        if self._ws is not None:
            asyncio.ensure_future(self._ws.close())

    async def start(self):
        delay = 1
        while not self._stop:
            try:
                await self._session()
                delay = 1
            except MagnupError as e:
                if e.code in ("unauthorized", "suspended", "forbidden"):
                    raise
                log.warning("magnup: %s", e)
            except (OSError, websockets.exceptions.WebSocketException, asyncio.TimeoutError) as e:
                log.warning("magnup: connection lost (%s)", e)
            if self._stop:
                break
            await asyncio.sleep(delay + random.random())
            delay = min(delay * 2, 60)

    async def _session(self):
        async with websockets.connect(self.url, max_size=2 ** 20, open_timeout=20) as ws:
            self._ws = ws
            reader = asyncio.ensure_future(self._read(ws))
            pinger = asyncio.ensure_future(self._ping())
            try:
                await self.request("hello", {"protocol": PROTOCOL, "client": self.client})
                await self.request("auth.resume", {"token": self.token})
                if self._commands:
                    await self.register_commands()
                await reader
            finally:
                pinger.cancel()
                reader.cancel()
                self._ws = None
                for fut in self._waiting.values():
                    if not fut.done():
                        fut.set_exception(MagnupError("offline", "connection closed"))
                self._waiting.clear()

    async def _ping(self):
        while True:
            await asyncio.sleep(25)
            try:
                await self.request("ping")
            except Exception:  # noqa: BLE001 - a missed ping is not fatal
                pass

    async def _read(self, ws):
        async for frame in ws:
            try:
                f = json.loads(frame)
            except ValueError:
                continue
            if "re" in f:
                fut = self._waiting.pop(f["re"], None)
                if fut and not fut.done():
                    if f.get("ok"):
                        fut.set_result(f.get("r") or {})
                    else:
                        err = f.get("err") or {}
                        fut.set_exception(MagnupError(err.get("code", "error"), err.get("msg", "")))
            elif "ev" in f:
                self._event(f["ev"], f.get("d") or {})

    def _spawn(self, coro):
        t = asyncio.ensure_future(coro)
        self._tasks.add(t)
        t.add_done_callback(self._done)

    def _done(self, t):
        self._tasks.discard(t)
        if not t.cancelled() and t.exception() is not None:
            log.error("magnup: handler failed", exc_info=t.exception())

    def _event(self, name, d):
        if name == "ready":
            self.ready = d
            self.me = d.get("user")
        if name == "interaction.create":
            self._spawn(self._interaction(Interaction(self, d)))
        for fn in self._events.get(name, []) + self._events.get("*", []):
            r = fn(d) if fn.__code__.co_argcount < 2 else fn(name, d)
            if inspect.isawaitable(r):
                self._spawn(r)

    async def _interaction(self, i):
        fn = None
        if i.type == "command" and i.name in self._commands:
            fn = self._commands[i.name][1]
        elif i.type == "component":
            for key, f in self._components:
                if i.component_id == key or (i.component_id or "").startswith(key + ":"):
                    fn = f
                    break
        if fn is None:
            return
        await fn(i)
