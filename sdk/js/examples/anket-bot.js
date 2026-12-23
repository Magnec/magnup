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
