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
