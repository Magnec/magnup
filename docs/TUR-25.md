# Tur 25 — 4.2.1 / 4.2.2: aramalar, medya, arayüz denetimi

## Bağımsız inceleme (4.2.2)

4.2.0'dan (`cb521b1`) 4.2.2'ye (`2103dc0`) kadar olan değişiklikler, kodu yazmamış biri
tarafından gözden geçirildi: sunucunun arama durum makinesi (cihaza bağlı arama,
`answered_elsewhere`, cevaplanıp gelinmeyen aramanın bitmesi, çevrimdışı telefona `call_end`),
uygulamanın arama durumu (`magnup_ops.dart`, `app_state.dart`, `voice.dart`, `voice_signal.dart`),
Android'in yerel arama parçaları (`IncomingCall`, `IncomingCallActivity`, `CallActionReceiver`,
`MagnupTelecom`, `KeepAlive`, `AppEngine`, `MagnupService`, `BootReceiver`, manifest), RED ve
SFU değişiklikleri (`voice.rs`, `third_party/str0m`), web'de uzak sesin çalınması, sürüm
numarası düzeltmesi, arayüz denetiminin davranışa dokunan kısımları ve lisans kayıtları.

### Düzeltilenler

| # | Önem | Yer | Senaryo | Düzeltme |
|---|---|---|---|---|
| 1 | Orta | `voice.rs` `call.accept` | Telefon aramayı bağlantısı üzerinden çaldırdı (çevrimiçiydi, push gitmedi), çalarken bağlantısı koptu (uykuya alındı, ağ değişti), arama bilgisayardan cevaplandı. `answered_elsewhere` olayı telefona ulaşamıyor, `call_end` push'u yalnız başta push gönderilen telefonlara gidiyordu: telefon 45 s çalmaya devam ediyordu. 4.2.2'nin arayan kapatınca düzelttiği boşluğun cevaplama tarafı. | `end_call`'daki gibi, şu an çevrimdışı olan telefonlar da `call_end` (answered_elsewhere) alır. Test: `an_answer_elsewhere_reaches_the_callee_phone_that_went_offline_while_ringing`. |
| 2 | Orta | `voice.dart` `_playOnWeb` | Web'de bir göndericinin iki ses hattı (mikrofon ve ekran sesi) aynı teklifte gelince iki oynatıcı yapılıyor, ilki haritadan düşüp aynı akışı ikinci kez, ses ayarı uygulanmadan ve sayfa kapanana kadar çalıyordu (yankı gibi çift ses). Ayrıca oynatıcı hazırlanırken odadan çıkılırsa oynatıcı serbest bırakılmıyordu. | Oynatıcılar hazır olmadan haritaya `Future` olarak konur; ayrılınca hepsi beklenip kapatılır; ayrılmadan sonra hazır olan oynatıcıya akış verilmez. |
| 3 | Düşük | `MagnupTelecom.kt` | Aynı arama Telecom'a bağlantısı yapılmadan ikinci kez verilirse (push ile bağlantı, uygulama arka plana gidip geri gelince) iki bağlantı oluşuyor, ikincisi birincinin yerini alıyor; birincisi Telecom'da sonlandırılmadan "çalıyor" kalıyordu (telefon kendini aramada sanar). | Bekleyen istekler tutulur, ikinci istek gönderilmez; Telecom yine de ikinci bağlantı yaparsa hemen kapatılır; reddedilen istek temizlenir. |
| 4 | Düşük | `MagnupTelecom.kt`, `app_state.dart` | Uygulama öndeyken (kendi çalma kartıyla çalarken) kulaklık/araç düğmesiyle cevaplama ya da reddetme hiçbir şey yapmıyordu (bildirim kaldırıldığı için Kotlin tarafı aramanın bilgisini bulamıyordu); Telecom aramayı etkin ya da bitmiş sayarken uygulama çalmaya devam ediyordu. | Bu durumda olay Dart'a `answer` / `hangup` olarak gider; uygulama çalan aramayı cevaplar ya da reddeder. Test: `android_call_test.dart`. |
| 5 | Düşük | `AppEngine.kt` `service.start` | "Hep bağlı kal" bayrağı yalnız düz bağlantı servisi başlatılınca yazılıyordu; Yakındakiler açıkken "hep bağlı kal" kapatılınca bayrak açık kalıyor, 10 dakikalık uyandırma alarmı ve yeniden başlatmadan sonra servisin geri gelmesi sürüyordu (gereksiz pil). | Uygulama her başlatmada `keep` değerini açıkça gönderir; kapalıysa alarm iptal edilir. |
| 6 | Düşük | `voice.rs` `red_with_history` | Büyük karelerle (yüksek bit hızlı gönderici) RED paketi ~3 KB'a çıkabiliyordu; tek datagramı aşan paket IP parçalarına bölünür, bir parçanın kaybı bütün paketi kaybettirir (RED'in amacının tersi). | RED yükü en çok 1100 bayt; sığmayan en eski blok bırakılır. Test: `red_keeps_two_earlier_frames`. |
| 7 | Lisans | `LISANSLAR.md`, `docs/UCUNCU-TARAF.md` | `third_party/str0m` (MIT OR Apache-2.0) depoya alınmıştı ama lisans tablosu "deponun tamamı AGPL" diyordu. | Tabloya satır eklendi; üçüncü taraf listesinde değiştirilmiş kopya belirtildi. Lisans metni (`LICENSE-MIT.txt`, özgün paketteki tek lisans dosyası) yerinde. |

### Denetlenip sorun bulunmayanlar

- RED ayrıştırma ve kurma: kısa/bozuk yük reddedilir, sınır dışı okuma yok; blok sayısı paket
  boyuyla sınırlı, geçmiş görüntüleyici başına 2 kare; uzaklık 14 bit, uzunluk 10 bit sınırları
  içinde. Yük türü her görüntüleyicinin kendi Opus/RED numarasıyla yazılır; RED almayana birincil
  kare açılarak gider. Kötü niyetli bir üye bu yolla sunucuyu düşüremez; en çok kendi sesini bozar.
- str0m yaması yalnız codec tanıma ve paketleyici seçimi; `MAGNUP:` ile işaretli.
- Sunucu: cihaza bağlı arama (`side_device`), aynı cihazdan ikinci `call.accept`, `on_login`'de
  `active` tekrarı, `watch_answered` zaman aşımı; arayan kapatınca çevrimdışı telefona `call_end`.
- Android: dışa açık bileşenler yalnız `MainActivity` (jeton denetimli), push alıcıları (MAC
  denetimli) ve `BIND_TELECOM_CONNECTION_SERVICE` izinli `MagnupConnectionService`; arama
  ekranı, Reddet alıcısı, uyandırma alarmı ve açılış alıcısı dışa kapalı. Uyanık tutma kilitleri
  süreli (10 s / 15 s), arama servisi kilidi servisle bırakılıyor.
- Web sürüm numarası: `String.fromEnvironment` + paketlemede `--dart-define`, test üç sürümü eşler.
- `AsyncFilledButton` çift dokunuşu doğru engelliyor; dar ekranda görüntülü arama ⋮ menüsünde,
  sesli arama ve Kapat düğmesi görünür kalıyor.

### Düzeltilmeyen, not edilenler

- **Telecom ile flutter_webrtc'nin ses yönetimi birlikte gerçek cihazda denenmeli.** Telecom
  (`setAudioModeIsVoip`) ve flutter_webrtc ses kipini ve ses odağını ayrı ayrı yönetiyor; özellikle
  "Android'den ses gitmiyor" şikâyeti için birkaç üretici telefonunda (Samsung, Xiaomi) uygulama
  önde/arkada/kilitliyken arama, ardından GSM araması gelip bekletme ve geri dönme denenmeli.
- Telecom bağlantı kurulurken (odaya girilmeden) gelen bekletme yok sayılıyor; Telecom aramayı
  bekletmede, uygulama konuşuyor sayabilir. Düşük.
- Ekran paylaşımında (durağan ekran) en yüksek katman 400 ms kare göndermezse "durmuş" sayılıyor;
  başka bir izleyicinin istediği alt katman anahtar karesiyle bir an alt katmana inilip 1–2 s
  içinde geri dönülüyor. Görüntü durağan olduğundan fark edilmesi zor. Düşük.
- Web'de sayfa yenilendikten sonra kullanıcı dokunmadan odaya otomatik dönülürse tarayıcının
  otomatik oynatma kuralı sesi engelleyebilir; şu an bunu algılayan bir uyarı yok. Düşük.
- Web'in "4.1 görünüyor" şikâyeti sürüm sabitinden kaynaklanıyordu (düzeltildi); tarayıcı ya da
  hizmet çalışanı (service worker) önbelleği eski sürümü bir süre daha gösterebilir.
