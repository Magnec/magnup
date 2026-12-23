# Görüşmelerin teknik değerlendirmesi (4.0 öncesi)

Tarih: 2026-12-22. Kod okunarak yapıldı (sunucu `voice.rs`, `turn.rs`; uygulama `voice.dart`,
`voice_ui.dart`, `magnup_ops.dart`; Android servis kodu; str0m 0.11.1 ve flutter_webrtc 1.8.0
kaynakları). Sayılar tahmindir, ölçülmedi. Kararlar: [0053](kararlar/0053-surum-4-0-kapsami.md).

## Bulgular

### Açılış süresi
- Kabul ettikten sonra ilk sese kadar yaklaşık 7 ağ gidiş-dönüşü + mikrofonun açılması:
  50 ms gecikmede kabaca 0,8–1,5 s; ilk görüntü için yaklaşık 1 s daha.
- Çalarken hiçbir hazırlık yapılmıyor: arayan oda, aranan kabul edene kadar hazırlanamıyor
  (`voice.rs` `room_arg`, `call:` odaları).
- `voice.join`, mikrofon ve bağlantı kurulumu sırayla bekliyor (`voice.dart` `join`).
- Karşı tarafın hatları bağlantı kurulduktan sonra ikinci bir teklif turuyla ekleniyor
  (`voice.rs` `negotiate`, `if !c.connected`); istemci sinyal sırası tutmadığı için bu öne
  alınamıyor.
- Her ICE adayı ayrı bir istekle ve veritabanı kilidi altında gönderiliyor; sunucu ICE-lite
  olduğundan muhtemelen gereksiz.
- Görüntülü aramada kamera 100 ms'lik bir yoklama döngüsünden sonra açılıyor.
- Her katılımcı için iki TURN aktarma yeri ayrılıyor (iş parçacığı + soket başına);
  500 sınırıyla yaklaşık 250 kişilik gizli bir tavan.

### Kalite
- Opus varsayılanlarda: mono, ~32 kbps, 20 ms, DTX kapalı. Sunucu → dinleyici bacağında
  kayba karşı koruma yok.
- Sessize alınca `track.enabled=false`: saniyede 50 boş paket gönderilmeye devam ediyor;
  sunucu açıp çöpe atıyor.
- Yalnız VP8. Android'de simulcast kapalı: telefondan gelen görüntü herkese en yüksek kalitede.
- Bant genişliği tahmini 800 kbps'tan başlıyor; katman bit hızları sabit tahmin (ekran
  "yüksek" 2,5 M sanılıyor, gerçekte 2,0 / 3,5 M).
- Ses öncelikli değil: bütçe eksiye düşse de her görüntü en düşük katmanıyla gidiyor;
  görünmeyen kutular için "kapalı" düzeyi yok (karar 0012 sesin öncelikli olmasını istiyordu).
- **Sıralama beklemesi:** sunucu sesi 15 paket, görüntüyü 30 paket sıraya sokuyor; tek bir
  kayıp ses paketi o kişinin sesini ~300 ms durdurup toplu bırakabiliyor.
- Yeniden bağlanma yok: ICE `failed` olunca yalnızca hata gösteriliyor; ağ değişimi izlenmiyor.

### Sunucu verimliliği
- Tek medya iş parçacığı bütün odaları taşıyor (tek çekirdek).
- Her paket için sunucudaki bütün istemciler taranıyor (sahibini bulmak, iletmek); her
  çerçevede oda adı kopyalanıyor, her alıcıya ayrı kopya.
- Her uyanışta her istemciye zamanlayıcı, `negotiate`, `allocate`: hafif yükte paket başına
  O(tüm istemciler).
- **Ciddi:** "konuşuyor" değişikliği medya iş parçacığından veritabanı kilidini alıp kanalın
  bütün üyelerine tam katılımcı listesini gönderiyor.
- **Ciddi:** TCP gönderimi tek bir küresel kilit altında 200 ms zaman aşımlı engelleyici
  yazma: zayıf bir TCP istemcisi bütün odaların medyasını durdurabiliyor.
- Tahmini kapasite (2 çekirdek): herkesin açık mikrofonla konuştuğu sesli odada 35–45 kişi;
  DTX ile konuşan sayısına göre ölçeklenir; 8 kişilik kameralı odada sınır ağ.

### İstemci
- Android: kamera her zaman 720p; görüntü ekranda yokken ya da uygulama arka plandayken de
  alınıp çözülüyor. Bildirimde kamera servis türü yok: Android 11+ arka planda kamera donuyor.
- Linux masaüstü: üç katman için yazılımla VP8 kodlama.

### Dayanıklılık
- WebSocket herhangi bir nedenle kapanınca (ağ değişimi dahil) bire bir arama anında bitiyor.
- Arama bildirimi yok: aranan çevrimiçi değilse arama ulaşmıyor.
- Android'de ses yönlendirme kodu yok: sesli bire bir arama hoparlörden çalıyor; kulaklık,
  hoparlör düğmesi, cihaz seçimi, yakınlık sensörü yok.
- 443 üzerinden TURN yok: yalnızca 80/443 açık ağlarda bağlantı kurulamıyor.
- Görüşmeler uçtan uca şifreli değil.

### Ölçüm
- `crates/magnupd/tests/voice.rs` içinde sahte bir str0m katılımcısı var (yalnız ses).
- Önerilen ölçümler: N sahte katılımcıyla yük testi (paket/s, medya iş parçacığı CPU,
  gecikme); kayıp/gecikme ekleyen UDP vekili (ses duraklama süresi); `voice.join`'dan ilk
  çerçeveye süre; okumayı bırakan TCP katılımcısı (diğerlerinde boşluk).

## Öncelik sırası

| # | İş | Fayda | Emek | Telefon? |
|---|---|---|---|---|
| 1 | TCP gönderimi: bağlantı başına sınırlı kuyruk | Odada ses kopmaları biter | K | Hayır |
| 2 | "Konuşuyor" medya iş parçacığından çıkar, yalnız odadakilere | Takılma biter, trafik azalır | K–O | Hayır |
| 3 | Ses sıralama beklemesi 3–5 pakete | 300 ms donmalar biter | K | Hayır, sonra saha |
| 4 | Kopunca görüşme sürer, ICE yeniden kurma | Ağ değişiminde kapanmaz | O | Evet |
| 5 | Hızlı açılış | Kabulden sese 0,5–1 s kazanç | O | Evet (süre) |
| 6 | DTX, sessizde gönderim yok | Veri, pil, sunucu yükü | K | Hafif |
| 7 | Ses öncelikli, görünmeyen görüntü alınmaz | Kötü ağda ses kalır; pil | O | Evet (pil) |
| 8 | Android ses yönlendirme | WhatsApp gibi arama | K–O | Evet |
| 9 | Sunucu sıcak yolu (dizinler, kopyalar, zamanlayıcı) | Kapasite, CPU | O | Hayır |
| 10 | Ölçülen katman bit hızları | Doğru katman seçimi | K | Hayır |
| 11 | Android simulcast | Zayıf bağlantıda telefon görüntüsü | O | Evet |
| 12 | Arka planda kamera | Donmuş görüntü yok, pil | K–O | Evet |
| — | Arama bildirimi (kapalı uygulamaya arama) | Arama her zaman ulaşır | B | Evet |
| 13–18 | En yüksek sesliler, TURN/443, H264/VP9, çok çekirdek, stereo ekran sesi, uçtan uca şifreleme | — | O–B | — |

13–18 bu sürümde yok (karar 0053).
