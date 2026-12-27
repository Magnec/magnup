# Magnup Bot API'si

Sürüm: magnupd 2.0 · Karar: [0047](kararlar/0047-tur-15-komutlar-botlar-sifreleme.md), [0048 §F](kararlar/0048-surum-2-0-kapsami.md) · English: [BOT-API.en.md](BOT-API.en.md)

Magnup sunucularında botlar kişiler gibi bağlanır, mesaj yazar, olayları dinler; bunun
üstüne Discord'daki gibi **eğik çizgi komutları** (`/selam`), **kartlar** (zengin mesajlar),
**düğmeler** ve **seçim menüleri** kullanabilir. Webhook'lar ise tek bir adrese istek
atarak kanala mesaj bırakır (GitHub, AzuraCast, izleme araçları). Bu belge bir bot ya da
webhook yazmak için gereken her şeyi anlatır. Buradaki örnek botlar her sürümde gerçek bir
sunucuya karşı otomatik olarak çalıştırılır: belgede gördüğün kod çalışır.

> **Kod yazmadan da olur (2.0).** Sık istenen işler için panelin **Mağaza** sayfasında hazır
> botlar var (seviye, haber beslemesi, duyuru zamanlayıcı, çekiliş, uyarı, istatistik;
> [BOT-MAGAZASI.md](BOT-MAGAZASI.md)). Küçük işler için sunucu sahibi panelde **Lua betiği**
> yazabilir ([LUA.md](LUA.md)). Bu belge ayrı çalışan bir bot yazmak içindir.

1. [Hızlı başlangıç](#1-hızlı-başlangıç)
2. [Bağlanma ve giriş](#2-bağlanma-ve-giriş)
3. [Olaylar](#3-olaylar)
4. [Mesaj göndermek](#4-mesaj-göndermek)
5. [Kartlar](#5-kartlar)
6. [Düğmeler ve seçim menüleri](#6-düğmeler-ve-seçim-menüleri)
7. [Komutlar](#7-komutlar)
8. [Etkileşimler](#8-etkileşimler)
9. [Webhook'lar](#9-webhooklar)
10. [İzinler](#10-izinler)
11. [Hız sınırları](#11-hız-sınırları)
12. [Hata kodları](#12-hata-kodları)
13. [Kütüphaneler](#13-kütüphaneler)
14. [Örnek botlar](#14-örnek-botlar)
15. [Sık sorulanlar](#15-sık-sorulanlar)
16. [Topluluk kataloğuna göndermek](#16-topluluk-kataloğuna-göndermek)

---

## 1. Hızlı başlangıç

1. **Botu oluştur.** Sunucunun yöneticisi tarayıcıda yönetim panelini açar
   (`https://SUNUCU/dashboard`), **Botlar ve webhook'lar → Bot oluştur** der; kullanıcı adı
   (ör. `selam-botu`), görünen ad ve botun gireceği kanalları yazar; **Yetkiler**
   bölümünde botun anahtarıyla neler yapabileceğini seçer ([§10.1](#101-yetkiler-20)).
2. **Anahtarı al.** Panel botun **anahtarını** (token) bir kez gösterir. Bu bir paroladır:
   koda değil ortam değişkenine koy. Kaybolursa panelden yenisi alınır, eskisi hemen
   geçersiz olur.
3. **Kütüphaneyi indir.** Her Magnup sunucusu iki küçük kütüphaneyi sunar:
   `https://SUNUCU/sdk/magnup.py` (Python 3.8+, yalnızca `pip install websockets`) ve
   `https://SUNUCU/sdk/magnup.js` (Node 18+ ve tarayıcı). Aynı dosyalar
   `https://magnup.com/sdk/` adresinde de durur.
4. **Yaz ve çalıştır.**

```python
# selam.py  —  pip install websockets ; curl -O https://SUNUCU/sdk/magnup.py
import os
import magnup

bot = magnup.Bot(os.environ["MAGNUP_URL"], os.environ["MAGNUP_TOKEN"])

@bot.command("selam", "Selam ver", options=[magnup.option("kişi", "user", "Kime")])
async def selam(i):
    await i.reply(f"Selam @{i.options.get('kişi') or i.username}! 👋")

bot.run()
```

```sh
MAGNUP_URL=https://chat.example.com MAGNUP_TOKEN=... python3 selam.py
```

Uygulamada kanala `/` yazınca `/selam` menüde görünür. JavaScript ile aynısı:

```js
// selam.mjs  —  curl -o magnup.mjs https://SUNUCU/sdk/magnup.js
import { Bot, option } from "./magnup.mjs";

const bot = new Bot(process.env.MAGNUP_URL, process.env.MAGNUP_TOKEN);
bot.command("selam", "Selam ver", [option("kişi", "user", "Kime")], i =>
  i.reply(`Selam @${i.options["kişi"] || i.username}! 👋`));
bot.start();
```

Kütüphane kullanmak zorunlu değildir: protokol düz JSON'dur, her dilden konuşulur
(bkz. [§2](#2-bağlanma-ve-giriş)). Tam protokol belgesi: [PROTOCOL.md](../protokol/PROTOCOL.md).

## 2. Bağlanma ve giriş

Bot `wss://SUNUCU/ws` adresine bir WebSocket açar. Çerçeveler UTF-8 JSON metindir (en çok
64 KiB). Üç tür çerçeve vardır:

```json
→ {"id": 1, "m": "hello", "p": {"protocol": "magnup/1", "client": "benim-botum 1.0"}}
← {"re": 1, "ok": true, "r": {"server": {"name": "…", "version": "1.6.0", …}}}
→ {"id": 2, "m": "auth.resume", "p": {"token": "BOTUN_ANAHTARI"}}
← {"re": 2, "ok": true, "r": {"user": {"username": "selam-botu", "bot": true, …}}}
← {"ev": "ready", "d": {"user": …, "channels": […], "users": […], …}}
```

- **İstek** (`id`, `m`, `p`): `id` senin seçtiğin pozitif bir sayıdır, bağlantı boyunca tekil.
- **Yanıt** (`re`, `ok`, `r` ya da `err: {code, msg}`): her isteğe tam bir yanıt.
- **Olay** (`ev`, `d`): sunucu her an gönderebilir.

`ready` olayı botun kanallarını, üyelerini, rollerini ve izinlerini taşır. Sonra bot, üye
olduğu kanalların ve özel mesajlarının bütün olaylarını alır.

- Bağlantıyı canlı tutmak için 20–30 saniyede bir `{"id": N, "m": "ping"}` gönder
  (yanıtı `{}`). Sunucu da WebSocket ping'i yollar.
- Bağlantı koparsa yeniden bağlan (1, 2, 4 … en çok 60 saniye bekleyerek). Kütüphaneler
  bunu kendisi yapar.
- Botlar parolayla giriş yapamaz; yalnızca anahtarla (`auth.resume`). Panelde yeni anahtar
  alınınca botun açık bağlantıları kapanır.
- Bir hesabın aynı anda en çok 10 bağlantısı olabilir.

## 3. Olaylar

En sık kullanılanlar (tam liste: [PROTOCOL.md](../protokol/PROTOCOL.md)):

| Olay | Ne zaman | `d` |
|---|---|---|
| `ready` | girişten hemen sonra | `{user, channels, users, roles, …}` |
| `message.new` | kanala ya da bota özel mesaj geldi | `{message: Message}` |
| `message.edited` | bir mesaj değişti | `{id, target, text, edited, extra?}` |
| `message.deleted` | bir mesaj silindi | `{id, target}` |
| `reaction.updated` | tepki eklendi/kalktı | `{id, target, reactions}` |
| `member.joined` / `member.left` | kanala biri girdi/çıktı | `{channel, member/user, …}` |
| `interaction.create` | biri botun komutunu çalıştırdı ya da düğmesine bastı | [§8](#8-etkileşimler) |
| `commands.changed` | bir botun komutları ya da paneldeki komut ayarları değişti | `{}` |
| `channel.joined` | bot bir kanala eklendi | `{state}` |

`Message`: `{id, target, from, text, ts, edited, reply_to, attachments, reactions, extra?}`.
`target` kanal adıdır (`#genel`) ya da özel mesajda karşı tarafın adı (`@deniz`); botun
kendi gönderdiği mesajlar da `message.new` olarak (diğer bağlantılarına) gelir, `from`
alanına bakarak kendini yok say.

## 4. Mesaj göndermek

| Yöntem | Parametreler | Yanıt |
|---|---|---|
| `msg.send` | `target` (`#kanal` ya da `@kişi`), `text`, `reply_to?`, `thread?`, `embeds?`, `components?` | `{message}` |
| `msg.edit` | `id`, `text?`, `embeds?`, `components?` | `{}` — yalnızca kendi mesajı |
| `msg.delete` | `id` | `{}` |
| `msg.react` / `msg.unreact` | `id`, `emoji` | `{}` |
| `typing` | `target`, `state: "active"\|"done"` | yanıt yok |

- Metin en çok 4000 karakter. Biçim IRC kodlarıyla yazılır: kalın `\x02`, italik `\x1D`,
  altı çizili `\x1F`, üstü çizili `\x1E`, eş aralıklı `\x11`. Kartlardaki metinler ise
  markdown'dır ([§5](#5-kartlar)).
- `@kişi` yazınca o kişiye bildirim gider. `@herkes` için botun `MENTION_ALL` izni olmalı.
- `msg.edit` ile `embeds` ya da `components` verilirse yalnızca verilenler değişir; boş
  liste (`[]`) onları kaldırır.
- Kartı olan ama metni olmayan mesajda sunucu ilk kartın başlığını metin yapar (bildirim,
  arama ve IRC için); uygulamalar bu metni kartın altında tekrar göstermez.

## 5. Kartlar

Kartları (Discord'daki *embed*) yalnızca **botlar ve webhook'lar** gönderebilir. Bir mesajda
en çok 10 kart olur.

```json
{"target": "#duyurular", "text": "Yeni sürüm çıktı", "embeds": [{
  "title": "Magnup 1.6.0", "url": "https://magnup.com",
  "description": "**Komutlar** ve *botlar* geldi. [Notlar](https://magnup.com/notlar)",
  "color": "#FF643D",
  "author": {"name": "Magnup", "url": "https://magnup.com", "icon": "https://magnup.com/maskot.png"},
  "fields": [{"name": "Sunucu", "value": "1.6.0", "inline": true}, {"name": "Uygulama", "value": "1.6.0", "inline": true}],
  "thumbnail": "https://magnup.com/img/logo.png",
  "image": "https://magnup.com/img/ekran.png",
  "footer": {"text": "magnup.com", "icon": "https://magnup.com/maskot.png"},
  "ts": 1797791338000
}]}
```

| Alan | Sınır | Not |
|---|---|---|
| `title` | 256 | `url` verilirse başlık bağlantı olur |
| `description` | 4096 | markdown: `**kalın**`, `*italik*`, `` `kod` ``, `~~çizili~~`, `[ad](https://…)` |
| `fields` | 25 alan; ad 256, değer 1024 | `inline: true` olanlar yan yana dizilir |
| `author.name` | 256 | |
| `footer.text` | 2048 | |
| hepsi birlikte | 6000 karakter | |
| `color` | `#RRGGBB` | Discord'un sayı biçimi de (`16737341`) kabul edilir |
| `image`, `thumbnail`, `icon` | yalnızca `https://` | bağlantılarda (`url`) `http://` da olur |
| `ts` | ms (1970'ten beri) | ISO metni (`"2026-12-20T18:30:00Z"`) de olur; uygulama yerel saatle gösterir |

Discord'un biçimi de anlaşılır (`timestamp`, `icon_url`, `image: {"url": …}`), Discord için
yazılmış kod çoğunlukla olduğu gibi çalışır. Göstereceği bir şey olmayan kart (yalnızca
renk) atılır. Hatalı kart `bad_request` alır; `msg` neyin yanlış olduğunu İngilizce söyler
(ör. `embed title is too long (300 characters, at most 256)`).

## 6. Düğmeler ve seçim menüleri

Bileşenler (`components`) mesajın altında satırlar hâlinde durur. Yalnızca **botlar**
gönderebilir (webhook'lar yalnızca bağlantı düğmesi).

```json
"components": [
  {"type": "row", "items": [
    {"type": "button", "id": "evet", "label": "Evet", "style": "success", "emoji": "👍"},
    {"type": "button", "id": "hayir", "label": "Hayır", "style": "danger"},
    {"type": "button", "label": "Belge", "style": "link", "url": "https://magnup.com/bots"}
  ]},
  {"type": "row", "items": [
    {"type": "select", "id": "renk", "placeholder": "Bir renk seç…", "min": 1, "max": 1, "options": [
      {"label": "Kırmızı", "value": "r", "emoji": "🔴", "description": "Sıcak"},
      {"label": "Mavi", "value": "b", "emoji": "🔵"}
    ]}
  ]}
]
```

- En çok **5 satır**; bir satırda en çok **5 düğme** ya da **1 seçim menüsü**.
- Düğme: `id` (1–100 karakter, mesajda tekil) bota geri gelir; `label` (≤ 80) ya da `emoji`
  gerekli; `style`: `primary` (turuncu), `secondary` (gri), `success` (yeşil), `danger`
  (kırmızı), `link` (bir adres açar; `id` yerine `url`, bota bir şey gitmez); `disabled: true`
  soluk gösterir.
- Seçim menüsü: `id`, 1–25 seçenek (`label` ≤ 100, `value` ≤ 100 tekil, `description?`,
  `emoji?`, `default?`), `min`/`max` (kaç seçenek seçilebilir; varsayılan 1/1), `placeholder?`.
- Discord'un sayılı biçimi (`type: 1/2/3`, `style: 1…5`, `custom_id`, `components`) de olur.
- Biri düğmeye basınca ya da seçim yapınca bota `interaction.create` gelir ([§8](#8-etkileşimler)).
  Bot düğmeyi kapatmak, sonucu göstermek için mesajı `interaction.update` ile değiştirir.

## 7. Komutlar

### 7.1 Yerleşik komutlar

Sunucu bunları kendisi çalıştırır; her uygulamada ve her dilde aynıdır (karar 0053; 3.x'teki
`/zar`, `/yasakla` gibi Türkçe adlar 4.0'da kaldırıldı). Açıklamalar ve cevaplar kişinin
dilinde gelir.

| Komut | Ne yapar | Kim görür |
|---|---|---|
| `/dice [sides]` | zar atar (2–1000 yüz, varsayılan 6) | herkes |
| `/coinflip` | yazı tura | herkes |
| `/poll question options` | anket açar: `/poll Ne yiyelim? \| Pizza \| Döner` | anket izni olan |
| `/game game [user]` | oyun masası açar (tavla, satranç, okey, xox, tkm, zar, bilgi yarışması) | oyun izni olan |
| `/radio` | radyo istasyonları (yalnızca sana) | herkes |
| `/events` | yaklaşan etkinlikler (yalnızca sana) | herkes |
| `/remind in text` | `/remind 2h toplantı` — süre: `30s`, `10m`, `2h`, `1d`, `1w` (eski `30sn`, `10dk`, `2sa`, `1g`, `1hf` de geçer) | herkes |
| `/status [text]` | durum mesajını değiştirir | herkes |
| `/me action`, `/shrug [text]`, `/tableflip` | eylem ve ifadeler | herkes |
| `/rules`, `/snippet [name]`, `/help [command]` | kurallar, mesaj kalıpları ve komut listesi (yalnızca sana) | herkes |
| `/kick user [reason]` | kanaldan atar | atma izni olan |
| `/ban user [duration] [reason]` | kanaldan yasaklar; süre verilirse süre bitince kalkar | yasaklama izni olan |
| `/mute user duration` | kanalda susturur | susturma izni olan |
| `/slowmode seconds` | yavaş mod (0 kapatır) | kanalı yöneten |
| `/clear count` | son 1–100 mesajı siler | mesajları yöneten |
| `/topic text` | kanal konusunu değiştirir | kanalı yöneten |
| `/announce text` | herkese özel mesaj ve telefon bildirimiyle duyuru | sunucu yöneticisi |

Yazılan adlar büyük/küçük harf ve Türkçe harf duyarsızdır. `/help kelime` açıklamasında o
kelime geçen komutu da bulur (`/help zar` → `/dice`). IRC alışkanlıkları (`/join`, `/part`,
`/msg`, `/nick`, `/away` …) uygulamada çalışmaya devam eder. Bir bot yerleşik bir komutun
adını kaydedebilir (listede `ad (Bot)` görünür; düz ad yerleşik komutu çalıştırır).

### 7.2 Bot komutu kaydetmek

Bot bağlanınca komutlarını `command.register` ile kaydeder. Her çağrı botun **bütün**
komutlarını yenisiyle değiştirir (boş liste hepsini siler); her bağlantıda tekrar çağırmak
güvenlidir. Kütüphaneler bunu kendisi yapar.

```json
→ {"id": 3, "m": "command.register", "p": {"commands": [
    {"name": "hava", "description": "Hava durumunu söyler",
     "options": [
       {"name": "şehir", "type": "string", "description": "Hangi şehir", "required": true, "hint": "İstanbul"},
       {"name": "gün", "type": "integer", "description": "Kaç gün sonrası", "min": 0, "max": 6},
       {"name": "birim", "type": "string", "choices": [{"name": "Santigrat", "value": "c"}, {"name": "Fahrenhayt", "value": "f"}]}
     ]},
    {"name": "temizlik", "description": "Moderatörler için", "permission": "moderator", "channels": ["#yonetim"]}
  ]}}
← {"re": 3, "ok": true, "r": {"commands": […]}}
```

| Alan | Kural |
|---|---|
| `name` | 1–32 karakter: küçük harf (Türkçe harfler olur), rakam, `-`, `_`. Yerleşik bir komutun adı olamaz (`conflict`). |
| `description` | 1–100 karakter; menüde görünür |
| `options` | en çok 25; zorunlular önce gelir |
| `options[].type` | `string`, `integer`, `number`, `boolean`, `user` (kişi seçilir, bota kullanıcı adı gelir), `channel` (`#ad`), `role` (rol adı) |
| `options[].required` | varsayılan `false` |
| `options[].choices` | en çok 25 `{name, value}`; menüde liste olarak çıkar (`string`, `integer`, `number`) |
| `options[].min` / `max` | sayılarda değer, metinde uzunluk sınırı |
| `options[].hint` | menüde kutunun içinde görünen örnek (≤ 50) |
| `permission` | kimler görür: `"everyone"` (varsayılan), `"moderator"`, `"admin"`, bir rol adı ya da rol numarası (o rütbe ve üstü) |
| `channels` | yalnızca bu kanallarda (boş: botun bulunduğu bütün kanallar) |

- Bir bot en çok 50 komut kaydeder. Bir botun komutu yalnızca **botun üyesi olduğu
  kanallarda** ve botla özel mesajda görünür.
- İki bot aynı adı kullanırsa menüde `/hava (HavaBotu)` diye ayrılır; çağıran uygulama
  `command.run` ile `bot` alanını gönderir.
- Sunucu yöneticisi **Yönetim → Komutlar** sayfasında her komutu kapatabilir, en düşük
  rütbeyi ve kanalları değiştirebilir; bu ayar botun kaydettiğinin önüne geçer ve bot
  komutlarını yeniden kaydedince kaybolmaz.
- Değişiklikte herkese `commands.changed` gider; uygulamalar menüyü tazeler.

`description_i18n` (4.0'dan beri, isteğe bağlı, komutlarda ve seçeneklerde): açıklamanın dil
etiketine göre metinleri, her biri 1–100 karakter (en çok 30 dil). Uygulaması o dillerden
birini konuşan kişi o metni, diğerleri `description`'ı görür.

### 7.3 Menüyü kim nasıl görür

Uygulamalar menüyü `command.list {channel}` ile alır. Botlar da çağırabilir:

```json
← {"commands": [{"name": "dice", "display": "dice", "description": "Zar at", "description_key": "cmd.dice.description",
    "group": "Genel", "group_key": "general", "kind": "builtin", "usage": "/dice [sides]",
    "options": [{"name": "sides", "type": "integer", "description": "Kaç yüzlü (varsayılan 6)", "description_key": "cmd.dice.opt.sides", "required": false, "min": 2, "max": 1000, "hint": "6"}]},
   {"name": "hava", "display": "hava", "kind": "bot", "bot": "hava-botu", "bot_display": "Hava Botu", "online": true, "group": "Bot", …}]}
```

Liste yalnızca o kişinin o kanalda kullanabileceği komutları içerir (izinler, rütbe,
kanal, paneldeki aç/kapa). Yerleşik komutların süre parametreleri `type: "duration"`
olarak görünür (`10m`, `2h` …); botlar bu türü kaydedemez. Açıklamalar soran bağlantının
dilindedir (botlar `locale` göndermezse İngilizce).

Uygulama bir komutu `command.run {channel, name, options?, text?, bot?}` ile çalıştırır:
`options` menüden doldurulan değerler (`{"şehir": "İzmir"}`), `text` elle yazılan satırın
geri kalanıdır (`"İzmir 2"`; tırnakla birden çok kelime: `"\"Yeni York\" 2"`; son metin
parametresi satırın geri kalanını alır). Sunucu değerleri türe, seçeneklere ve sınırlara
göre denetler; hatalı değer bota hiç gitmez, kişi Türkçe bir açıklama görür
(`“gün” değeri 0–6 arasında olmalı. Kullanım: /hava şehir [gün] [birim]`).

## 8. Etkileşimler

### 8.1 Bota gelen

Biri botun komutunu çalıştırınca:

```json
← {"ev": "interaction.create", "d": {
    "id": 4182734, "token": "…", "type": "command", "name": "hava",
    "options": {"şehir": "İzmir", "gün": 2},
    "resolved": {"users": {}},
    "user": {"username": "deniz", "display_name": "Deniz", …},
    "channel": "#genel", "target": "#genel", "ts": 1797791338000}}
```

Düğmeye basınca ya da menüden seçince:

```json
← {"ev": "interaction.create", "d": {
    "id": 4182735, "token": "…", "type": "component",
    "component_id": "renk", "component_type": "select", "values": ["b"],
    "message_id": 991, "message": {…düğmenin olduğu mesaj…},
    "user": {…}, "channel": "#genel", "target": "#genel", "ts": …}}
```

- `options` adı → değer eşlemidir. `integer`/`number` sayı, `boolean` `true/false`, `user`
  kullanıcı adı (ayrıntısı `resolved.users` içinde), `channel` `#ad`, `role` rol adıdır.
  Verilmeyen isteğe bağlı parametreler yer almaz.
- `channel`/`target`: cevabın gideceği yer. Özel mesajda çağrıldıysa çağıranın adı
  (`@deniz`).
- Yalnızca kapsamdaki bilgiler gelir: bot, çağıranın görebildiği mesajları ve botun üye
  olduğu kanalları bilir.
- Ephemeral (yalnızca bir kişinin gördüğü) bir mesajdaki düğmede `message_id` `null`,
  `ephemeral_id` doludur.
- `token` ileride HTTP ile cevap vermek için ayrılmıştır; WebSocket'te gerekmez.

### 8.2 Cevap vermek

Bot **3 saniye içinde** şunlardan biriyle cevap verir:

| Yöntem | Ne zaman | Parametreler | Sonuç |
|---|---|---|---|
| `interaction.reply` | ilk cevap | `id`, `text?`, `embeds?`, `components?`, `ephemeral?` | kanalda bir mesaj (ya da yalnızca çağırana görünen bir mesaj) |
| `interaction.defer` | işin uzun sürecekse | `id`, `ephemeral?` | kişi "**Bot düşünüyor…**" görür; 15 dakika içinde `followup` |
| `interaction.update` | yalnızca düğme/menü | `id`, `text?`, `embeds?`, `components?` | düğmenin olduğu mesaj değişir (verilmeyenler aynı kalır, `[]` kaldırır) |
| `interaction.followup` | ilk cevaptan sonra, 15 dakika | `id`, `text?`, `embeds?`, `components?`, `ephemeral?` | yeni bir mesaj |

```json
→ {"id": 9, "m": "interaction.reply", "p": {"id": 4182734, "text": "İzmir: 24°C, güneşli ☀️"}}
← {"re": 9, "ok": true, "r": {"message": {"id": 992, "extra": {"interaction": {"id": 4182734, "name": "hava", "user": "deniz"}}, …}}}
```

- 3 saniye içinde cevap gelmezse kişi "**Bot yanıt vermedi**" görür ve etkileşim kapanır
  (geç gelen cevap `unknown_interaction` alır). Uzun işler için önce `defer`, sonra `followup`.
- `ephemeral: true`: mesajı yalnızca çağıran kişi görür ("Yalnızca sen görüyorsun ·
  Kapat"), sunucuda saklanmaz, başka cihazlara ve geçmişe düşmez. `defer` `ephemeral` ise
  ardından gelen `followup` da öyle olur. Ephemeral mesajdaki düğmeler 15 dakika çalışır.
- Kanala düşen cevap normal bir mesajdır; `extra.interaction = {id, name, user}` taşır,
  uygulamalar üstünde "deniz /hava kullandı" yazar.
- Aynı etkileşime ikinci kez `reply`: `already_answered` (ek mesaj için `followup`).
- Botun bağlantısı yoksa kişi komutu çalıştırınca `bot_offline` alır ("… şu an bağlı değil").

### 8.3 Kişinin uygulamasına giden

Botlar için değil, uygulama yazanlar için: çağıran kişiye (bütün cihazlarına) şu olaylar
gider.

| Olay | Anlamı |
|---|---|
| `interaction.state {id, target, bot, name?, message?, state, ephemeral?, error?}` | `state`: `deferred` ("… düşünüyor"), `done` (cevap geldi), `failed` (`error: "Bot yanıt vermedi"`) |
| `message.ephemeral {message}` | yalnızca bu kişiye görünen mesaj: `id: 0`, `ephemeral: N` (aynı `N` ile gelen yeni mesaj eskisinin yerine geçer), `from`, `text`, `extra.embeds?`, `extra.components?` |

Düğmeye basmak `interaction.click {message, component, values?}` (ephemeral mesajda
`message` yerine `ephemeral: N`) ile olur.

## 9. Webhook'lar

Webhook, bir kanala dışarıdan mesaj bırakan bir adrestir; bağlantı gerekmez. Panelde
**Botlar ve webhook'lar → Webhook oluştur** ile açılır; adres bir kez gösterilir:

```
https://SUNUCU/api/hooks/ID/GİZLİ
```

Adresi bilen herkes kanala yazabilir; gizli tut. Webhook şu gövdeleri tanır
(`Content-Type: application/json`):

| Biçim | Gövde | Kanala düşen |
|---|---|---|
| Magnup | `{"text": "…", "embeds"?: […], "components"?: […]}` | metin, kartlar, bağlantı düğmeleri |
| Discord | `{"content"?: "…", "embeds"?: […]}` | metin ve kartlar (Discord webhook'u bekleyen araçlar olduğu gibi çalışır) |
| Slack | `{"text": "…", "attachments"?: […], "blocks"?: […]}` | metin; attachment'lar karta dönüşür, `<https://x\|ad>` bağlantıya |
| AzuraCast | "şimdi çalıyor" JSON'u | "🎵 Şimdi çalıyor" kartı (kapak, istasyon, dinleyici sayısı); canlı yayın başlayınca "🔴 Canlı yayın" |

```sh
curl -X POST https://SUNUCU/api/hooks/ID/GİZLİ \
  -H 'Content-Type: application/json' \
  -d '{"text": "Derleme bitti ✅", "embeds": [{"title": "main · 1.6.0", "color": "#2ECC71", "url": "https://ci.example.com/42"}],
       "components": [{"type": "row", "items": [{"type": "button", "style": "link", "label": "Kayıtlar", "url": "https://ci.example.com/42"}]}]}'
```

- Yanıt: `{"id": MESAJ_NO}`. Aynı AzuraCast şarkısı ikinci kez gelirse yazılmaz, yanıt
  `{"skipped": "same song"}`.
- Tanınmayan gövde `400` alır; hata metni desteklenen biçimleri sayar. Bilinmeyen webhook
  `404`, saniyede 5'ten fazla istek `429`.
- Webhook'lar yalnızca **bağlantı düğmesi** gönderebilir: tıklanan bir düğmeye cevap verecek
  bir bağlantıları yoktur. Düğmeli mesaj için bot kullan.

**AzuraCast kurulumu.** AzuraCast'te istasyonu aç → **Web Hooks → Add Web Hook → Generic
Web Hook**; adres olarak webhook adresini yaz; tetikleyici olarak **Song changed** (ve
istersen **Live streamer connected**) seç. Biçimi Magnup kendisi tanır.

## 10. İzinler

Botun neler yapabileceğini iki şey belirler: anahtarın **yetkileri** (2.0, §10.1) ve
hesabın **rolleri** (izinler). Bir işlem için ikisi de gerekir.

- Bot da bir hesaptır: izinleri `@everyone` rolünden ve panelde verilen rollerden gelir;
  kanal ve kategori izinleri ona da uygulanır. Bir kanala yazmak için o kanalın üyesi
  olmalı (panelde botu oluştururken ya da sonradan kanala ekleyerek).
- Moderasyon (atma, yasaklama, mesaj silme) kişilerdeki kurallarla aynıdır: yalnızca
  rütbesi bottan düşük olanlara.
- Kartları ve bileşenleri yalnızca bot hesapları gönderir; kişiler `forbidden` alır.
- `command.register` ve `interaction.*` cevapları yalnızca bot hesaplarına açıktır.
- Botun komutu, onu çağıran kişinin izniyle değil botun kendi izniyle iş yapar; komutun
  kimlere görüneceğini `permission`, `channels` ve paneldeki ayarlar belirler. Kritik
  işlerde `user` bilgisine bakarak kendin de denetle.

### 10.1 Yetkiler (2.0)

Her bot anahtarının bir yetki listesi vardır; panelde **Botlar → (kalkan) Yetkiler**
penceresinden değişir. Listede olmayan bir yöntemi çağıran bot `forbidden` alır; `msg` hangi
yetkinin eksik olduğunu söyler:

```json
← {"re": 7, "ok": false, "err": {"code": "forbidden", "msg": "This bot token lacks the `reactions` scope (Tepki ekleme); the server's admins can grant it in Dashboard → Bots"}}
```

| Yetki | Panelde | Açtığı yöntemler |
|---|---|---|
| `messages.send` | Mesaj gönderme | `msg.send` (kanallara), `msg.edit`, kendi mesajını `msg.delete`, `typing` |
| `messages.read` | Mesajları okuma | kanal mesaj olayları (`message.new`, `message.edited`, `message.deleted`, `reaction.updated`, `poll.updated`, `typing`…), `msg.history`, `msg.search` (okuma kanalları seçiliyse yalnızca `target` ile), `msg.pins`, `msg.remind`, `msg.reminders`, `inbox.*` |
| `messages.manage` | Mesajları yönetme | başkasının mesajını `msg.delete`, `msg.pin`, `msg.unpin` |
| `reactions` | Tepki ekleme | `msg.react`, `msg.unreact`, `msg.vote` |
| `dm` | Özel mesaj gönderme | `msg.send` ve `msg.schedule` ile `@kişi`, `fun.send` |
| `threads` | Alt başlık açma | `msg.send` ile `thread` |
| `commands` | Eğik çizgi komutları | `command.register`, `command.list`, `command.run`, `interaction.*` |
| `roles` | Rol verme ve alma | `role.assign`, `channel.role`, `channel.vip`, `role.create/update/delete/reorder` |
| `channels` | Kanal açma ve düzenleme | yeni kanal açan `channel.join`, `channel.update/delete/reorder/topic`, izinler, kategoriler |
| `moderation` | Moderasyon | `channel.kick`, `channel.ban`, `channel.unban`, `channel.mute`, `channel.purge`, `channel.purge.preview` |
| `games` | Oyun daveti | `game.*` (masa açmak, kişiyi oyuna çağırmak), `tourney.*` |

- Yetki gerekmeyenler: `channel.list`, `channel.part`, var olan kanala `channel.join`,
  `channel.perms`, `category.perms`, `role.list`, `emoji.list`, `profile.get`, `profile.set`,
  `presence.set`, `read.mark`, `server.rules`, `server.rules.accept`, `server.safety`,
  `event.list`, `radio.list`, `radio.now`. Başka her yöntem (davetler, etkinlikler, ses…)
  bütün yetkileri olan ve okuma kanalı sınırı olmayan bir anahtar ister (4.1). Bot
  anahtarları panele hiç girmez.

- Yeni botlar varsayılan olarak `messages.send`, `messages.read`, `reactions`, `dm`,
  `threads`, `commands` ile açılır. 2.0'dan önce açılmış botlar (yetki kaydı olmayan)
  bütün yetkilere sahiptir.
- **Okuma kanalları:** `messages.read` yalnızca seçilen kanallarla sınırlanabilir. Okuyamadığı
  bir kanalın olaylarını bot hiç almaz, geçmişini isteyemez. Komutlar, düğmeler ve özel
  mesajlar her zaman gelir: yalnızca komutla çalışan bir bot için `messages.read` gerekmez.
- Yetki tek başına izin vermez: rol vermek için botun rolünde **Rolleri yönet** izni, ve
  verilen rolün botun en yüksek rolünden düşük olması da gerekir; atmak için **At** izni ve
  kişinin bottan düşük rütbede olması…
- Kütüphaneler yetkileri bilmez; `MagnupError("forbidden", …)` yakalayıp kullanıcıya
  anlamlı bir şey söyle.

## 11. Hız sınırları

| Ne | Sınır |
|---|---|
| Bağlantı başına istek | saniyede 20 (anlık 40) |
| `msg.send` | saniyede 5 |
| `command.run` + `interaction.click` (kişiler) | saniyede 5 (anlık 25) |
| Bir botun aynı anda cevap bekleyen etkileşimi | 50 |
| Webhook | webhook başına saniyede 5 |
| Bağlantı | hesap başına 10 |

Aşılınca `rate_limited` gelir; biraz bekleyip tekrar dene.

## 12. Hata kodları

Hata yanıtı: `{"re": N, "ok": false, "err": {"code": "…", "msg": "…"}}`. `msg` botlara giden
yöntemlerde İngilizce ve açıklayıcıdır; `command.run` ve `interaction.click` hatalarında
kişiye gösterilecek Türkçe metindir.

| Kod | Anlamı |
|---|---|
| `bad_request` | parametre eksik ya da hatalı (kart/bileşen sınırları dahil); `msg` hangisi olduğunu söyler |
| `unauthorized` | giriş yapılmadı ya da anahtar geçersiz |
| `forbidden` | izin yok (ör. kişi kart göndermeye çalıştı, komut panelden kapalı) |
| `not_found` | kanal, kişi ya da mesaj yok |
| `not_member` | bot o kanalın üyesi değil |
| `conflict` | komut adı yerleşik bir komutun adı |
| `rate_limited` | hız sınırı |
| `too_large` | metin çok uzun |
| `muted` / `banned` | bot o kanalda susturulmuş ya da yasaklı |
| `unknown_command` | böyle bir komut yok |
| `bot_offline` | komutun botu bağlı değil |
| `unknown_interaction` | etkileşim yok ya da süresi doldu (3 saniye / 15 dakika) |
| `already_answered` | etkileşime zaten cevap verildi; `followup` kullan |
| `expired` | ephemeral mesajın süresi doldu |
| `internal` | sunucu hatası |

## 13. Kütüphaneler

İki kütüphanenin yapısı aynıdır. Kaynak: depoda `sdk/python/magnup.py` ve
`sdk/js/magnup.js`; her sunucu `/sdk/magnup.py` ve `/sdk/magnup.js` adreslerinde sunar.

| Python | JavaScript | Ne yapar |
|---|---|---|
| `Bot(url, token)` | `new Bot(url, token)` | `url`: `https://SUNUCU` (ya da `wss://SUNUCU/ws`) |
| `@bot.command(ad, açıklama, options=[…], permission=, channels=)` | `bot.command(ad, açıklama, options, handler, {permission, channels})` | komut; bağlanınca kaydedilir |
| `@bot.component("oy")` | `bot.component("oy", handler)` | `id`'si `oy` olan ya da `oy:` ile başlayan bileşenlerin tıklamaları |
| `@bot.on("message.new")` | `bot.on("message.new", handler)` | herhangi bir olay (`"*"`: hepsi) |
| `await bot.send(hedef, text=, embeds=, components=, reply_to=)` | `await bot.send(hedef, {text, embeds, components}, {replyTo})` | mesaj gönderir, mesajı döndürür |
| `await bot.edit(id, …)`, `await bot.react(id, emoji)` | `bot.edit(id, …)`, `bot.react(id, emoji)` | |
| `await bot.request(yöntem, p)` | `bot.request(yöntem, p)` | herhangi bir yöntem; hata `MagnupError(code, msg)` |
| `bot.run()` / `await bot.start()` | `await bot.start()` | bağlanır; koparsa yeniden bağlanır |
| `bot.me`, `bot.ready` | `bot.me`, `bot.ready` | botun kendisi, son `ready` |

`Interaction`: `id`, `type`, `name`, `options`, `user`, `username`, `channel`,
`component_id`/`componentId`, `values`, `message`; `reply()`, `defer()`, `followup()`,
`update()`. Python'da `reply(text, embeds=, components=, ephemeral=)`, JavaScript'te
`reply("metin")` ya da `reply({text, embeds, components, ephemeral})`.

Yardımcılar: `option(ad, tür, açıklama, …)`, `choice(ad, değer)`, `button(id, etiket, …)`,
`link_button`/`linkButton(etiket, adres)`, `select(id, seçenekler, …)`,
`select_option`/`selectOption`, `row(…)`, `embed(…)`. Hepsi düz sözlük/nesne döndürür;
istersen JSON'u elle de yazabilirsin.

**JavaScript notları.** Dosya bir ES modülüdür: Node'da `magnup.mjs` olarak kaydet ya da
yanına `{"type": "module"}` içeren bir `package.json` koy. Node 22 ve sonrasında WebSocket
yerleşiktir; Node 18–21'de `npm install ws`. Tarayıcıda `<script type="module">` ile çalışır
(anahtarı tarayıcıya koymak herkesin görmesi demektir: yalnızca kendi aracın için).

## 14. Örnek botlar

Üç örnek bot her iki dilde depoda `sdk/python/examples/` ve `sdk/js/examples/` altındadır.
`MAGNUP_URL` ve `MAGNUP_TOKEN` ortam değişkenleriyle çalışır. Hepsi her sürümde gerçek bir
sunucuya karşı otomatik test edilir (`crates/magnupd/tests/server.rs`, `example_bots_*`).

### 14.1 Selam botu: komut, kart, düğme, mesaj dinleme

`/selam [kişi]`, düğmeyle tekrar atılan `/şans [yüz]` ve `!ping` → `pong 🏓`.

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

### 14.2 Anket botu: düğmeler, mesajı güncelleme, ephemeral cevap

`/oylama soru seçenekler` her seçenek için bir düğme koyar; oy verince kart güncellenir,
oy veren "Oyun kaydedildi" mesajını yalnızca kendisi görür.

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

### 14.3 Radyo duyuru botu: arka plan işi

Sunucunun radyo istasyonlarında çalan şarkı değişince kanala kart bırakır (`MAGNUP_CHANNEL`,
varsayılan `#radyo`; `MAGNUP_POLL` saniyede bir bakar); `/çalan` çalanı yalnızca soran
kişiye gösterir.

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

## 15. Sık sorulanlar

**Botumu bir sunucuya nasıl eklerim?** Botlar sunucuya özeldir: her sunucunun yöneticisi
kendi panelinde bot hesabı açar ve anahtarı sana verir. Aynı kodu birden çok sunucuda,
her biri için ayrı anahtarla çalıştırabilirsin.

**Botum mesajları okuyabilir mi?** Yalnızca üyesi olduğu kanalların ve kendisine gelen
özel mesajların mesajlarını. Uçtan uca şifreli özel mesajları okuyamaz.

**Discord botumu taşıyabilir miyim?** Kartlar ve bileşenler Discord'un biçimini de
anlar; komut ve etkileşim akışı aynıdır (3 saniye, `defer`, 15 dakika `followup`,
`ephemeral`). Farklar: bağlantı Gateway yerine tek bir WebSocket, cevaplar HTTP yerine aynı
bağlantıdan, `options` bir dizi değil ad → değer eşlemi.

**Komutum menüde görünmüyor.** Bot o kanalın üyesi mi, bağlı mı (`command.register`
bağlantıda çağrılır), paneldeki **Komutlar** sayfasında kapalı ya da rütbe sınırlı mı,
`permission`/`channels` doğru mu? `command.list {channel}` ile bot da kendi gözüyle bakabilir.

**Komut adım Türkçe olabilir mi?** Evet: `/şarkı`, `/çalan` gibi. Kişi `/sarki` yazsa da bulunur.

**Botum `forbidden` alıyor, rolü doğru.** Anahtarın yetkilerine bak (§10.1): ör. tepki için
`reactions`, özel mesaj için `dm` gerekir.

**Botum kanal mesajlarını almıyor.** `messages.read` yetkisi kapalı ya da okuma yalnızca
başka kanallarla sınırlı (§10.1).

## 16. Topluluk kataloğuna göndermek

Botunu başka sunucular da kullansın istiyorsan magnup.com'daki **topluluk kataloğuna**
gönder. Sunucu sahipleri paneldeki **Mağaza → Topluluk kataloğu**'nda botunu görür,
istediği yetkileri okuyup onaylar ve **Ekle** der: kendi sunucusunda bot hesabı açılır,
yetkileri senin istediklerin olur, komutların menüye önceden eklenir ve anahtar sunucu
sahibine bir kez gösterilir. Anahtarı sana (ya da botunun ayar sayfasına) o verir.

```sh
curl -X POST https://chat.magnup.com/api/directory/bots -H 'Content-Type: application/json' -d '{
  "name": "Hava Durumu",
  "description": "Şehirlerin hava durumunu /hava ile söyler.",
  "homepage": "https://ornek.com/hava",
  "source": "https://github.com/ornek/hava-botu",
  "author": "Ece Yılmaz",
  "permissions": ["messages.send", "commands"],
  "manifest": {
    "username": "hava-botu",
    "display_name": "Hava",
    "commands": [{"name": "hava", "description": "Hava durumu",
                  "options": [{"name": "şehir", "type": "string", "required": true}]}],
    "endpoint": "https://ornek.com/hava/kurulum",
    "setup": "Anahtarı ayar sayfasına yapıştırın.",
    "webhook": false
  }
}'
```

- Cevap `{"slug": "hava-durumu", "status": "pending", "edit_key": "…"}`. Dizin yöneticileri
  onaylayınca listelenir. Düzenlemek için aynı gövdeyi
  `POST /api/directory/bots/hava-durumu` adresine `X-Magnup-Edit-Key` başlığıyla gönder;
  kayıt yeniden incelemeye düşer. Saatte en çok 5 gönderim.
- `permissions`: §10.1'deki yetkiler. İhtiyacın olandan fazlasını isteme: sunucu sahipleri
  listeyi görür. Komut varsa `commands` kendiliğinden eklenir.
- `manifest.commands`: `command.register` biçimi; bot bağlanınca yine kendisi kaydeder
  (önceden kayıt yalnızca menüde hemen görünsün diyedir).
- `manifest.webhook: true`: kurulumda ilk seçilen kanal için bir webhook da açılır ve adresi
  sunucu sahibine gösterilir.
- `manifest.endpoint` ve `setup`: sunucu sahibine kurulumdan sonra gösterilir (anahtarı
  nereye gireceği).
- Kurallar ve uç noktaların tamamı: [BOT-MAGAZASI.md §2](BOT-MAGAZASI.md),
  [PROTOCOL.md §29.5](../protokol/PROTOCOL.md).
- Katalog botları **üçüncü taraf** olarak işaretlenir. Kaynak kodunu açık tutman güven
  verir; panel kaynak bağlantısını kartta gösterir.
