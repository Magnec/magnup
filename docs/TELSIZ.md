# Telsiz kanalı

Karar: [0051 §B](kararlar/0051-surum-3-1-kapsami.md) · Sürüm: 3.1.0 · Protokol:
[PROTOCOL.md §33](../protokol/PROTOCOL.md) · Sunucu: `crates/magnupd/src/api_ptt.rs` · Uygulama:
`app/lib/core/ptt.dart`, `app/lib/core/ptt_queue.dart`, `app/lib/ui/ptt_view.dart`

Telsiz, bas-konuş (push-to-talk) kanalıdır: düğmeyi basılı tutarsın, konuşursun, bırakınca sesin
kanaldaki herkese gider ve sırayla çalar. Bir anda tek kişi konuşur. İçeride adı `ptt`'dir;
**Radyo** (AzuraCast/internet radyosu, karar 0043) ile ilgisi yoktur.

## Kullanıcı için

- **Açmak:** kanal oluştururken tür sorulur: Yazılı, Sesli, Forum, Sahne, **Telsiz**
  (uygulamada "Kanal oluştur ya da katıl", panelde Kanallar → **Kanal oluştur**). Telsiz
  seçilince "Sesler ne kadar saklansın?" da sorulur (varsayılan **5 dakika**: yalnız o an kanalda olanlar duyar, gerçek telsiz gibi).
- **Konuşmak:** büyük düğmeyi basılı tut, konuş, bırak. Bilgisayarda pencere seçiliyken
  **Boşluk** tuşu (ya da Ayarlar'daki bas-konuş tuşu) da olur. En çok **60 saniye**; süre
  dolunca kendiliğinden gönderilir. Yarım saniyeden kısa dokunuş gönderilmez ("Konuşmak için
  düğmeyi basılı tut.").
- **Sıra:** biri konuşurken herkesin düğmesi kilitlenir ve "Deniz konuşuyor…" yazar; konuşanın
  süresi akar. Kendi sesin daha gönderilirken yeniden basarsan "Önceki sesin gönderiliyor…"
  yazar; aynı hesapla başka bir cihazdan konuşuyorsan "Başka bir cihazından konuşuyorsun". Bırakınca "Deniz sesini gönderiyor…", ses gelince çalar.
- **Dinlemek:** "Otomatik çal" açıkken (varsayılan) açtığın telsiz kanalı **dinlenen kanal**
  olur; yeni sesler geldikleri sırayla, biri bitince öteki çalar. Başka pencereye geçsen de
  çalmaya devam eder. Başka biri konuşmaya başlayınca kısa bir "bip" duyulur (Ayarlar'daki
  bas-konuş sesleri açıksa kendi konuşmanda da).
- **Kaçırdıkların:** bu cihazda dinlenmemiş sesler listede noktayla işaretli; üstte
  "Kaçırdıkların: 5 ses · 0:42 · **Hepsini çal**" (eskiden yeniye) ve "Dinlendi say".
  Listedeki bir sese dokununca o çalar; tekrar dokununca durur.
- **Arka plan:** Android'de dinlerken kalıcı bir bildirim görünür: "Telsiz: #kanal" ve
  **Durdur** düğmesi; ekran kapalıyken de çalar. Çalarken diğer uygulamaların sesi kısılır
  (müzik vb.), bir arama gelirse durur, kuyruk kalır; arama sürerken gelen yeni sesler de
  beklemede kalır ve arama bitince (Android sesi geri verince) kuyruk kaldığı yerden sürer. Linux masaüstünde pencere arkadayken de
  çalar. Web uygulaması sekme açık olduğu sürece çalar.
- **Kayıt neden var:** konuşma canlı akış değil, bırakınca gönderilen kısa bir ses kaydıdır (gerekçe aşağıda). Proje sahibi telsizde kayıt beklemediği için (karar 0051) varsayılan süre 5 dakikadır: ses o an dinleyenlerde çalar ve kısa sürede sunucudan silinir. Kaçıranlar için daha uzun süre kanal ayarıdır. Hiç kaydedilmeyen canlı akış ileride ayrıca yapılabilir.
- **Saklama:** sesler kanalın süresi dolunca (varsayılan **5 dakika**) dosyalarıyla birlikte
  silinir. Kanal ayarlarında (uygulama: kanal bilgisi → "Seslerin saklanma süresi"; panel:
  Kanallar'da süre rozetine tıkla) 5 dakika, 1 saat, 6 saat, 24 saat, 3 gün, 7 gün ya da süresiz
  seçilir. Yeni süre kanaldaki seslere de uygulanır. Uygulamadaki seçim sunucunun izin
  verdiği süreleri (`ptt.state` → `ttls`) gösterir ve `PttController.setTtl` ile kaydeder
  (telsiz ekranı hemen güncellenir); yalnızca kanalı yönetenler değiştirir, diğerleri süreyi
  görür (karar 0053 Ek 2).
- **Moderasyon:** "Seste moderasyon" izni olan (moderatörler, kanal yöneticisi) konuşanı
  **Kes** ile durdurur; o ses gönderilmez, konuşana "… konuşmanı kesti; sesin gönderilmedi."
  yazar. Denetim kaydına `ptt.cut` düşer. Sesler başka mesajlar gibi tek tek silinebilir ve
  toplu silmeye girer.
- Telsiz kanalına yazı yazılmaz (sunucu reddeder).

## Kim konuşabilir

**Karar:** var olan **Konuşma** izni (`SPEAK`, bit 15) kullanılır; yeni bit eklenmedi.

- Gerekçe: telsizde yapılan iş sesli odadaki gibi canlı konuşmaktır; `SPEAK` zaten @herkes'te
  açık gelir (karar: "varsayılan kanalı gören herkes konuşur") ve kanal bazında
  kısıtlanabilir (`CHANNEL_SCOPED`). `VOICE_MESSAGES` (sesli mesaj) yazılı kanallardaki kayıtlı
  mesaj içindir; telsizi kapatmak isteyen sesli mesajı da kapatmak zorunda kalmamalı.
  Bit 31 (Toplu silme) dolu ve panelin JavaScript'i 31 üstü bitlerde dikkat ister; yeni bit
  gerekmediği için bu sorun yok.
- Kanalı görmek (`VIEW`) ve kanalın üyesi olmak gerekir; susturulmuş kişi konuşamaz;
  doğrulama bekleyen (sunucu doğrulama istiyorsa) konuşamaz.
- Bir kanalda yalnızca bazı roller konuşsun: kanal izinlerinde @herkes için **Konuşma**'yı
  kapat, istenen role aç. Rol ayarlarındaki etiket artık "Konuşma (sesli oda, sahne ve telsiz)".
- **Kes:** `VOICE_MODERATE` ("Seste moderasyon"). Saklama süresini değiştirmek:
  `MANAGE_CHANNEL` (kanalı yönetme).

## Tasarım: canlı yayın mı, kısa kayıt mı?

**Karar: bırakınca gönderilen kısa kayıt (clip).** Konuşma sırası (kim konuşuyor) canlıdır.

| | Canlı (WebRTC/SFU) | Kayıt (seçilen) |
|---|---|---|
| Gecikme | ~0,2 sn | konuşma süresi + yükleme (16 kHz mono WAV; 5 sn'lik ses ~160 KB, genelde < 1 sn) |
| Dinleyen için | her dinleyici sürekli bir WebRTC bağlantısı tutar; arka planda Android'de mikrofon/ağ servisi, pil | yalnız WebSocket ve bir dosya indirme |
| Geç gelen | kaçırır | geçmişte bulur, "Hepsini çal" |
| Sıra ve saklama | ayrıca kaydetmek gerekirdi | kayıt zaten mesaj: geçmiş, okunmamış, silme, bildirim, toplu silme, süre dolunca silme hazır |
| Bağlantı kopunca | ses gider | yükleme yeniden denenebilir; sıra sunucuda tutulur |

Sesli odalar sunucunun kendi SFU'sunu (str0m) kullanır; telsizde her dinleyicinin bir eş
bağlantısı açık tutması, özellikle arka planda dinleyen telefonlar için ağır ve kırılgandır.
Sesli mesajlar zaten 16 kHz WAV kaydedip `/api/upload` ile yüklüyor; telsiz aynı yolu kullanır.
Telsizde konuşmalar kısa olduğu için kayıt gecikmesi kabul edilebilir; "Deniz konuşuyor…"
göstergesi canlı olduğundan dinleyen ne olduğunu anında görür.

İleride gerekirse aynı sıra denetimiyle canlı aktarım eklenebilir (konuşan, sesi parçalar halinde
gönderir); protokol buna kapalı değil.

## Konuşma sırası (sunucu)

- Sıra bellekte, kanal başına bir kayıt (`App::ptt`, `api_ptt::Floors`): kim, hangi bağlantı,
  ne zamandan beri, "konuşuyor" mu "gönderiyor" mu, son süre.
- `ptt.talk`: sıra boşsa verilir, kanaldaki herkese `ptt.floor` gider; doluysa `conflict`
  ("Ece konuşuyor"). Aynı kişi başka cihazından da alamaz.
- Bırakınca `ptt.release {sending: true}`: sıra 20 saniye daha onda kalır ("gönderiyor").
  `ptt.send` sesi kanala koyar ve sırayı boşaltır. Ses olmadan bırakmak (`ptt.release`) sırayı
  hemen boşaltır.
- Sıra kendiliğinden boşalır: bağlantı kapanınca (`left`), moderatör kesince (`cut`), konuşan
  60 + 3 saniyeyi aşınca önce "gönderiyor"a geçer (`max`), ardından 20 saniyede ses gelmezse
  (`timeout`). Denetim saniyede bir, oyun saatinin iş parçacığında (`api_ptt::sweep`); sıra
  boşken tek bir kilit ve boş harita kontrolüdür.
- Kilit sırası: sıra haritası tutulurken veritabanı kilidi alınmaz.

## Saklama (sunucu)

- Ses, `extra.voice` ve `extra.ptt` taşıyan bir kanal mesajıdır; eki ses dosyasıdır.
- Gönderilirken `messages.expires = ts + süre` yazılır (yalnız seslere; kanaldaki başka mesajlar,
  ör. bot ya da sistem satırları, kendi sürelerini korur); silmeyi süreli mesajların dakikalık işi
  yapar (`messages_expires` dizini, 200'lük parçalar, aralarda kilit bırakılır, dosyalar kilit
  dışında silinir, herkese `message.deleted {expired: true}`). Yeni bir tarama eklenmedi.
- Kanalın süresi `ptt_channels (channel_id, ttl)` tablosunda (şema 31). Süre değişince kanalın
  sesleri arka planda, id sırasıyla 200'erli parçalarla yeniden damgalanır (`api_ptt::restamp`,
  `messages_channel` dizini, parçalar arası 3 ms); yalnızca `extra.ptt` taşıyan sesler değişir.
- Sunucunun genel saklama süresi (gün) ve kanalın kendi saklama süresi de geçerlidir; hangisi
  önce dolarsa.
- Sesler yükleyenin depolama kotasına sayılır; silinince düşer.

## Uygulama

- `PttController` (tek, uygulama genelinde): sıra bilgisi, kayıt (`record` paketi, 16 kHz PCM →
  WAV), yükleme, `ptt.send`, oynatıcı (media_kit), kuyruk, dinlenen kanal, Android servisi ve ses
  odağı.
- `PttQueue` (saf mantık, `test/ptt_queue_test.dart`): dinlenmemişler, sırayla çalma, "Hepsini
  çal", bu cihazda "buraya kadar dinlendi" noktası (tercihlerde `telsiz.heard`).
- Mikrofon, sıra cevabı beklenirken açılır (ilk kelime kaybolmasın); sıra verilmezse kayıt atılır.
- Android: `MagnupService` "mediaPlayback" türünde başlar (izin
  `FOREGROUND_SERVICE_MEDIA_PLAYBACK`), bildirimde **Durdur** (`ptt.stop` geri çağrısı); çalarken
  `AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK`. Android isteği reddederse (arama sürüyor) istek
  tutulmaz, ses çalmaz, kuyruk bekler ve 10 sn sonra yeniden denenir. Geçici odak kaybında
  (`ptt.focusLost {transient: true}`, arama) çalan ses durur, istek tutulur ve yeni sesler
  çalmaz; Android `AUDIOFOCUS_GAIN` verince (`ptt.focusGained`) kuyruk sürer. Kalıcı kayıpta
  istek bırakılır. Sesli odadayken sesli oda
  bildirimi önceliklidir.
- Dinlerken Android'de bağlantı arka plana geçince kapatılmaz (her zaman bağlı gibi).

## Sınırlar ve açık kalanlar

- Gecikme konuşma süresi kadardır (bkz. tasarım). Canlı aktarım yok.
- Donanım ses tuşuyla konuşma yok (karar gereği zorunlu değil).
- Web'de sekme kapalıyken çalmaz; tarayıcı mikrofon izni ister.
- "Dinlendi" bilgisi cihaza özeldir, hesaplar arası eşitlenmez.
- Bir kanalda sıra bellekte tutulur; sunucu yeniden başlarsa sıra boşalır (konuşan yeniden basar).
