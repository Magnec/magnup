# 0047: Komutlar ve botlar, webhook biçimleri, oyun iyileştirmeleri, şifrelemenin ikinci aşaması

**Durum:** Kabul edildi · **Tarih:** 2026-12-20 · **Sürüm:** 1.6.0

## Bağlam

Proje sahibi (1.5.0 sonrası):

> "bu paket adlarını değiştirelim daha sonra magnup_server, magnup_client yapalım daha
> okunaklı anlamlı olsunlar."

> "2-3 ve 4 yapalım ayrıca webhookda sorun var sanırım. magnup sunucularında komutlarda
> çalışabilsin bazı komutlar olsun discorddaki gibi botlarda da olsun... discord gibi olsun
> mutlaka bu magnup sunucuları içinde geliştiriciler bot vs yazacakları için dokümanda
> sorunsuz olsun.."

> "tek seferde yapalım hepsini olur mu?"

Gönderilen AzuraCast günlüğü: AzuraCast'in "şimdi çalıyor" webhook'u `chat.magnup.com`'a
400 aldı (`` `text` is required ``). AzuraCast kendi JSON'unu yolluyor; sunucu yalnızca
`{text}` / `{content}` kabul ediyordu.

Sorulara cevaplar:

- **Paket adları:** `magnup_server-SÜRÜM-linux-amd64.tar.gz`, `magnup_client-SÜRÜM-linux-amd64.deb`,
  `magnup_client-SÜRÜM-android.tar.gz` (içindeki APK'lar `magnup_client-SÜRÜM-android-arm64.apk` …),
  `magnup_site-SÜRÜM.tar.gz`. Sunucu programının adı (`magnupd`), systemd servisi ve Linux
  paket adı (`magnup`) değişmez.
- **Bot mesajlarında düğme ve seçim menüsü:** evet.
- **Geliştirici belgeleri:** Türkçe ve İngilizce.
- **İleri gizlilik:** Signal tarzı (her mesajda anahtar değişir) + kurtarma şifresiyle açılan
  şifreli geçmiş yedeği.
- **Kapsam:** hepsi tek turda (1.6.0).

## Karar

### 1. Webhook biçimleri

`POST /api/hooks/{id}/{token}` şu gövdeleri tanır:

| Biçim | Nasıl anlaşılır | Kanala düşen |
|---|---|---|
| Magnup | `text` | metin (+ isteğe bağlı `embeds`, `username`) |
| Discord | `content` ve/veya `embeds` | metin + kartlar |
| Slack | `text` + `attachments`/`blocks` | metin (+ attachment'lar karta) |
| AzuraCast | `now_playing.song` / `station` | "🎵 Şimdi çalıyor" kartı (kapak resmi, istasyon); canlı yayın başlayınca "🔴 Canlı yayın" |

AzuraCast'te aynı şarkı (aynı `sh_id`) ikinci kez yazılmaz. Tanınmayan gövde yine 400
alır; hata metni desteklenen biçimleri sayar.

### 2. Zengin mesajlar (kartlar) ve bileşenler

Mesajın `extra` alanında (sunucu doğrular, sınırlar Discord'unkine yakın):

```json
"embeds": [{
  "title": "…", "url": "https://…", "description": "… (markdown)",
  "color": "#RRGGBB",
  "author": {"name": "…", "url": "…", "icon": "https://…"},
  "fields": [{"name": "…", "value": "…", "inline": true}],
  "image": "https://…", "thumbnail": "https://…",
  "footer": {"text": "…", "icon": "https://…"}, "ts": 1797791338000
}],
"components": [{"type": "row", "items": [
  {"type": "button", "id": "evet", "label": "Evet", "style": "primary|secondary|success|danger", "emoji": "👍", "disabled": false},
  {"type": "button", "label": "Belge", "style": "link", "url": "https://…"},
  {"type": "select", "id": "renk", "placeholder": "Seç…", "min": 1, "max": 1,
   "options": [{"label": "Kırmızı", "value": "r", "description": "…", "emoji": "🔴"}]}
]}]
```

Sınırlar: en çok 10 kart, kart başına başlık 256, açıklama 4096, 25 alan (ad 256, değer 1024),
alt bilgi 2048; toplam 6000 karakter. En çok 5 satır, satırda en çok 5 düğme ya da 1 menü,
menüde en çok 25 seçenek. Kartları ve bileşenleri yalnızca **botlar ve webhook'lar** gönderebilir
(kişiler değil). Resim adresleri `https` olmalı.

### 3. Komutlar

- **Komut menüsü:** `/` yazınca açılan liste (ad, açıklama, parametreler), yazdıkça süzülür;
  ok tuşları/Tab/Enter, telefonda dokunarak. Parametreler sırayla doldurulur; seçenekli
  parametrede seçenekler listelenir.
- **Yerleşik komutlar** (sunucu tarafında, her istemcide aynı):
  - Herkes: `/zar [yüz]`, `/yazıtura`, `/anket soru seçenek…`, `/oyun tür [@kişi]`, `/radyo`,
    `/etkinlik`, `/hatırlat süre metin`, `/durum metin`, `/me eylem`, `/shrug [metin]`,
    `/tableflip`, `/kurallar`, `/yardım`.
  - Yönetim (yetkisi olana görünür): `/at @kişi [gerekçe]`, `/yasakla @kişi [süre] [gerekçe]`,
    `/sustur @kişi süre`, `/yavaşmod saniye`, `/temizle sayı`, `/konu metin`, `/duyuru metin`.
  - IRC alışkanlıkları (`/join`, `/part`, `/msg`, `/nick`, `/away` …) çalışmaya devam eder;
    menüde Türkçe adlarıyla görünür.
- **Bot komutları** (Discord'daki "uygulama komutları"):
  - Bot `command.register {commands:[…]}` ile komutlarını kaydeder: ad (küçük harf, 1–32,
    Türkçe harf serbest), açıklama, parametreler (`string`, `integer`, `number`, `boolean`,
    `user`, `channel`, `role`; zorunlu mu, seçenekler, en az/en çok), varsayılan izin (herkes /
    bir rütbe ve üstü), kapsam (tüm sunucu ya da belirli kanallar).
  - Kullanıcı çağırınca bota `interaction.create {id, token, type: "command", name, options,
    user, channel}` gider. Bot 3 saniye içinde `interaction.reply {id, text?, embeds?,
    components?, ephemeral?}` ya da `interaction.defer {id, ephemeral?}` ("… düşünüyor")
    ile cevap verir; ertelenen yanıt 15 dakika içinde `interaction.followup`. Zaman aşılırsa
    kullanıcı "Bot yanıt vermedi" görür.
  - Düğmeye basma / menüden seçme de `interaction.create {type: "component", component_id,
    values?, message_id}` olarak bota gider; bot `interaction.update` ile mesajı değiştirebilir.
  - `ephemeral: true` yanıtı yalnızca çağıran kişi görür ("Yalnızca sen görüyorsun"), saklanmaz.
  - Aynı adı iki bot kaydederse menüde `/ad (BotAdı)` diye ayrılır; yerleşik komutun adını bot
    alamaz.
- **Panel → Komutlar:** tüm komutlar (yerleşik + botların), her biri için aç/kapat, hangi
  rütbe kullanabilir, hangi kanallarda.

### 4. Geliştiriciler için

- `docs/BOT-API.md` (Türkçe) ve `docs/BOT-API.en.md` (İngilizce): bağlanma, olaylar, mesaj
  gönderme, komutlar, etkileşimler, kartlar ve bileşenler, webhook'lar, hız sınırları, hata
  kodları, örnekler. magnup.com'da `/botlar` ve `/en/bots` sayfaları bu belgelerden üretilir.
- Küçük kütüphaneler: **Python** (`magnup.py`, yalnızca `websockets`) ve **JavaScript**
  (`magnup.js`, Node 18+ ve tarayıcı). Sunucu `/sdk/` altında sunar, site indirme verir.
- Örnek botlar (her iki dilde): selam/zar botu, anket botu (düğmeli), radyo duyuru botu.
  **Örnek botlar otomatik testte gerçek sunucuya karşı çalışır**; belgedeki kod her sürümde
  doğrulanır.

### 5. Tur 14'ten kalanlar

- **Canlı duyuru:** panelden gönderilen duyuru çevrimiçi herkese `server.announce` olayı;
  uygulamada üstte kapatılabilir şerit (sunucu rengiyle). Çevrimdışına yine özel mesaj + telefon.
- **Panel → "Gelişmiş":** ham yollar, PID, komutlar vb. varsayılan gizli; "Gelişmiş ayrıntıları
  göster" ile açılır (tarayıcı hatırlar).
- **Ses süresi:** sesli odaya giriş/çıkış kaydı (`voice_sessions`); panel genel bakışa günlük
  ses dakikası grafiği, kişi ayrıntısına toplam ses süresi.
- **Radyo:** AzuraCast webhook'u gelen istasyonda uygulamanın Radyo sayfası çalan şarkıyı ve
  kapağı gösterir.

### 6. Oyun iyileştirmeleri

- Telefonda okey ıstakası: iki katlı ıstaka (gerçek ıstaka gibi), taşlar sürüklenebilir;
  yatay ekranda tek kat.
- Satranç: ön hamle (sıra rakipteyken hamle sıraya alınır), sağ tık / uzun basışla ok ve kare
  işaretleme.
- Tavla: hamleler "Onayla" ile gönderilir, öncesinde "Geri al".
- Tekrar izleme: hamle listesi (satrançta cebirsel gösterim), listeden hamleye atlama.
- Taş-kağıt-makas ve bilgi yarışması için çizim simgeler (emoji yerine).
- Topluluk (dış) oyunları Android'de uygulamanın içinde açılır (WebView); masaüstü Linux'ta
  tarayıcıda açılmaya devam eder (Linux'ta güvenilir gömülü tarayıcı yok).

### 7. Şifreleme, ikinci aşama

- **Dosya, resim, sesli mesaj:** iki taraf da şifreliyse ek cihazda rastgele bir anahtarla
  AES-256-GCM ile şifrelenir, sunucuya şifreli bayt gider. Anahtar, ad, tür, boyut ve önizleme
  (küçük resim) şifreli mesajın içinde. Sunucu küçük resim üretemez; uygulama üretir.
- **İleri gizlilik:** Signal'in X3DH + Double Ratchet şeması, **cihaz başına**:
  - Her cihazın kimlik anahtarı (X25519 + imza için Ed25519), imzalı ön anahtar (haftalık
    yenilenir) ve tek kullanımlık ön anahtarlar sunucuda.
  - Bir mesaj, alıcının ve gönderenin diğer cihazlarının her biri için ayrı oturumla şifrelenir.
  - Her mesajda anahtar ilerler; ele geçirilen bir anahtar geçmiş mesajları açmaz.
- **Şifreli geçmiş yedeği:** cihaz, açtığı mesajları kurtarma şifresinden türetilen anahtarla
  (mevcut Argon2id) şifreleyip parça parça sunucuya yedekler. Yeni cihaz kurtarma şifresiyle
  yedeği açıp eski mesajları görür. Yedeği açmayan (şifreyi bilmeyen) biri geçmişi göremez.
- **Güvenlik numarası:** iki kişinin kimlik anahtarlarından 60 haneli numara ve QR kod;
  karşılaştırılıp "Doğrulandı" işaretlenir. Doğrulanmış kişinin anahtarı değişirse konuşmada
  uyarı çıkar.
- **Geçiş:** 1.3 tarzı (v1) mesajlar okunmaya devam eder. İki tarafın tüm cihazları yeni
  sürümdeyse v2 kullanılır; değilse v1 ile gönderilir ve konuşmada belirtilir.
- Kriptografi uygulamada `cryptography` paketiyle; protokol test vektörleri ve iki-cihaz,
  üç-cihaz, sıra dışı mesaj, kayıp mesaj testleri zorunlu.

### 8. Paketler

`paketle-*.sh`, `derle*.sh`, `magnup-guncelle.sh` (eski adları da tanır), site indirme
listesi ve belgeler yeni adlara geçer.

## Sonuç

Sürüm 1.6.0. İş planı ve durum: [TUR-15.md](../TUR-15.md).
