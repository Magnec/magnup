# Görüşmeler 4.0: sunucu tarafı

Tarih: 2026-12-22 · Karar: [0053 §B](kararlar/0053-surum-4-0-kapsami.md) · Değerlendirme:
[GORUSME-ANALIZ-4-0.md](GORUSME-ANALIZ-4-0.md) · Protokol: PROTOCOL §10.3 · Ölçümler:
[PERFORMANS.md §7](PERFORMANS.md#7-ses-ve-görüntü-40) · Dal: `tur20-ses-sunucu`

Bu belge sunucuda (`magnupd`, `magnup-push`) neyin değiştiğini ve ölçülen farkı anlatır.
Uygulama tarafı ayrı dalda (`tur20-ses-istemci`).

## Ölçüm düzeneği

`crates/magnupd/examples/voice_bench.rs`: sunucuyu aynı süreçte açar; sahte WebRTC
katılımcıları (str0m) WebSocket ile girip odaya katılır. Beş ölçüm: yük (N kişi konuşur, K'si
üç katmanlı kamera gönderir), kayıp (bir gönderenin önüne paket düşüren küçük UDP vekili),
kurulum süresi (`voice.join`'dan ilk duyulan sese), yavaş TCP okuyucu (ICE-TCP ile bağlı, soketini
yavaş okuyan bir katılımcı; diğerlerinde boşluk var mı). Her ses paketinde gönderilme anı
yazılı; gecikme, titreşim ve boşluk doğrudan ölçülür.

## Önce / sonra

| Ölçüm | 3.2 | 4.0 |
|---|---:|---:|
| %3 kayıpta en uzun ses boşluğu | 350 ms | 100 ms |
| %3 kayıpta 100 ms'yi aşan boşluk (15 s'de) | 24 | 1 |
| Yavaş TCP okuyucu varken diğerlerinde en uzun boşluk | 429 ms | 31 ms |
| Yavaş TCP okuyucu varken 100 ms'yi aşan boşluk (60 s'de) | 36 | 0 |
| 10 kişi konuşurken gecikme p50 / p99 | 2,3 / 4,5 ms | 0,3 / 3,3 ms |
| 30 kişi (43 500 paket/s) medya iş parçacığı CPU | %52–54 | %44–50 |
| `voice.join` → ilk ses (yerel ağ) | 103 ms | 82 ms |

CPU sayıları gürültülü (makinede başka derlemeler vardı); paket başına işin çoğu şifreleme
olduğundan kapasite tahmini değişmedi (2 çekirdekte açık mikrofonla 35–45 kişi), DTX ile susanlar
yük olmaktan çıkar.

## Ne değişti

1. **TCP gönderimi medyayı durdurmaz.** Her TCP medya bağlantısının (ve TURN-TCP'nin) kendi
   yazıcı iş parçacığı ve 256 paketlik kuyruğu var; medya iş parçacığı yalnızca kuyruğa koyar,
   doluysa paket düşer (sıkışık UDP yolu gibi). 5 s'de bitmeyen yazma bağlantıyı kapatır.
2. **"Konuşuyor" medya iş parçacığından çıktı.** Medya iş parçacığı yalnızca değişikliği
   bildirir; `magnupd-voice-ev` iş parçacığı oda listesini günceller ve yeni olay
   `voice.speaking {room, user, on}`'u yalnızca odadakilere gönderir. Kanalın bütün üyelerine
   tam `voice.state` gönderilmez. Eski (3.x) uygulamalar odadaysa onlara (yalnız onlara) tam
   `voice.state` gider; dışarıdan bakanlar konuşma halkasını artık görmez. Ölü bağlantıların
   temizliği (veritabanı kilidi alan `voice.state` yayını) de oraya taşındı.
3. **Ses sıralama beklemesi 15 → 3 paket.** Görüntüde 30 kaldı: kayıp paket yeniden gönderilir
   (NACK/RTX), erken vazgeçmek resmi bir sonraki anahtar kareye kadar bozar.
4. **Opus DTX:** sunucunun cevabında `usedtx=1`. Tarayıcı ve libwebrtc susunca 400 ms'de bir paket
   gönderir. Sessizdeki istemcinin hiç göndermemesi de sorun değil.
5. **Sıcak yol:** istemciler anahtarla (katılımın numarası) tutuluyor; kaynak adres → istemci,
   kişi → istemci ve oda → üyeler dizinleri var. Bir paket yalnızca sahibine, bir çerçeve yalnızca
   odadakilere gider; çerçeve başına oda adı kopyalanmıyor. Zamanlayıcılar bir yığında: her
   uyanışta bütün istemciler yerine yalnızca zamanı gelenler ve bir şey alanlar sürülür. Bakım
   (ölü bağlantı, konuşuyor, katman seçimi, yeni hatlar) 50 ms'de bir.
6. **Katman seçimi, ses öncelikli:** her katmanın bit hızı ölçülür (sabit tahmin yalnızca ölçüm
   gelene kadar). Önce ses bütçeden düşülür; sonra her resim en düşük katmanıyla, ekranlar önce;
   sığmayan resim o izleyici için **durur**. %15 pay olunca ve en erken 3 s sonra geri gelir.
   Tek akışlı (simulcast'sız) görüntü de durabilir. `voice.layers`'ta yeni düzey `"off"`:
   iletilmez, bütçeye sayılmaz.
7. **Kopunca görüşme sürer:** WebSocket kapanınca katılımcı, peer bağlantısı ve arama 30 s
   (`voice.resume_seconds`) tutulur; `voice.state`'te `reconnecting: true`. Aynı oturumun yeni
   bağlantısında `ready.voice_active {room, call_id?}`; `voice.resume` yeri geri alır. Uygulamanın
   aynı peer bağlantısından gönderdiği tam teklif (ICE yeniden kurma, aynı DTLS parmak izi) aynı
   sunucu bağlantısında cevaplanır: DTLS, sunucunun hatları ve bant tahmini sürer. ICE kopuk kalma
   sınırı 15 → 20 s; WebSocket'i kopmuş ve 30 s'si dolmamış katılımcıda uygulanmaz.
8. **Hızlı açılış:** arayan çalarken `call:<id>` odasına katılıp bağlantısını kurabilir (aranan
   kabulden önce katılamaz; odada başka kimse olmadığından medya iletilmez). `caps: ["queue"]`
   bildiren istemciye sunucu kendi teklifini bağlantı kurulmadan, `voice.offer` cevabı gider
   gitmez gönderir; hiçbir istemciye sunucu teklifi o cevaptan önce gitmez (cevap kuyruğa
   girdikten sonra API medya iş parçacığına haber verir). `voice.candidate` veritabanına
   dokunmadan kabul ediliyor; katılma cevabında `trickle: false` (sunucu ICE-lite, adaylara
   gerek yok).
9. **Arama bildirimi:** `call.start` artık arananın çevrimiçi olmasını istemez; arananın açık
   bağlantısı olmayan oturumlarındaki her telefona yüksek öncelikli push gider (FCM veri mesajı
   ağ geçidinden, UnifiedPush doğrudan; değerlerin hepsi metin). Çalma bitince (iptal, cevapsız,
   reddedildi, başka cihazda açıldı) `call_end`. Çalma 30 → 45 s. Arayan başına dakikada 5 arama.
   "Rahatsız etmeyin" (bağlı bir cihazda) ya da arayanla özel konuşmayı sessize almış olmak push'u
   engeller. Bağlanan bağlantıya, kendisi için çalan arama `ready`'den hemen sonra `call.ringing`
   ile gelir. Eski ağ geçidi `call` alanını bilmez, içeriksiz uyandırma gönderir; uygulama
   bağlanınca aramayı yine görür.
10. **TURN:** tahsis başına iş parçacığı yerine tokio görevi; TCP istemcileri için sınırlı
    kuyruk. Tavan 500 → 2000 tahsis (katılımcı başına ~2: yaklaşık 1000 aktarılan kişi); sınır
    artık dosya tanıtıcısı sayısı.

## Uyumluluk

- Hepsi `magnup/1` içinde ekleme. 3.x uygulamaları: `caps` göndermezler, konuşma bilgisini oda
  içindeyken `voice.state` ile almaya devam ederler, sunucu teklifi bağlantıdan sonra gelir.
  Kopunca 30 s bekletilirler; yeniden `voice.join` yaparlarsa eski yer hemen değişir.
- 3.2 sunucusu `caps`'i, `voice.resume`'u ve `"off"` düzeyini bilmez (`"off"` orada en yüksek
  katman sayılırdı: uygulama yalnızca sürümü 4 ve üstü sunucuya gönderir).

## Gizlilik notu

Mesaj bildirimleri hâlâ içeriksiz. Arama bildirimi ise arayanın kullanıcı adını, görünen adını ve
sunucunun adresini taşır (tam ekran arama, uygulama bağlanmadan arayanı göstermeli): FCM'de
Google, anahtarsız UnifiedPush'ta dağıtıcı bunları görebilir. Sitedeki gizlilik metni ("bildirim
içerik taşımaz") buna göre güncellenmeli.

## Yerinde (cihazda) denenmesi gerekenler

- Gerçek telefonda Wi-Fi ↔ mobil geçişte ICE yeniden kurma ve `voice.resume` (aynı peer
  bağlantısı; parmak izi değişmemeli).
- Kilitli/kapalı telefonda FCM ve UnifiedPush ile tam ekran arama; `call_end` ile çalmanın
  durması; 45 s.
- Android/Chrome'un `usedtx=1`'e uyup uymadığı (susunca paket hızı) ve konuşuyor göstergesinin
  DTX ile doğru çalışması.
- Kötü ağda (ör. 300 kbps) görüntünün durup sesin kalması, ağ düzelince geri gelmesi.
- ICE-TCP ve TURN-TCP ile gerçek yavaş bağlantı.
- Gerçek ağda kurulum süresi (çalarken hazırlık ve erken teklif ile).

## 4.0.1 düzeltmesi

Karar: [0054](kararlar/0054-surum-4-0-1.md) §2 · Dal: `tur21-arama`

**Belirti (sahibin bildirimi):** sunucu ve uygulamalar 4.0.0; Android ya da masaüstünden başlatılan
sesli ya da görüntülü bire bir arama, **karşı taraf cevaplayınca** hemen kapanıyor.

**Yeniden üretme.** İki yoldan:

1. Gerçek libwebrtc ile: sunucu (aynı süreçte, iki kayıtlı kişi) ve başsız Chrome (Playwright,
   sahte kamera/mikrofon) içinde uygulamanın sırasını adım adım yapan iki istemci: `call.start` →
   çalarken `voice.join {room: "call:<id>", caps: ["queue"]}` + dört hatlı `voice.offer`
   (mikrofon sendonly, simulcast kamera, ekran, ekran sesi; iz sonradan `replaceTrack` ile) →
   aranan `call.accept` → `voice.join` + `voice.offer` → sunucu tekliflerine sırayla yanıt.
   Görüntülü aramada (25 s çalma) aranan cevaplayınca `magnupd-sfu` iş parçacığı **%100 işlemciye
   çıktı ve bir daha dönmedi**: arananın bağlantısı hiç kurulamadı, arayana sunucu teklifi hiç
   gitmedi, iki tarafın ICE'si 5 s sonra `disconnected` oldu; tarayıcı kapandıktan dakikalar sonra
   da iş parçacığı dönüyordu. `gdb` yığını hep `Sfu::fire_timers` içindeydi; geçici sayaçla görülen:
   aynı istemcinin zamanlayıcısı yüz binlerce kez, hep `t == now`, str0m'in sebebi `Pacing`.
2. Testte: `crates/magnupd/tests/voice.rs` → `an_answered_voice_call_stays_up_while_the_callee_connects`
   ve `an_answered_video_call_stays_up_while_the_callee_connects`. Uygulama biçimli sahte str0m
   eşleri (dört hat, 20 ms'de ses, görüntülüde 33 ms'de 3 kB VP8 karesi); arayan çalarken bağlanır,
   arananın ağı (telefonlardaki gibi) sinyalleşmeden 1,5 s sonra başlar. **Düzeltmeden önce ikisi de
   kalıyor** (sesli arama da: "Burak should hear Ayşe"), sonra geçiyor. Eski testler bunu
   yakalamıyordu: eşler yalnız sesliydi ve aynı anda bağlanıyordu, pencere çok kısaydı.

**Kök neden (sunucu).** Medya iş parçacığı zamanı gelen str0m zamanlayıcılarını tek bir `now`
ile, yığında `t <= now` kalmayana kadar çalıştırıyordu. str0m bir şeyin saatin ilerlemesini
beklediğini (burada: henüz DTLS'i kurulmamış bir eşe gidecek paketleri tutan **pacer**) son
zamanını, yani `now`'u döndürerek söyler. Aynı `now` ile yeniden çağrılınca yine `now` döner:
döngü bitmez. 4.0'da `caps: ["queue"]` ile sunucu arananın hatlarını bağlantı kurulmadan
açıyor ve arayan çalarken zaten bağlı olduğu için onun sesi/görüntüsü aranana hemen iletilmeye
başlıyordu: tam cevaplama anında bağlantısı kurulmamış bir eşe medya gidiyordu. (Kalabalık bir
odaya katılan da aynı duruma düşebiliyordu.) İş parçacığı takılınca:

- arananın `voice.offer`'ı 10 s sonra `error.voice_no_answer` ("Ses sunucusu yanıt vermedi") ile
  döner; uygulama katılmayı başarısız sayıp `voice.leave` gönderir; sunucu "odadan çıkan aramayı
  bitirir" kuralıyla aramayı `ended` bitirir → kullanıcı "cevaplayınca kapandı" görür;
- iş parçacığı sunucu yeniden başlatılana kadar takılı kalır: sonraki her aramada arayanın
  çalarken gönderdiği teklif de 10 s'de düşer, uygulama yine `voice.leave` gönderir; cevap 10 s
  içinde geldiyse arama cevaplanır cevaplanmaz biter, gelmediyse çalarken iptal olur. Sesli
  odalar da çalışmaz.

**Düzeltme.**

- `Sfu::fire_timers`: yalnızca geçişin başında zamanı gelmiş olanlar çalışır; geçiş sırasında
  kurulan zamanlayıcı bir sonraki geçişe kalır, yine "şimdi" isteyen 1 ms sonraya kurulur. Döngü
  her zaman biter, sonraki turda saat ilerlemiş olur. (Tek başına yeterli; test ve tarayıcıyla
  doğrulandı.)
- `forward`: bağlantısı (DTLS) kurulmamış katılımcıya medya iletilmez (str0m yalnızca
  biriktirirdi); `Connected` olunca açık görüntü hatlarından yeni anahtar kare istenir.
- Günlük: her arama sonu `arama N bitti: <sebep>[, S s konuşuldu]`, odadan çıkış
  `arama N: bir taraf odadan çıktı (…)`, medya iş parçacığı 10 s'de cevap vermezse uyarı.
- Uygulama (`voice.dart`): arayanın çalarken kurduğu (sessiz) bağlantı başarısız olursa artık
  `voice.leave` gönderilmez; 4.0 sunucusunda bu çalan aramayı iptal ediyor, cevaplanmışsa
  bitiriyordu. Arama `active` olunca uygulama zaten yeniden katılıyordu (yeni katılma eski yeri
  değiştirir). Test: `app/test/call_flow_test.dart` (sahte sunucu bağlantısıyla arama akışı;
  düzeltmeden önce kalıyor).

**Uyumluluk.** Kök neden sunucuda: **4.0.1 sunucusu 4.0.0 uygulamalarıyla güncelleme olmadan
çalışır** (tarayıcı denemesi 4.0.0 uygulamasının sırasını birebir yapıyor). Uygulama düzeltmesi
yalnızca başarısız erken bağlantının aramayı kapatmasını önler. Protokol değişmedi; 3.x
uygulamaları etkilenmez. Sesli oda (kameralı, iki kişi, Chrome) ve mevcut oda testleri geçiyor.

**Üretim sunucusunda teşhisi doğrulamak** (4.0.0 çalışırken, yeniden başlatmadan önce):

- 4.0.0 bu durumda **günlüğe hiçbir şey yazmaz** (`journalctl -u magnupd` içinde yalnızca açılıştaki
  `ses ve görüntü: <IP>:<port> (UDP + TCP)` satırı görünür). Kesin işaret işlemcide:

  ```
  ps -L -o tid,pcpu,time,comm -p $(pidof magnupd)
  # ya da: top -H -p $(pidof magnupd)
  ```

  `magnupd-sfu` satırı, kimse görüşmede değilken bile sürekli ~%100 (`time` sütunu hızla artar)
  ise iş parçacığı takılmıştır. Uygulamada aranan tarafta kısa bir an "Ses sunucusu yanıt
  vermedi" hatası da görülebilir. `systemctl restart magnupd` geçici olarak düzeltir; ilk
  görüntülü aramada (ya da arananın bağlantısı yavaş kurulan bir sesli aramada) yeniden takılır.
- 4.0.1'de aramaların nasıl bittiği görünür:

  ```
  journalctl -u magnupd --since today | grep -E "arama [0-9]+|medya iş parçacığı"
  ```

  Beklenen: `arama 12: bir taraf odadan çıktı (…)` ve `arama 12 bitti: ended, 95 s konuşuldu`
  (biri kapatınca), `arama 13 bitti: missed` / `declined` / `cancelled`. Konuşma süresi 0–10 s olan
  `ended` satırları ya da `ses: medya iş parçacığı voice.offer'a 10 saniyede cevap vermedi`
  uyarısı görülürse sorun sürüyor demektir: bu satırlar ve `ps -L` çıktısı bildirilmeli.
