# Görüşmeler 4.0: uygulama tarafı

Tarih: 2026-12-22 · Karar: [0053](kararlar/0053-surum-4-0-kapsami.md) §B · Değerlendirme:
[GORUSME-ANALIZ-4-0.md](GORUSME-ANALIZ-4-0.md) · Ortak sözleşme: [TUR-20.md](TUR-20.md) · Dal:
`tur20-ses-istemci`.

Sunucu tarafı ayrı dalda (`tur20-ses-sunucu`) yapılıyor; burada uygulamanın ne gönderdiği ve ne
beklediği tam olarak yazılı, birleştirmede ikisi buna göre uzlaştırılır.

## Dosyalar

| Dosya | Ne var |
|---|---|
| `app/lib/core/voice.dart` | Görüşme denetleyicisi: katılma, sinyal, yeniden bağlanma, katmanlar, kamera, Android ses yolu |
| `app/lib/core/voice_signal.dart` | Platformdan bağımsız parçalar: sinyal sırası, Opus DTX, katman hesabı, mikrofon kapısı, ses yolu seçimi |
| `app/lib/core/call_push.dart` | Arama push'u (`call` / `call_end`) ve hesabın bulunması |
| `app/lib/core/magnup_ops.dart` | Arama akışı: çalarken bağlanma, push'tan gelen arama, bildirim düğmeleri |
| `app/lib/core/mobile.dart` (+ `mobile_web.dart`) | Android kanalı: arama bildirimi, kilit ekranı, yakınlık, ağ değişimi, izinler |
| `app/lib/ui/voice_ui.dart` | "Yeniden bağlanıyor…", "Çalıyor…", ses yolu düğmesi, görünmeyen kutunun bildirimi |
| `app/android/.../IncomingCall.kt` | Tam ekran gelen arama bildirimi (CallStyle) |
| `app/android/.../CallPushReceiver.kt`, `MagnupPushService.kt` | FCM ve UnifiedPush'ta arama push'unu yerel olarak yakalar |
| `app/android/.../MainActivity.kt` | Kilit ekranı, yakınlık sensörü, ağ izleme, izinler, bildirimden açılış |
| `app/test/voice_signal_test.dart`, `app/test/call_push_test.dart` | Testler |

## Ne değişti

### 1. Hızlı açılış

- `voice.join` isteği, mikrofonun açılması (`getUserMedia`) ve görüntülü aramada kameranın
  açılması **aynı anda** başlar. Bağlantı (peer connection) `voice.join` yanıtındaki ICE
  sunucularıyla kurulur; teklif mikrofon açılmadan gidebilir: mikrofon hattı izsiz eklenir
  (`addTransceiver`, sendonly), mikrofon gelince `replaceTrack` ile takılır.
- Kamera, eski 100 ms'lik "bağlandı mı" döngüsü yerine katılmayla birlikte açılır ve
  bağlantı kurulmadan hattına takılır (`replaceTrack` yeniden anlaşma istemez).
- **Arayan çalarken bağlanır:** `call.start` başarılı olunca uygulama hemen
  `voice.join {room: "call:<id>"}` yapar (sessiz kip). 4.0 öncesi sunucu bunu reddederse hata
  gösterilmez; arama `active` olunca eskisi gibi katılır.
- **Aranan:** "Yanıtla"ya basınca mikrofon `call.accept` yoldayken açılır (`warmUp`);
  sözleşmeye uygun olarak kabulden önce açılmaz.
- **Sinyal sırası:** bütün teklif/yanıt adımları tek bir sıradan geçer (`SignalQueue`):
  bizim teklifimiz ve sunucunun yanıtı, sunucunun teklifi ve bizim yanıtımız, ICE yeniden
  kurma. Sunucunun teklifi bizim teklifimizin yanıtı uygulanmadan gelirse beklenir. Bu
  yetenek `voice.join` içinde `caps: ["queue"]` ile bildirilir; sunucu bunu görünce
  bağlantı kurulmadan da yeniden anlaşabilir (karşı tarafın hatları ilk turda eklenebilir).
- **Aday gönderimi:** varsayılan olarak ICE adayları eskisi gibi `voice.candidate` ile gider.
  Sunucu `voice.join` (ya da `voice.resume`) yanıtında `trickle: false` derse gönderilmez.
  Elle kapatmak için `VoiceController.trickleCandidates = false`.

### 2. Sessizde gönderim yok, Opus DTX

- Sessize alma ve bas-konuş artık `track.enabled = false` değil: mikrofonun izi göndericiden
  çıkarılır (`replaceTrack(null)`), hiç paket gitmez. Açınca iz geri takılır. Hızlı
  değişimler (bas-konuş) zincirlenir, yalnızca son istek uygulanır, aynı şey iki kez
  yapılmaz (`MicGate`).
- Android'de ekran paylaşımı telefon sesiyle yapılırken (karar 0050 §H) iz takılı kalır, eskisi
  gibi yalnızca mikrofonun payı yerelde susturulur.
- **Opus DTX:** sunucunun SDP'sinde (yanıt ve teklif) Opus `fmtp` satırına `usedtx=1` eklenir
  (libwebrtc gönderme ayarını karşı tarafın SDP'sinden okur). Sunucu kendisi `usedtx`
  yazıyorsa dokunulmaz. Kapatmak için `VoiceController.opusDtx = false`.

### 3. Yeniden bağlanma

- Bağlantı ayarı `continualGatheringPolicy: "gather_continually"`: yeni ağ bulunur.
- ICE `failed` olunca hemen, `disconnected` 3 saniyeden uzun sürünce, Android'de varsayılan ağ
  değişince (Wi-Fi ↔ mobil, `net.changed`) onarım başlar:
  1. Sunucu bağlantısı yaşıyor mu? 4 saniyelik bir `ping`. Ağ değişince eski TCP bağlantısı
     fark etmeden asılı kalabiliyor; cevap yoksa bağlantı hemen yenilenir
     (`AppState.reconnectNow`: çekirdekte `disconnect` + `connect`).
  2. Sunucu bağlantısı yaşıyorsa: `restartIce()` + tam bir `voice.offer` (ICE yeniden kurma).
- WebSocket kopunca çekirdek giderek artan aralıklarla dener (2, 4, 8… s); görüşme sırasında bu
  çok yavaş, bu yüzden en çok 3 saniyede bir hemen yeniden denetilir.
- WebSocket geri gelince `ready`'den sonra uygulama `voice.resume {room, caps}` gönderir;
  başarılıysa tam bir `voice.offer` ile ICE'yi yeniden kurar. Başarısızsa (30 s geçti ya da
  4.0 öncesi sunucu): bire bir arama bitmiş sayılır; oda ise baştan `voice.join` ile katılınır
  (kamera açıksa yine açılır).
- `ready` içinde `voice_active {room, call_id?}` gelir ama uygulamada süren görüşme yoksa
  (uygulama yeniden başladı) `voice.leave {room}` gönderilir, diğerleri 30 s hayalet görmesin.
- Onarım sürerken üstte ve sahnede **"Yeniden bağlanıyor…"**; 40 saniyede düzelmezse görüşme
  biter ("Bağlantı koptu."), bire bir aramada `call.end` gönderilir.

### 4. Ses öncelikli, görünmeyen görüntü alınmaz

- Her görüntü kutusu ekrana gelince boyunu bildirir (eskisi gibi `l`/`m`/`h`), ekrandan
  gidince (`dispose`: başka pencere, oda görünümü kapandı) "gizlendi" der.
- `voice.layers` artık her uzak görüntü için bir değer taşır: gösterilenler kendi
  düzeyinde, **gösterilmeyenler ve uygulama arkadayken hepsi `"off"`**. Yeni açılan kutu
  60 ms içinde, diğer değişiklikler 600 ms içinde toplanıp gönderilir.
- "Arkada": Flutter yaşam döngüsü `hidden`/`paused` (telefonda başka uygulama, masaüstünde
  pencere gizli, web'de başka sekme). `inactive` sayılmaz (çekilen bildirim perdesi,
  izin penceresi). Arkaya geçiş 1,5 saniye gecikmeli uygulanır, dönüş hemen.
- 4.0 öncesi sunucular `"off"`u tanımaz (en yüksek kalite sanır); onlara `"off"` yerine `"l"`
  gönderilir. Sunucunun 4.0 olduğu `ready.server.version` ile anlaşılır.

### 5. Android ses yolu

- Sesli bire bir arama telefon kulaklığından, görüntülü arama ve odalar hoparlörden başlar;
  sesli aramada kamera açılınca hoparlöre geçer.
- Arama/oda düğmelerinde ses yolu düğmesi: yalnızca kulaklık + hoparlör varsa ikisi arasında
  geçer; Bluetooth ya da kablolu kulaklık varsa liste açılır.
- Bluetooth/kablolu kulaklık bağlanınca ses ona geçer, ayrılınca önceki seçime ya da
  varsayılana döner (flutter_webrtc'nin `ondevicechange` olayı + `pickRoute`).
- Android 12+ Bluetooth kulaklıklar `BLUETOOTH_CONNECT` izniyle listelenir: ilk görüşmede
  bir kez sorulur.
- Telefon kulaklığından sesli aramada (kamera ve ekran paylaşımı kapalı) yakınlık sensörü
  ekranı karartır (`PROXIMITY_SCREEN_OFF_WAKE_LOCK`), telefon kulaktan uzaklaşınca ekran açılır.

### 6. Android simulcast

- flutter_webrtc 1.8.0 Android'de donanım VP8 kodlayıcısını simulcast bağdaştırıcısıyla
  sarıyor (LiveKit'in `SimulcastVideoEncoderFactoryWrapper`'ı, yazılım yedekli). Bu sürümde
  Android de masaüstüyle aynı katmanları gönderir: kamera `l` (¼), `m` (½), `h` (tam, 720p,
  1,2 Mbit/s); ekran `l`/`h`.
- Güvence: katmanlı hat kurulamazsa (istisna) o bağlantıda tek katmana düşülür. Gerçek
  cihazlarda sorun çıkarsa `VoiceController.androidSimulcast = false` yapılır; o zaman
  telefon kamerası 960×540, 800 kbit/s ile tek katman gider (izleyicilerin göstereceği en büyük
  boyut sunucudan gelmediği için sabit bir tavan seçildi).
- **Cihazda doğrulanmalı** (aşağıdaki listeye bakın).

### 7. Android'de arka planda kamera

- Görüşmede uygulama arka plana geçince kamera kapanır, `voice.media {camera: false}`
  gönderilir; dönünce (kamera açıktıysa) yeniden açılır ve `camera: true` gider. Ekran
  paylaşımı arka planda sürer. Bu yüzden ön plan hizmetine kamera türü eklenmedi.

### 8. Gelen arama bildirimi

- Push yükü (sözleşme): `{"type":"call","call_id","from","from_name","video","server"}` ve
  `{"type":"call_end","call_id"}`. FCM'de veri mesajı alanları (hepsi metin), UnifiedPush'ta
  gövdedeki JSON. Eski içeriksiz uyandırmalar (`magnup`, FCM `{"w":"1"}`) eskisi gibi
  bekleyen mesajları getirir.
- Android yerel olarak, Flutter başlamadan çalar (`IncomingCall`): yüksek önemli kanal
  "Gelen aramalar", telefonun zil sesi (`FLAG_INSISTENT` ile tekrarlı) ve titreşim, kilit
  ekranında görünür, tam ekran amaç (Android 14+ `USE_FULL_SCREEN_INTENT` izniyle), Android
  12+ `CallStyle.forIncomingCall` (olmazsa iki düğmeli sıradan bildirim). 45 saniyede kalkar.
- Uygulama öndeyse yerel bildirim gösterilmez: uygulamanın çalma kartı çalar. Uygulama
  arkadayken WebSocket üzerinden `call.ringing` gelirse de aynı yerel bildirim gösterilir
  (`call.show`; aynı `call_id` tek bildirim).
- Düğmeler `MainActivity`'yi açar (kilit ekranının üstünde, ekranı açarak):
  - **Yanıtla:** uygulama bağlanır, `ready`'den sonra `call.accept {id}` ve görüşmeye katılır
    (görüntülü aramada kamerayla).
  - **Reddet:** bağlanır, `call.decline {id}` gönderir, uygulama yalnızca bunun için
    açıldıysa geri çekilir (`moveTaskToBack`).
  - **Bildirime dokunma / tam ekran:** uygulamanın çalma kartı açılır.
- Push'un hangi hesaba ait olduğu `server` alanıyla bulunur (adres ya da ad; `https://`,
  sondaki `/` ve büyük/küçük harf fark etmez); tek Magnup hesabı varsa o.
- `call_end` push'u, `call.state ended/answered_elsewhere` ya da 45 saniye çalmayı durdurur.
- Android 14'te tam ekran izni yoksa Ayarlar → Bildirimler → Telefon'da "Gelen aramalar tam
  ekran çalsın" satırı çıkar, sistem sayfasına götürür.
- Linux masaüstü ve web: uygulama açıkken eskisi gibi uygulama içi çalma kartı; değişmedi.

### 9. Arayüz

- Ses çubuğu: "Yeniden bağlanıyor…" ve (arayan, çalarken) "Çalıyor…".
- Sahnenin üstünde "Yeniden bağlanıyor…" etiketi.
- Ses yolu düğmesi (Android).
- Ayarlar → Bildirimler → Telefon: arama push'unda arayanın adının gittiği yazıldı; Android
  14+ tam ekran izni satırı.

## Protokol: uygulamanın gönderdikleri ve beklediği (uzlaştırma için)

Gönderilen:

| Ne | Biçim | Not |
|---|---|---|
| Katılma | `voice.join {room, caps: ["queue"]}` | Yanıt: `{ice_servers, participants, trickle?}`; `trickle: false` aday göndermeyi keser |
| Arayan, çalarken | `voice.join {room: "call:<id>", caps: ["queue"]}` | `call.start` yanıtından hemen sonra; reddedilirse `active`'te yeniden |
| İlk teklif | `voice.offer {room, sdp, tracks: {mid: "audio"\|"camera"\|"screen"\|"screenaudio"}}` | Eskisi gibi; mikrofon hattı artık sendonly ve izsiz başlayabilir |
| ICE yeniden kurma | `voice.offer {room, sdp, tracks}` | Aynı yöntem, var olan bağlantıda; SDP yeni ICE kimlik bilgileri taşır, sunucunun eklediği alma hatları da içinde; `tracks` yalnızca bizim 4 hattımızı adlandırır |
| Sunucu teklifine yanıt | `voice.answer {room, sdp}` | Sıradan geçer |
| Yeniden giriş | `voice.resume {room, caps: ["queue"]}` | WebSocket geri gelince, `ready`'den sonra. Başarılıysa ardından ICE yeniden kurma teklifi. Yanıtta `ice_servers`/`trickle` varsa okunur (zorunlu değil). Hata → arama bitti / oda baştan |
| Hayalet temizliği | `voice.leave {room}` | `ready.voice_active` var ama uygulamada görüşme yok |
| Katmanlar | `voice.layers {room, caps: {"user\|camera": "l"\|"m"\|"h"\|"off", ...}}` | Her uzak görüntü listelenir; 4.0 öncesi sunucuya `"off"` yerine `"l"` |
| Kamera arkada | `voice.media {room, camera: false}` / dönünce `camera: true` | Android |
| Bağlantı yoklaması | `ping {}` | 4 s; onarım başında |
| Arama | `call.accept {id}`, `call.decline {id}`, `call.end {id}` | Push'tan gelen aramada `id` = push'un `call_id` |

Beklenen:

| Ne | Biçim |
|---|---|
| Sunucu teklifi | `voice.offer` olayı `{room, sdp, tracks}`; `caps: ["queue"]` ile bağlantı kurulmadan da gelebilir |
| `ready` | `voice_active {room, call_id?}` (isteğe bağlı) |
| `voice.resume` | Başarı ya da hata (hata → 30 s geçti) |
| Push | `{"type":"call","call_id","from","from_name","video","server"}` / `{"type":"call_end","call_id"}`; FCM'de veri alanları (metin, `video: "true"/"false"`), yüksek öncelik |
| `call.ringing` | Push'tan açılan uygulamaya yeniden gelirse aynı `id` olduğu için yok sayılır |
| `voice.speaking` | `{room, user, on}`: katılımcının `speaking` alanını günceller; `voice.state` içindeki `speaking` de okunmaya devam eder (eski sunucular) |

## Karar verilen ayrıntılar (sözleşmenin söylemediği)

1. Yetenek adı `caps: ["queue"]`, hem `voice.join` hem `voice.resume`'de.
2. Aday göndermeyi kapatma işareti: join/resume yanıtında `trickle: false`. Yoksa gönderilir.
3. `voice.resume` yanıtı `voice.join` yanıtı gibi okunur (`ice_servers`, `trickle`); boş olabilir.
4. ICE yeniden kurma da `voice.offer` ile; sunucu, var olan katılımcının yeni teklifini kabul
   etmeli (tam teklif: alma hatları dahil).
5. `"off"` yalnızca sunucu sürümü ≥ 4 ise; değilse `"l"`. Geliştirme sırasında sunucu sürümü
   3.2.0 kaldığı için denemelerde `"l"` gider; sürüm 4.0.0 olunca kendiliğinden `"off"`.
6. Kopmada uygulama 40 saniye bekler (sunucu 30 s tutar), sonra görüşmeyi bitirir.
7. Push'ta `server` alanı adres ya da ad olabilir; ikisi de eşleşir.
8. Bildirimden **Yanıtla** görüntülü aramayı kamerayla açar (WhatsApp gibi).
9. **Reddet** de uygulamayı açar (bağlantı gerekiyor); yalnızca bunun için açıldıysa geri çekilir.
10. Android simulcast açık; kapatma anahtarı ve tek katman tavanı (960×540, 800 kbit/s) hazır.
11. Arka plan için `inactive` sayılmaz; 1,5 s gecikme.
12. Bluetooth izni ilk görüşmede bir kez istenir; izin verildikten sonra kulaklık listesi
    bir sonraki görüşmede kesin görünür (flutter_webrtc'nin AudioSwitch'i başlarken okur).

## Gerçek cihazda denenecekler

Ortamda emülatör ve telefon yok: APK derlendi, birleşik manifest doğrulandı. Aşağıdakiler
telefonda (tercihen biri Android 14+, biri Android 12–13, biri Google servissiz + ntfy) ve
masaüstü/web ile karşılıklı denenmeli.

Açılış
- [ ] Sesli arama: aranan "Yanıtla"ya bastıktan sonra ilk sese kadar geçen süre (önce/sonra karşılaştır).
- [ ] Görüntülü arama: iki taraf da kamerasıyla açılıyor; kamera sesle aynı anda geliyor.
- [ ] Arayan çalarken bağlanıyor (4.0 sunucusu); çalarken karşı taraf hiçbir ses duymuyor.
- [ ] 3.2 sunucusunda arama eskisi gibi çalışıyor (erken katılma sessizce reddediliyor).
- [ ] Kalabalık odaya katılınca diğerlerinin ses/görüntüsü ilk turda geliyor (sıra).

Sessiz / DTX
- [ ] Sessize alınca karşı taraf hiçbir şey duymuyor; açınca ses hemen geliyor (gecikme/kırpılma yok).
- [ ] Bas-konuş hızlı bas-bırak: ilk hece kesilmiyor.
- [ ] Bağlantı penceresinde "Giden" sessizken ~0 kbit/s; konuşmadan dururken (DTX) çok düşük.
- [ ] Ayarlar → Ses'te gürültü bastırma değiştirince mikrofon sürüyor, sessizdeyse sessiz kalıyor.

Yeniden bağlanma
- [ ] Görüşmede Wi-Fi'yi kapat (mobil veriye geç): "Yeniden bağlanıyor…" çıkıp birkaç saniyede düzeliyor.
- [ ] Wi-Fi'yi geri aç: yine düzeliyor.
- [ ] Uçak kipi 10 s → kapat: görüşme sürüyor. 45 s → görüşme "Bağlantı koptu." ile bitiyor.
- [ ] Sunucuyu yeniden başlat (görüşme sırasında): görüşme sürüyor ya da odaya yeniden katılıyor.
- [ ] Masaüstünde ağ kablosunu 5 s çek: düzeliyor.

Görüntü
- [ ] Odadan başka kanala geç: o sırada gelen trafik düşüyor (bağlantı penceresi "Gelen"); dönünce görüntüler 1 s içinde geliyor.
- [ ] Telefonda uygulamayı arkaya al: gelen görüntü duruyor, kamera kapanıyor, diğerleri "kamera kapalı" görüyor; dönünce kamera açılıyor.
- [ ] Bildirim perdesini çekip bırakınca kamera kapanmıyor.

Ses yolu (Android)
- [ ] Sesli bire bir arama kulaklıktan, görüntülü arama ve oda hoparlörden başlıyor.
- [ ] Ses yolu düğmesi kulaklık ↔ hoparlör geçiyor.
- [ ] Bluetooth kulaklık görüşmede bağlanınca ses ona geçiyor, kapatınca telefona dönüyor; liste doğru.
- [ ] Kablolu kulaklık tak/çıkar.
- [ ] Kulaktan konuşurken ekran kararıyor, uzaklaştırınca açılıyor; hoparlöre geçince kararmıyor.
- [ ] İlk görüşmede "yakındaki cihazlar" izni bir kez soruluyor.

Simulcast (Android)
- [ ] Telefon kamerası açıkken masaüstünde küçük/büyük kutu arasında geçiş: kalite değişiyor (bağlantı penceresinde kare/sn ve bit hızı), görüntü donmuyor.
- [ ] Düşük donanımlı bir telefonda kamera görüntüsü gidiyor (yazılım yedeği). Sorun olursa `androidSimulcast = false`.
- [ ] Telefondan ekran paylaşımı sürüyor.

Gelen arama bildirimi (Android)
- [ ] Uygulama kapalı (son uygulamalardan silinmiş), ekran kilitli: arama tam ekran çalıyor, zil ve titreşim var.
- [ ] Uygulama arkada, ekran açık: üstte arama bildirimi (CallStyle düğmeleri) çalıyor.
- [ ] Yanıtla → uygulama açılıyor, bağlanıyor, görüşme başlıyor (kilit ekranının üstünde).
- [ ] Reddet → arayan "reddetti" görüyor, uygulama geri çekiliyor.
- [ ] Arayan iptal edince bildirim kayboluyor (`call_end`); başka cihazda yanıtlanınca kayboluyor.
- [ ] 45 s yanıtsız: bildirim kalkıyor, cevapsız arama kaydı.
- [ ] Android 14: tam ekran izni kapalıyken üst bildirim olarak çalıyor; Ayarlar satırı izin sayfasını açıyor.
- [ ] Google servissiz telefon + ntfy (UnifiedPush): aynı akış.
- [ ] Uygulama öndeyken push gelirse yalnızca uygulamanın çalma kartı çalıyor (çift zil yok).
- [ ] Rahatsız Etme açıkken davranış (sistem kuralına uyuyor).
