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
