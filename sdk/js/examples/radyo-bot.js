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
