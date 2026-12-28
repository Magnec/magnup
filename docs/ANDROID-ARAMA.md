# Android'de gelen arama: her durumda çalması ve yanıtlanması (4.2.1, 4.2.2)

> 4.2.2 bölümü en üstte; 4.2.1'in incelemesi aşağıda olduğu gibi duruyor.
>
> 4.2.3: Telecom Android 13+ telefonlarda hiç devreye girmiyordu (yalnız eski `android.software.connectionservice`
> özelliğine bakılıyordu); düzeltildi ve emülatörde sınandı: [SES-SORUNU-4-2-3.md](SES-SORUNU-4-2-3.md).

## 4.2.2: tek yönlü ses, kilitli telefon, susmayan zil, Android'in arama sistemi

Proje sahibinin 4.2.1 raporu (2026-12-24, gerçek telefonlar):

1. Android uygulamasından ses karşıya hiç gitmiyor (sesli ve görüntülü, uygulama açıkken
   de); Android karşıyı duyuyor.
2. Telefon kilitliyken arama hiç gelmiyor.
3. Web'den arandı, uygulama arkadaydı, üst bildirim geldi ve titredi; arayan açılmadan
   kapattı; bildirim titremeye ve ekranda durmaya devam etti.
4. Onay: Android'in arama sistemine (Telecom) bağlanmak (WhatsApp/Telegram gibi).

Ortam 4.2.1'deki gibi: KVM yok, emülatör yok; kod incelemesi (flutter_webrtc 1.8.0 ve
içindeki `io.github.webrtc-sdk:android:150.7871.10` dahil, Java/Kotlin kaynak ve bayt kodu),
Kotlin derlemesi, Dart testleri (`magnup/android` kanalı taklit edilerek), sunucu testi.

### 1. Android'den ses gitmiyor

**İncelenen ve elenen olası nedenler** (kanıtıyla):

- *4.2'nin mikrofon kısıtları* (`community_prefs.dart`, `optional` listesi). flutter_webrtc
  Android `getUserMedia(audio)` → `MediaConstraintsUtils.parseMediaConstraints`: yalnız
  `mandatory` (harita) ve `optional` (tek anahtarlı haritaların listesi) okunur, değerler
  metne çevrilir; düz anahtarlar (`echoCancellation: true`) yok sayılır. Liste libwebrtc'de
  `CopyConstraintsIntoAudioOptions` ile ses seçeneklerine çevrilir; tanımadığı adları
  (`googEchoCancellation2`, `googDAEchoCancellation`, `googTypingNoiseDetection`,
  `googNoiseSuppression2`, `googAutoGainControl2`) yok sayar. Bozuk biçim yok, iz `ended`
  ya da `muted` olmaz, `getUserMedia` sessizce başka bir şeye dönmez. **Neden değil**; yine
  de liste libwebrtc'nin okuduğu dört ada indirildi (testli).
- *İzin*: izin yoksa `getUserMedia` hata verir ve 4.2.1'den beri arama "mikrofon yok" diye
  biter; proje sahibi görüşmede karşıyı duyuyor, yani katılım başarılı. **Neden değil.**
- *Sessize alma / bas-konuş / arka plan*: `voice.setBackground` yalnız görüntüyü ve kamerayı
  etkiler, mikrofona dokunmaz; `muted` her katılımda `false` başlar (sunucu sahnede ya da
  SPEAK hakkı yoksa `true` döndürür, bu da arayüzde görünür); `voiceMode` varsayılanı
  `activity`. **Neden değil.**
- *İz göndericiye takılmıyor mu*: teklif mikrofon açılmadan gider, iz sonra `replaceTrack`
  ile takılır (4.0'dan beri, karar 0053). Android'de `rtpSenderReplaceTrack` →
  `RtpSender.setTrack(track, false)`; libwebrtc'de `AudioRtpSender::SetSend` →
  `SetAudioSend(ssrc, …)` → gönderim akışı başlar, ADM kaydı `AudioState::AddSendingStream`
  ile açılır. Masaüstü uygulaması aynı yolu (aynı libwebrtc) kullanıyor ve sesi gidiyor.
  Akış doğru; **ama** `MicGate` `replaceTrack` hata verirse hatayı yutuyor ve bir sonraki
  sessize al/aç'a kadar yeniden denemiyordu: iz göndericiye hiç takılmazsa karşı hiçbir şey
  duymaz ve hiçbir yerde görünmezdi. Düzeltildi (aşağıda).
- *Ön plan hizmeti türü (Android 14)*: uygulama açıkken etkinlik görünür, mikrofon izinli;
  görüşme bağlanınca hizmet `microphone` türüyle başlar. Uygulama açıkken **neden değil**;
  arka planda yanıtlama (Bluetooth düğmesi, kilit ekranı) için aşağıda.
- *Sunucu*: Android'in görüntüsü masaüstüne ulaşıyor, yani aynı taşıma üzerinden giden
  paketler sunucuya varıyor. Ortam/SFU incelemesi (ayrı çalışma) Android biçimli teklifleri
  dört çeşitle denedi: sunucu sesi doğru iletiyor.
- **Asıl neden büyük olasılıkla karşı taraf**: aynı incelemede **web uygulamasının uzak sesi
  hiç çalmadığı** bulundu (`voice.dart` web'de uzak ses izini bir oynatıcıya bağlamıyordu,
  `totalSamplesReceived` 0 kalıyordu). Proje sahibinin denemesinde karşı taraf web'di:
  "Android'in sesi gitmiyor" aslında "web Android'in sesini çalmıyor". Bu, o çalışmada
  düzeltildi.

**Bulunan istemci hataları (Android'e özgü ya da Android'de görünür):**

1. **Telefonun mikrofonu sistem çapında sessizde kalabiliyor.** `AudioManager.setMicrophoneMute`
   bütün telefonun ayarıdır ve onu koyan uygulama gittikten sonra da kalır (başka bir arama
   uygulaması, bir telefon görüşmesi, kendi önceki aramamız). flutter_webrtc'nin ses yönetimi
   (`AudioSwitch`) etkinleşirken `mute(false)` der ve kapanırken eski hâli **geri yükler**.
   Sessizdeki mikrofon sıfır kaydeder: paketler gider, içi sessizlik; karşı taraf hiçbir şey
   duymaz, hiçbir şey hata vermez. Artık her katılımda ve sessizlik algılanınca Android
   tarafı `audio.unmute` ile denetleyip açar.
2. **Eş bağlantı hiç `dispose` edilmiyordu**, yalnız `close`. flutter_webrtc Android'de ses
   yönetimini (çağrı ses kipi `MODE_IN_COMMUNICATION`, ses odağı) son eş bağlantı
   `dispose` edilince bırakır. Bu yüzden ilk aramadan sonra telefon süreç boyunca "çağrı"
   kipinde kalıyordu (müzik çağrı akışından çalıyor, sonraki aramalar ses yönetimini yeniden
   başlatmıyor, `mute(false)` bir daha çağrılmıyordu). Artık `close` + `dispose`.
3. **`MicGate` başarısız `replaceTrack`'i yeniden denemiyordu** (yukarıda). Artık kendiliğinden
   3 kez yeniden dener.
4. **Hiçbir şey "sesiniz gitmiyor" demiyordu.** Yeni `MicHealth` (`voice_signal.dart`):
   görüşme istatistiklerinden (her 2 s) mikrofon hattının `outbound-rtp.packetsSent` ve
   `media-source.totalAudioEnergy` değerlerine bakar. Mikrofon açıkken:
   - paket çıkmıyorsa: 4 s sonra iz yeniden takılır, 8 s sonra mikrofon yeniden açılır,
     12 s sonra görüşme ekranında "Mikrofonunuzun sesi karşıya gitmiyor" yazar;
   - paketler çıkıyor ama enerji tam sıfırsa (dijital sessizlik: sistem susturmuş, başka bir
     uygulama mikrofonu tutuyor, uygulama izinsiz arka plandan kaydediyor, telefonun
     mikrofon erişimi anahtarı kapalı): 8 s sonra sistem mikrofonu açılır ve mikrofon
     yeniden açılır, 24 s sonra "Mikrofonunuz yalnız sessizlik veriyor: …" yazar. Gerçek bir
     mikrofon sessiz odada da biraz gürültü duyar, gürültü bastırma açıkken bile enerji
     tam sıfır kalmaz.
   Bu, gerçek telefonda kök nedeni de söyler: uyarı hiç çıkmıyorsa ses telefondan çıkıyor
   demektir (sorun sunucuda/karşı tarafta), "gitmiyor" çıkıyorsa iz/gönderim, "sessizlik"
   çıkıyorsa Android'in kaydı.
5. Ses yolu: ses yönetimi her aramada yeniden etkinleştiği için (2.) flutter_webrtc ilk uzak
   ses geldiğinde kendi varsayılanına (hoparlör) dönebilir; seçilen yol (sesli aramada
   ahize) uzak ses gelince yeniden uygulanır.

**Sonuç**: Android tarafında sesi her aramada, uygulama açıkken de "hiç" göndermeyen kesin
bir hata **bulunamadı**; mikrofon akışı ve kısıtlar libwebrtc düzeyinde doğru. Bulunan
1–3 belirli durumlarda (sistem mikrofonu sessizde kalmış, `replaceTrack` reddi, ikinci
arama) sesi kesebilen gerçek ama koşullu hatalar ve düzeltildi. Asıl şikâyetin en olası
nedeni web'in uzak sesi çalmamasıdır (yukarıda). `MicHealth` uyarısı telefonda hangisi
olduğunu gösterir: uyarı yoksa ses telefondan çıkıyor demektir.

### 2. Telefon kilitliyken arama gelmiyor

İki yol var:

- **Push (uygulama kapalı/uyuyor)**: resmi sunucunun ağ geçidinde Firebase anahtarı yok
  (GORUSMELER-4-2 §5.4), UnifiedPush uygulaması da yoksa push yok. "Hep bağlı kal" kapalıyken
  bağlantılar arka planda 45 s sonra uyutulur: o andan sonra arama gelmez.
  - **Hata**: Ayarlar'daki uyarı yalnız sunucunun "bu telefonu çaldıramam" yanıtına
    (`no_fcm`, `no_gateway`, `unreachable`) bakıyordu. Telefonun hiç uyandırma adresi
    yoksa (yapıda Firebase yok ya da Google servisleri yok, UnifiedPush uygulaması yok)
    sunucuya kayıt olunmaz, sunucu `none` der ve **hiçbir uyarı çıkmıyordu**. Artık bu durumda
    "Aramalar bu telefonu uyandıramıyor … yalnız 'Hep bağlı kal' açıkken gelir" yazar.
  - "Hep bağlı kal" açık ama Magnup pil iyileştirmesinden muaf değilse ayrı bir uyarı ve
    sistem sayfasına giden düğme.
- **Açık bağlantı ("Hep bağlı kal")**: ön plan hizmeti süreci tutar, Android ön plan
  hizmetine Doze'da da ağ verir (`FOREGROUND_SERVICE` süreç durumu), ama CPU uyur. Bağlantı bu
  sırada ölürse (ağ değişti, modem boştaki bağlantıyı kesti) çekirdek bunu ancak 75 s
  sessizlikten sonra anlar ve CPU uyurken zamanlayıcılar ilerlemez: ölü bağlantıyla arama
  çalmaz.
  - **KeepAlive**: "hep bağlı" hizmeti çalışırken ~10 dakikada bir Doze'da izinli bir alarm
    (`setAndAllowWhileIdle`) telefonu birkaç saniye uyandırır, Dart her Magnup bağlantısına
    `ping` atar, yanıt yoksa hemen yeniden bağlanır; Dart çalışmıyorsa başlatılır.
  - **Ağ değişince** (Wi-Fi ↔ mobil) yalnız görüşme değil, arka plandaki bütün bağlantılar da
    `ping` ile denetlenir, ölü olan hemen yeniden açılır.
  - Gelen aramanın bildirimi gösterilirken CPU 10 s uyanık tutulur (bildirim ve Dart'ın
    devamı uykuya takılmasın).

### 3. Arayan kapattı, bildirim çalmaya devam etti

Bildirimin anahtarı tutarlı (Dart `s.info.id` ↔ yerel `account|call_id`; test eklendi).
Asıl neden:

- **Bağlantı çalma sırasında uyutuluyordu.** "Hep bağlı kal" kapalıyken uygulama arkaya
  geçince 45 s'lik zamanlayıcı kurulur ve süresi dolunca bağlantıları **arama çalarken bile**
  kapatırdı (yalnız sesli oda denetleniyordu, çalan arama değil). Arama zamanlayıcının
  sonuna yakın geldiyse bildirim çaldı, bağlantı altından kapandı, arayanın kapatması
  (`call.state ended`) gelemedi; sunucu arayanın telefonuna push da atmadı, çünkü çalmaya
  başladığında telefon çevrimiçiydi (`pushed` boş). Bildirim 45 s dolana kadar titredi.
  Ağ kopması ya da Doze'da ölen bağlantı aynı sonucu verir.

Düzeltmeler:

- Uygulama: çalan ya da süren arama varken bağlantılar uyutulmaz; zamanlayıcı aramadan sonra
  yeniden başlar.
- Uygulama: çalan aramanın bağlantısı koparsa hemen yeniden bağlanılır (çekirdeğin artan
  bekleme süresi beklenmez); `ready` sonrası sunucu çalmayı yineler ya da arama 6 s içinde
  düşer (`_callAfterReady`) ve bildirim kalkar.
- **Sunucu (öneri, bu dalda yok)**: çalarken biten aramada `call_end` push'u yalnız
  çalınan (`pushed`) telefonlara gidiyor; çalmaya bağlantıdan başlayıp sonra bağlantısı
  kopan telefona gitmiyor. `end_call`'da aranan kişinin o an çevrimdışı telefonlarını da
  (`call_targets`) eklemek bunu kapatır; yama ve testi hazır, `voice.rs` başka bir çalışmada
  değiştiği için birleştirmeye bırakıldı. Push'u olmayan resmi sunucuda (Firebase anahtarı
  yok) zaten etkisiz; uygulama tarafındaki düzeltmeler bu durumda yeterli.
- Yerel: `call_end` push'u bildirimi, tam ekran arama ekranını ve Telecom aramasını
  kaldırır ve aramayı 90 s "bitti" olarak hatırlar: push'lar birbirini geçip `call_end`
  önce gelirse geç gelen çalma push'u çalmaz.

Öteki "zil susmuyor / eski ekran kalıyor" yolları:

| Durum | Ne olur (4.2.2) | Durum |
|---|---|---|
| Arayan çalarken kapattı, bağlantı açık | `call.state ended` → Dart → `call.cancel` (bildirim + yerel ekran) + `telecom.end missed` | kod + Dart testi |
| Arayan kapattı, bağlantı çalarken koptu/uyutuldu | Uyutulmaz; koparsa hemen yeniden bağlanır, `ready` sonrası arama 6 s içinde düşer | kod + Dart testi |
| Başka cihazda yanıtlandı | `answered_elsewhere` → kalkar, Telecom "başka yerde yanıtlandı" | kod + Dart testi |
| Başka cihazda reddedildi | `ended declined` (aynı yol) | kod |
| Cevapsız (sunucunun çalma süresi) | `ended missed`; yerelde `setTimeoutAfter` 45 s, yerel ekran 45 s, Telecom 50 s | kod |
| Uygulama çalarken öldürüldü | Bildirim 45 s sonra kendi kalkar; sunucunun `call_end` push'u (push varsa) hemen kaldırır | kod |
| Dart hiç çalışmıyor (push ile çaldı) | `call_end` push'u yerelde işlenir (Dart gerekmez) | kod |
| `call_end` push'u çalma push'undan önce geldi | Çalma push'u yok sayılır (90 s) | kod |

### 4. Android'in arama sistemi (Telecom, self-managed)

Proje sahibi onayladı (Bluetooth/araçtan yanıtlama, telefon görüşmesinde bekletme, Rahatsız
Etmeyin uyumu, ses yönlendirmesi). `androidx.core:core-telecom` Gradle önbelleğinde yok
(çevrimdışı derleme), platformun `ConnectionService` API'si doğrudan kullanıldı
(`MagnupTelecom.kt`).

Tasarım:

- `MANAGE_OWN_CALLS` izni (normal izin, kendiliğinden verilir), `MagnupConnectionService`
  (`BIND_TELECOM_CONNECTION_SERVICE`), `CAPABILITY_SELF_MANAGED` + görüntülü arama yetenekli
  bir `PhoneAccount` ("Magnup aramaları"), ilk aramada kaydedilir.
- **Gelen arama**: `IncomingCall.show` bildirimi eskisi gibi hemen gösterir (Dart'sız da) ve
  aramayı `addNewIncomingCall` ile Telecom'a verir. Telecom bağlantıyı oluşturur (çalıyor);
  `onShowIncomingCallUi` bizim bildirimimizi/yerel ekranı kullanır (bildirim yoksa yeniden
  gösterir). Bluetooth kulaklık / araç / saat:
  - **Yanıtla** (`onAnswer`): yerel arama ekranı açıksa onun Yanıtla'sı (ekrandaki etkinlik
    MainActivity'yi açabilir); değilse MainActivity yanıt anahtarıyla açılmaya çalışılır ve
    arama ayrıca Dart'a verilir (Android arka plandan etkinlik açtırmazsa da yanıtlansın).
  - **Reddet** (`onReject`): bildirimdeki Reddet ile aynı (`IncomingCall.decline`).
- **Giden arama**: Dart arama başlayınca `telecom.outgoing` → `placeCall` → bağlantı
  "aranıyor"; yanıtlanınca `telecom.active` → `setActive`.
- Uygulama öndeyken yanıtlanan gelen arama (bildirim gösterilmemişti): `telecom.active`
  Telecom'a hemen etkin olarak eklenir.
- **Bitiş**: Dart her bitişte `telecom.end {reason}` (local, remote, missed, rejected,
  elsewhere, error) → `setDisconnected(DisconnectCause)` + `destroy`. Dart, aramanın durumunu
  her yeniden çizimde ve her bitişte (`_callGone`) Telecom'la eşitler (`_syncTelecom`).
- **Bekletme**: `CAPABILITY_HOLD | SUPPORT_HOLD`. Görüşme sırasında telefon görüşmesi
  yanıtlanınca Android `onHold` der: Dart mikrofonu göndericiden alır ve gelen sesi kapatır
  (kişinin kendi sessize almasına dokunmadan), ekranda "Beklemede"; `onUnhold` ya da
  "Sürdürmek için dokunun" geri alır. Telefon görüşmesi Magnup görüşmesi sürerken "bekleyen
  arama" olarak çalar.
- **Ses yolu**: uygulama yol seçince (`_applyRoute`) Telecom'a da söylenir
  (API 34+ `requestCallEndpointChange`, öncesi `setAudioRoute`); Telecom yolu değiştirince
  (kulaklık bağlandı, sistemin kendi denetimi) Dart'a `route` gelir ve flutter_webrtc aynı
  yola geçer. Kulaklığın sessize alma düğmesi `mute` olarak gelir. `setAudioModeIsVoip(true)`.
- **Desteklenmeyen telefon**: `android.software.connectionservice` yoksa, izin yoksa ya da
  kayıt bir kez hata verirse Telecom süreç boyunca kapanır; aramalar 4.2.1'deki gibi çalışır
  (bildirim, yerel ekran, flutter_webrtc ses yolu). Telecom bağlantıyı reddederse
  (`onCreate…ConnectionFailed`: acil arama, bekletilemeyen başka arama) yalnız bizim
  bildirimimiz kalır.
- Rahatsız Etmeyin: bildirim `CATEGORY_CALL` ve kişi bilgisiyle; Telecom'daki self-managed
  arama sistemin "görüşmede" durumunu doğru gösterir. "Aramalar: herkes" dışında DND
  Magnup aramasını yine susturabilir (sınır).

Sınırlar / cihazda denenecek: arka planda (ekran açık, kilit açık, uygulama arkada) Bluetooth
ile yanıtlamada Android 14+ mikrofonu arka plandan açmaya izin vermeyebilir; `MicHealth`
o zaman "yalnız sessizlik" uyarısını gösterir ve uygulamayı öne getirmek sesi açar.

### 4.2.2 senaryo matrisi (eklenenler)

| Durum | Ne olur | Durum |
|---|---|---|
| Uygulama açık, sesli/görüntülü, mikrofon sistemde sessizde kalmış | Katılımda `audio.unmute` açar | kod |
| `replaceTrack` bir an reddedildi | `MicGate` 3 kez yeniden dener | kod + test |
| Mikrofon hattından paket çıkmıyor | 4 s iz yeniden, 8 s mikrofon yeniden, 12 s uyarı | kod + test |
| Paketler sessizlik taşıyor | 8 s sistem mikrofonu + mikrofon yeniden, 24 s uyarı | kod + test |
| İkinci arama (aynı süreç) | Ses yönetimi yeniden başlar (`dispose`), seçilen yol korunur | cihaz |
| Kilitli, "hep bağlı" kapalı, push yok | Arama gelmez; Ayarlar'da "Aramalar bu telefonu uyandıramıyor" | kod |
| Kilitli, "hep bağlı" açık, Doze | Alarm ~10 dk'da bir bağlantıyı denetler; ağ değişince hemen | cihaz |
| "Hep bağlı" açık, pil iyileştirmesi açık | Ayarlar'da uyarı + sistem sayfası | kod |
| Bluetooth kulaklıktan yanıtla/reddet/kapat | Telecom `onAnswer`/`onReject`/`onDisconnect` | cihaz |
| Görüşmede telefon görüşmesi yanıtlandı | Magnup "Beklemede", bitince sürdür | cihaz |
| Araç/kulaklık bağlandı | Ses yolu Telecom'dan Dart'a, flutter_webrtc izler | cihaz |
| Telecom yok / reddetti | 4.2.1 davranışı | kod |

### Gerçek telefonda denenecekler (4.2.2)

1. Uygulama açıkken web'den sesli ve görüntülü arama: Android'in sesi karşıya gidiyor mu?
   Gitmiyorsa görüşme ekranında hangi uyarı çıkıyor ("gitmiyor" / "yalnız sessizlik" / hiç)?
2. Aynı aramayı ikinci kez (uygulamayı kapatmadan) ve bir müzik uygulaması çaldıktan sonra.
3. "Hep bağlı kal" kapalı, Ayarlar → Telefon'da "Aramalar bu telefonu uyandıramıyor" görünüyor mu?
4. "Hep bağlı kal" açık, pil iyileştirmesi kapalı: telefon kilitli 15–30 dk bekledikten sonra
   arama geliyor mu? Wi-Fi'yi kapatıp mobil veriyle de.
5. Uygulama arkada, web'den ara, çalarken web'den kapat: bildirim hemen kalkıyor mu? Aynısını
   uygulamayı arkaya aldıktan ~40 s sonra arayarak.
6. Bluetooth kulaklıkla gelen aramayı yanıtla / reddet; görüşmede kulaklıktan kapat.
7. Magnup görüşmesi sürerken telefonla aranıp hücresel aramayı yanıtla: Magnup "Beklemede"
   olmalı; hücresel bitince "Sürdürmek için dokunun".
8. Görüşmede kulaklık/araç bağla-çıkar: ses doğru yere geçiyor mu?

---

## 4.2.1 incelemesi

4.2.0'dan sonra proje sahibi: "gelen sesli/görüntülü aramada Yanıtla düğmesi yok, arama
yanıtlanamıyor". Bu belge Android'in yerel tarafını (Kotlin: `IncomingCall`, `MainActivity`,
`AppEngine`, push alıcıları, arka plan servisi) her durum için inceler. Uygulamanın kendi çalma
kartı ve Dart'taki arama durumu ayrı bir işin konusu (`voice_ui.dart`, `magnup_ops.dart`).

## Ortam: neyle denendi

- Bu makinede **KVM yok** (`/dev/kvm` yok, 2 çekirdek): Android emülatörü çalıştırılamadı
  (x86_64 emülatörü KVM'siz pratikte açılmıyor, ARM görüntüsü hiç). Gerçek bir senaryo
  `adb` ile sürülemedi.
- Yapılanlar: kodun satır satır incelenmesi (Android çerçevesinin ve Flutter gömücüsünün
  davranışıyla karşılaştırarak), Kotlin derlemesi (`compileDebugKotlin`), Android lint,
  Flutter testleri (yeni: `app/test/android_call_test.dart`, `magnup/android` kanalı taklit
  edilerek), `flutter analyze`.
- JVM birim testi (Robolectric) eklenemedi: Maven deposuna bu ortamdan ulaşılamıyor.

Matristeki durumlar: **kod** = kod incelemesi (ve varsa Dart testi) ile doğrulandı, gerçek
cihazda denenmedi; **cihaz** = mantığı doğru görünüyor ama üreticiye/Android sürümüne bağlı,
gerçek telefonda denenmeli; **sınır** = bilinen, bu sürümde çözülmeyen kısıt.

## Bulunan hatalar

### 1. Kilitli telefonda arama açılınca çalma susuyor, ekranda yanıtlayacak bir şey kalmıyordu

Tam ekran amaç (`setFullScreenIntent`) uygulamanın kendisini (`MainActivity`) açıyordu ve
`onCallIntent` **her** eylemde, "open" dahil, bildirimi hemen kaldırıyordu (zil, titreşim,
Yanıtla/Reddet düğmeleri onunla gider). Uygulama kapalıysa (süreç yok, push ile çaldı) Flutter
motorunun başlaması, Rust çekirdeğinin açılması, hesapların yüklenmesi birkaç saniye sürer;
`call.launch` bunların sonunda sorulur. Bu sürede ekranda açılış görüntüsü vardır, zil susmuştur,
düğme yoktur. Flutter'ın çalma kartı da herhangi bir nedenle gelmezse (hesap eşleşmedi, kart
çizilmedi) arama sessizce kaybolur. Proje sahibinin "Yanıtla düğmesi yok" dediği durumun yerel
taraftaki karşılığı bu.

Düzeltme:

- Tam ekran amaç artık **yerel arama ekranını** açar: `IncomingCallActivity` (kilit ekranının
  üstünde, ekranı açar, ekranı açık tutar; arayanın adı, sesli/görüntülü, büyük **Reddet** ve
  **Yanıtla**). Flutter'ı beklemez, anında çizilir. Bildirim arkada çalmaya devam eder.
  - **Yanıtla**: `MainActivity`'yi aramanın canlı "answer" anahtarıyla açar (kilit ekranının
    üstünde); Dart `call.action answer` / `call.launch` ile aramaya katılır.
  - **Reddet**: `IncomingCall.decline` → bildirim kalkar, Dart `call.decline` gönderir (Dart
    çalışmıyorsa ekransız başlatılır, bkz. 3).
  - Arama başka yerde yanıtlanınca, bitince, reddedilince ya da 45 s dolunca ekran kapanır
    (`IncomingCall.cancel` → `IncomingCallActivity.close`; ekran geri gelince bildirim yoksa
    kendini kapatır).
  - Ses tuşları zili susturur (bildirim sessiz kanala, `magnup_calls_silent`, taşınır; Android
    eski bildirimin çaldığını durdurur), arama ekranda kalır.
- Bildirime **dokunmak** ("open") bildirimi artık kaldırmaz: uygulamanın çalma kartı gelince
  Dart kaldırır (`setVisible(true)` / `handleCallPush('open')` → `call.cancel`). Kart hiç
  gelmezse bildirim Yanıtla düğmesiyle 45 s çalmaya devam eder.

### 2. Kilit ekranında bildirimin "Reddet"i önce kilidi açtırıyordu

Bildirim düğmeleri etkinlik (`PendingIntent.getActivity`) açıyordu. SystemUI, kilit ekranındaki
bir bildirim düğmesi etkinlik açacaksa önce kilidi açtırır (`dismissKeyguardThenExecute`).
Reddetmek için PIN/desen istenmesi ve ardından uygulamanın açılıp geri çekilmesi kötü bir deneyim.

Düzeltme: **Reddet** bir yayın (`CallActionReceiver`, dışa kapalı, anahtarı yine denetlenir).
Kilit açtırmaz, uygulamayı açmaz; Dart çalışıyorsa hemen, çalışmıyorsa ekransız başlatılıp
`call.launch` ile reddeder (alıcı süreci 9 s önde tutar). **Yanıtla** etkinlik olmak zorunda
(görüşme ekranı gerekir): tam ekran izni yoksa (aşağıda) kilit ekranındaki bildirimden yanıtlamak
kilidi açtırır.

### 3. Süreç öldürülünce, yeniden başlatınca, güncellemeden sonra: "Hep bağlı kal" bağlı kalmıyordu

`MagnupService` `START_STICKY`. Android (ya da üretici: Xiaomi, Samsung, Huawei son uygulamalardan
kaydırınca) süreci öldürünce servisi boş bir niyetle yeniden başlatır: bildirim yine "Magnup"
görünür ama Flutter motoru ve Dart yoktur, kimse bağlanmaz. Sunucu telefonu çevrimdışı görür,
push'a döner; resmi sunucuda Firebase anahtarı olmadığından (GORUSMELER-4-2 §5.4) push da yoktur:
**hiçbir şey çalmaz**, kullanıcı ise bildirime bakıp bağlı sanır. Telefon yeniden başlayınca ya da
uygulama güncellenince de uygulama açılana kadar hiçbir şey çalışmıyordu.

Düzeltme:

- `AppEngine.startDart`: süreç motorunda Dart'ı etkinlik olmadan başlatır (ekran yok). Dart
  `engine.headless` ile bunu sorar ve kendini arka planda sayar (`setActive(false)`): arama
  bildirimle çalar, bağlantılar "hep bağlı kal"ı izler. Uygulama sonra açılırsa etkinlik çalışan
  motora bağlanır.
- `MagnupService` boş niyetle (yeniden başlatma) ya da `ACTION_RESTART` ile gelince Dart'ı başlatır.
- `BootReceiver` (`BOOT_COMPLETED`, `MY_PACKAGE_REPLACED`): servis en son "hep bağlı kal" için
  başlatılmışsa (`keep_connected`, `service.start` düz bağlantıyla yazılır, `service.stop` siler)
  servisi yeniden başlatır. Android 14+'da tür `remoteMessaging` (açılışta izinli türlerden).

### 4. Uygulamadan çalma kartı açıkken çıkılınca (güç tuşu, ana ekran) arama yanıtlanamıyordu

Uygulama öndeyken bağlantıdan gelen arama yalnız uygulamanın kendi kartıyla ve sesiyle çalar
(yerel bildirim gösterilmez). Kart açıkken güç tuşuna basılırsa ya da ana ekrana dönülürse kart
görünmez olur, uygulamanın zil sesi çalmaya devam eder, ama kilit ekranında ya da bildirimlerde
yanıtlanacak hiçbir şey yoktur (kilit açılıp uygulamaya dönmek gerekir).

Düzeltme (`app_state.dart` `setVisible`): çalan gelen arama varken uygulama görünmez olunca
uygulamanın zili durur ve arama bildirimi gösterilir (kilitliyse tam ekran yerel arama ekranı);
geri gelince eskisi gibi bildirim kalkar, kart çalar. Test: `android_call_test.dart`.

### 5. Küçük düzeltmeler

- `MainActivity.onDestroy` sonradan oluşturulmuş yeni bir örneğin kanal işleyicilerini ekransız
  olanlarla değiştirebiliyordu (iki örnek aynı motoru paylaştığında). Artık yalnız motoru en son
  gösteren örnek bırakırken yapılır.
- Bekleyen arama eylemi (`call.launch`) etkinliğe değil sürece ait (`AppEngine`): ekransız
  başlatılan Dart da sorabilir.

## Akış (4.2.1)

```
 push (call) ─► CallPushReceiver (FCM) ─┐
           └──► MagnupPushService (UP) ─┼► IncomingCall.show: bildirim (CallStyle), zil, titreşim
 bağlantı (call.ringing, uygulama arkada) ─┘        │
                                                    ├─ kilitli/uyuyor ─► IncomingCallActivity
                                                    │                    ├ Yanıtla ─► MainActivity ─► Dart: call.accept
                                                    │                    └ Reddet ─► Dart: call.decline (ekransız)
                                                    ├─ Yanıtla düğmesi ─► MainActivity ─► Dart: call.accept
                                                    ├─ Reddet düğmesi ──► CallActionReceiver ─► Dart: call.decline
                                                    └─ dokunma ─────────► MainActivity: çalma kartı (bildirimi Dart kaldırır)
```

## Senaryo matrisi

| Durum | Ne olur (4.2.1) | Durum |
|---|---|---|
| Uygulama önde, bağlantıdan arama | Uygulamanın çalma kartı ve zili; yerel bildirim yok | kod (kart: Dart işi) |
| Uygulama önde, FCM/UP push'u (bağlantı kopuk) | Yerel taraf çalmaz (`inFront`), Dart `onCallPush` → kart | kod |
| Önde, kart çalarken güç tuşu / ana ekran | Bildirim + kilitliyse yerel arama ekranı (hata 4) | kod + Dart testi |
| Arkada (etkinlik duruyor), bağlantı açık | Dart `call.show` → bildirim; kilit açıksa üst bildirim (Yanıtla/Reddet), kilitliyse yerel ekran | kod |
| Arkada, 45 s sonra bağlantı uyutuldu ("hep bağlı" kapalı) | Yalnız push ile çalar; resmi sunucuda FCM anahtarı yok → UnifiedPush yoksa çalmaz | sınır (sunucu ayarı) |
| Son uygulamalardan kaydırıldı, süreç yaşıyor (servis) | Motor süreçte kalır (4.2), Dart çalar | kod |
| Kaydırıldı, üretici süreci öldürdü | Servis yeniden başlar, Dart ekransız başlar, bağlanır (hata 3) | cihaz |
| Telefon yeniden başladı, "hep bağlı" açık | `BootReceiver` → servis → Dart ekransız (hata 3) | cihaz |
| Uygulama güncellendi | `MY_PACKAGE_REPLACED` → aynı | cihaz |
| Uygulama zorla durduruldu (Ayarlar → Durmaya zorla) | Android hiçbir şey teslim etmez (FCM de) | sınır |
| Ekran kilitli / kapalı | Tam ekran amaç → yerel arama ekranı, ekran açılır | cihaz |
| Doze | FCM yüksek öncelikli push Doze'u deler; açık bağlantı Doze'da ağsız kalabilir → pil iyileştirmesinden muaf tutulmalı (Ayarlar → Telefon) | cihaz |
| Yanıtla (bildirim, kilit açık) | `MainActivity` (anahtar) → `call.action`/`call.launch` → `call.accept` | kod |
| Yanıtla (yerel arama ekranı, kilitli) | `MainActivity` kilit ekranının üstünde → görüşme | cihaz |
| Reddet (bildirim, kilitli) | Yayın, kilit açtırmaz (hata 2) | kod |
| Reddet (yerel ekran), Dart çalışmıyor | Dart ekransız başlar, bağlanır, reddeder | cihaz |
| Bildirime dokunma | Uygulama açılır; bildirim kart gelene kadar çalar (hata 1) | kod |
| Arama başka cihazda yanıtlandı / bitti | `call_end` push'u ya da `call.state` → bildirim ve yerel ekran kalkar | kod |
| 45 s yanıt yok | `setTimeoutAfter`, yerel ekran kendi zamanlayıcısıyla kapanır | kod |
| Ses tuşu (yerel ekran) | Zil ve titreşim durur, arama ekranda kalır | cihaz |
| Bildirim izni yok (Android 13+) | Bildirim gösterilemez. Dart çalışıyorsa kendi zilini çalar (uygulamaya girince kart). Uygulama kapalıysa hiçbir şey çalamaz: Android arka plandan ekran açtırmaz. Ayarlar'da "Gelen aramalar çalamaz" uyarısı | sınır |
| "Gelen aramalar" türü kapalı | Aynı (uyarı "tür kapalı") | sınır |
| Tam ekran izni yok (Android 14+) | Üst bildirim (CallStyle izinli: `FLAG_FSI_REQUESTED_BUT_DENIED`), kilit ekranında bildirim; Reddet kilitsiz, **Yanıtla kilidi açtırır**; Ayarlar'da uyarı + sistem sayfası | cihaz |
| Rahatsız Etmeyin | `CATEGORY_CALL`; "aramalar: herkes" ise çalar, "yıldızlı kişiler" ise çalmaz (Magnup kişileri telefon rehberinde değil). Kullanıcı Magnup'ı DND istisnalarına ekleyebilir | sınır |
| Bluetooth kulaklık | Zil telefonun zil yoluyla kulaklığa gider; **kulaklığın yanıtla düğmesi çalışmaz** (Telecom/ConnectionService yok); görüşmede ses yolu flutter_webrtc ile kulaklığa geçer (BLUETOOTH_CONNECT izni gerekir) | sınır |
| Hücresel arama sürerken | Android bildirim sesini görüşme içi bip'e çevirir; Magnup yanıtlanırsa mikrofon hücresel aramayla çakışır, beklemeye alma yok | sınır |
| Magnup görüşmesi sürerken (PiP açık) | Sunucu meşgul kişiyi çaldırmaz; PiP'te görüntü sürer (`inactive`) | kod |
| İki Magnup hesabı | Bildirim, anahtar, PendingIntent ve yerel ekran hesap+arama numarasıyla ayrılır; yerel ekran aynı anda bir aramayı gösterir (ikincisi bildirimde) | kod |
| FCM ile gelen arama | `CallPushReceiver`, `mac` denetimi → bildirim | kod |
| UnifiedPush ile gelen arama | `MagnupPushService`, yalnız şifre çözülmüş gövde, `mac` → bildirim | kod |
| İmzasız push (4.1 öncesi sunucu) | Çalmaz; Dart bağlanır, arama `call.ringing` olarak gelir | kod |
| Görüşmede yakınlık sensörü | `PROXIMITY_SCREEN_OFF_WAKE_LOCK`, bırakırken kulaktan uzaklaşmayı bekler | kod |
| Görüşme bitince kilit ekranı | Dart `lockscreen false` → uygulama kilidin arkasına geçer | kod |
| PiP giriş/çıkış (görüntülü) | 12+: `setAutoEnterEnabled`; 8–11: `onUserLeaveHint`; `pip.changed` Dart'a | cihaz |

## Gerçek telefonda denenmesi gerekenler

1. Kilitli ve ekranı kapalı telefona (uygulama kapalı ve arkada iki ayrı deneme) arama: yerel
   ekran anında gelmeli; Yanıtla görüşmeyi kilit ekranının üstünde açmalı; Reddet kilitsiz
   kapatmalı ve arayan "reddetti" görmeli.
2. Ses tuşu: zil susmalı, ekran kalmalı.
3. Kilit açıkken başka uygulamadayken: üst bildirimde Yanıtla/Reddet; Reddet uygulamayı açmamalı.
4. Uygulamada kart çalarken güç tuşu: tam ekran yerel arama ekranı gelmeli.
5. "Hep bağlı kal" açık: son uygulamalardan kaydırma (özellikle Xiaomi/Samsung), yeniden başlatma,
   APK güncellemesi; ardından uygulamayı açmadan arama gelmeli. Bildirim çubuğunda "Bağlantı"
   bildirimi görünmeli.
6. Android 14+: Ayarlar → Uygulamalar → Magnup → Tam ekran bildirimleri kapalıyken davranış.
7. Rahatsız Etmeyin, Bluetooth kulaklık, hücresel görüşme sırasında arama (sınırları doğrulamak).

## İleride (öneri, karar gerekir)

- **Telecom `ConnectionService` (self-managed)**: Bluetooth kulaklık/araç düğmesiyle yanıtlama,
  hücresel aramayı beklemeye alma, DND'de arama uygulaması gibi davranma, sistemin arama
  ekranıyla uyum. Büyük bir iş ve `MANAGE_OWN_CALLS` izni; ayrı bir karar konusu.
- Resmi sunucuya Firebase anahtarı (GORUSMELER-4-2 §5.4): uygulama kapalıyken push'la çalma.


## Telecom'u kapatma anahtarı (4.2.2)

Ayarlar → Telefon → **Android'in arama sistemini kullan** (varsayılan açık). Telecom ile flutter_webrtc telefonun ses kipini ve ses odağını ayrı ayrı yönetiyor; bazı telefonlarda bu çakışabilir (bağımsız inceleme, TUR-25). Böyle bir telefonda anahtar kapatılınca Telecom hiç kullanılmaz ve uygulama 4.2.1'deki gibi çalışır. Tercih hem uygulamanın ayarlarında hem yerel tarafta (`magnup_telecom` SharedPreferences) tutulur.

## Yeni kurulan telefonda mikrofon (5.3.1)

**Belirti:** aynı sürüm bir telefonda çalışıyor, yeni kurulan telefonda karşı taraf sizi duymuyor; 45 saniye
sonra "Mikrofonunuzun sesi karşıya gitmiyor … çıkıp yeniden girin" yazıyor.

**Neden:** 4.x'ten beri bağlantı ve mikrofon aynı anda açılıyor. İzin ilk kez soruluyorsa bağlantı, izin penceresi
açıkken kuruluyor. libwebrtc'nin ses aygıtı `AudioRecord`'u izinsiz açmaya çalışıyor
(`AudioFlinger could not create record track, status: -1`) ve bu hatadan sonra **süreç yeniden başlayana kadar**
bir daha kaydetmiyor. İzin verilmesi, mikrofonu yeniden açmak, yeni `PeerConnection` (`AudioDeviceWatch`)
düzeltmiyor. Emülatör denemesi izinleri `pm grant` ile önceden verdiği için bunu görmemişti.

**Düzeltme:** `AppState.micReady()`; `perm.media` izni ister ve yanıtı bekler. `startCall`, `_accept` ve
`VoiceController.join` ondan önce hiçbir şey kurmaz (karşı telefon da çalmaz). Aynı anda başka bir izin penceresi
varsa Android isteği boş yanıtlar; MainActivity yarım saniyede bir yeniden sorar. Kilit ekranında önce kilit
açtırılır. İzin verilmezse gelen arama kartı kalır, sayfa ayarlara götürür. **Kural: izin verilmeden
`PeerConnection` kurulmaz.**

**Deneme:** `tools/e2e/android_call.py` durumları `ask` (izin sorulunca verilir), `slow` (15 s sonra), `deny`
(reddedilir, sonra ayarlardan verilir), `home` (konuşurken uygulamadan çıkılır; `dumpsys` ile hizmet türü ve
"silenced" bakılır). 5.3.0'da izin sorulan dört durumun dördünde mikrofon hattından sıfır paket çıktı; düzeltmeyle
yedi yeni durumun hepsi geçti. Dart tarafı: `app/test/mic_permission_test.dart`.
