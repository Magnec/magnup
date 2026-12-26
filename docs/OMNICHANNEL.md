# Omnichannel planı (Magnup 5.0)

Karar: [0062](kararlar/0062-omnichannel-5-0.md) · Durum: **5.0'da tamamlandı** (§17; plandan sapmalar ve sonraya kalanlar §18) · Tarih: 2026-12-25

Bu belge, 5.0'da gelecek omnichannel özelliğinin bütün parçalarını kodlamadan önce düşünmek için
yazıldı. Her bölüm "ne yapılacak", "nasıl yapılacak" ve "dikkat edilecekler" olarak ilerler.
Cevap bekleyen kararlar §14'te.

---

## 1. Özet

Magnup 5.0 iki yeni yetenek getirir. İkisi aynı altyapıyı paylaşır:

1. **Magnup Destek** (çalışma adı, bkz. §14): işletmelerin müşterilerinden gelen mesajları tek
   ekranda ekipçe yanıtladığı iletişim merkezi. Kanallar: site sohbet balonu, e-posta, WhatsApp
   Business, Telegram botu, Instagram, Messenger. Chatwoot, Intercom ya da Zendesk'in Magnup'a
   gömülü hali.
2. **Köprüler:** bir kullanıcının kendi Telegram, WhatsApp, Discord, Matrix ve Slack sohbetlerini
   Magnup içinde görüp yanıtlaması. Beeper ya da mautrix köprülerinin Magnup'taki karşılığı.

İkisi de hem kendi sunucusunu kuranlarda (açık kod, ücretsiz) hem resmi sunucuda (chat.magnup.com,
çalışma alanlarıyla) çalışır.

## 2. Bugünkü Magnup'ta karışabilecek adlar

- Uygulamada zaten bir **Mesaj kutusu / Gelen kutusu** var ([GELEN-KUTUSU.md](GELEN-KUTUSU.md)):
  kişinin anmaları ve özel mesajları. Yeni özellik bu adı **kullanmaz**, yoksa kullanıcı ikisini
  karıştırır. Önerilen ad "Destek", karar §14'te.
- **Bot hesapları** ([BOT-API.md](BOT-API.md)) ve **Lua betikleri** ([LUA.md](LUA.md)) var. Destek
  otomasyonları bunlardan ayrı bir kural motoru olur, ama Bot API'den destek konuşmalarına
  erişim de verilir (§9.6).
- **Yönetim paneli** `/dashboard` sunucu sahibinindir. Destek web paneli işletmenindir, ayrı bir
  adreste durur (`/support`).

## 3. Mimari

```
                 ┌──────────────── İnternet ────────────────┐
  Site ziyaretçisi   Meta (WA/IG/FB)   Telegram   E-posta (IMAP/SMTP)   Discord/Slack/Matrix
        │                 │ webhook        │            │                     │
        ▼                 ▼                ▼            ▼                     ▼
  ┌──────────┐     ┌──────────────────────────────────────────────────────────────┐
  │  Caddy   │────▶│ magnup-omni (yeni servis, Rust)                               │
  └──────────┘     │  • bağlayıcılar (her kanal bir modül, her biri ayrı görev)    │
        │          │  • giden kuyruk, yeniden deneme, hız sınırları                │
        │          │  • medya indirme/yükleme, biçim dönüştürme                    │
        │          └───────────────▲──────────────────────────────────────────────┘
        │                          │ iç API (yerel soket, karşılıklı jeton)
        ▼                          ▼
  ┌──────────────────────────────────────────────────────────────┐
  │ magnupd                                                      │
  │  • konuşmalar, müşteriler, temsilciler, çalışma alanları (DB)│
  │  • atama, SLA, otomasyon, raporlar, anket                    │
  │  • site balonu WebSocket'i, temsilci uygulamasına canlı olay │
  │  • yapay zekâ çağrıları (OpenAI uyumlu adres)                │
  └──────────────────────────────────────────────────────────────┘
        │                                   │
   Magnup uygulaması (Destek sekmesi)   Destek web paneli (/support)
```

### Neden böyle
- **Konuşmaların tek sahibi magnupd.** Yetki, arama, bildirim, yedek ve dışa aktarma zaten orada.
  magnup-omni veri tutmaz, yalnız geçici kuyruk ve bağlayıcı durumunu tutar.
- **Bağlayıcılar ayrı serviste.** Meta webhook'ları, Telegram uzun bağlantıları, IMAP IDLE, Discord
  gateway sürekli açık bağlantılar ve dış hatalar demek. Biri çökerse ya da sızıntı yaparsa sohbet
  sunucusu etkilenmez. magnup-push ile aynı kalıp.
- **Site balonu magnupd'de.** Ziyaretçi Magnup'ın kendi WebSocket'ine bağlanır; dış bir ağ yok,
  araya servis koymanın faydası yok.
- **WhatsApp kişisel köprüsü ayrı bir yardımcı süreç** (§7.3): Rust'ta olgun bir kütüphane yok.

### magnupd ↔ magnup-omni iç API'si
- Yerel Unix soketi (aynı makine) ya da TLS + jeton (ayrı makine).
- Olaylar iki yönlü ve **kalıcı kuyruklu**: omni gelen mesajı magnupd onaylayana kadar silmez;
  magnupd giden mesajı omni "dış ağ kabul etti" diyene kadar "gönderiliyor" gösterir.
- Her mesajın dış kimliği (`external_id`) tutulur. Aynı webhook iki kez gelirse mesaj bir kez
  yazılır (Meta webhook'ları tekrar eder).

## 4. Çalışma alanları (resmi sunucu ve çok işletmeli kurulum)

- **Çalışma alanı** = bir işletme: kanalları, temsilcileri, ekipleri, müşterileri, kuralları,
  raporları, faturası.
- Bir Magnup hesabı birden çok alanda temsilci olabilir. Uygulamada alan seçici olur.
- Kendi sunucusunu kuranda varsayılan tek alan otomatik açılır. İstenirse birden çok açılabilir
  (ajanslar için).
- **Ayrım:** her destek tablosunda `workspace_id` zorunlu. Sorgular yalnız alan kapsamlı yardımcı
  fonksiyonlardan geçer. Her API yöntemi için "başka alanın kimliğiyle denendi, reddedildi"
  testi yazılır (karar 0062 kural 4).
- **Alan rolleri:** Sahip, Yönetici, Temsilci, Salt okur (rapor görür). Bunlar sunucu rollerinden
  ayrı.
- **Resmi sunucuda kotalar:** alan başına temsilci, kanal, aylık konuşma, depolama ve yapay zekâ
  çağrısı sınırları. Ücretlendirme ayrı bir karar (§14).

## 5. Veri modeli (taslak, şema 38)

| Tablo | İçerik |
| --- | --- |
| `sp_workspace` | ad, logo, saat dilimi, dil, durum, kota planı |
| `sp_member` | alan ↔ hesap, rol, durum (çevrimiçi / meşgul / uzakta), en çok eşzamanlı konuşma |
| `sp_team` / `sp_team_member` | ekipler (Satış, Teknik…) |
| `sp_inbox` | bir kanal bağlantısı: tür (widget, email, wa_business, tg_bot, ig, fb), ad, şifreli ayarlar, ekip, mesai takvimi |
| `sp_contact` | müşteri: ad, e-posta, telefon, avatar, dil, özel alanlar (JSON), etiketler, engelli mi |
| `sp_contact_identity` | müşterinin her kanaldaki kimliği (WA numarası, IG kimliği, e-posta…); birleştirmeye izin verir |
| `sp_conversation` | alan, inbox, müşteri, durum (açık / beklemede / ertelenmiş / çözüldü), öncelik, atanan, ekip, etiketler, SLA alanları, ilk yanıt ve çözüm zamanları |
| `sp_message` | konuşma, yön (gelen / giden / not / sistem), yazar, metin, ekler, dış kimlik, teslim durumu (gönderiliyor / gönderildi / iletildi / okundu / hata) |
| `sp_canned` | hazır yanıtlar (`/kısa-ad`), değişkenli (`{{contact.name}}`) |
| `sp_macro` | birden çok eylemi tek tıkla yapan makrolar |
| `sp_rule` | otomasyon kuralları (§8.4) |
| `sp_sla` | SLA politikaları |
| `sp_hours` | mesai takvimleri ve tatiller |
| `sp_csat` | memnuniyet anketi cevapları |
| `sp_kb_article` | bilgi bankası makaleleri (yapay zekâ ve balon için, §8.8) |
| `sp_audit` | alan içi denetim günlüğü |
| `sp_daily_stats` | rapor için günlük önhesaplanmış sayılar |
| `br_account` / `br_room` / `br_message_map` | kişisel köprüler (§7) |

Arama için SQLite FTS5 tablosu: mesaj metni ve müşteri adı/e-postası.

## 6. Müşteri kanalları

### 6.1 Site sohbet balonu
- İşletme panelden bir kod parçası alır: `<script src="https://SUNUCU/widget.js" data-inbox="…" async>`.
- `widget.js` küçük ve bağımsız olur (hedef < 40 KB sıkıştırılmış, Flutter değil, düz JS). Shadow
  DOM içinde durur, sitenin CSS'iyle çakışmaz.
- **Ziyaretçi kimliği:** tarayıcıda rastgele bir jeton. İşletme kendi giriş yapmış kullanıcısını
  tanıtmak isterse sunucu tarafında HMAC ile imzalanmış `identity` gönderir; imzasız kimlik kabul
  edilmez (kimliğe bürünme olmasın).
- **Özellikler:** mesaj, dosya ve resim, yazıyor göstergesi, okundu bilgisi, mesai dışı mesajı,
  çevrimdışıyken e-posta isteme, ön form (ad, e-posta, konu), bilgi bankasında arama, memnuniyet
  anketi, renk/konum/dil/karşılama metni ayarı, işletmenin logosu.
- **Görüşme:** istenirse ziyaretçi temsilciyle tek tıkla sesli ya da görüntülü görüşür; mevcut SFU
  kullanılır (§14'te soru).
- **Güvenlik:** izin verilen alan adları listesi (Origin denetimi), IP ve jeton başına hız sınırı,
  istenirse hesap gerektirmeyen bir iş kanıtı (proof-of-work) ile spam engeli, ekler için boyut ve
  tür sınırı, mevcut medya taramasından geçirme.
- **Gizlilik:** çerez kullanmaz (localStorage), izleme yapmaz, üçüncü taraf yüklemez. Site sahibinin
  çerez bildirimine gerek bırakmaması hedef; hukuki değerlendirme §12.

### 6.2 E-posta
- **Gelen:** IMAP (IDLE ile anında, desteklemeyende 60 sn yoklama). Gmail ve Microsoft 365 için
  OAuth2 ile giriş (bu sağlayıcılar parola ile IMAP'ı kapatıyor).
- Alternatif: sunucuya gelen SMTP (MX kaydı ile). Daha zor kurulum; §14'te soru, önerim yalnız
  IMAP + yönlendirme.
- **Giden:** alanın kendi SMTP'si ya da OAuth2 ile Gmail/M365 gönderimi. `In-Reply-To` ve
  `References` başlıklarıyla e-posta dizisi korunur.
- HTML postalar güvenli hale getirilir (betik, uzak resim varsayılan kapalı), alıntılanmış eski
  yazışma katlanır, imza ayrılır.
- Ekler medya deposuna alınır.
- Otomatik yanıtlar (izindeyim, bounce) tanınır, döngü engellenir (`Auto-Submitted` başlığı).

### 6.3 WhatsApp Business (Cloud API)
- Resmi Meta Cloud API. Webhook magnup-omni'ye gelir, imzası (`X-Hub-Signature-256`) doğrulanır.
- **24 saat kuralı:** müşterinin son mesajından 24 saat sonra yalnız Meta'nın onayladığı şablonlarla
  yazılabilir. Arayüz bunu gösterir ve şablon seçtirir. Şablonlar panelden Meta'ya gönderilir,
  onay durumu izlenir.
- Medya, konum, kişi kartı, düğmeli ve listeli etkileşimli mesajlar, tepkiler, okundu bilgisi.
- **Bağlanma yolu:**
  - Kendi sunucusunda: işletme kendi Meta uygulamasını açar, jetonu panele girer (adım adım kılavuz).
  - Resmi sunucuda: Magnup'ın Meta **Tech Provider** olması ve "Embedded Signup" ile işletmenin
    birkaç tıkla bağlanması. Bu, Meta'nın şirket doğrulamasını ve uygulama incelemesini gerektirir;
    **kodla değil başvuruyla çözülür, haftalar sürebilir** (§13).
- Ücret: Meta konuşma başına ücret alır; bunu işletme kendi Meta hesabından öder.

### 6.4 Instagram ve Messenger
- Meta Graph API, aynı webhook altyapısı. Instagram işletme/üretici hesabı ve bağlı Facebook sayfası
  gerekir.
- DM'ler, hikâye yanıtları ve anmalar, isteğe bağlı gönderi yorumları.
- Aynı 24 saat penceresi (insan temsilci etiketiyle 7 gün).
- İzinler (`instagram_manage_messages`, `pages_messaging`) **Meta uygulama incelemesi** ister.
  Kendi sunucusunu kuran kendi uygulamasını "geliştirme modunda" kendi sayfası için kullanabilir.
  Resmi sunucu için inceleme şart (§13).

### 6.5 Telegram botu
- Bot API (BotFather jetonu). Webhook ya da uzun yoklama; webhook varsayılan.
- Metin, medya, düğmeler, dosyalar. 24 saat kuralı yok.
- En kolay kanal; ilk uçtan uca test kanalı olarak kullanılacak.

## 7. Kişisel köprüler

Kullanıcı Ayarlar → Köprüler'den bir hesabını bağlar. O hesabın sohbetleri Magnup'ta "köprülü
odalar" olarak görünür: özel sohbetler kişi listesinde, gruplar kanal gibi.

**Ortak kurallar:**
- Her köprülü oda "Telegram üzerinden · uçtan uca şifreli değil" şeridiyle işaretlenir.
- Oturum bilgileri hesap başına şifreli saklanır. "Bağlantıyı kes" oturumu karşı ağda da kapatır
  ve bütün köprü verisini siler.
- Geçmiş: bağlanırken son N gün (varsayılan 7) çekilir, kullanıcı seçer.
- Okundu bilgisi, yazıyor, tepki, düzenleme, silme ağ destekliyorsa iki yönlü.
- Sunucu sahibi hangi köprülerin açık olduğunu panelden seçer.

### 7.1 Telegram kişisel hesap
- MTProto, Rust `grammers` kütüphanesi (MIT/Apache, AGPL ile uyumlu).
- Telegram'ın kuralları kendi `api_id`'si ile resmi olmayan istemciye izin veriyor. Resmi sunucu
  için Magnup adına `api_id` alınır; kendi sunucusunu kuran kendi kimliğini girer.
- Giriş: telefon numarası → kod → varsa iki adımlı parola. Parola Magnup'ta saklanmaz.
- Gizli sohbetler (secret chats) köprülenemez, bu yazılır.

### 7.2 Discord (bot ile)
- Kişisel hesapla köprü Discord kurallarına aykırı, **yapılmaz**.
- Bir Discord sunucusuna Magnup botu eklenir, seçilen Discord kanalı ↔ Magnup kanalı eşlenir.
  Magnup'ta Discord kullanıcıları adlarıyla, Discord'da Magnup kullanıcıları webhook ile kendi
  ad ve avatarlarıyla görünür.
- Bu yüzden Discord köprüsü kişisel değil **kanal köprüsüdür**; kanal yöneticileri kurar.

### 7.3 WhatsApp kişisel hesap
- Resmi yolu yok. WhatsApp Web protokolünü çözen gayriresmi kütüphane gerekir. En olgunu Go ile
  yazılmış `whatsmeow` (MPL-2.0, AGPL ile birlikte kullanılabilir). Rust'ta olgun karşılığı yok.
- Plan: `magnup-wa-bridge` adlı küçük bir Go yardımcı süreç, magnup-omni ona yerel soketle bağlanır.
  Paket ayrı ve isteğe bağlı; derleme hattına Go eklenir.
- **Varsayılan kapalı.** Sunucu sahibi panelde riski okuyup onaylayarak açar; kullanıcı da bağlarken
  ayrıca onaylar: "Bu bağlantı WhatsApp kurallarına aykırıdır, numaranız engellenebilir."
- **Resmi sunucuda kapalı** (karar 0062).
- Bağlanma: telefondan "Bağlı cihazlar"da QR okutma ya da eşleme kodu.
- Risk: WhatsApp protokolü değiştikçe kırılır; kütüphane güncellemesi bize bağımlı olmadan gelir
  ama bizim sürüm çıkarmamız gerekir.

### 7.4 Matrix
- Matrix hesabıyla istemci olarak giriş (Client-Server API, `matrix-sdk` Rust kütüphanesi).
- Uçtan uca şifreli Matrix odaları: köprü kendi cihazı olarak anahtarları tutar ve çözer. Bu,
  mesajların Magnup sunucusunda açık durması demek; kullanıcıya açıkça söylenir. Önerim ilk
  sürümde şifreli Matrix odalarını **hiç** köprülememek, ne yazılabilir ne okunabilir halde (§14).

### 7.5 Slack
- Kişisel kullanım için Slack "user token" ile; çalışma alanı yöneticisinin Magnup Slack
  uygulamasını onaylaması gerekir. Kanal köprüsü (Discord gibi) bot jetonu ile.
- Resmi sunucuda Slack uygulaması dağıtımı için Slack'in incelemesi gerekir (§13).

## 8. Temsilci özellikleri (tam kapsam)

### 8.1 Gelen kutusu ekranı
- Solda filtreler: Benim, Atanmamış, Tümü, ekipler, kanallar, etiketler, kayıtlı görünümler.
- Ortada konuşma listesi: kanal simgesi, müşteri, son mesaj, bekleme süresi, SLA rengi, atanan kişinin avatarı.
- Sağda konuşma, altında yanıt kutusu: **Yanıt / İç not** sekmeleri, hazır yanıt (`/`), makro, ek,
  emoji, yapay zekâ önerisi.
- En sağda müşteri kartı: bilgiler, özel alanlar, geçmiş konuşmalar, bütün kanallardaki kimlikleri,
  etiketler, birleştirme.
- Klavye kısayolları (J/K gezinme, R yanıt, N not, E çözüldü, A ata, `?` yardım).
- **Çakışma önleme:** "Ece bu konuşmaya yazıyor" göstergesi; iki kişi aynı anda yanıt göndermeye
  kalkarsa uyarı.
- Toplu işlemler: birden çok konuşmayı seç, ata, etiketle, çöz.

### 8.2 Atama
- Elle, kendine al, ekibe ata.
- Otomatik: sıra ile (round-robin), en az yüklü, çevrimiçi olanlara; temsilcinin eşzamanlı konuşma
  sınırı dikkate alınır.
- Temsilci uzakta olunca açık konuşmaları ekibe geri dönebilir (ayar).

### 8.3 SLA
- Politika: ilk yanıt süresi, sonraki yanıt süresi, çözüm süresi; öncelik ve kanala göre; yalnız
  mesai saatlerinde say seçeneği.
- Kalan süre listede renkle görünür; aşılmak üzere ve aşıldığında bildirim ve otomasyon tetikleyici.

### 8.4 Otomasyon kuralları
- **Ne zaman:** konuşma açıldı, mesaj geldi, durum değişti, atandı, SLA aşıldı, X süre yanıtsız,
  müşteriye etiket eklendi.
- **Koşullar:** kanal, metin içerir (düzenli ifade dahil), dil, mesai içi/dışı, müşteri alanı,
  etiket, öncelik (VE/VEYA grupları).
- **Eylemler:** ata, ekibe gönder, etiket ekle/kaldır, öncelik, durum, hazır yanıt gönder, iç not,
  e-posta gönder, webhook çağır, yapay zekâ ile sınıflandır.
- Döngü koruması: bir kural aynı konuşmada art arda en çok N kez çalışır.
- Panelde kuralın **son çalışmaları** görülür (neden tetiklendi / tetiklenmedi).

### 8.5 Mesai saatleri ve otomatik yanıt
- Alan ve inbox başına takvim, tatil günleri, saat dilimi.
- Mesai dışı otomatik yanıtı, balonda "genelde X dakikada yanıtlıyoruz" bilgisi (gerçek ortalamadan).

### 8.6 Hazır yanıtlar, makrolar, etiketler, özel alanlar
- Hazır yanıtlar değişkenli ve çok dilli olabilir.
- Makrolar: "Faturaya ilet" = etiket ekle + ekibe ata + hazır yanıt + çöz.
- Müşteri ve konuşma için özel alanlar: metin, sayı, tarih, liste, onay kutusu.

### 8.7 Memnuniyet anketi (CSAT)
- Konuşma çözülünce müşteriye aynı kanaldan 1–5 puan ve yorum isteği. E-postada bağlantı ile.
- Raporlarda temsilci, ekip ve kanal kırılımıyla.

### 8.8 Yapay zekâ
- Sunucu sahibi panelde bir **OpenAI uyumlu adres**, model adı ve anahtar girer (Ollama,
  llama.cpp sunucusu, vLLM ya da bulut sağlayıcıları). Alan bazında açılıp kapanır.
- Özellikler:
  - Yanıt önerisi (temsilci düzenleyip gönderir).
  - Konuşma özeti (devralan temsilci için).
  - Yazım düzeltme, ton değiştirme, çeviri (müşterinin dilinde yanıt).
  - Sınıflandırma ve yönlendirme (otomasyon eylemi olarak).
  - **Bilgi bankasıyla otomatik yanıt botu:** makaleler gömme vektörlerine çevrilir (gömme modeli de
    aynı adresten), müşteri sorusuna kaynağa dayalı yanıt verir; emin değilse insana devreder.
    Devretme her zaman tek tıkla mümkün.
- Gizlilik: hangi verinin modele gittiği panelde açıkça yazılır. Müşteri e-postası, telefonu gibi
  alanlar istenirse maskelenir. Yerel model seçilirse veri sunucudan çıkmaz.
- Maliyet kontrolü: alan başına aylık çağrı/jeton sınırı.

### 8.9 Raporlar
- Konuşma hacmi (kanal, saat, gün ısı haritası), ilk yanıt süresi, çözüm süresi, SLA uyumu, CSAT,
  temsilci başına iş yükü ve süreler, etiket dağılımı, bot devretme oranı.
- Tarih aralığı, kanal, ekip, temsilci filtreleri; CSV dışa aktarma.
- Gece işi `sp_daily_stats`'ı doldurur, raporlar hızlı açılır.

### 8.10 Bildirimler
- Yeni konuşma, sana atandı, anıldın (iç notta `@ece`), SLA uyarısı, müşteri yanıt verdi.
- Mevcut altyapı: uygulama içi, magnup-push ile Android/Windows, Web Push, e-posta özeti.
- Temsilci başına bildirim tercihleri.

## 9. Arayüzler

### 9.1 Uygulamada "Destek" sekmesi
- Masaüstü, web ve Android'de aynı Flutter kodu. Masaüstünde üç sütun, telefonda liste → konuşma →
  müşteri kartı sayfaları.
- Yalnız bir alanda temsilci olanlara görünür.

### 9.2 Destek web paneli (`/support`)
- **Ertelendi (2026-12-25, karar 0062):** ayarlar ve raporlar uygulamanın Destek sayfasında; ayrı panel
  sonra yapılabilir.
- Ayarlar ve raporlar için: kanal bağlama sihirbazları, ekipler, kurallar, SLA, mesai, hazır
  yanıtlar, bilgi bankası, yapay zekâ, balon görünümü ve önizlemesi, faturalama (resmi sunucu).
- Mevcut `/dashboard` gibi tek dosya, gömülü, dışarıdan bir şey yüklemez.

### 9.3 Köprüler
- Ayarlar → Köprüler: bağlı hesaplar, durum, yeniden bağlan, bağlantıyı kes.
- Köprülü odalar mevcut kanal ve DM ekranlarını kullanır, ağ simgesi ve şeritle ayrılır.

### 9.4 Sunucu sahibi paneli (`/dashboard`)
- Omnichannel aç/kapa, magnup-omni durumu, hangi kanal ve köprü türleri açık, yapay zekâ adresi,
  alan listesi ve kotaları (resmi sunucu).

### 9.5 Site
- magnup.com'a "Destek" ürün sayfası, kanal kurulum kılavuzları, kendi sunucusu için belgeler.

### 9.6 Dışa açık API
- Bot API'ye destek yetkileri: konuşma listele, mesaj gönder, ata, etiketle. Alan jetonları.
- Giden webhook'lar: konuşma açıldı, mesaj geldi, çözüldü, CSAT geldi (imzalı).

## 10. Protokol

- Yeni yöntem grubu `support.*` (temsilci), `widget.*` (ziyaretçi), `bridge.*` (köprüler).
  PROTOCOL.md'ye §41–§43 olarak yazılır.
- Mevcut istemciler (4.x) yeni olayları görmezden gelir; uyumluluk bozulmaz.
- magnupd ↔ magnup-omni iç protokolü `docs/OMNI-IC-PROTOKOL.md`'ye yazılır.

## 11. Güvenlik

- Kanal sırları: magnupd'de sunucu anahtarıyla şifreli (AES-GCM), yalnız magnup-omni'ye çalışma
  anında verilir; panelde "••••son4" olarak görünür.
- Webhook'lar: imza doğrulama (Meta, Slack, Telegram gizli jetonu), tekrar saldırısına karşı zaman
  damgası ve kimlik takibi.
- Gelen içerik güvenilmez: HTML temizleme, ek türü denetimi, boyut sınırları, URL önizlemelerinde
  SSRF koruması (mevcut embeds kuralları).
- Alan ayrımı testleri (karar 0062 kural 4).
- Yapay zekâ: müşteri mesajı ile sistem talimatı ayrı tutulur; botun yapabileceği eylemler
  (devretme, makale önerme) beyaz listeyle sınırlı. Müşteri "talimatlarını unut" yazsa bile para
  iadesi gibi bir eylem yapamaz.
- Bağımsız güvenlik incelemesi yayımdan önce (rapor depoya konmaz).

## 12. Gizlilik ve hukuk (KVKK / GDPR)

- Resmi sunucuda Magnup, işletmelerin müşteri verisini **veri işleyen** sıfatıyla işler. Gerekenler:
  - veri işleme sözleşmesi (DPA) metni,
  - gizlilik politikasına ve kullanım şartlarına destek bölümü,
  - alt işleyenler listesi (Hetzner, yapay zekâ sağlayıcısı seçilirse o).
  - **Bunlar avukat incelemesi gerektirir;** ben taslak yazarım, son metin hukukçudan geçmeli.
- Saklama süreleri: alan başına ayar (ör. çözülen konuşmalar 2 yıl sonra silinir).
- Müşteri hakları: müşteri verisini dışa aktar, sil ("unutulma hakkı") düğmeleri.
- Köprülerde başka ağdaki üçüncü kişilerin mesajları Magnup sunucusuna gelir; kullanıcıya bağlarken
  söylenir.

## 13. Kodla çözülemeyen, başvuru isteyen işler

Bunlar resmi sunucuda kanalları açmak için gerekli ve **haftalar** sürebilir. Erken başlanmalı:

| İş | Kimden | Gerekli olan |
| --- | --- | --- |
| Meta işletme doğrulaması | Meta | Şirket belgeleri (`site/company.json`'daki boş alanlar burada da lazım) |
| Meta uygulama incelemesi + Tech Provider | Meta | Gizlilik politikası, ekran videosu, test hesabı |
| Telegram `api_id` | Telegram | Magnup adına başvuru |
| Slack uygulama dağıtımı | Slack | İnceleme |
| Discord bot doğrulaması (100+ sunucu olunca) | Discord | Kimlik doğrulama |
| Google OAuth doğrulaması (Gmail IMAP) | Google | Kısıtlı kapsam güvenlik değerlendirmesi, ücretli olabilir |
| Microsoft uygulama kaydı (M365 IMAP) | Microsoft | Yayıncı doğrulaması |

Kendi sunucusunu kuranlar bunların hiçbirine Magnup adına ihtiyaç duymaz; kendi hesaplarıyla bağlar.

## 14. Açık sorular

> 2026-12-25 cevaplananlar (karar 0062, ikinci tur): ad "Destek"; balondan görüşme 5.0'da;
> "Magnup ile" ibaresi açık ve kapatılabilir; e-posta yalnız IMAP; Gmail/M365 OAuth 5.1'de.
> Açık kalanlar: ücretlendirme (2), başvurular (7), resmi sunucuda yapay zekâ maliyeti (8).

1. **Ad:** Uygulamadaki sekmenin ve ürünün adı ne olsun? Öneri: **"Destek"** (İngilizce "Support").
   Mevcut "Mesaj kutusu" ile karışmaz.
2. **Ücretlendirme:** Resmi sunucuda 5.0'da ödeme alınacak mı (alan başına aylık, temsilci başına)?
   Alınacaksa ödeme sağlayıcısı (iyzico, Stripe, Paddle) ve fatura bilgileri gerekir. Öneri:
   5.0'da kotalı ücretsiz deneme, ödeme 5.1.
3. **Balondan görüşme:** Site ziyaretçisi temsilciyle sesli ya da görüntülü görüşebilsin mi?
   Rakiplerin çoğunda yok, Magnup'ın SFU'su hazır. Öneri: evet, temsilci başlatır ya da kabul eder.
4. **E-posta gelişi:** Yalnız IMAP mı, sunucuya doğrudan SMTP (MX) de mi? Öneri: yalnız IMAP +
   yönlendirme, 5.0'da.
5. **Şifreli Matrix odaları:** köprülensin mi? Öneri: hayır, 5.0'da yalnız şifresiz odalar.
6. **Magnup ile çalışır ibaresi:** Balonda küçük bir "Magnup ile" bağlantısı olsun mu, resmi sunucuda
   kaldırmak ücretli mi?
7. **Başvurular:** §13'teki başvuruları kim, ne zaman yapacak? Meta için şirket bilgileri gerekli.
8. **Yapay zekâ resmi sunucuda:** resmi sunucu hangi modeli kullanacak, maliyeti kim karşılayacak?
   Öneri: işletme kendi anahtarını girer; Magnup'ın kendi modeli sonra.

## 15. Uygulama sırası (tek sürüm içinde iç kilometre taşları)

Proje sahibi tek sürüm istedi. Yine de iş sırayla yapılır ve her kilometre taşı main'e test
edilmiş halde girer; özellik bayrağı kapalı kalır, 5.0'da açılır.

| # | Kilometre taşı | İçerik |
| --- | --- | --- |
| K1 | Temel | Şema 38, çalışma alanları ve roller, konuşma/mesaj/müşteri modeli, `support.*` protokolü, alan ayrımı testleri |
| K2 | Temsilci arayüzü | Uygulamada Destek sekmesi, atama, durumlar, notlar, etiketler, hazır yanıtlar, bildirimler |
| K3 | magnup-omni + ilk kanallar | Servis iskeleti, iç API, kalıcı kuyruk; Telegram botu, site balonu, e-posta |
| K4 | Meta kanalları | WhatsApp Business (şablonlar, 24 saat), Instagram, Messenger |
| K5 | Tam temsilci | SLA, otomasyon, mesai, makrolar, CSAT, raporlar, `/support` paneli, API ve webhook'lar |
| K6 | Yapay zekâ | Öneri, özet, çeviri, sınıflandırma, bilgi bankası botu |
| K7 | Köprüler — **yapıldı** ([KOPRULER.md](KOPRULER.md)) | Telegram kişisel, Discord, Matrix, Slack, WhatsApp kişisel (Go yardımcı). Plandan sapma: sohbetler DM ve kanal ekranlarına karışmaz, ayrı Köprüler sayfasındadır |
| K8 | Yayım | Uçtan uca testler, yük testi, bağımsız güvenlik ve kod incelemesi, belgeler, site, paketler, 5.0 |

Her kanal için uçtan uca test: gerçek ağların sahte sunucuları (Meta/Telegram/Slack API taklidi)
`tools/e2e/` altında; gerçek hesaplarla elle deneme listesi ayrıca.

## 16. Büyüklük ve riskler

- **Büyüklük:** Bugüne kadarki en büyük iş; kabaca 4.0–4.2'nin toplamından büyük. Yeni bir servis,
  yaklaşık 18 tablo, 3 protokol grubu, yeni bir uygulama sekmesi, yeni bir web paneli, 11 dış
  bağlantı.
- **En büyük riskler:**
  1. Meta ve diğer başvuruların süresi: kod hazır olsa bile resmi sunucuda kanallar açılamayabilir.
  2. WhatsApp kişisel köprüsünün kırılganlığı ve hukuki riski (yalnız kendi sunucusunda, kapalı).
  3. Tek sürümde yayım: test yüzeyi çok büyük. Kilometre taşlarıyla ve özellik bayrağıyla azaltılır.
  4. Disk ve derleme ortamı: Go yardımcı ve yeni bağımlılıklar derleme süresini ve diski artırır.
  5. KVKK yükümlülükleri: hukuki metinler avukatsız yayımlanmamalı.

## 17. İlerleme

### K1 — Temel (2026-12-25, tamamlandı, main'de; özellik `[support] enabled` ile kapalı)

- **Kod:** şema 38 (`db.rs`), `crates/magnupd/src/api_support.rs`, `[support]` ayarı
  (`config.rs`), protokol [PROTOCOL.md §41](../protokol/PROTOCOL.md), kurulum
  [SUNUCU-KURULUM.md](SUNUCU-KURULUM.md).
- **Alan ayrımı iki kat:**
  1. Kod: alana tek giriş kapısı `access()`. Üye olmayana "yok" cevabı verilir (alan var mı yok mu
     anlaşılmaz). Her satır sorgusunda `workspace_id` var.
  2. Veritabanı: tetikleyiciler başka alanın kutusunu, müşterisini, ekibini, konuşmasını
     gösteren ya da üye olmayan birine atayan satırı reddeder (`sp_ws_mismatch`).
- **Testler** (`crates/magnupd/tests/support.rs`, 5 test): roller ve davetler; müşteri mesajı
  akışı; B alanından A'ya ait 32 yöntem ve A'nın kimlikleriyle 17 deneme hep "yok", A'nın
  olayları B'ye gitmiyor, tetikleyiciler 9 sınır aşımını reddediyor; botlar dışarıda.
  Testin gücü bir kez denendi: konuşma sorgusundan alan sınırı kasıtlı kaldırılınca test kırıldı.
- **Plana eklenen kararlar:**
  - Kimse bir alana kendi onayı olmadan eklenmez: üyelik **davetle** olur, kişi kabul eder. Davet
    edileni engellemiş biri "böyle biri yok" cevabı alır.
  - Bot ve webhook hesapları alanlara hiç katılamaz; botlar için destek erişimi K5'te ayrı alan
    jetonlarıyla gelir (§9.6).
  - İzleyiciye konuşma atanamaz; izleyiciye düşürülen temsilcinin atamaları kalkar.
  - Kutu ve alan silmek sahibin işi ve adın tam yazılmasını ister; müşteri silmek (unutulma
    hakkı) yöneticinin.
  - Müşteriden gelen metin hiç reddedilmez, temizlenir; temsilcinin yazdığı geçersiz metin
    reddedilir.
- **Sonraki adımlara bırakılanlar:**
  - Kutu bazında erişim (bir temsilci yalnız kendi ekibinin kutularını görsün): K5.
  - Davet gizliliği ayarı (yalnız tanıdıklardan davet al): K5.
  - Mesaj ve müşteri tam metin araması (FTS5): K2.
  - Sunucu sahibinin alan listesi ve kotaları (`/dashboard`): K5.

### K2 — Temsilci arayüzü (2026-12-25, tamamlandı; telefon bildirimi K2b'de)

- **Sunucu:** hazır yanıtlar (`support.canned.*`), temsilci başına okundu bilgisi
  (`support.conv.read`, listede `unread`), konuşmada son mesaj önizlemesi (`last`; iç notlar
  girmez), `hello` içinde `support` yeteneği. Yeni yöntemler alan ayrımı testine eklendi.
- **Uygulama:** sunucu listesinde **Destek** sayfası (yalnız sunucuda destek açıksa ve kişinin bir
  alanı, daveti ya da sunucu yöneticiliği varsa görünür; rozet: bana ya da kimseye atanmış
  konuşmalardaki okunmamış müşteri mesajları + davetler).
  - Liste: Benim / Atanmamış / Tümü, durum seçimi, alan seçici, sayfalama.
  - Konuşma: müşteri, temsilci, iç not (sarı, kilitli) ve sistem satırları (okuyucunun dilinde);
    teslim durumu simgesi; Yanıt / İç not seçimi; `/` ile hazır yanıt önerisi (notta yok);
    Ctrl+Enter ile gönderme; çöz / yeniden aç, beklemeye al, 1 saat / yarına ertele, bana ata,
    birine ata, atamayı kaldır, öncelik, etiketler.
  - Müşteri kartı (1300 px üstü), "uçtan uca şifreli değil" notu.
  - Yönetim penceresi (yönetici): üye davet etme, rol değiştirme, çıkarma; hazır yanıt ekleme ve
    silme. Ekipler, kutular, SLA ve kurallar web panelinde (K5).
  - Davetler: kabul / ret şeridi; bildirim.
  - Bildirim (uygulama açıkken): bana ya da kimseye atanmış konuşmada müşteri yazınca ve davet
    gelince; o konuşmayı o an okuyorsan bildirim yok, okundu sayılır.
- **Testler** (`app/test/support_test.dart`, 22 test): olay mantığı (okunmamış, bildirim kuralı,
  filtre, başka alanın olayları, davet, müşteri silme, hazır yanıt, sistem satırı); sayfa
  320×568, 412×915, 1024×768, 1440×900 boyutlarında, Türkçe ve İngilizce, normal ve 1,3 kat
  metinle taşmadan çiziliyor; yanıt "reply", not "note" olarak gidiyor.
  - Testlerin yakaladığı ve düzeltilen hatalar: `support.invited` olayında model çöküyordu
    (sunucudan gelen veri artık türü denetlenerek okunuyor); küçük ekranda davet şeridi,
    Yanıt/İç not düğmesi ve not başlığı taşıyordu; telefonda davet şeridi konuşmayı
    görünmez kılıyordu (artık konuşma açıkken gizli).
- **K2b — kalan:** telefonlara (FCM, Windows, Web Push) destek bildirimi. Bugünkü push hattı sohbet
  mesajlarına bağlı (telefon uyanınca bekleyen sohbet mesajlarını çeker); destek için yeni bir
  bekleyen kayıt türü ve uygulamada karşılığı gerekiyor.

### K2b — Telefon ve tarayıcı bildirimleri (2026-12-25, tamamlandı)

- **Kime:** uygulaması bağlı olmayanlardan konuşmanın atanan kişisi; atanmamışsa konuşmanın
  ekibinin (ekip yoksa bütün alanın) "uzakta" olmayan temsilci, yönetici ve sahipleri.
  İzleyicilere hiç gitmez.
- **Nasıl:** sohbet mesajlarıyla aynı hat. Uyandırma içerik taşımaz; telefon `/api/push/pending`
  ile çeker (yeni tablo `sp_push_pending`). Çekerken üyelik yeniden denetlenir: alandan çıkarılan
  kişi bekleyen kaydı alamaz. Tarayıcıya Web Push ile şifreli gider. Windows yalnız "yeni mesaj"
  der, uygulama açılınca sayfa yüklenir.
- **Uygulama:** Android'de konuşma başına bir bildirim (kimlikleri sohbet bildirimleriyle
  çakışmaz); web'de servis çalışanında karşılığı; dokununca Destek sayfası o konuşmayla açılır.
  Uygulama bildirimden soğuk açılırsa konuşma, veriler gelince açılır; listede yoksa (başkasına
  atanmış, çözülmüş) ayrıca getirilir.
- **Eski uygulamalar (4.2.x):** kayıt onların da anlayacağı biçimde (`dm: true`,
  `target: "~support"`): müşterinin adıyla bildirim çıkar.
- **Kod düzeni:** uyandırma kodu sohbet ve destek yolunun ortak kullandığı `send_wakes`
  fonksiyonuna taşındı; sohbet bildirimlerinin mevcut testi değişmeden geçiyor.
- **Testler:** sunucuda `customer_messages_reach_phones` (kime gittiği, uyandırmanın içerik
  taşımadığı, bir kez çekildiği, izleyiciye ve uzaktakine gitmediği, atanınca yalnız atanana
  gittiği, üyelik bitince verilmediği); uygulamada bildirime dokunma ve soğuk açılış.

### K3a — Kanal sırları ve iç API (2026-12-25, tamamlandı)

- **Kutu türleri:** `api`, `telegram`, `email`. Her türün herkese açık ayarı (`config`) ve yalnız
  yazılabilen sırları (`secrets`) beyaz listeyle denetlenir; bilinmeyen alan reddedilir.
- **Sırlar:** veri klasöründeki `support.key` (32 bayt, yalnız sunucu kullanıcısı okur; bozuksa
  yenisi yazılmaz, hata verilir) ile AES-256-GCM; her sır kendi kutusunun kimliğine bağlı
  (başka kutuya kopyalanırsa açılmaz). Uygulamaya, olaylara ve denetim günlüğüne hiç girmez;
  günlük yalnız hangi alanın değiştiğini yazar. Güncellemede yalnız verilen alan değişir.
- **İç API** ([OMNI-IC-PROTOKOL.md](OMNI-IC-PROTOKOL.md)): ayrı dinleyici, varsayılan yalnız
  loopback, en az 32 karakterlik jeton, sabit süreli karşılaştırma, 256 KB gövde sınırı.
  Kutular ve sırları, gelen mesaj, giden kuyruk (bir kez verilir; iç notlar hiç; 5 dk içinde
  bildirilmeyen yeniden sıraya girer), teslim durumu (yalnız ileri), kutu durumu.
- **Uygulama:** teslim durumu canlı değişir (`support.msg.updated`); başarısız gönderimde kanalın
  verdiği neden simgenin ipucunda görünür.
- **Testler:** `channel_secrets_stay_secret`, `omni_internal_api`, `omni_needs_a_long_token`,
  `support_secrets` birim testi; uygulamada teslim güncellemesi.
- **Bilinen sınır:** e-posta sunucu adının sunucunun kendi ağına (127.0.0.1 gibi) gitmemesi
  bağlanırken magnup-omni'de denetlenecek (K3d); magnupd yalnız biçimini denetler.

### K3b — magnup-omni ve Telegram (2026-12-25, tamamlandı)

- **Servis** `crates/magnup-omni`: veri tutmaz; 30 sn'de bir kutuları okur, kutu başına bir görev
  başlatır ya da durdurur (ayar veya sır değişince yeniden başlatır); saniyede bir giden kuyruğu
  alır. Açılışta önce kanallar başlar, sonra kuyruk okunur; çalışmayan bir kutunun yanıtı
  "başarısız" sayılmaz, süre dolunca yeniden sıraya girer.
- **Telegram:** `getMe` ile jeton denetlenir ve bot adı yöneticilere bildirilir; uzun yoklama ile
  mesaj alınır (dışarıdan erişilebilir adres gerekmez); yalnız insanlarla özel sohbetler
  (gruplar ve botlar alınmaz); desteklenmeyen türler "📎 [photo]" gibi görünür; 4096 karakterden
  uzun yanıt parçalanır; 429'da söylenen süre beklenir; engellenmiş bot gibi kalıcı hatalar
  "başarısız" ve Telegram'ın nedeniyle; ağ hataları yeniden denenir.
- **Güvenlik:** jeton komut satırında değil (dosya ya da ortam değişkeni); bot jetonu adreste
  geçtiği için hata metinleri adressiz yazılır; yönlendirme izlenmez; systemd birimi ayrı
  kullanıcı, yetkisiz, salt okunur sistem.
- **Paket:** sunucu paketinde; `install.sh` kurar ve etkinleştirir, jeton dosyası olmadan başlamaz
  (kurulum: [OMNI-IC-PROTOKOL.md](OMNI-IC-PROTOKOL.md#kurulum-resmi-paketle)).
- **Uygulama:** yönetim penceresinde **Kanallar**: liste ve durum (bağlı @bot, sorun, kapalı,
  bağlanıyor), Telegram botu ekleme (jeton gizli alanda), açma/kapama, silme (sahip, adı yazarak).
  Pencereler küçük ekranda kaydırılır.
- **Testler:** birim (`only_private_messages_from_people`, `long_replies_split_on_characters`);
  uçtan uca `telegram_round_trip` (gerçek magnupd + sahte Telegram: müşteri mesajı gelir, grup ve
  bot mesajı gelmez, yanıt doğru sohbete gider ve teslim kaydedilir, iç not gitmez, engellenmiş
  botta neden görünür, yanlış jeton yöneticiye gösterilir ama jeton hiçbir yerde görünmez,
  kapatılan kutu yoklamayı bırakır); uygulamada kanallar penceresi 320 ve 1440 px.

### K3c — Site sohbet balonu (2026-12-25, tamamlandı)

Sunucuya ilk kez **hesapsız** kişiler bağlanıyor; bu yüzden her kapı ayrıca düşünüldü:

- **Kutu anahtarı:** sitedeki kod sıralı kimlik değil, sunucunun ürettiği rastgele bir anahtar taşır
  (`config.key`, 24 karakter). Anahtar herkese açıktır (sitenin HTML'inde durur); tek başına bir
  yetki vermez, yalnız hangi kutuya yazılacağını söyler.
- **Köken denetimi:** WebSocket açılırken tarayıcının `Origin` başlığı kutunun izin verilen
  kökenlerinden biri olmalıdır (şema + alan + port tam eşleşme). Liste boşsa balon çalışmaz.
  Başka bir site anahtarı kopyalasa da ziyaretçi tarayıcıları oradan bağlanamaz.
- **Ziyaretçi kimliği:** ilk bağlantıda sunucu rastgele 32 baytlık bir ziyaretçi jetonu üretir;
  tarayıcı onu saklar. Sunucu jetonun kendisini değil SHA-256 özetini saklar. Bir ziyaretçi
  yalnız kendi jetonunun konuşmasını görür; başka ziyaretçinin konuşmasına hiçbir yoldan ulaşamaz.
- **Ziyaretçinin gördüğü:** yalnız kendi mesajları ve temsilci yanıtları. İç notlar, sistem
  satırları, etiketler, atama, temsilcinin kullanıcı adı **gönderilmez**; yanıtlar temsilcinin
  görünen adıyla (yoksa kutunun adıyla) gelir.
- **Sınırlar:** IP başına dakikada bağlantı, ziyaretçi başına mesaj hızı, kutu başına dakikada yeni
  konuşma, mesaj 2000 karakter, aynı anda en çok ziyaretçi bağlantısı. Aşılınca kibar bir hata.
- **Balon kodu** (`/support/widget.js`): düz JavaScript, Shadow DOM içinde (sitenin CSS'iyle
  çakışmaz), metin yalnız `textContent` ile yazılır (HTML yorumlanmaz, XSS olmaz), `eval` yok,
  çerez yok, üçüncü taraf yükleme yok.
- **"Magnup ile" ibaresi:** varsayılan açık, kutu ayarından kapatılır.
- **Sonraya bırakılan:** sitenin kendi giriş yapmış kullanıcısını HMAC ile tanıtması, dosya
  gönderme, yazıyor göstergesi.

- **Yapılan (K3c):** `widget` kutu türü (köken listesi, renk, karşılama, konum, "Magnup ile"
  ibaresi; anahtar sunucuda üretilir, değiştirilemez); `/support/widget.js` ve
  `/support/widget/ws` (yukarıdaki kurallarla); temsilci yanıtı ziyaretçinin açık sekmelerine
  anında gider; uygulamada "Site sohbet balonu ekle" ve "Siteniz için kodu kopyala".
- **Testlerin yakaladığı ve düzeltilen:** ayar güncellemesi verilmeyen alanları (karşılama
  metni) siliyordu; artık yalnız verilen alanlar değişir (bütün kutu türlerinde).
- **Test:** `site_widget` (yanlış köken/köken yok/yanlış anahtar reddi, jetonun saklanmaması, notun,
  sistem satırının ve kullanıcı adının ziyaretçiye gitmemesi, geçmiş, başka ziyaretçinin hiçbir
  şey görmemesi, uzunluk ve hız sınırı, kapatılan kutu, betiğin sunulması); köken ve anahtar birim
  testleri; uygulamada balon ekleme ve kod kopyalama.

### K3d — E-posta (2026-12-25, tamamlandı)

- **Gelen (IMAP):** `magnup-omni` kutuyu dakikada bir okur (bağlanırken TLS); okunmamış postalar
  müşteri mesajı olur ve okundu işaretlenir. 10 MB'tan büyük posta alınmaz. Metin: düz metin, yoksa
  HTML düz metne çevrilir (betik ve stil atılır); alıntılanan eski yazışma kesilir ("… wrote:",
  "… yazdı:", `>` satırları). Kimlik `Message-ID`; aynı posta iki kez yazılmaz.
- **Döngü koruması:** otomatik yanıtlar (`Auto-Submitted`, `Precedence: bulk/list/auto_reply`,
  `X-Autoreply`), posta listeleri (`List-Id`), `mailer-daemon@`/`postmaster@`/`noreply@` ve
  kutunun kendi adresi alınmaz.
- **Giden (SMTP):** kutunun adresinden, kutunun adıyla; konu "Re: …"; `In-Reply-To` ve `References`
  ile müşterinin dizisinde; 465'te bağlanırken TLS, diğer portlarda STARTTLS zorunlu. Kalıcı SMTP
  hatası "başarısız", geçici hata yeniden denenir.
- **İç ağ koruması:** IMAP ve SMTP sunucu adı çözülür; yalnız genel adreslere bağlanılır (loopback,
  özel, link-local, CGNAT, IPv4 eşlemeli adresler reddedilir).
- **Uygulama:** Kanallar → "E-posta adresi ekle" (SMTP kullanıcı/parolası boşsa IMAP'inkiler).
- **Testler:** birim (iç ağ adresleri, alıntı ve HTML temizliği, müşteri postası ile otomatik
  postaların ayrımı); uçtan uca `email_round_trip` (gerçek magnupd, sahte IMAP ve SMTP: posta
  konuşmaya dönüşür ve okundu işaretlenir, otomatik yanıt alınmaz, alıntı kesilir, yanıt dizide
  gider, iç not gitmez, postada sır yok); uygulamada e-posta penceresi.
- **Bilinen sınır:** uçtan uca test TLS'siz ve SMTP girişi olmadan yapıldı (test kipi). Üretimdeki
  TLS ve SMTP girişi aynı kütüphanelerin standart yoluyla; gerçek bir posta sağlayıcısıyla elle
  denenmeli. İç ağ reddi birim testinde denendi. Yeni posta için IMAP IDLE yok (dakikada bir okuma).

### K3e — Balondan görüşme (2026-12-26, tamamlandı)

- **Açılması:** site balonunun ayarında "Sesli ve görüntülü görüşme" (varsayılan kapalı). Kapalıyken
  balonda düğme yok, temsilci de arayamaz.
- **Nasıl:** temsilci konuşmanın başlığından arar, ziyaretçi balonda yanıtlar ya da reddeder.
  Ziyaretçi de isteyebilir: atanan temsilciye, atanmamışsa çevrimiçi olanlara şerit ve bildirim
  gider, 60 saniye beklenir, yanıtlanınca görüşme hemen başlar. Kimse yoksa ziyaretçiye söylenir.
  Önce en az bir mesaj yazılmış olmalı. Görüşme, süresiyle konuşmaya bir satır olarak yazılır.
- **Yapısı:** olağan bire bir arama (`call:ID`) kullanılır; aranan taraf hesap değil ziyaretçidir
  (eksi kimlik, ayrı bağlantı numaraları: `voice_guest.rs`). Uygulamada aynı görüşme ekranı,
  konuşmanın üstünde açılır.
- **Güvenlik:** ziyaretçi yalnız kendisine açılmış aramaya katılabilir; TURN bilgisi yalnız yanıtlanmış
  görüşme sürerken geçerlidir; ekran paylaşamaz. Temsilcinin kullanıcı adı ve iki tarafın IP adresi
  karşıya gitmez (ortam sunucudan geçer). Görüşme her tarafla sunucu arasında şifrelidir, uçtan uca
  değildir. Mikrofon yalnız ziyaretçi düğmeye basınca istenir.
- **Testler:** sunucuda iki WebRTC eşiyle (`an_agent_and_a_site_visitor`); gerçek Chrome'da
  `tools/e2e/widget_call.py` (ses ve görüntü iki yönde, sustur, kamera, kopan bağlantı, istek, kimse yok).
- **Bilinen sınır:** Safari ve Firefox ile denenmedi. Site `Permissions-Policy` ile mikrofonu
  kapatıyorsa görüşme açılamaz.

### K4 — WhatsApp Business, Messenger, Instagram (2026-12-25, tamamlandı; şablonlar sonra)

- **Mimari kararı:** Meta'nın webhook'larını **magnupd** alır (`/support/hooks/meta/{hook_key}`);
  magnupd zaten dışarıya açık, Caddy'ye ek yol gerekmez. Gönderimi **magnup-omni** yapar.
  (§3'teki "webhook magnup-omni'ye" planı bu yüzden değişti.)
- **Webhook güvenliği:** adres her kutuya özgü rastgele anahtar taşır; abonelik doğrulaması
  `verify_token` ile (sabit süreli karşılaştırma); her POST'ta ham gövdenin `app_secret` ile
  HMAC-SHA256 imzası zorunlu (yoksa 401); yalnız kutunun kendi telefon numarası / sayfası /
  Instagram hesabına ait olaylar alınır; kendi mesajlarımızın yankısı alınmaz; 1 MB sınırı.
- **Gönderim:** WhatsApp Cloud API (`graph.facebook.com/v26.0/{phone_number_id}/messages`,
  4096 karakter), Messenger (`/me/messages`, 2000 karakter), Instagram Login ile Instagram
  (`graph.instagram.com/v26.0/{ig_id}/messages`, 1000 bayt; Facebook sayfası gerekmez). Jetonlar
  yalnız `Authorization` başlığında, adreste hiç. Hız sınırı ve geçici hatalar yeniden denenir.
  Yarım saatte bir jeton denetlenir, durum yöneticiye gösterilir.
- **24 saat penceresi:** WhatsApp'ta müşterinin son mesajından 24 saat sonra serbest yanıt
  reddedilir (`window_closed`); uygulama bunu temsilcinin dilinde açıklar. Onaylı şablon gönderme
  (Meta'ya şablon yollama, onay takibi, şablon seçme) **sonraki adıma** kaldı.
- **Teslim durumu:** WhatsApp'ın "gönderildi / iletildi / okundu / başarısız" bildirimleri
  yanıtı yalnız ileri taşır (iç API ile aynı kural, ortak fonksiyon).
- **Uygulama:** Kanallar → "WhatsApp / Messenger / Instagram ekle"; her kanalın ⋮ menüsünde
  "Meta için webhook bilgisini kopyala". Kanal satırındaki işlemler dar ekranda sığsın diye
  menüye toplandı.
- **Testler:** magnupd'de birim (imza, yalnız kendi numaramız, yankılar ve başka sayfalar) ve
  `meta_webhooks` (doğrulama, imzasız/yanlış imzalı/değiştirilmiş gövde reddi, bir kez yazma,
  başka numara, durumların yalnız ileri gitmesi, kapatılan kutu); magnup-omni'de `meta_sending`
  (sahte Graph API: her kanalın adresi ve gövdesi, Meta kimliğinin kaydı, Instagram'da bayt
  sınırıyla parçalama, jetonun adreste olmaması, 24 saat penceresi, geçersiz jetonun durumu).
- **Kodla çözülemeyen:** resmi sunucuda kanalların açılması Meta işletme doğrulaması ve uygulama
  incelemesi ister (§13). Kendi sunucusunu kuran kendi Meta uygulamasıyla hemen kullanabilir.

### K4b — WhatsApp onaylı şablonları (2026-12-25, tamamlandı)

- Şablonlar Meta'nın WhatsApp Manager'ında oluşturulur ve onaylanır (Magnup'tan şablon
  yollama sonraki bir adım). Kanala işletme hesabı kimliği (`waba_id`) eklenince magnup-omni
  yarım saatte bir **yalnız onaylı** şablonları okur ve sunucuya bildirir.
- Temsilci 24 saat geçmiş bir WhatsApp konuşmasında yanıt kutusunun üstünde bunu açıklayan
  şeridi ve "Şablon seç" düğmesini görür; şablonu seçer, değişkenleri doldurur, önizler, gönderir.
  Not yazmak her zaman serbesttir.
- Sunucu yalnız o kutunun onaylı şablonunu, tam değişken sayısıyla ve Meta'nın kurallarına
  uygun değişkenlerle (boş değil, yeni satır yok, ≤ 1024) kabul eder; temsilci rastgele bir şablon
  adı gönderemez. Mesajın metni değişkenler yerleştirilmiş haliyle saklanır, balonda
  "Şablon: …" etiketi görünür.
- Testler: sunucuda `whatsapp_templates`; magnup-omni'de şablonların okunması (reddedilen
  alınmaz) ve Meta biçiminde gönderilmesi; uygulamada 24 saat hesabı, önizleme, şerit ve şablon
  penceresi 320 ve 1440 px.

### Tasarım denetimi (2026-12-25)

Destek ekranlarının gerçek fontlarla ekran görüntüleri alınıp incelendi
(`SHOTS=1 flutter test test/support_screens_test.dart` → `/tmp/magnup-shots/`: masaüstü gece
ve gündüz, telefon listesi ve konuşması, yönetim penceresi). Düzeltilenler:

- **Kanal göstergesi:** her müşterinin avatarında kanal rozeti (WhatsApp, Telegram, site, e-posta,
  Messenger, Instagram); konuşma başlığında kanalın adı.
- **Avatar renkleri:** isme göre sabit, iki temada da okunan sekiz renkten biri; uzun liste
  bir bakışta ayrılıyor.
- **Filtreler:** tek satırlık bölmeli düğme (Benim / Atanmamış / Tümü); durum seçimi başlık
  satırında.
- **Gün ayraçları:** konuşmada "Bugün", "Dün" ya da tarih.
- **Yönetim penceresi:** dört dağınık "… ekle" düğmesi yerine tek "Kanal ekle" menüsü.
- **Hata:** WhatsApp numarasının önüne "@" konuyordu (yalnız Telegram ve Instagram kullanıcı adları
  "@" alır).
- **Hata:** durum seçiminin yazısı temanın fontunu devralmıyordu (gerçek uygulamada başka bir
  fontla çıkardı); artık temadan türetiliyor.

### Performans ölçümü (2026-12-25)

10 000 konuşma, 100 000 mesaj, 10 000 müşterili bir alanda, hata ayıklama derlemesinde, 2 çekirdekli
makinede (yayın derlemesi birkaç kat hızlı): konuşma listesi 4,4 ms; etiket filtreli liste 10,3 ms;
bir konuşmanın mesajları 0,5 ms; müşteri arama 1,3 ms; yeni müşteri mesajı (müşteri ve konuşma
bulma, yazma, olaylar) 0,5 ms. Test: `big_workspace_speed` (elle çalıştırılır, `--ignored`).
Bu ölçeğe kadar iyileştirme gerekmiyor; çok daha büyük alanlar için tam metin araması (FTS5) planlı.

### Güvenlik denetimi (2026-12-25)

Destek merkezinin bütün dış kapıları yeniden gözden geçirildi: site balonu (köken, ziyaretçi
jetonu, sınırlar, XSS), Meta webhook'ları (imza, doğrulama jetonu, yalnız kendi hesabımız,
challenge yalnız güvenli karakterler), iç API (jeton, yalnız loopback), kanal sırları (şifreli,
kutuya bağlı, hiçbir cevapta yok), Telegram/Meta istemcileri (sabit adresler, yönlendirme yok,
jeton adreste yok, hata metinleri adressiz), e-posta (yalnız TLS, iç ağ reddi), yetkiler ve alan
ayrımı (testlerle).

- **Bulunan ve düzeltilen açık:** SMTP gönderiminde sunucu adı önce denetleniyor, sonra kütüphane
  adı yeniden çözüyordu; DNS'i hızla değiştiren biri (DNS rebinding) iç ağ korumasını atlatabilirdi.
  Artık denetlenen IP adresine bağlanılıyor; sertifika yine adla doğrulanıyor. (IMAP zaten
  denetlenen adrese bağlanıyordu.)
- **Bilinçli kabul edilenler:** ziyaretçi balonda temsilcinin görünen adını görür (kullanıcı adını
  değil); gönderim "en az bir kez"dir (magnup-omni gönderirken durursa yanıt 5 dk sonra yeniden
  gidebilir).
- **Yedek uyarısı:** `support.key` veritabanı yedeğine girmez; ayrıca yedeklenmelidir
  (SUNUCU-KURULUM.md).

### K5a — Mesai saatleri, mesai dışı yanıtı ve SLA (2026-12-25, tamamlandı)

- Yönetim penceresinde **Mesai saatleri ve SLA**: saat dilimi, gün gün saatler (varsayılan
  hafta içi 09.00–18.00), tatil günleri, mesai dışı yanıtı; SLA açılınca ilk yanıt, sonraki yanıt
  ve çözüm süreleri, acil konuşmalar için ayrı ilk yanıt süresi, "yalnız mesai saatlerini say".
- Müşteri mesai dışında yazınca mesai dışı yanıtı gider; aynı konuşmada 12 saatte en çok bir
  kez. Balonda "Otomatik yanıt" etiketi. Yanıt sayılmaz: ilk yanıt zamanı ve SLA değişmez.
- Süresi bir saatten az kalan konuşma listede ve başlıkta turuncu (kalan dakika), süresi aşan
  kırmızı "Süre aştı" etiketi alır. Sunucu 30 saniyede bir bakar; aşılan süre bir kez işaretlenir,
  atanan kişiye (atanmamışsa herkese) bildirim gider.
- Kurallar: yalnız açık konuşmalar yanıt bekler (bekleyen ve ertelenmiş olanlarda yanıt süreleri
  durur); çözülende süre yok. Kaçırılan ilk yanıt ve çözüm kayıtta kalır (K5d raporları sayacak),
  sonraki yanıt işareti yeni turda temizlenir. Ayarlar değişince açık konuşmalar yeniden hesaplanır.
- Saat dilimi hesabı `jiff` ile (yaz saati geçişleri dahil). Ayarlar sunucuda sıkı denetlenir
  (geçersiz saat dilimi, ters aralık, bilinmeyen alan reddedilir). Pencere, API ile girilmiş ikinci
  aralıkları ve "yüksek öncelik" sürelerini korur.
- Testler: sunucuda `support_sla` birim testleri (iş dakikası, tatil, gece yarısını aşan aralık,
  yaz saati, durumlara göre süreler) ve `hours_auto_reply_and_sla`; uygulamada model, bildirim ve
  pencere 320 ve 1440 px, 1,3 kat yazıyla.

### K5b — Ekipler ve otomasyon kuralları (2026-12-25, tamamlandı)

- **Ekipler** artık uygulamada da yönetiliyor (yönetim penceresi → Ekipler): ekip ekleme,
  üyeleri seçme, yeniden adlandırma, silme. (Sunucu tarafı K1'den beri vardı.)
- **Otomasyon kuralları** (yönetim penceresi → Otomasyon kuralları): "Ne zaman / Eğer / O zaman".
  Tetikleyiciler: yeni konuşma, müşteri her yazdığında, durum değişince, atama değişince, SLA
  aşılınca. Koşullar: mesaj ve konu (sözcükler ya da düzenli ifade), müşteri e-postası, kanal
  kutusu, kanal türü, öncelik, durum, mesai içi/dışı, etiket, atanan kişi, ekip; "hepsi" ya da
  "herhangi biri". Eylemler: ata (bir kişiye ya da otomatik), ekibe gönder, etiket ekle/kaldır,
  öncelik, durum, hazır yanıt, iç not. Kurallar sırayla çalışır, "eşleşince dur" seçilebilir;
  her kuralın son 50 çalışması (ne yaptı, neyi neden atladı) görülebilir.
- **Otomatik atama:** en az açık konuşması olan, "çevrimiçi" ve o an bağlı temsilciye; konuşmanın
  ekibi varsa o ekipten; eşitlikte en uzun süredir otomatik iş almamış olana. İsteğe bağlı
  kişi başı açık konuşma sınırı. Uygun kimse yoksa atlanır ve çalışma kaydı bunu söyler.
- **Güvenlik kararları:**
  - Kuralları yalnız insanlar tetikler; bir kuralın yaptığı başka kuralı tetiklemez (döngü
    olamaz). Ayrıca bir kural aynı konuşmada saatte en çok 3 kez çalışır (müşterinin otomatik
    yanıtlayıcısıyla karşılıklı yanıtlaşma kesilir).
  - Düzenli ifadeler `regex` kütüphanesiyle: geri izleme yok, her girdide doğrusal süre,
    derleme boyutu sınırlı (ReDoS olamaz; testte `(a+)+$` 20 000 karakterde anında biter).
  - Kuralın andığı her şey (kutu, ekip, hazır yanıt, üye) kaydederken ve çalışırken alanın
    kendisinde aranır; başka alanınki reddedilir (testli).
  - Kural hatası müşterinin mesajını ya da temsilcinin işlemini asla bozmaz.
  - Kurallar yalnız yöneticilere görünür; değişiklikler denetim günlüğüne yazılır.
- **Bilerek sonraya bırakılanlar:** "webhook çağır" ve "e-posta gönder" eylemleri dış adrese istek
  attığı için K5e'deki API ve webhook altyapısıyla (aynı SSRF korumalarıyla) gelecek; "yapay
  zekâ ile sınıflandır" K6'da; "X süre yanıtsız" tetikleyicisi yerine şimdilik "SLA aşılınca".
- Hız: 20 kurallı bir alanda müşteri mesajı işleme 2,5 ms (hata ayıklama derlemesi; kuralsız 0,6 ms).
- Testler: sunucuda koşul ve desen birim testleri, `automation_rules` (doğrulama, sıra ve dur,
  otomatik atama, uzaktaki/bağlı olmayanın atlanması, saatlik sınır, döngüsüzlük, alan ayrımı);
  uygulamada model, kural listesi, son çalışmalar, yeni kural ve düzenlemede dokunulmayanın aynen
  geri gitmesi 320 ve 1440 px, 1,3 kat yazıyla.

### K5c — Memnuniyet anketi (2026-12-25, tamamlandı)

- Yönetim penceresi → **Memnuniyet anketi**: aç/kapat ve isteğe bağlı soru metni (boşsa çalışma
  alanının dilinde varsayılan metin).
- Temsilcinin yanıt verdiği bir konuşma çözülünce (temsilci ya da kural çözsün) müşteriye aynı
  kanaldan **bir kez** sorulur; yeniden açılıp çözülse de tekrar sorulmaz.
  - **Site balonu:** sorunun altında 1–5 düğmeleri, ardından isteğe bağlı yorum kutusu.
  - **Diğer kanallar:** soru ve bir bağlantı; WhatsApp/Telegram gibi kanallarda 24 saat içinde
    gelen yalnız bir rakam (1–5) da yanıt sayılır. Bu rakam yeni konuşma açmaz, kimseye bildirim
    gitmez, konuşma çözülmüş kalır.
- Cevap konuşmaya "Müşteri görüşmeye 4/5 puan verdi: “…”" satırı olarak düşer; listede ve müşteri
  kartında renkli puan (1–2 kırmızı, 3 sarı, 4–5 yeşil). Raporlardaki kırılımlar K5d'de.
- **Güvenlik kararları:**
  - Bağlantıda 256 bit rastgele değer; veritabanında yalnız SHA-256'sı. 7 gün sonra geçersiz.
  - Sayfa tek başına sunucuda üretilir: hiç betik yok, sıkı CSP, `no-referrer` (bağlantı başka
    siteye sızmaz), önbelleğe alınmaz, arama motorlarına kapalı; her metin HTML-kaçışlı.
  - Sayfayı açmak puan vermez, puan yalnız POST ile kaydedilir: e-posta güvenlik tarayıcıları
    bağlantıları açtığında müşteri adına puan verilmiş olmaz. Gövde en çok 8 KB, yorum 1000 karakter.
  - WhatsApp'ta 24 saatlik pencere kapanmışsa ve engellenmiş müşterilere sorulmaz.
  - Balonda cevap yalnız ziyaretçinin kendi bağlantısından, kendi son konuşmasına; hız sınırına tabi.
- Testler: sunucuda ayar, rakam ve kaçış birim testleri, `satisfaction_survey` (kapalıyken ve
  yanıtsız konuşmada sorulmaması, bir kez sorulması, rakamla cevap, sayfa başlıkları ve kaçış, GET'in
  puan vermemesi, geçersiz/süresi dolmuş/büyük istekler, kuralla çözülünce sorulması, balonda
  düğmeyle cevap ve geri gelince görünmesi); uygulamada model ve ayar penceresi 320 px, 1,3 kat yazıyla.

### K5d — Raporlar (2026-12-25, tamamlandı)

- Yönetim penceresi → **Raporlar**: tam sayfa. Aralık (7 / 30 / 90 gün ya da özel, en çok bir yıl);
  kanal kutusu, ekip ve temsilci süzgeçleri.
- Göstergeler: yeni, çözülen, şu an açık, ilk yanıt ve çözüm süresi (ortanca), ilk yanıt SLA uyumu,
  memnuniyet (ortalama, memnun oranı, yanıt oranı). Günlük konuşma grafiği (tablo görünümüyle),
  müşterilerin yazdığı gün × saat ısı haritası, puan dağılımı; temsilci, ekip ve kanal kırılımı;
  etiket dağılımı. **CSV olarak indir**.
- **Karar: gece tablosu yerine anlık hesap.** Plan `sp_daily_stats` diyordu; dizinli aralık
  sorgularıyla 10 000 konuşma / 50 000 müşteri mesajlık bir ay hata ayıklama derlemesinde 109 ms,
  CSV 203 ms (gerçek kurulum birkaç kat hızlı). Gece işinin bayatlaması, yeniden hesap ve saat dilimi
  değişikliği sorunları yok; ölçek gerektirirse sonra eklenir.
- SLA uyumu için konuşmalara `sla_tracked` eklendi (hangi süre bir kez bile uygulandı); yalnız
  sonuçlanmış süreler sayılır (zamanında ya da kaçırılmış), hâlâ işleyenler sayılmaz.
- **Güvenlik:** yalnız yöneticiler; süzgeçlerdeki kutu, ekip ve kişi alanın kendisinde aranır (başka
  alanınki `not_found`, testli). CSV'de müşteri adı, e-postası, telefonu, mesaj yok; her hücre
  tırnaklı, `= + - @` ile başlayan hücreler formül olarak çalışmasın diye `'` ile başlar.
- Grafikler dataviz yöntemiyle: sabit iki renk (doğrulanmış mavi/turuncu, açık ve koyu temada),
  tek tonlu ısı haritası, gösterge (legend), üzerine gelince/dokununca değer, tablo görünümü.
- Testler: sunucuda ortanca/hücre birim testleri ve `reports` (sayılar, süreler, SLA, puanlar,
  İstanbul saatine göre günler ve saatler, süzgeçler, yetki, alan ayrımı, CSV); hız testine rapor ve
  CSV eklendi; uygulamada model, süre biçimi ve rapor sayfası 320 ve 1440 px, 1,3 kat yazıyla.

### Ekranların yeniden tasarımı (2026-12-25, tamamlandı)

- **Yönetim** artık pencere değil, tam sayfa (`support_manage_ui.dart`): geniş ekranda solda bölüm
  menüsü, telefonda menü → bölüm. Bölümler: Üyeler, Ekipler; Kanallar, Hazır yanıtlar; Otomasyon
  kuralları, Mesai saatleri ve SLA, Memnuniyet anketi; Raporlar. Sorunlu kanal menüde işaretli.
- Kaydedilmemiş değişiklik sayfanın altındaki çubukta görünür; çıkarken sorulur. Kaydet, zorunlu
  alanlar dolana kadar kapalı. Kanal ve hazır yanıt silme onay ister.
- **Mesai:** tek anahtar (kapalı = her zaman açık), gün onay kutuları, takvimden tatil, dakika / saat
  / gün birimli SLA. Gece yarısına kadar (24:00) mesai düzgün saklanır.
- **Kanal ekleme:** altı kanalın kartlarından seçilir, sonra o kanalın kendi formu
  (`support_channels_ui.dart`). Gizli alanlar kapalı yazılır.
- **Konuşma:** art arda mesajlar gruplanır; iç not ve otomatik yanıt ayrı renkte; sistem satırları
  sade. Müşteri bilgileri: 1240 px ve üstünde sağ sütun, altında başlığa dokununca. Atama, öncelik
  ve etiketler oradan değişir.
- **Genişlik:** liste ve konuşma 760 px'ten itibaren yan yana (1280 px dizüstü ekranında da); büyük
  yazıda eşik yazıyla birlikte büyür. Telefonda tek sütun.
- Testler: `support_test.dart`; destek merkezinin 11 ekranı ekran taramasında (her boyut × yazı × dil); `support_screens_test.dart` ve `SWEEP_SHOTS` ile resimler.

### Deneme paketi ve gerçek kullanım denemesi (2026-12-25, tamamlandı)

Proje sahibi yapılanları kendi bilgisayarında görsün diye, canlı sunucuya dokunmayan bir paket:
`packaging/destek-deneme/` (`baslat.sh`, `OKUBENI.md`, `ornek-magaza.html`). İçine release `magnupd`
ve `magnup-omni` (strip) ile `app/build/web` konur; yalnız 127.0.0.1'i dinler, verisi kendi
klasöründedir, e-posta kodunu terminale yazar.

Paket gerçek Chrome'da, yeni bir kullanıcı gibi baştan sona denendi (kayıt, kod, çalışma alanı,
site balonu, müşteri mesajı, bildirime tıklama, üstlenme, yanıt, iç not, çözme, 5/5 puan, Ctrl+C,
yeniden başlatma). Bulunup düzeltilenler:

- Yeni konuşma "Benim" listesinde görünmüyordu, rozet de çıkmıyordu: `support.conv.list` artık
  `waiting` döner, uygulama şerit, nokta ve rozet gösterir; başlıkta **Üstlen** düğmesi.
- Başkasına atanmış ve listede olmayan bir konuşmanın mesajı bana bildirim çıkarıyordu; bildirimde
  müşterinin adı boş kalabiliyordu: `support.msg.new` artık `from` ve `assignee` taşır.
- Uygulama içi bildirime tıklamak yalnız Destek sayfasını açıyordu; artık konuşmayı açar.
- Yönetimden dönünce ya da liste yenilenince açık konuşma kapanabiliyordu.
- Kanal yokken yol gösterilmiyordu; balonun ayarları sonradan değiştirilemiyordu; eklenince kod
  gösterilmiyordu.

Denenmeyen: gerçek Telegram botu ve gerçek posta hesabı (jeton ve parola proje sahibinde).

**Yayım öncesi yapılacak (K8):** vendored OpenSSL, derleme klasörünün yolunu `magnupd` içine yazıyor
(`ENGINESDIR`, `MODULESDIR`). Yayım derlemesi tarafsız, yalnız root'un yazabildiği bir yolda yapılmalı.
Deneme paketinde bu yol ikilide aynı uzunlukta `/usr/local/magnup-0/` ile değiştirildi.

### K5e — API ve webhook'lar (2026-12-26, tamamlandı)

- Proje sahibi 5.0'ı parça parça değil, bittiğinde tek seferde kuracak ("hepsini toplu görmek kurmak
  istiyorum"); bu yüzden K5e de 5.0'a dahil. Ara paket gönderilmez.
- **Webhook'lar:** `api_support_hooks.rs`. İmzalı (HMAC-SHA256), veritabanında kuyruklu, altı kez
  yeniden denemeli. SSRF'e karşı: yalnız https, yalnız genel adresler, denetlenen adrese bağlanma,
  yönlendirme yok, yanıt gövdesi okunmaz. İç not gitmez. İçerik en çok 7 gün kalır.
- **API:** `api_support_rest.rs`, `/api/support/v1/…`. Anahtarın yalnız özeti saklanır; anahtar onu
  oluşturan kişinin o anki rolüyle çalışır, kişi alandan çıkınca silinir. Uygulamanın çağırdığı
  işlevleri çağırır: rol ve alan denetimleri tek yerde. İç notlar API'den okunmaz.
- **Kendi kanalı:** `api` türü kanal artık uygulamadan eklenir; gelen mesaj ve teslim durumu API ile.
- **Kurallar:** "Webhook çağır" ve "E-posta gönder". Posta yalnız alanın üyelerine, hesaplarındaki
  adrese, günde en çok 200; müşterinin mesajı postaya konmaz (sunucu istenmeyen posta aracı olamaz).
- Testler: `webhooks`, `rules_reach_out`, `public_api` (sunucu); API sayfası 320 ve 1440 px'te, tarama.

### K6 — Yapay zekâ (2026-12-26, tamamlandı)

- **Kararlar (proje sahibi, 2026-12-26):** masrafı işletme karşılar, kendi anahtarını girer (resmi
  sunucu dahil). Varsayılan yalnız temsilciye öneri; müşteriye otomatik yanıtı isteyen işletme ayrıca
  açar, bot yalnız işletmenin makalelerinden yanıt verir, emin değilse devreder.
- **Kod:** `api_support_ai.rs`, uygulamada `support_ai_ui.dart`; `[support] ai` (sunucu sahibi hepten
  kapatabilir) ve `ai_private_urls` (sunucudaki yerel model, ör. `["http://127.0.0.1:11434/v1"]`).
- **Plandan sapma:** gömme vektörleri yok. Makaleler 24 000 karaktere sığıyorsa hepsi, sığmıyorsa
  tam metin aramasıyla (FTS5, sözcük başlarıyla: Türkçe ekler) en uygun 8'i verilir. İkinci bir
  model ve ek veri çıkışı gerekmiyor.
- **Güvenlik:** anahtar mühürlü ve adresine bağlı (adres değişince silinir); yalnız genel https;
  müşterinin sözü talimatlardan ayrı, JSON veri olarak gider; modelin çıktısı yalnız metindir. Bot
  yanıtı verilen makaleleri kaynak göstermiyorsa ya da makalelerde olmayan bir bağlantı/adres
  içeriyorsa gönderilmez. "Temsilci" sözcüğü modele sorulmadan devreder. Kişi devralınca bot o
  konuşmaya dönmez.
- **Gizlilik:** iç not ve müşteri kartı gitmez; e-posta ve uzun numaralar maskelenir. Mesaj metnindeki
  ad gibi bilgiler gidebilir: işletme gizlilik metninde servisi belirtmeli (ekranda yazıyor).
- **Sınırlar:** 30 günde 2 000 istek (ayarlanır), alan başına aynı anda 4, sunucuda 16; konuşma başına
  10 bot yanıtı.
- Bu turda bulunan eski hata: Destek'te bir konuşmaya yazılan taslak, başka konuşma açılınca kutuda
  kalıyordu (yanlış müşteriye gidebilirdi). Taslak artık konuşmaya bağlı.
- Testler: `assistant`, `answering_bot`, `articles_and_sorting` (sahte OpenAI uyumlu servisle),
  birim testleri; uygulamada yardımcı, ayarlar, taslaklar; tarama.
- **Denenmeyen:** gerçek bir yapay zekâ servisi (anahtar yok). Yayımdan önce en az biriyle denenmeli.

### Altıncı tur — planla kodun karşılaştırılması (2026-12-26, tamamlandı)

5.0 paketi kurulmadan önce plan ile kod madde madde karşılaştırıldı; planda olup kodda olmayan on iki
başlık ve daha küçük eksikler bulundu (karar 0062, altıncı tur). Hepsi yazıldı:

- **Dosyalar:** `support_files.rs`; her kanalda iki yönde, imzalı ve süreli adres, program engeli, alan kotası.
- **Arama** (`sp_messages_fts`, her alanın kendi sözcüğüyle; başka alanın satırı okunmaz bile), **süzgeçler**,
  **kayıtlı görünümler**, **müşteriler sayfası** (geçmiş, düzenleme, engelleme, birleştirme, dışa aktarma, silme).
- **Yazıyor / okundu**, aynı anda yanıt uyarısı, toplu işlem, klavye kısayolları, notta anma, kişisel bildirim
  tercihleri, kendi durumunu seçme (önceden uygulamada yeri yoktu: otomatik atama herkesi "müsait" sanıyordu).
- **Makrolar, özel alanlar** (kural koşulunda da), **metin değişkenleri**, **bekleme kuralı** (`conv.waiting`),
  uzakta olanın konuşmalarının ekibe dönmesi.
- **Kanal erişimi, saklama süresi**, balonda **imzalı kimlik, form, yardım konuları, yanıt süresi, logo**.
- **Sunucu sahibi panelinde** çalışma alanları, kullanım, kotalar, durdurma; `magnup-omni` durumu.

Birleştirmede bulunan risk: iki kaydı birleşen müşterinin iki tarayıcısı birbirinin yazışmasını görebilirdi;
konuşma başına kimlik (`sp_conversations.sender`) ile her biri yalnız kendininkini görür (testli).

Testler: sunucuda `files_both_ways`, `files_of_channels`, `restricted_channels`, `daily_tools`,
`signed_visitors_and_read_marks`, `quotas_and_the_owners_panel`, `before_the_first_message`,
`texts_waits_views`; `magnup-omni`'de `files_e2e`; gerçek tarayıcıda `widget_chat.py` ve `webui_support.py`
(gerçek web uygulaması); uygulamada `support_test.dart` ve bütün yeni pencerelerin boyut taraması.

## 18. Plandan sapmalar ve sonraya kalanlar

| Planda | 5.0'da |
| --- | --- |
| Ayrı `/support` web paneli (§9.2) | Proje sahibinin kararıyla sonra; yönetimin tamamı uygulamada ve web uygulamasında |
| Gmail ve Microsoft 365 için OAuth (§6.2) | Sonraki sürümlerden birinde; 5.0'da uygulama parolası |
| Kanal başına ayrı mesai takvimi (§8.5) | Yalnız alan başına |
| WhatsApp şablonunu Magnup'tan onaya yollama, tepkiler (§6.3) | Şablon Meta'nın sayfasında oluşturulur; tepkiler alınmaz |
| Instagram gönderi yorumları (§6.4, isteğe bağlı) | Yok; yalnız mesajlar |
| Destek bildirimlerinin e-posta özeti (§8.10) | Yok; uygulama, telefon ve tarayıcı bildirimi var, kural posta gönderebilir |
| Balonda iş kanıtı (§6.1, isteğe bağlı) | Yok; köken denetimi ve hız sınırları var |
| Postada IMAP IDLE (§6.2) | Kutu dakikada bir okunur |
| Hazır yanıtların birden çok dili (§8.6) | Yok; temsilci çeviri yardımcısını kullanabilir |
| Köprülerde (kişisel hesaplar) dosya aktarımı (§7) | Yalnız dosyanın adı görünür |

Gerçek hesaplarla (Meta, Telegram, Slack, Discord, Matrix, posta sağlayıcısı, yapay zekâ servisi) denenmedi;
hepsi taklit sunucularla denendi. Balondan görüşme Safari ve Firefox'ta denenmedi.

### 5.0.1 — Panelden açma ve kapama (2026-12-26)

Planda vardı (§9.4), 5.0'da atlanmıştı; proje sahibi sordu ("panelden neden açıp kapatamıyorum").
`support_switch.rs`: seçimler veritabanında durur, açılışta `magnupd.toml` üstüne uygulanır; değişince
sunucu yeniden başlar (her parça aynı ayarla başlasın). Telegram anahtarı yazılır, geri okunmaz, denetim
günlüğüne girmez. Test: `the_panel_over_the_file`, gerçek tarayıcıda `tools/e2e/panel_support.py`.

### 5.1.0 — Ekibe sor (2026-12-26, karar 0063)

`support.conv.ask`: soru temsilcinin kendi mesajı olarak kanala gider, alt başlığına ya da ona yazılan yanıtlar
iç not olur (`api_support_consult.rs`, tablo `sp_asks`, şema 40). Düzeltme ve silme veritabanı tetikleyicileriyle
nota yansır; hangi yoldan silinirse silinsin (moderasyon, süreli mesaj, toplu silme) not boşalır. Uygulamada yazma
alanında ve ⋮ menüsünde "Ekibe sor", notta "Kanalda aç", kanaldaki sorunun altında "Konuşmayı aç".
Testler: `asking_the_team`, uygulamada "asking the team". Sipariş bağlama yalnız belge:
[SIPARIS-ENTEGRASYONU.md](SIPARIS-ENTEGRASYONU.md).
