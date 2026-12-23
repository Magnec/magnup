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
