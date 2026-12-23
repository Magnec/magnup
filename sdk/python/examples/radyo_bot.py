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
