# Bildirimler (4.2.3)

Proje sahibinin 4.2.2 sonrası bildirimi: "Web'de arama geldiğinde başka sekmedeysem bildirim
çıkmıyor, kaçırıyorum. Bildirime tıklayınca ilgili uygulama açılsın ya da sekmeye gitsin;
bildirimler sezgisel olmalı." Bu belge 4.2.3'te bütün platformlarda bildirimlerin nasıl
davrandığını, tarayıcıların neye izin verdiğini ve nasıl denendiğini anlatır.

## Sorunun nedeni (web)

1. **Arka plan sekmesinde olaylar geç işleniyordu.** Web uygulaması sunucudan gelen her
   şeyi bir kuyruğa koyup 50 ms'lik bir zamanlayıcıyla işliyordu. Chrome arka plandaki
   sekmenin zamanlayıcılarını saniyede bire, sekme 5 dakikadan uzun arkadaysa **dakikada
   bire** indirir ("intensive throttling"). 45 saniye çalan bir arama, sekme bir süredir
   arkadaysa çoğu zaman hiç görülmüyordu. Artık her WebSocket mesajından hemen sonra kuyruk
   boşaltılır (`NativeCore.onEvent` → `AppState._pollSoon`); soketin kendi olayları
   yavaşlatılmaz.
2. **İzin sayfa açılır açılmaz isteniyordu.** Tarayıcılar kullanıcı bir şeye tıklamadan
   gelen izin sorularını sessizce gizler (Chrome "sessiz izin" balonu) ya da hiç sormadan
   reddeder (Firefox). Soru gözden kaçınca izin "sorulmadı" durumunda kalıyor, uygulama o
   oturumda bir daha denemiyordu: **hiçbir bildirim çıkmıyordu**.
3. Bildirim yalnız sekme gizliyken çıkıyordu; pencere görünür ama başka bir uygulama öndeyken
   (odak yokken) çıkmıyordu.
4. Arama bildiriminde düğme yoktu, arama bitince kalkmıyordu; sekme çalmıyor, başlığı ve
   simgesi değişmiyordu. Arka plan sekmesinde zamanlayıcılar dakikada bire kadar yavaşladığı
   için zil sesi tekrarları da kayboluyordu.
5. Tıklama yalnız konuşmayı seçiyordu; mesajın kendisine gitmiyor, olmayan bir özel konuşma
   penceresini açamıyordu.
6. Sekme kapalıyken web'e hiçbir şey ulaşamıyordu (Web Push yoktu).

## Tek karar yeri: `NotificationRouter`

`app/lib/core/notification_router.dart` (saf Dart, platform bağımlılığı yok):

- **Ne gösterilir:** `Notice` (tür, başlık, metin, hedef, etiket, grup, arama düğmeleri).
  `message()`, `call()`, `missedCall()`, `other()` üretir.
- **Ne zaman gösterilir:** `shouldShow()` — bildirimler açık, uygulama önde değil, Rahatsız
  Etme kapalı (sunucunun çaldırdığı arama Rahatsız Etme'de de gösterilir; sunucu zaten Rahatsız
  Etme'deki kişiyi telefonundan çaldırmaz).
- **Tıklama nereye gider:** bildirim yükü `NotifTarget` (hesap, pencere, mesaj kimliği, arama
  kimliği) JSON olarak taşır; `parseClick(payload, actionId)` her platformun tıklamasını
  (`''`, `answer`, `decline`) tek biçime çevirir. 4.2.3 öncesi bildirimlerin `hesap\npencere`
  yükü de anlaşılır (güncellemeden sonra bildirim alanında kalanlar).
- **Etiketler:** konuşma başına bir (`m:hesap:pencere`, yeni mesaj eskisinin yerine geçer),
  arama başına bir (`c:hesap:kimlik`; cevapsız kalınca "Cevapsız arama" aynı etiketle yerine
  geçer). Linux/Windows/Android için etiketten sabit bir sayı (`idOf`, FNV-1a) üretilir.

`AppState.followNotification(click)` tıklamayı izler: pencereyi öne getirir (Windows: tepsiden
de; Linux: `magnup/linux` kanalı `present`; web: sekmeyi servis çalışanı ya da sayfa bildirimi
odaklar), hesap bağlı değilse bağlanır, mesaj kimliği varsa `openMessage` ile mesaja kayar
(yoksa konuşmayı açar, yoksa oluşturur), arama bildiriminde **Cevapla** aramayı cevaplar,
**Reddet** reddeder (pencereyi öne getirmeden), bildirimin kendisi çalma kartını gösterir;
arama bitmişse arayanla konuşmayı açar. Uygulama içi bildirimler (köşe kutucukları, zil
listesi) de aynı yere gider (`openNotification`, mesaj kimliğiyle).

Bir konuşma açılınca ya da uygulamaya dönülünce o konuşmanın sistem bildirimleri kaldırılır.
Arama çalmayı bırakınca (cevaplandı, reddedildi, iptal, başka cihazda cevaplandı, uygulamaya
dönüldü) arama bildirimi kaldırılır.

## Davranış tablosu

| | Web (Chrome/Edge/Firefox masaüstü) | Linux | Windows | Android |
|---|---|---|---|---|
| Mesaj/bahsetme/özel mesaj, uygulama arkada | Sistem bildirimi (servis çalışanıyla), sekme başlığında `(3)`, simgede kırmızı sayı | D-Bus bildirimi | Toast (uygulama açıkken); kapalıyken WNS "Yeni mesaj" | Bildirim, sunucu başına grup + özet |
| Tıklama | Sekme öne gelir, sunucu + konuşma + mesaj açılır; sekme kapalıysa uygulama o konuşmayla açılır | Pencere öne gelir (Wayland'da yalnız "dikkat ister" işareti olabilir), konuşma + mesaj | Pencere öne gelir (tepsiden de), konuşma + mesaj | Uygulama açılır, tam o konuşma + mesaj (soğuk başlangıçta da) |
| Gelen arama, uygulama arkada | Bildirim **Cevapla / Reddet** düğmeli, kalıcı (`requireInteraction`); sekme çalar (döngülü ses), başlık "📞 Arama: X" ile yanıp söner, simgede yeşil nokta | Bildirim Cevapla / Reddet, süresiz; uygulama çalar | Toast `incomingCall` senaryosu, Cevapla / Reddet; pencere öne gelir ve görev çubuğu yanıp söner | Yerel tam ekran arama bildirimi (değişmedi) |
| Arama bitince | Bildirim, ses, başlık ve simge eski haline döner; cevapsızsa "Cevapsız arama: X" | Bildirim kalkar, cevapsızsa yazılır | Toast kalkar | Yerel taraf kaldırır |
| Sekme / uygulama kapalı | **Web Push** (tarayıcı çalışıyorsa): mesajlar ve aramalar, düğmeli; tıklama uygulamayı açar | — (uygulama çalışmıyorsa bildirim yok) | WNS (4.2) | FCM / UnifiedPush (değişmedi) |
| Ayarlar | Ayarlar → Bildirimler → Tarayıcı bildirimleri: izin durumu, "Aç" düğmesi, engellenmişse nasıl açılacağı; "Hiçbir sekme açık değilken de" (Web Push) | Masaüstü bildirimleri anahtarı | Windows grubu (WNS) | Telefon grubu |

## Web ayrıntıları

**İzin.** Sayfa açılınca izin istenmez. Kişi bir sunucuya bağlanınca sohbet penceresinin
üstünde uygulamanın kendi şeridi çıkar: "Magnup başka bir sekmedeyken arama ve mesajları
kaçırmamak için tarayıcı bildirimlerini açın. [Şimdi değil] [Aç]". Tarayıcının sorusu ancak
**Aç**'a tıklanınca gelir. Şimdi değil denirse bu tarayıcıda bir daha çıkmaz (Ayarlar'dan
açılabilir). İzin reddedilmişse Ayarlar ve bir bildirim balonu nasıl açılacağını yazar
(adres çubuğundaki simge → Site ayarları → Bildirimler → İzin ver, sonra sayfayı yenile).

**Servis çalışanı** (`app/web/magnup_sw.js`). Flutter'ın kendi dosyalarına ve önbelleğine
dokunmaz, hiçbir sayfayı denetlemez. Kayıt kapsamları: `magnup-sw/local/` (açık sayfanın kendi
bildirimleri) ve hesap başına `magnup-sw/<hesap>/` (bir push aboneliği tek bir sunucu
anahtarına bağlıdır, birden çok sunucu ayrı kayıtlarla çalışır). Düğmeli bildirimler
yalnız servis çalışanıyla gösterilebilir; Android Chrome'da sayfa bildirimi hiç çalışmaz.
Servis çalışanı yoksa (güvenli olmayan adres) sayfa bildirimine (`new Notification`) düşer.

Tıklamada servis çalışanı uygulamanın sekmesini bulur, öne getirir ve sayfaya
`{type: 'magnup-notif', payload, action, call}` gönderir. Sekme yoksa uygulamayı
`?mnotif=…` adresiyle açar; uygulama başlarken okur ve adresten siler. **Güvenlik:** böyle
bir bağlantıyı herhangi bir sayfa üretebilir; bu yüzden adresten gelen tıklama düğmeye
basmış sayılmaz: arama ancak `mac`'i bu tarayıcının o hesaba verdiği arama anahtarıyla
doğrulanırsa (PROTOCOL §36, Windows `magnup://` bağlantıları gibi) çalar; doğrulanmazsa en
fazla arayanla konuşma açılır, Cevapla hiçbir zaman kendiliğinden basılmaz.

**Çalma.** Arka plan sekmesinde zamanlayıcılar dakikada bire kadar yavaşlar; bu yüzden zil
sesi tekrarlanan bir zamanlayıcıyla değil, döngülü bir `<audio>` öğesiyle çalınır (ses çalan
sekme yavaşlatılmaz). Tarayıcı sesi başlatmayı reddederse (sayfaya hiç tıklanmamışsa,
autoplay kuralı) yalnız başlık ve simge yanıp söner. Başlık yalnız sekme arkadayken yanıp
söner; önde çalma kartı zaten görünür. Okunmamış sayısı başlığa ve simgeye doğrudan yazılır:
Flutter sekme gizliyken kare çizmez, uygulamanın kendi başlığı ancak sekmeye dönülünce
güncellenirdi.

**Web Push** (sunucu 4.2.3 ve sonrası, PROTOCOL §40). İzin verilmişse ve "Hiçbir sekme açık
değilken de" açıksa uygulama her hesabın kaydını sunucunun VAPID anahtarına (`push.vapid`)
abone eder ve `push.register {kind: "webpush", target, p256dh, auth, call_key}` ile kaydeder.
Tarayıcı sekme kapalıyken sunucuya soru soramaz; bu yüzden her push bildirimde görünecek
alanları kendisi taşır, **yalnız o tarayıcının çözebileceği biçimde şifreli** (RFC 8291) ve
sunucunun VAPID imzasıyla (RFC 8292). Push servisi (Google, Mozilla, Microsoft, Apple) içeriği
göremez. Mesajlar tek tek gider (kuyruk ve 10 sn aralığı yok; konuşma başına `Topic` ile
teslim edilmemiş eskisinin yerine geçer). Arama push'u `mac` ve hesabın dilinde bildirim
sözcüklerini (`l`) taşır; `call_end` gelince servis çalışanı çalan bildirimi kapatır,
cevapsızsa "Cevapsız arama" gösterir. Sunucu, bağlantısı açık olan oturuma push göndermez
(sekme açıkken bildirimleri sayfa kendisi gösterir).

### Tarayıcılar neye izin veriyor

| | Chrome / Edge (masaüstü) | Firefox (masaüstü) | Safari (macOS 16+) | Android Chrome | iOS Safari |
|---|---|---|---|---|---|
| Bildirim izni | Tıklamayla istenir; tıklamasız istek sessiz balona düşer | Yalnız tıklamayla | Yalnız tıklamayla | Tıklamayla | Yalnız ana ekrana eklenmiş web uygulamasında (16.4+) |
| Düğmeler (Cevapla/Reddet) | Var (en çok 2) | Yok (yalnız tıklama; düğmeler görünmez) | Yok | Var | Yok |
| Kalıcı bildirim (`requireInteraction`) | Var | Yok sayılır | Yok sayılır | Kısmen | Yok |
| Sekme kapalıyken Web Push | Tarayıcı açıkken (Windows'ta "arka planda çalış" ayarıyla tarayıcı kapalıyken de) | Tarayıcı açıkken | Tarayıcı açıkken | Evet | Ana ekrana eklenmişse |
| Bildirimsiz push | Yasak (her push bir bildirim göstermeli; az sayıda istisnaya göz yumulur, sonra "Bu site arka planda güncellendi" çıkar) | Kotalı | Yasak | Yasak | Yasak |
| Arka plan sekmesinde ses | Daha önce sayfaya tıklandıysa çalar | Benzer | Kısıtlı | Kısıtlı | Hayır |

Sonuç: masaüstü Chrome/Edge'de tam deneyim; Firefox ve Safari'de bildirim ve tıklama var,
düğme yok (bildirime tıklayınca çalma kartı açılır, oradan cevaplanır). Başka cihazda
cevaplanan ya da reddedilen arama için gelen `call_end` push'u hiçbir şey göstermez; Chrome
bunu ara sıra tolere eder.

## Masaüstü ayrıntıları

- **Linux:** `flutter_local_notifications` (D-Bus). Arama bildirimi `im` kategorisinde,
  "kritik" aciliyette, süresiz, Cevapla/Reddet eylemli. Tıklamada uygulama
  `magnup/linux` kanalıyla (`app/linux/runner/my_application.cc`) pencereyi gösterir,
  simge durumundan çıkarır ve öne getirir. GNOME/Wayland odak çalmayı engelleyebilir; o
  durumda pencere "hazır" diye işaretlenir.
- **Windows:** Uygulama açıkken kendi toast'ları: arama toast'ı `incomingCall` senaryosu,
  uzun süreli, Cevapla (yeşil) / Reddet (kırmızı). Windows bir düğmenin argümanını yük olarak
  verdiği için düğme argümanları eylemi yükün içinde taşır. Tıklama pencereyi tepsiden de öne
  getirir. Uygulama kapalıyken yerel bir toast'a tıklanırsa uygulama açılır ve tıklamayı
  izler. WNS toast'ları (uygulama kapalı) 4.2'deki gibi `magnup://` bağlantılarıyla çalışır.

## Android ayrıntıları

- Mesaj bildirimine dokunmak tam o konuşmayı ve mesajı açar; uygulama kapalıyken de: yük
  hesap yüklenene kadar bekletilir, sonra izlenir (eskiden 800 ms sonra hesaplar hazır olmadan
  deneniyordu).
- Arka planda (FCM/UnifiedPush) gösterilen bildirimler mesaj kimliğini taşır ve sunucu başına
  bir grup + özet bildirimiyle toplanır. Uygulama içinden gösterilenler konuşma başına tektir.
- Konuşma açılınca onun bildirimleri (arka planda gösterilenler de) kaldırılır; grubun son
  bildirimi gidince özet de gider.
- Arama bildirimi değişmedi: dokunmak uygulamayı çalma kartıyla açar (`IncomingCall.kt`,
  `open` → `handleCallPush(.., 'open')`), Cevapla/Reddet düğmeleri 4.2.1'deki gibi.

## Testler

- `app/test/notification_router_test.dart`: yükün gidiş-dönüşü (düğmeli/düğmesiz, Linux ve
  Windows biçimleri), eski yük, yabancı yükler, etiket/sayı kararlılığı, `shouldShow` tablosu;
  sahte bir `NoticeSink` ile AppState: arkadayken arama bildirimi düğmeli, önde gösterilmez,
  uygulamaya dönülünce / başka cihazda cevaplanınca / iptal edilince kalkar, cevapsız
  bildirimi, Cevapla cevaplar, Reddet reddeder, bitmiş aramada konuşma açılır ve geç Cevapla
  bir şey yapmaz, özel mesaj bildirimi mesaj kimliğiyle ve açılınca kalkar, Rahatsız Etme ve
  anahtar, eski yük, Linux'ta `magnup/linux` kanalına `present` (sahte kanal).
- `crates/magnupd/tests/webpush.rs`: `push.vapid` kalıcı anahtar; anahtarsız ya da http
  abonelik reddedilir; özel mesaj şifreli push ile gider (tarayıcı gibi çözülür, VAPID imzası
  doğrulanır), ikinci mesaj bekletilmez, kuyruğa bir şey yazılmaz; arama push'u `mac`, TTL 60,
  `Topic` ve Türkçe sözcüklerle; iptalde `call_end`.
- `crates/magnupd/src/webpush.rs` birim testleri: VAPID JWT imzası ve `aud`/`exp`/`sub`;
  anahtar ikinci kez aynı.
- `tools/e2e/webui_notify.py` (`python3 tools/e2e/run.py webui_notify --web <derleme>`):
  gerçek web uygulaması başsız Chrome'da, sekme gizli ve odaksız gösterilerek: yüklemede izin
  sorulmaz, şerit çıkar, Aç izni ister; arama bildirimi servis çalışanıyla ve iki düğmeyle,
  başlık yanıp söner, simge işaretlenir, iptalde bildirim kapanır ve ses durur; özel mesaj
  bildirimi mesaj kimliğiyle, başlıkta sayı; servis çalışanının tıklama mesajı konuşmayı
  açar; Cevapla mesajı aramayı cevaplar. Servis çalışanına DevTools protokolüyle push
  verilerek (`ServiceWorker.deliverPushMessage`) Web Push yolu da denenir: uygulama sekmesi
  öndeyken mesaj push'u bildirim göstermez, başka sekme öndeyken gösterir (doğru etiket ve
  yükle); arama push'u Cevapla/Reddet düğmeli bildirim gösterir; `call_end` (cevapsız) onu
  "Cevapsız arama"ya çevirir. Mevcut `webui_call` senaryosu da yeniden geçti.

## Proje sahibinin gerçek cihazda denemesi gerekenler

Başsız Chrome gerçek bildirimi ekranda göstermez, gerçek tıklama ve gerçek push servisi
yoktur. Şunlar elle denenmeli:

1. **Chrome (Windows/Linux/macOS), chat.magnup.com:** giriş yap → şeritte **Aç** → izin ver.
   Başka bir sekmeye geç, başka bir cihazdan ara: bildirim Cevapla/Reddet ile çıkmalı, sekme
   çalmalı, sekme başlığı "📞 Arama: …" ile yanıp sönmeli. Bildirimdeki **Cevapla**: sekme
   öne gelmeli ve görüşme başlamalı. Arayan kapatınca bildirim kalkmalı, "Cevapsız arama"
   çıkmalı.
2. Aynı şekilde özel mesaj: bildirime tıklayınca sekme öne gelip o konuşma ve mesaj açılmalı;
   başlıkta `(1)` görünüp okununca kalkmalı.
3. **Sekme kapalı** (tarayıcı açık): Ayarlar → Bildirimler → Tarayıcı bildirimleri →
   "Hiçbir sekme açık değilken de" açık; sekmeyi kapat, ara ve mesaj at: bildirimler gelmeli,
   tıklayınca uygulama o konuşmayla / çalan aramayla açılmalı. (Sunucunun 4.2.3 olması ve
   push servislerine — fcm.googleapis.com, updates.push.services.mozilla.com,
   *.notify.windows.com, web.push.apple.com — https ile çıkabilmesi gerekir.)
4. **Firefox:** bildirim ve tıklama; düğme olmadığı için tıklama çalma kartını açmalı.
5. **İzin reddi:** bir tarayıcıda izni reddet: Ayarlar'da nasıl açılacağı yazmalı.
6. **Windows uygulaması:** pencere tepsideyken mesaj ve arama toast'ı; toast'a tıklayınca
   pencere tepsiden çıkıp konuşma açılmalı; arama toast'ında Cevapla/Reddet çalışmalı.
7. **Linux (GNOME, KDE):** bildirime tıklayınca pencere öne gelmeli (Wayland'da yalnız
   dikkat işareti olabilir); arama bildiriminde Cevapla/Reddet.
8. **Android:** uygulama kapalıyken iki sunucudan mesaj: sunucu başına grup; bir bildirime
   dokun: o konuşma ve mesaj açılmalı; konuşmayı okuyunca bildirimleri kalkmalı.

## Değişen dosyalar

- `app/lib/core/notification_router.dart` (yeni), `notifier.dart`, `notifier_web.dart`,
  `desktop_window.dart` (yeni), `app_state.dart`, `magnup_ops.dart`, `mobile.dart`,
  `mobile_web.dart`, `models.dart`, `native.dart`, `native_web.dart` (olaylar hemen); `app/lib/main.dart` (sekme başlığı);
  `app/lib/ui/conn_banner.dart` (izin şeridi), `chat_view.dart`, `settings_page.dart`.
- `app/web/magnup_sw.js` (yeni); `app/linux/runner/my_application.cc`.
- `crates/magnupd/src/webpush.rs` (VAPID), `api_push.rs` (`webpush` türü, `push.vapid`),
  `api.rs`; `crates/magnupd/locales/{en,tr}.json`; `crates/magnupd/tests/webpush.rs` (yeni);
  `protokol/PROTOCOL.md` §40.
- `tools/e2e/webui_notify.py` (yeni), `tools/e2e/run.py`.
