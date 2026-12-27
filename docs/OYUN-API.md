# Magnup Oyun API'si

Sürüm: magnupd 1.6 (ilk: 1.3.0) · Karar: [0043](kararlar/0043-tur-11-kapsami.md)

Magnup'ta oyunlar sunucuda hakemlik edilir: kuralları, sırayı ve gizli bilgiyi (okey
taşları, zar) sunucu tutar, uygulama yalnızca ekranı çizer ve hamle önerir. Böylece hile
yapılamaz. Tavla, satranç, okey, kâğıt oyunları (pişti, batak, King; 2.0) ve mini oyunlar
`magnupd`'nin içindedir. **Başka geliştiriciler de Magnup için oyun yapabilir.** Bu belge
ikisini de anlatır:

1. [Nasıl çalışır](#1-nasıl-çalışır)
2. [Kendi oyununu yapmak: 5 adım](#2-kendi-oyununu-yapmak-5-adım)
3. [Oyun botu (hakem) protokolü](#3-oyun-botu-hakem-protokolü)
4. [Oyun sayfası ve JS SDK'sı](#4-oyun-sayfası-ve-js-sdksı)
5. [Örnek: Dört Taş](#5-örnek-dört-taş)
6. [Masa yöntemleri (uygulama yazanlar için)](#6-masa-yöntemleri-uygulama-yazanlar-için)
7. [Yerleşik oyunların hamleleri](#7-yerleşik-oyunların-hamleleri)
8. [Sınırlar, güvenlik ve sık sorulanlar](#8-sınırlar-güvenlik-ve-sık-sorulanlar)

---

## 1. Nasıl çalışır

```
 Oyuncunun uygulaması                 Magnup sunucusu                 Sizin sunucunuz
 ┌───────────────────┐   wss /ws     ┌────────────────┐   wss /ws    ┌──────────────┐
 │ Magnup (masa,     │ ────────────► │ masalar,       │ ◄─────────── │ oyun botu    │
 │ koltuklar, sohbet)│               │ koltuklar,     │  game.move → │ (hakem:      │
 │  ┌─────────────┐  │  wss /ws/game │ davetler,      │ ← game.state │ kurallar)    │
 │  │ oyun sayfası│◄─┼──────────────►│ skor tablosu   │              └──────────────┘
 │  │ (sizin HTML)│  │  bilet ile    └────────────────┘
 │  └─────────────┘  │
 └───────────────────┘
```

Bir **masa** Magnup'ta açılır: Oyunlar sekmesindeki lobide, bir kanalda (davet kartıyla),
bir özel mesajda ya da bir sesli odada. Masayı Magnup yönetir: kim oturdu, kim izliyor,
davet kartı, rövanş, sonuçlar ve skor tablosu. Oyunun kendisi iki parçadır:

| Parça | Nerede çalışır | Ne yapar |
|---|---|---|
| **Oyun botu** | Sizin sunucunuz (Node, Python, Go… ne isterseniz) | Hakemdir. Kuralları bilir, hamleyi denetler, her hamleden sonra her koltuğun neyi göreceğini Magnup'a gönderir. |
| **Oyun sayfası** | Oyuncunun cihazı (web uygulamasında pencerenin içinde, Android ve Linux uygulamasında uygulamanın içinde) | Ekrandır. Masayı çizer, oyuncunun hamlesini önerir. Kural bilmesine gerek yoktur. |

Oyuncunun önerdiği hamle Magnup üzerinden botunuza gider (`game.move`). Bot kabul ederse
yeni durumu gönderir (`game.state`), Magnup da onu herkese dağıtır; kabul etmezse nedenini
yalnız o oyuncuya bildirir (`game.reject`). Sayfa hiçbir zaman başkasının gizli bilgisini
görmez: her koltuğa ne gösterileceğine bot karar verir.

## 2. Kendi oyununu yapmak: 5 adım

1. **Bot hesabı açtırın.** Oyununuzun çalışacağı Magnup sunucusunun yöneticisi, yönetim
   panelinde **Botlar → Yeni bot** ile bir hesap açar ve **jeton** üretir. (chat.magnup.com
   için magnup.com'daki iletişim yolunu kullanın.) Jeton bir paroladır: kodunuza değil,
   ortam değişkenine koyun.
2. **Oyun sayfanızı yayınlayın.** Herkese açık bir **https** adresinde durmalıdır
   (ör. `https://oyunum.example/dort-tas/`). Statik bir HTML dosyası yeterlidir.
3. **Botunuzu yazın** ([§3](#3-oyun-botu-hakem-protokolü)). Bot `wss://SUNUCU/ws` adresine
   bağlanır, jetonla giriş yapar ve `game.register` ile oyunu kaydeder.
4. **Sayfanızı yazın** ([§4](#4-oyun-sayfası-ve-js-sdksı)). `magnup-oyun.js` ile birkaç
   satırda bağlanır, masayı çizer, hamle gönderir.
5. **Deneyin.** Bot bağlanınca oyununuz o sunucudaki herkesin **Oyunlar** sekmesinde
   "Topluluk oyunları" altında görünür; masa açılabilir, kanala davet edilebilir.

Bir bot birden fazla oyun kaydedebilir. Kaydı güncellemek için `game.register`'ı aynı
`key` ile yeniden çağırın (ad, kişi sayısı, adres değişir; masalar etkilenmez).

## 3. Oyun botu (hakem) protokolü

Bot, Magnup uygulamaları gibi `magnup/1` protokolünü konuşur
([PROTOCOL.md](../protokol/PROTOCOL.md)): WebSocket üzerinden JSON çerçeveler.

```json
→ {"id": 1, "m": "hello", "p": {"protocol": "magnup/1"}}
← {"re": 1, "ok": true, "r": {"server": {...}}}
→ {"id": 2, "m": "auth.resume", "p": {"token": "BOT_JETONU"}}
← {"re": 2, "ok": true, "r": {...}}           (ardından "ready" olayı gelir; görmezden gelebilirsiniz)
```

Her isteğe tek cevap gelir (`re` = isteğin `id`'si; `ok: false` ise `err: {code, msg}`).
Olaylar `{"ev": "...", "d": {...}}` biçimindedir. Tarayıcı dışından bağlandığınız için
`Origin` başlığı göndermeyin (Node'un yerleşik `WebSocket`'i göndermez).

### 3.1 Oyunu kaydetmek: `game.register`

```json
→ {"id": 3, "m": "game.register", "p": {
     "key": "dort-tas",                 // 1–32 harf, rakam ya da '-'
     "name": "Dört Taş",                // 1–40 karakter, oyuncuların gördüğü ad
     "min": 2, "max": 2,                // kişi sayısı (1–16)
     "ui": "https://oyunum.example/dort-tas/",   // oyun sayfası (https)
     "about": "Dört taşı yan yana getiren kazanır."   // en çok 200 karakter
   }}
← {"re": 3, "ok": true, "r": {"key": "ext:botadi:dort-tas"}}
```

Dönen `key` oyunun sunucudaki tam adıdır (`ext:<bot>:<key>`); masalarda `kind` olarak
görünür. Yalnızca **bot hesapları** oyun kaydedebilir.

**Onay (1.4'ten beri):** Dönüşte `approved` alanı da vardır. Sunucunun politikası
(yönetim paneli → Oyunlar → Ayarlar) üç türlüdür:

- `approve` (varsayılan): yeni oyun `approved: false` döner ve bir yönetici panelden
  onaylayana kadar oyuncuların listesinde görünmez. Kayıtlı bir oyunu güncellemek onayını
  değiştirmez.
- `open`: oyun hemen yayına girer (`approved: true`).
- `off`: sunucu dış oyun almaz; `game.register` `forbidden` döner.

### 3.2 Botun aldığı olaylar

| Olay | Ne zaman | `d` |
|---|---|---|
| `game.started` | Masa doldu ya da masayı açan "Başlat" dedi; rövanş başladı | `{id, kind, seats: ["Ayşe", "Cem"], options}` — `seats[i]` i. koltuktaki kişinin kullanıcı adı |
| `game.move` | Bir oyuncu hamle önerdi ya da oyundan çekildi | `{id, seat, user, move}` — `move` sayfanın gönderdiği nesnedir; çekilmede `{"resign": true}` |
| `game.table` | Masa her değiştiğinde (özet) | `{table: {id, kind, status, seats, turn, outcome, ...}}` — `status: "done"` gelince o masayı bellekten silebilirsiniz |

`game.started` geldiğinde oyunu kurun ve **hemen ilk durumu gönderin**; durum gelene kadar
oyuncular boş bir ekran görür.

Çekilmeyi (`resign`) Magnup kendisi sonuçlandırır: çekilen kaybeder, diğerleri kazanır.
Botun yapacağı tek şey o masayı unutmaktır.

### 3.3 Durumu göndermek: `game.state`

Her geçerli hamleden sonra (ve oyun başında) çağırın:

```json
→ {"id": 9, "m": "game.state", "p": {
     "id": 7081767621,                  // masa
     "views": [ {...}, {...} ],         // her koltuğun göreceği (sıra koltuk sırasıdır)
     "spectator": {...},                // izleyicilerin göreceği
     "turn": 1,                         // sıradaki koltuk (yoksa/oyun bittiyse yazmayın)
     "outcome": {                       // yalnız oyun bittiğinde
        "winners": [0], "draw": false, "scores": [], "reason": "Ayşe dört taşı birleştirdi"
     }
   }}
```

- `views[i]` yalnızca i. koltuktaki kişiye (ve onun oyun sayfasına) gider. **Gizli bilgiyi
  burada ayırın:** okey gibi bir oyunda her koltuğa yalnızca kendi taşlarını koyun,
  `spectator`'a hiçbirini koymayın.
- Görünümün biçimi tamamen sizindir; sayfanız onu `masa.game` olarak alır. 64 KiB'ı
  geçmeyin.
- `turn` Magnup'ın kimin sırası olduğunu göstermesi içindir (koltuk çipi vurgulanır).
- `outcome` gönderdiğinizde oyun biter: sonuç kaydedilir, skor tablosu güncellenir, masa
  "rövanş" bekler. `winners` kazanan koltuklar, `draw: true` beraberlik, `scores` isteğe
  bağlı puanlar (skor tablosuna eklenir; boşsa kazanana 1 puan), `reason` herkese gösterilen
  kısa açıklama (en çok 80 karakter).

### 3.4 Hamleyi reddetmek: `game.reject`

```json
→ {"id": 10, "m": "game.reject", "p": {"id": 7081767621, "seat": 1, "msg": "Bu sütun dolu"}}
```

Yalnız o koltuktaki kişi `game.rejected {id, msg}` olayını alır (SDK'da `red` olayı).
Masanın durumu değişmez.

### 3.5 Botun sorumlulukları

- **Her hamleyi denetleyin.** Sayfa da sizin kodunuzdur ama oyuncunun cihazında çalışır;
  değiştirilebilir. Sıra, kural ve gizlilik denetimi botta olmalıdır.
- Botunuz yeniden başlarsa bellekteki masalar kaybolur. Sürüp giden masalara gelen hamleleri
  `game.reject` ile ("Bot yeniden başlatıldı") cevaplayın ya da durumu kalıcı saklayın.
- Bağlantı koparsa birkaç saniye bekleyip yeniden bağlanın ve `game.register`'ı tekrar
  çağırın (zararsızdır).

## 4. Oyun sayfası ve JS SDK'sı

### 4.1 Sayfa nasıl açılır

Oyuncu masaya girdiğinde Magnup sayfanızı şu adresle açar:

```
https://oyunum.example/dort-tas/#ticket=Bİ̇LET&server=https://chat.magnup.com&ws=wss://chat.magnup.com/ws/game&id=42
```

| Parça | Anlamı |
|---|---|
| `ticket` | Bu kişinin **yalnızca bu masa** için giriş bileti (6 saat geçerli). Hesabına erişim vermez. |
| `server` | Magnup sunucusunun adresi |
| `ws` | Sayfanın bağlanacağı adres (`/ws/game`) |
| `id` | Masa |

Bilgiler adresin `#` kısmındadır; tarayıcı bunları sizin sunucunuza göndermez.

- **Web uygulamasında** (app.magnup.com ya da sunucunun kendi adresi) sayfa pencerenin
  içinde, korumalı bir `iframe`'de açılır (`sandbox="allow-scripts allow-same-origin
  allow-popups"`). Ses çalabilir, tam ekran olabilir.
- **Android uygulamasında** (1.6'dan beri) ve **Linux masaüstü uygulamasında** (3.0'dan
  beri, karar 0050 §E) sayfa oyun ekranının içinde bir WebView'de açılır (Android'in
  WebView'i; Linux'ta WebKitGTK 4.1). Adres ve bilet aynıdır (`#ticket=…`), JavaScript
  açıktır. Kurallar:
  - Yalnızca `https` adresleri açılır (geliştirme kipinde `http://127.0.0.1`/`localhost`).
  - Görünümde yalnızca sayfanızın kendi kökeni (şema, alan adı, kapı) yüklenir; başka bir
    siteye giden bağlantılar (ve `mailto:`) dış tarayıcıda açılır. `javascript:`,
    `file:`, `intent:` gibi adresler hiç açılmaz. Sayfanın içindeki çerçeveler (`iframe`)
    tarayıcıdaki gibi çalışır.
  - Üstte ince bir şerit: sayfada geri, yenile, **Tarayıcıda aç**. Sayfa yüklenemezse
    "Yeniden dene" ve "Tarayıcıda aç".
  - Linux'ta görünüm Flutter'ın üstünde ayrı bir yerel parçadır; oyun ekranının üstünde
    bir pencere ya da menü açıkken geçici olarak gizlenir.

Sayfanız her durumda çalışmalı; telefon ekranına (dik ve yatay) da sığmalıdır.

### 4.2 SDK'yı yüklemek

`magnup-oyun.js` bağımlılığı olmayan küçük bir dosyadır. İki yol:

```html
<!-- 1) Magnup sunucusundan (her Magnup sunucusu /sdk/magnup-oyun.js adresinde sunar) -->
<script src="https://chat.magnup.com/sdk/magnup-oyun.js"></script>

<!-- 2) Kendi sitenize kopyalayarak (depoda: oyun-sdk/magnup-oyun.js) -->
<script src="magnup-oyun.js"></script>
```

Oyununuz birden çok Magnup sunucusunda oynanacaksa SDK'yı adresteki `server`'dan
yükleyebilirsiniz (örnekte böyle yapılıyor).

### 4.3 SDK başvurusu

```js
const oyun = await MagnupOyun.baglan();     // adresteki biletle bağlanır
```

| Türkçe | İngilizce | Açıklama |
|---|---|---|
| `MagnupOyun.baglan(opts?)` | `MagnupGame.connect(opts?)` | Bağlanır, `Promise<Oyun>` döner. `opts` verilmezse adresteki `#ticket…` okunur; elle `{ticket, ws, id}` da verebilirsiniz. Bilet yoksa ya da süresi geçtiyse hata verir. |
| `oyun.on("masa", fn)` | `on("table", fn)` | Masa her değiştiğinde `fn(masa)`. Kaydolurken masa varsa hemen bir kez çağrılır. |
| `oyun.on("red", fn)` | `on("rejected", fn)` | Botunuz son hamleyi reddetti: `fn(neden)`. |
| `oyun.on("durum", fn)` | `on("status", fn)` | Bağlantı: `"baglaniyor"`, `"bagli"`, `"koptu"` (kendiliğinden yeniden bağlanır), `"kapali"`. |
| `oyun.hamle(nesne)` | `move(obj)` | Hamle önerir. Nesne olduğu gibi botunuza gider. `Promise` hamle iletilince çözülür; sonuç yeni `masa` olayıyla ya da `red` ile gelir. Masa oynanmıyorsa ya da kişi oyuncu değilse hata verir. |
| `oyun.kalk()` | `leave()` | Masadan kalkar (oyun sürüyorsa çekilmiş sayılır) ve bağlantıyı kapatır. |
| `oyun.yenile()` | `refresh()` | Masayı yeniden ister. |
| `oyun.koltuk()` | `seat()` | Bu kişinin koltuğu (0'dan) ya da izleyiciyse `null`. |
| `oyun.siraBende()` | `myTurn()` | Oyun sürüyor ve sıra bu kişide mi? |
| `oyun.table` | | Son masa nesnesi |
| `oyun.user` | | Bu kişi: `{id, username, display_name, avatar, ...}` |
| `oyun.kapat()` | `close()` | Bağlantıyı kapatır. |

**Masa nesnesi** (`masa`):

```js
{
  id: 42, kind: "ext:botadi:dort-tas", name: "Dört Taş",
  place: "#oyun-gecesi",        // "" lobi, "#kanal", "@kişi"
  status: "waiting" | "playing" | "done",
  seats: ["Ayşe", "Cem"],       // boş koltuk null
  you: 1,                       // bu kişinin koltuğu; izleyiciyse null
  turn: 0,                      // botun bildirdiği sıra
  game: {...},                  // botun bu koltuk için gönderdiği görünüm (views[you] ya da spectator)
  outcome: null | {winners: [0], draw: false, scores: [], reason: "..."},
  spectators: 3
}
```

### 4.4 Doğrudan protokolle (SDK'sız)

SDK kullanmak zorunda değilsiniz. Sayfa `ws` adresine bağlanır, `hello` ve
`auth.game {ticket}` gönderir; cevap `{user, table}`'dır. Ardından `game.table {table}` ve
`game.rejected {id, msg}` olayları gelir. Bu bağlantı yalnızca şu yöntemleri, yalnızca o
masa için kullanabilir: `game.get {id}`, `game.move {id, move}`, `game.leave {id}`,
`game.kinds`, `ping`. `/ws/game` adresine her siteden bağlanılabilir ama orada yalnızca
oyun biletiyle giriş yapılır; parola ya da oturum jetonu kabul edilmez.

## 5. Örnek: Dört Taş

Depoda çalışan tam bir örnek var: [`oyun-sdk/ornek/dort-tas/`](../oyun-sdk/ornek/dort-tas/)

| Dosya | İçerik |
|---|---|
| `bot.mjs` | Hakem (Node 22+, paket gerekmez): kurallar, `game.register`, `game.started` → ilk durum, `game.move` → denetim, `game.state` / `game.reject`, kazananı bulup `outcome` göndermek. ~170 satır. |
| `index.html` | Ekran: SDK'yı yükler, tahtayı çizer, tıklanan sütunu `oyun.hamle({col})` ile gönderir, reddedilirse kısa uyarı gösterir. |

Çalıştırmak:

```bash
# Sayfayı herkese açık bir https adresine koyun (ör. GitHub Pages), sonra:
MAGNUP_WS=wss://chat.magnup.com/ws \
MAGNUP_TOKEN=<bot jetonu> \
OYUN_UI=https://kullanici.github.io/dort-tas/ \
node bot.mjs
```

Kendi bilgisayarınızda denemek için `magnupd`'yi geliştirme kipinde çalıştırın
(`public_url = "http://127.0.0.1:8080"`); o kipte `ui` için `http://127.0.0.1:PORT/`
adresleri de kabul edilir.

## 6. Masa yöntemleri (uygulama yazanlar için)

Magnup uygulamalarının (ve kendi istemcinizi yazıyorsanız sizin) kullandığı yöntemler.
Ayrıntılı alanlar [PROTOCOL.md §21](../protokol/PROTOCOL.md)'dedir.

| Yöntem | Parametreler | Döner |
|---|---|---|
| `game.kinds` | — | `{kinds: [{key, name, min, max, bots, about, external, ui?, by?, times?, default_time?}], quiz_categories, reactions, ranks}` |
| `game.create` | `kind, place?, options?` | `{table}` — `place`: `""` lobi, `"#kanal"` (sesli oda da bir kanaldır), `"@kişi"`. Kanal ya da kişiye davet kartı gider. Kişi başına en çok 5 açık masa. |
| `game.list` | — | `{tables: [özet]}` görebildiğin açık masalar |
| `game.get` | `id` | `{table}` (senin görünümünle) |
| `game.join` | `id, seat?` | `{table}`; iki kişilik oyun dolunca kendiliğinden başlar. Masanın bağlantısıyla gelen, oyun sürerken bilgisayarın yerine oturabilir (5.3) |
| `game.link` | `id, guests?` | `{url, guests, may_guests}`; masanın bağlantısı, masada oturanlara (5.3, PROTOCOL §44) |
| `game.open` | `key` | `{table}`; bağlantıyla gelen üye masayı görür, sonra `game.join` |
| `game.start` | `id, bots?` | Yalnız masayı açan. Okeyde boş koltuklara bilgisayar oturur. |
| `game.leave` | `id` | Kalk; oyun sürüyorsa çekil. Masayı açan kalkarsa ve masa beklemedeyse masa kapanır. |
| `game.watch` | `id, on` | İzleyici ol / bırak |
| `game.move` | `id, move` | Hamle ([§7](#7-yerleşik-oyunların-hamleleri)); dış oyunlarda `{forwarded: true}` |
| `game.rematch` | `id` | Herkes isteyince yeniden başlar; iki kişilikte renkler değişir |
| `game.ticket` | `id` | `{ticket, server, ws, id}` dış oyun sayfası için |
| `game.stats` | `kind?` | `{top, week, week_start, mine}`: puan (Elo), rütbe, haftalık lig |
| `game.chat` / `game.react` | `id, text` / `id, key` | masa sohbeti ve hızlı tepkiler. 2.0'dan beri oyuncunun satırı masaya (herkese), izleyicininki **izleyici sohbetine** gider: izleyicilere ve izleyici sohbetini açmış oyunculara. |
| `game.spectator_chat` | `id, on` | (2.0) Oyuncu izleyici sohbetini gösterir / gizler; `{table}`. Görünümde `spectator_chat` (açmamış oyuncuya `null`) ve `see_spectators`. |
| `game.history` / `game.replay` / `game.profile` | `user?, kind?` / `id` / `user` | geçmiş oyunlar, tekrar izleme kayıtları, profil puanları |
| `game.close` / `game.kick` | `id` / `id, seat` | masayı açan (beklerken) ya da `MANAGE_GAMES` |

Olaylar: `game.table {table}` (oyuncu ve izleyicilere tam görünüm), `game.summary {table}`
(masanın bulunduğu yerdeki diğer kişilere özet), `game.chat`, `game.react`, `game.kicked`.
Dış oyunlarda saat yoktur; süreyi botunuz tutar. Davet kartı, mesajın `extra.game =
{id, kind, name}` alanıdır.

1.5'ten beri `game.alert {id, kind, by?, minutes?, table}` kişiye uyarıdır: masasına biri
oturdu (`joined`), masa doldu (`ready`), oyun başladı (`started`), sıra ona geçti (`turn`),
masası 10/30 dakikadır bekliyor (`waiting`), özel masaya çağrıldı (`invited`), 2.0'dan beri
turnuva masası hazır (`tourney`, `by`: turnuvanın adı). Dış oyunlarda
da çalışır: botunuz `game.state` ile `turn` gönderdiğinde sırası gelen kişi uyarılır.
Özetteki `created` masanın açıldığı an (ms). Ayrıntı: PROTOCOL.md §20.2.

### 6.1 Turnuvalar (2.0)

Kurallar ve akış [TURNUVA.md](TURNUVA.md)'de, alanlar PROTOCOL.md §28'da.

| Yöntem | Parametreler | Döner |
|---|---|---|
| `tourney.list` | — | `{tournaments: [özet], can_create, kinds: [{key, name}]}` (sürenler, kayıttakiler ve son 14 günde bitenler) |
| `tourney.get` | `id` | `{tournament}`: özet + `players_detail`, `standings`, `rounds_detail`, `joined`, `my_table`, `can_manage` |
| `tourney.create` | `name, kind, format (elim\|league\|swiss), starts?, max_players?, options? ({time}/{move_time}), rounds?, double?, forfeit?, prize_role?, channel?, about?` | `{tournament}` |
| `tourney.join` / `tourney.leave` | `id` | `{tournament}`; sürerken `leave` çekilmektir |
| `tourney.start` / `tourney.cancel` | `id` | açan ya da yönetici |
| `tourney.result` | `match, result (a\|b\|draw)` | yönetici: takılan maçın sonucu |
| `tourney.result` (dörtlü masa) | `match, places: [1–4, oyuncu sırasıyla]` | yönetici: takılan masanın sonucu (3.0) |

Turnuva masasında `game.join` "hazırım" demektir; özet `tourney: {id, match, name, round,
ready, deadline}` taşır. Olay: `tourney.updated {tournament}`.

**Dörtlü turnuvalar (3.0, karar 0050 §B):** `kinds` içinde `okey` ve `okey101` `group: true`
ile gelir. Biçimler aynı anahtarlarla: `elim` masa elemesi, `league` puan ligi, `swiss`
İsviçre usulü masalar; `rounds` (lig ve İsviçre, 1–10, varsayılan 3), `options.hands` ve 101
için `swap`, `katlama`, `indicator`. Ayrıntıda maçlar masadır: `players: [{user, place,
points, score, through}]`, `bots`, `result: done|bye|null`; puan durumu `points` (sıralama
puanı 3/2/1/0), `firsts`, `score`, `buchholz`, `reached`. `ready` koltuk başına bir değer.
Ayrıntı: PROTOCOL.md §30.4, [TURNUVA.md](TURNUVA.md) §2.1.

## 7. Yerleşik oyunların hamleleri

| Oyun (`kind`) | Hamle | Not |
|---|---|---|
| Tavla (`tavla`) | `{"roll": true}`, `{"from": p, "to": q}`, 1.6'dan beri `{"steps": [[p, q], …]}` | Haneler 1–24. Beyaz (koltuk 0) 24→1 oynar, kırık taşı `from: 25`, toplanan taş `to: 0`; siyah (koltuk 1) 1→24, kırık `from: 0`, toplama `to: 25`. Görünümde `legal: [[from, to]]` (o anki adım için). Mars 2 sayılır. **Tüm el birden (1.6):** `steps` en çok 4 adımdır ve ya hepsi uygulanır ya hiçbiri: her adım sırasıyla kurala uygun olmalı ve sonunda el bitmiş olmalı (oynanabilen her zar oynanmış). Yarım el `Zarların hepsi oynanmadı` hatası verir, durum değişmez. Görünümdeki `turn_moves: true` sunucunun bunu kabul ettiğini söyler; eski sunucuda alan yoktur ve adımlar tek tek gönderilir. Uygulamalar adımları cihazda oynatır, "Geri al" ile geri alır, "Onayla" ile `steps` gönderir. |
| Satranç (`chess`) | `{"from": "e2", "to": "e4", "promo"?: "q"\|"r"\|"b"\|"n"}`, `{"draw": "offer"\|"accept"}` | Görünümde `board` (64 kare), `moves` (yasal hamleler: `"e2e4"`, terfide `"e7e8q"`), `history`, `check`, `last`, `captured`, `draw_offer`. |
| Okey (`okey`) | `{"draw": "pile"\|"left"}`, `{"discard": taşId}`, `{"finish": taşId}` | Her koltuk yalnız kendi `hand`'ini görür. `finish`: o taşı atıp kalan 14 taşla bitir (seri/per, 12-13-1, 7 çift). Çifte ve okey atarak bitirmek ×2. **3.0:** `options.hands` (1, 2, 4, 6, 8; varsayılan 1): birden fazlaysa dağıtan her el döner, eli bitiren puanını yazar, en yüksek toplam kazanır; görünümde `hand_no`, `hands`, `totals`, `past`, `last_hand`, el arasında `phase: "hand_end"`. |
| 101 Okey (`okey101`) | `{"draw": "pile"\|"left"}`, `{"meld": [[taşId, …], …]}`, `{"add": taşId, "to": perSırası, "end"?: "low"\|"high"}`, `{"discard": taşId}` (`finish` da olur) | Dört koltuk (boşlara bilgisayar). Başlayan 22, diğerleri 21 taş; başlayan atarak başlar. `meld`: ilk kez açarken seri/gruplar toplamı en az 101 ya da en az 5 çift (hepsi aynı istekte); sonra istediğin kadar (çift açan yalnız çift, seri açan yalnız seri/grup). Elde en az bir taş kalmalı. `add`: açtıktan sonraki ellerde bir pere taş işle (okey de olur, okey geri alınmaz). Görünüm: `hand`, `counts`, `indicator`, `okey`, `pile`, `discards`, `turn`, `phase` (`draw`\|`play`\|`hand_end`), `melds: [{owner, kind: run\|set\|pair, tiles: [{id, c, n, as: {c, n}}], value}]`, `opened` (koltuk başına `null`\|`runs`\|`pairs`), `opened_now`, `from_left` (soldan alınan taşın id'si, kullanılana kadar), `penalties`, `hand_no`, `hands`, `totals`, `past` (biten ellerin puanları), `last_hand` (el sonunda: `hand, winner, reason, scores, penalties, hands` = herkesin elinde kalanlar), `rule: {open, pairs}` (o anki açılış barajı). `options.hands`: 1, 3, 5, 7 (varsayılan 3). Sonuçta `scores` = toplam ceza puanları (düşük iyi; puan hesabı da öyle). **Masa kuralları (3.0)**, `options` içinde `true`/`false`: `team` (eşli; biri bitince eşi o el yazmaz, takım toplamı; `team_totals`, kazananlar iki eş, `scores` takım toplamı), `swap` (hamle `{"swap": gerçekTaşId, "to": perSırası}`: açtıktan sonraki ellerde okeyin yerine gerçek taşı koy, okey ele gelir; aynı elde kullanılmalı, atılamaz, tutulursa 101 ceza; görünümde `swapped`), `katlama` (sonra açan önceki en yüksek seri açılışını, çiftte en çok çifti geçmeli; `rule` yükselir), `indicator` (hamle `{"show": taşId}`: ilk turunda göstergenin eşini gösteren −101; `can_show`, `indicator_shown`, `bonus`). Görünümde her zaman `rules`. |
| Dama (`dama`) | `{"path": ["c3", "c4"]}`, `{"from": "c3", "to": "c4"}`, `{"draw": "offer"\|"accept"\|"decline"}` | Türk daması, beyaz (koltuk 0) başlar, 1–2. ve 7–8. sıralar boş başlar. `path`: almalarda her iniş karesi sırayla. `from/to` tek bir yasal hamle oraya gidiyorsa yeter. Görünüm: `board` (64 kare: `w`, `W` dama, `b`, `B`, `null`), `white` (beyaz mı oynuyor), `moves` (sırası gelene: `[{path, taken}]`, zorunlu en çok alma uygulanmış), `must_capture`, `last`, `history` (`d3-d4`, `d4xd6xd8D`), `pieces: [[taş, dama], [taş, dama]]`, `quiet`, `draw_offer`. Bilgisayar oyuncu var. **3.0:** satranç saatiyle oynanır (`options.time`: satrançtaki saatler, varsayılan `5+3`; süresi biten kaybeder); ön hamle uygulamanın işidir (sıra gelince yasal bir `path` gönderilir ya da düşer). |
| XOX (`xox`) | `{"cell": 0..8}` | |
| Taş Kağıt Makas (`rps`) | `{"pick": "tas"\|"kagit"\|"makas"}` | Seçimler tur bitene kadar gizli; 3 turdan 2'si. |
| Zar (`dice`) | `{}` (at) | Beraberlikte berabere kalanlar yeniden atar. |
| Bilgi Yarışması (`quiz`) | `{"answer": 0..3}` | 10 soru, 15 sn; doğru cevap 100 + hız bonusu en çok 50. `options.category` ile tek kategori. |
| Pişti (`pisti`, 2.0) | `{"card": id}`, `{"next": true}` | `options.players` 2 ya da 4 (4 = eşli, 0+2 / 1+3), `options.target` 101 ya da 151. Görünüm: `hand`, `counts`, `deck`, `pile` (kapalı kartlar `{"hidden": true}`), `taken` ve `pisti` / `pisti_count` (taraf başına), `scores`, `teams`, `history` (el el puan ve döküm). |
| Batak (`batak`, 2.0) | `{"bid": n}`, `{"pass": true}`, `{"trump": 0..3}`, `{"card": id}`, `{"next": true}` | `options.mode` `ihaleli` / `koz`, `options.pairs` (eşli), `options.hands` 4, 8, 12. Görünüm: `phase` (`bid`, `trump`, `play`, `scored`), `calls` (`null`, `"pass"`, sayı), `high`, `min_bid` (tekli 4, eşli 7), `declarer`, `contract`, `says` (koz batak), `trump`, `trick`, `last_trick`, `tricks`, `scores`. Renge uyma, büyüğünü atma, koz atma, kozun üstüne çıkma ve kırılmadan koz açmama sunucuda denetlenir. |
| King (`king`, 2.0) | `{"contract": "el"\|"kupa"\|"erkek"\|"kiz"\|"rifki"\|"soniki"}`, `{"contract": "koz", "trump": 0..3}`, `{"card": id}`, `{"next": true}` | 20 el. Görünüm: `phase` (`choose`, `play`, `scored`), `chooser`, `contract` (`{key, name, trump}`), `options` (seçen kişiye: seçebilecekleri), `used` (ceza başına oynanma), `koz_used`, `ceza_used`, `trick`, `last_trick`, `taken` (alınan cezalı kartlar), `hand_points`, `scores`, `history`. |

**Kâğıt oyunlarında ortak (2.0):** kart `{"id", "s", "r"}`: `id = s × 13 + r − 2`; `s` 0 maça,
1 kupa, 2 karo, 3 sinek; `r` 2–14 (11 vale, 12 kız, 13 papaz, 14 as). Sıra sağa döner
(koltuk + 1). Oynanabilecek kartlar sırası gelen oyuncunun görünümünde `legal` (kart id'leri).
Herkese açık olaylar `log` dizisindedir, her biri artan bir `n` ile (`seq` en büyüğü; son 28
kayıt): `hand` (yeni el), `deal`, `play {seat, card, take?}`, `trick {seat}`, `sweep`, `bid`,
`pass`, `say`, `won`, `trump`, `contract`, `scored {points, scores}`. Uygulamalar görmedikleri
kayıtları sırayla canlandırır. Biten bir elden sonra `phase: "scored"`: kimsenin sırası
değildir, oturan herkes `{"next": true}` gönderebilir (hamle süresine sayılmaz); bütün
insanlar gönderince ya da 8 saniye sonra yeni el dağıtılır. Tekrar izleme kayıtlarında her
karede bütün eller (`hands`) görünür; canlı masada kimse başkasının elini görmez.

## 8. Sınırlar, güvenlik ve sık sorulanlar

- **Bilet** yalnızca bir kişiyi bir masaya sokar, 6 saat geçerlidir, hesabın mesajlarına ya
  da başka masalara erişim vermez.
- **Masa temizliği:** biten masa 10 dk, bekleyen 30 dk, hamle yapılmayan 60 dk sonra
  kapanır ("Masa kapandı"; skora yazılmaz).
- **Hız sınırı:** her bağlantı saniyede birkaç istekle sınırlıdır (`rate_limited`).
- **Gizlilik:** Magnup, botunuza yalnızca oyuncuların kullanıcı adını, koltuğunu ve
  hamlesini gönderir; mesajlarını, e-postasını ya da IP adresini göndermez. Oyun sayfanız
  oyuncunun tarayıcısında çalıştığı için sizin sunucunuz sayfa isteklerinde onun IP'sini
  görür; gizlilik politikanızda bunu belirtin.
- **Hangi sunucular?** Oyun, botun hesabının bulunduğu Magnup sunucusunda görünür. Birden
  çok sunucuda yayınlamak için her birinde bir bot hesabı açtırıp aynı botu birkaç kez
  bağlayın.
- **Oyunu kaldırmak:** sunucu yöneticisi botu silerse oyunu da kaldırılır.
- **Sayfa nerede açılır?** Web sürümünde pencerenin içinde (iframe), Android'de (1.6'dan
  beri) ve Linux masaüstünde (3.0'dan beri, WebKitGTK) uygulamanın içinde. Her yerde
  "Tarayıcıda aç" ile dış tarayıcıya da geçilebilir.
