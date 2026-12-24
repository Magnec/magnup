# Android'de gelen arama: her durumda çalması ve yanıtlanması (4.2.1)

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
