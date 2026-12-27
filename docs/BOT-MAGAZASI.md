# Bot mağazası ve topluluk kataloğu

Karar: [0048 §F](kararlar/0048-surum-2-0-kapsami.md) · Panel: **Mağaza** (`/dashboard#store`, katalog `/dashboard#store?catalog`) · Protokol: [PROTOCOL.md §29](../protokol/PROTOCOL.md) · İlgili: [BOT-API.md](BOT-API.md), [LUA.md](LUA.md)

Bu belge 2.0 ile gelen üç şeyi anlatır: sunucunun içinde çalışan **hazır botlar**,
geliştiricilerin botlarının listelendiği **topluluk kataloğu** ve bot anahtarlarının
**yetkileri**. Lua betikleri ayrı belgededir: [LUA.md](LUA.md).

---

## 1. Hazır botlar

Panel → **Mağaza → Hazır botlar**. Her bot bir karttır: ne yaptığı, komutları, kullandığı
yetkiler, **Ekle** / **Kapat** ve **Ayarlar**. Ekle, botun hesabını bir kez açar
(`seviye-botu` gibi; ad alınmışsa sonuna sayı eklenir), komutlarını kaydeder ve botu açar.
Kapat komutları kaldırır, işleri durdurur; ayarlar ve veriler (XP, uyarılar…) saklanır.

Hazır botlar **sunucunun içinde** çalışır: anahtarları yoktur, bağlantı kopması diye bir şey
olmaz, `/` menüsünde her zaman “bağlı” görünürler. Komutları her kanalda çalışır; bot,
cevap vereceği kanala o an katılır. Komutların kimlere ve nerede açık olacağı
**Komutlar** sayfasından değiştirilebilir (bot komutu gibi).

| Bot | Hesap | Komutlar | Ne yapar |
|---|---|---|---|
| **Seviye** | `seviye-botu` | `/level [user]`, `/leaderboard` | Kanal mesajlarına XP (varsayılan 15–25, 60 saniyede bir), seviye atlayınca kutlama, seviye rolleri |
| **Haber Beslemesi** | `besleme-botu` | `/feeds` | RSS/Atom beslemelerindeki yeni yazıları kanala kart olarak gönderir |
| **Duyuru Zamanlayıcı** | `duyuru-zamanlayici` | `/scheduled` (moderatörler) | Her gün, her hafta, N saatte bir ya da bir kez kanala duyuru |
| **Çekiliş ve Kura** | `cekilis-botu` | `/giveaway prize duration [winners]` (moderatörler), `/pick options [count]`, `/teams people [count]` | Düğmeyle katılınan çekiliş, listeden kura, takım dağıtma |
| **Moderasyon Yardımcısı** | `moderasyon-yardimcisi` | `/warn user reason`, `/warnings [user]`, `/unwarn user [all]` (moderatörler) | Uyarı kaydı, kişiye özel mesaj, kayıt kanalı, N. uyarıda susturma |
| **Sayaç ve İstatistik** | `istatistik-botu` | `/stats`, `/member [user]` | Sunucunun sayıları; kanal konusunda canlı sayaç; günlük/haftalık özet |

**Neden anket, hatırlatıcı ve karşılama yok?** Bunlar zaten var: `/poll` ve `/remind`
yerleşik komutlardır, karşılama **Karşılama** sayfasındadır; rol ödülleri ve otomatik
moderasyon da kendi sayfalarında. Mağazanın altında “Sunucuda zaten var” bölümü bunlara
götürür. Bilgi yarışması **Oyunlar**'dadır.

### 1.0 Diller ve 4.0'daki ad değişikliği (karar 0053 Ek 2)

Komut ve seçenek adları her dilde aynı ve **İngilizce**; açıklamalar, kartlar, cevaplar ve
panel formu okuyanın dilinde gelir (`crates/magnupd/locales/*.json`, `store.*`, `scope.*`
anahtarları). Türkçe takma ad **yoktur**: 3.x'te kurulmuş botlarda eski adlar çalışmaz.
Yükseltmede şema 34 kurulu botların komutlarını ve **Komutlar** sayfasındaki komut başına
ayarları (`c:<bot>:<ad>`) yeni adlara taşır; sunucu açılırken açık botlar komutlarını
(açıklama ve seçeneklerle) yeniden kaydeder.

| Bot | Eski komut | Yeni komut | Seçenekler (eski → yeni) |
|---|---|---|---|
| Seviye | /seviye | **/level** | kişi → `user` |
| Seviye | /sıralama | **/leaderboard** | — |
| Haber Beslemesi | /besleme | **/feeds** | — |
| Duyuru Zamanlayıcı | /duyurular | **/scheduled** | — |
| Çekiliş ve Kura | /çekiliş | **/giveaway** | ödül → `prize`, süre → `duration`, kazanan → `winners` |
| Çekiliş ve Kura | /kura | **/pick** | seçenekler → `options`, adet → `count` |
| Çekiliş ve Kura | /takım | **/teams** | kişiler → `people`, sayı → `count` |
| Moderasyon Yardımcısı | /uyar | **/warn** | kişi → `user`, gerekçe → `reason` |
| Moderasyon Yardımcısı | /uyarılar | **/warnings** | kişi → `user` |
| Moderasyon Yardımcısı | /uyarısil | **/unwarn** | kişi → `user`, hepsi → `all` |
| Sayaç ve İstatistik | /istatistik | **/stats** | — |
| Sayaç ve İstatistik | /üye | **/member** | kişi → `user` |

Değişmeyenler: botların iç adları (`seviye`, `cekilis`… panel adresleri, veritabanı) ve
hesap adları (`seviye-botu`…); kullanıcı adı değiştirmek bağlantıları ve geçmişi
etkileyeceği için 4.0'da dokunulmadı. Yeni kurulan botun görünen adı ve “hakkında” metni
kuran yöneticinin dilinde yazılır (hesap adı gibi bir kez saklanır). Varsayılan kutlama ve
sayaç metinleri kaydedilmedikçe okuyanın (sayaçta: kanal konusu herkese tek metin olduğu için
kuran yöneticinin) dilindedir; panelde kaydedilen metin olduğu gibi kullanılır.

### 1.1 Seviye
- **Ayarlar:** mesaj başına en az/en çok XP (1–100), iki XP arası bekleme (0–3600 sn),
  seviye atlayınca: mesaj gönderme / kişinin yazdığı kanala / seçilen kanala / özelden,
  kutlama metni (`{user}`, `{level}`; 3.x'in `{kişi}`, `{seviye}` adları da çalışır), **seviye rolleri** (en çok 20: “5. seviye → Müdavim”),
  XP verilmeyen kanallar.
- Seviye için gereken XP: `5n² + 50n + 100` (0→1: 100, 1→2: 155 …). Yalnızca kişilerin kanal
  mesajları sayılır (botlar, özel mesajlar sayılmaz).
- Seviye rolü olarak yönetim izni olan roller ve ayarı yapan yöneticiden yüksek roller
  seçilemez. Rol verilince denetim kaydına `role.give` (via: seviye) yazılır.
- **Geçmiş mesajlardan başlat:** henüz XP'si olmayanlara silinmemiş kanal mesajı başına 20
  XP verir (rol ödüllerinin kullandığı mesaj sayısıyla aynı veri). **XP'yi sıfırla** herkesi
  sıfırlar (verilen roller kalır).
- `/level`: kart (seviye, ilerleme çubuğu, XP, sıra); `/leaderboard`: ilk 10.

### 1.2 Haber Beslemesi
- **Ayarlar:** denetleme sıklığı (10 dk – günde bir), en çok 10 besleme: adres, isteğe bağlı
  ad, kanal.
- RSS 2.0, RSS 1.0 ve Atom okunur. İlk başarılı denetimde mevcut yazılar yalnızca
  hatırlanır (kanal eski yazılarla dolmaz); sonra her denetimde en çok 5 yeni yazı, eskiden
  yeniye, kart olarak gider: başlık (bağlantılı), 300 karakterlik düz metin özet, altta
  beslemenin adı.
- **Güvenlik ve sınırlar:** yalnızca `http`/`https`; 10 saniye zaman aşımı; en çok 1 MiB;
  en çok 3 yönlendirme; yerel ağ adresleri (127.0.0.1, 10.x, 192.168.x, 169.254.x, ::1 …)
  okunmaz (geliştirme için `magnupd.toml`'da `[bots] allow_private_hosts = true`).
  Besleme başına son 500 yazının kimliği saklanır.
- Panelde her beslemenin son denetimi ve hatası görünür; **Şimdi denetle** hemen çalıştırır.

### 1.3 Duyuru Zamanlayıcı
- En çok 25 duyuru: açık/kapalı, kanal, ne zaman (her gün HH:MM, her hafta seçilen günler,
  N saatte bir, bir kez tarih+saat), isteğe bağlı başlık (verilirse kart olarak gider),
  metin (`{server}`, `{date}`; `{sunucu}`, `{tarih}` da çalışır).
- Saatler panelin açıldığı tarayıcının saat dilimine göredir (kaydederken saklanır;
  Türkiye için UTC+3).
- “N saatte bir” ilk duyuruyu kaydedildikten N saat sonra gönderir.
- Panelde her duyurunun “Sıradaki” zamanı ve **Şimdi gönder** düğmesi (denetim kaydı
  `store.announce`). `/scheduled` sıradaki 10 duyuruyu yalnızca çağırana gösterir.

### 1.4 Çekiliş ve Kura
- `/giveaway prize duration [winners]` (varsayılan moderatörler; süre 1 dakika – 4 hafta, kazanan
  1–20): kanala “🎉 Katıl” düğmeli kart; düğmeye basan katılır, yeniden basan çıkar
  (yalnızca ona görünen bir onay; kartta katılımcı sayısı güncellenir). Süre bitince
  kazananlar rastgele seçilir, kart “Çekiliş bitti” olur, kazananlar etiketlenerek duyurulur
  (ayar: **Kazananları etiketle**). Aynı anda en çok 20 çekiliş.
- Panelde süren çekilişler ve **Şimdi bitir**.
- `/pick Ece | Kerem | Selin 2`: listeden rastgele seçer. `/teams Ece, Kerem, Selin, Deniz 2`:
  takımlara dağıtır. Ayırıcı `|` ya da virgül.

### 1.5 Moderasyon Yardımcısı
- `/warn user reason`: yalnızca kendinden düşük rütbedekiler (sunucu sahibi herkese),
  botlar ve kendin uyarılamaz. Kişiye özel mesaj (ayar), kayıt kanalına satır (ayar),
  denetim kaydına `store.warn`.
- **Kaçıncı uyarıda sustursun** (0: hiç) ve **süre** (10 dk – 1 hafta): eşiğe ulaşan kişi
  bütün kanallarında susturulur (`store.mute`).
- **Uyarılar ne zaman düşsün:** 7/30/90 gün ya da hiç. Düşen uyarılar sayılmaz ve
  listelenmez ama panelde son 50 uyarı görünür; buradan tek tek silinebilir
  (`store.warn_delete`).

### 1.6 Sayaç ve İstatistik
- `/stats`: üyeler (bu hafta katılanlar), çevrimiçi, bugünkü ve 7 günlük mesaj, en
  hareketli 3 kanal, en çok yazan 3 kişi. `/member [user]`: katılma tarihi, mesaj sayısı (bu
  hafta), seste geçen süre.
- **Sayaç kanalı:** seçilen kanalın konusu 10 dakikada bir “👥 {members} üye · 🟢 {online}
  çevrimiçi” olur (`{today}` da kullanılabilir; 3.x'in `{üye}`, `{çevrimiçi}`, `{bugün}`
  adları da çalışır).
- **Özet:** her gün ya da haftanın bir günü, seçilen saatte istatistik kartı.

### 1.7 Yetkiler ve güvenlik
- Hazır botların ve betiklerin yaptıkları denetim kaydına yazılır: `store.enable`,
  `store.disable`, `store.settings`, `store.seed_xp`, `store.reset_xp`, `store.warn`,
  `store.warn_delete`, `store.mute`, `store.announce`.
- Mağazayı yöneticiler (Yönetici izni) ve sunucu sahibi kullanır.
- Botlar sayfası hazır botları “Mağaza” etiketiyle gösterir; anahtarları yoktur, oradan
  silinemezler (“Yönet” düğmesi buraya getirir).

## 2. Topluluk kataloğu

Geliştiricilerin yazdığı botlar **magnup.com dizininde** (chat.magnup.com'daki magnupd'nin
dizin kipi; bkz. [TOPLULUK.md §1](TOPLULUK.md)) listelenir. Katalog botları **üçüncü taraf
yazılımıdır**: geliştiricinin kendi bilgisayarında çalışır; panel bunu her yerde açıkça
yazar.

### 2.1 Sunucu sahibi için
Panel → **Mağaza → Topluluk kataloğu**: arama, kartlar (ad, geliştirici, “Üçüncü taraf”,
açıklama, komutlar, istediği yetkiler, ana sayfa ve kaynak kodu bağlantıları). **Ekle**
bir onay penceresi açar: istediği yetkiler açıklamalarıyla, gireceği kanallar, üçüncü
taraf uyarısı. Onaylayınca sunucu kaydı **dizinden kendisi** okur (tarayıcının söylediğine
güvenmez), yayında değilse reddeder, sonra:

- bir bot hesabı açar (manifestteki kullanıcı adı; alınmışsa sonuna sayı),
- botun yetkilerini kaydın istediği yetkiler yapar,
- seçilen kanallara ekler,
- manifestteki komutları önceden kaydeder (bot bağlanana kadar menüde “bağlı değil”),
- manifest webhook istiyorsa ilk kanal için bir webhook açar,
- **anahtarı bir kez gösterir** (adres, anahtar, webhook adresi, geliştiricinin kurulum notu).

Kurulan topluluk botları kataloğun altında ve Botlar sayfasında “Topluluk botu · üçüncü
taraf” etiketiyle görünür; yetkileri oradan daraltılır, anahtarı yenilenir ya da silinir.
Denetim kaydı: `catalog.install`. Katalog adresi Keşif sayfasındaki dizin adresidir.

### 2.2 Geliştirici için: kaydı göndermek
`POST https://chat.magnup.com/api/directory/bots` (JSON; adres başına saatte 5):

```json
{
  "name": "Hava Durumu",
  "description": "Şehirlerin hava durumunu /hava ile söyler.",
  "homepage": "https://ornek.com/hava",
  "source": "https://github.com/ornek/hava-botu",
  "author": "Ece Yılmaz",
  "permissions": ["messages.send", "commands"],
  "manifest": {
    "username": "hava-botu",
    "display_name": "Hava",
    "commands": [{"name": "hava", "description": "Hava durumu", "options": [{"name": "şehir", "type": "string", "required": true}]}],
    "endpoint": "https://ornek.com/hava/kurulum",
    "setup": "Anahtarı botun ayar sayfasına yapıştırın.",
    "webhook": false
  }
}
```

Cevap: `{"slug": "hava-durumu", "status": "pending", "edit_key": "…"}`. Kayıt dizin
yöneticileri onaylayınca listelenir. Düzenlemek için aynı gövdeyle
`POST /api/directory/bots/hava-durumu` ve `X-Magnup-Edit-Key: …` başlığı (kayıt yeniden
incelemeye düşer). Kurallar: ad 2–60, açıklama 10–500 karakter, ana sayfa ve kaynak
`https://`, yetkiler §3'teki anahtarlar (komut varsa `commands` kendiliğinden eklenir),
kullanıcı adı 2–24 karakter (harf, rakam, `-`, `_`), en çok 50 komut.

### 2.3 Dizin yöneticisi için
`[directory] enabled = true` olan sunucunun Katalog sekmesinin altında **Katalog yönetimi**:
bütün kayıtlar (İncelemede / Yayında / Reddedildi / Gizli), **Onayla**, **Reddet**, **Gizle**,
**Sil**. Gizlenen kaydın sahibi onu düzenleyemez. Denetim kaydı: `catalog.submit` (yapan:
Sunucu), `catalog.review`.

## 3. Bot yetkileri

Her bot anahtarının **yetkileri** vardır; rollerindeki izinlerin **üstüne** bir sınırdır
(yetki tek başına izin vermez: ör. rol verebilmek için botun rolünde Rolleri yönet izni de
olmalı). Yetkisi olmayan bir yöntemi çağıran bot `forbidden` alır (İngilizce açıklama
hangi yetkinin eksik olduğunu söyler).

| Anahtar | Ad | Neyi açar |
|---|---|---|
| `messages.send` | Mesaj gönderme | `msg.send` (kanallara), `msg.edit`, kendi mesajını `msg.delete`, `typing`, zamanlanmış mesajlar |
| `messages.read` | Mesajları okuma | kanal mesaj olaylarını almak; `msg.history`, `msg.search`, `msg.pins`; isteğe bağlı **yalnızca seçilen kanallar** |
| `messages.manage` | Mesajları yönetme | başkasının mesajını `msg.delete`, `msg.pin`/`unpin` |
| `reactions` | Tepki ekleme | `msg.react`, `msg.unreact` |
| `dm` | Özel mesaj gönderme | `msg.send` hedefi `@kişi` |
| `threads` | Alt başlık açma | `msg.send` ile `thread` |
| `commands` | Eğik çizgi komutları | `command.register`, `interaction.*` |
| `roles` | Rol verme ve alma | `role.assign`, `channel.role`, `channel.vip`, `role.create|update|delete|reorder` |
| `channels` | Kanal açma ve düzenleme | yeni kanal açan `channel.join`, `channel.update|delete|reorder|topic`, izinler, kategoriler |
| `moderation` | Moderasyon | `channel.kick|ban|unban|mute|purge` |
| `games` | Oyun daveti | `game.*` |

- **Yeni bot** (panel → Bot oluştur): varsayılan `messages.send`, `messages.read`,
  `reactions`, `dm`, `threads`, `commands`; pencerede değiştirilebilir.
- **2.0'dan önceki botlar** (yetki kaydı yok) bütün yetkilere sahiptir; panel “hepsi (2.0
  öncesi bot)” yazar; kaydedilince yalnızca seçilenler kalır.
- **Mesajları okuma** kapalıysa ya da kanal seçilmemişse bot o kanalın mesaj olaylarını
  (`message.new`, `message.edited`, `message.deleted`, tepkiler, anket oyları, “yazıyor” bilgisi…) hiç almaz (3.0'dan beri yazıyor ve anket olayları da); komutları,
  düğmeleri ve özel mesajları yine alır.
- Panel → Botlar: her botun yetkileri satırında, **Yetkiler** (kalkan) düğmesiyle pencere:
  onay kutuları ve okuyabileceği kanallar. Denetim kaydı: `bot.scopes`.
- Katalog botlarının yetkileri kaydın istediğidir; hazır botların ve betiklerin yetkileri
  sabittir (değiştirilemez).

## Veritabanı (şema 26)

| Tablo | İçerik |
|---|---|
| `store_bots` | hazır botun durumu, ayarları (`config`), işlerin durumu (`state`), bot hesabı |
| `store_xp` | kişi başına XP, seviye, son XP zamanı |
| `store_warnings` | uyarılar |
| `store_giveaways` | çekilişler (mesaj, ödül, bitiş, katılanlar, kazananlar) |
| `store_feed_items` | beslemelerde görülen yazıların kimlikleri |
| `bot_scopes` | bot anahtarlarının yetkileri ve okuyabileceği kanallar |
| `scripts`, `script_kv`, `script_logs` | Lua betikleri, depoları, günlükleri |
| `catalog_bots` | (yalnızca dizin) katalog kayıtları |
| `catalog_installs` | bu sunucuya kurulan katalog botları |

## Kod ve testler

| Dosya | İçerik |
|---|---|
| `crates/magnupd/src/api_store.rs` | hazır botlar, sunucu içi botların etkileşimleri, yetkiler, besleme okuyucu |
| `crates/magnupd/src/scripts.rs`, `api_scripts.rs` | Lua kapalı kutusu ve sunucudaki karşılığı |
| `crates/magnupd/src/catalog.rs` | katalog, dizin tarafı |
| `crates/magnupd/src/admin_store.rs` | panel uç noktaları (mağaza, katalog, betikler, yetkiler) |
| `crates/magnupd/web/panel.html` | Mağaza, Betikler, Botlar sayfaları |

- Birim: seviye hesabı, takvim (sıradaki duyuru), RSS/Atom okuma, yerel adres denetimi,
  katalog kaydı denetimi; Lua kapalı kutusu (yasak kütüphaneler, sonsuz döngü, `pcall`
  kaçışı, bellek, çalışma başına API sınırı, desenler, JSON).
- Uçtan uca (`tests/server.rs`): `store_bots_commands_settings_and_jobs`,
  `store_feeds_refuse_private_addresses`, `bot_scopes_limit_what_tokens_do`,
  `catalog_submit_review_and_install` (iki sunucu), `lua_scripts_owner_only_events_and_sandbox`.

## Bilinen sınırlar

- Hazır botlar ve betikler uygulamada çevrimiçi noktası göstermez (bağlantıları yoktur);
  `/` menüsünde “bağlı” görünürler.
- Besleme okuyucusu ve betikler her adresi (yönlendirmeler dahil) denetler ve bağlantıyı
  denetlenen IP adresine yapar; DNS yeniden bağlama ile yerel ağa ulaşılamaz.
- Duyuru zamanlayıcının saat dilimi sabit bir farktır; yaz saati uygulanan bölgelerde
  bir saat kayabilir (Türkiye'de yaz saati yok).
- Katalog yalnızca kaydın biçimini denetler; botun ne yaptığını denetlemez.
