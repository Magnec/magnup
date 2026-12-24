# Bire bir arama akışı (4.2.1)

Bu belge sesli ve görüntülü bire bir aramanın sunucuda ve uygulamada uçtan uca nasıl
işlediğini, durum makinesini, denenen senaryoları ve 4.2.1'de düzeltilen hataları anlatır.
Protokolün kendisi `protokol/PROTOCOL.md` §10.1, §10.3, §10.4, §13 ve §36'dadır; ses ve
görüntünün taşınması (SFU) bu belgenin konusu değildir (`docs/GORUSMELER-4-2.md`). Android'in
yerel arama ekranı (`IncomingCall.kt`, `IncomingCallActivity`) ayrıca incelenir.

İlgili kod:

| Yer | Dosya |
|---|---|
| Sunucu: arama kayıtları, `call.*`, çalma süresi | `crates/magnupd/src/voice.rs` (`call`, `end_call`, `on_login`, `detach_all`, `room_arg`, `watch_answered`) |
| Sunucu: telefon bildirimleri | `crates/magnupd/src/api_push.rs` (`call_ring`, `call_end`, `call_targets`) |
| Uygulama: durum makinesi | `app/lib/core/magnup_ops.dart` ("calls", "calls from a push") |
| Uygulama: arama nesnesi | `app/lib/core/models.dart` (`CallInfo`) |
| Uygulama: odaya katılma, yeniden bağlanma | `app/lib/core/voice.dart` (`join`, `onReady`, `_lost`) |
| Uygulama: ekranlar | `app/lib/ui/voice_ui.dart` (`CallLayer`, `_IncomingCallScreen`, `_RoomControls`) |
| Testler | `crates/magnupd/tests/voice.rs` (`s_*`), `app/test/call_scenarios_test.dart`, `app/test/call_flow_test.dart`, `app/test/call_layout_test.dart` |

## 1. Sunucudaki durum makinesi

Bir arama `Call` kaydıdır: arayan, aranan, görüntülü mü, ne zaman cevaplandı (`answered`),
telefonuna push gidenler (`pushed`) ve 4.2.1'den beri **her tarafın konuştuğu cihaz**
(arayanın aramayı başlattığı oturum, arananın cevapladığı oturum). Medya `call:ID` adlı özel
odadan geçer.

```mermaid
stateDiagram-v2
    [*] --> Caliyor: call.start (izin, engel, meşgul, hız sınırı denetlendi)
    Caliyor --> Bitti: call.end (arayan) → cancelled
    Caliyor --> Bitti: call.decline (aranan) → declined
    Caliyor --> Bitti: 45 sn → missed
    Caliyor --> Bitti: arayan odadan çıktı → cancelled
    Caliyor --> Bitti: arayan 30 sn içinde geri gelmedi → cancelled
    Caliyor --> Cevaplandi: call.accept (arananın bir cihazı)
    Cevaplandi --> Bitti: call.end / call.decline (iki taraf da) → ended
    Cevaplandi --> Bitti: bir taraf odadan çıktı ya da 30 sn içinde dönmedi → ended
    Cevaplandi --> Bitti: 30 sn içinde iki taraf odada değil → ended (4.2.1)
    Bitti --> [*]: iki tarafa call.state ended {reason}, push call_end, DM'e kayıt
```

Olaylar:

| Ne oldu | Arayanın cihazları | Arananın cihazları | Telefonlar (push) |
|---|---|---|---|
| `call.start` | başlatan: yanıt `{id, room, online, push}`; diğerleri: `call.state ringing` | `call.ringing` | uygulaması kapalı oturumlara `call` |
| `call.accept` | başlatan cihaz: `call.state active`; **diğerleri: `answered_elsewhere` (4.2.1)** | cevaplayan: yanıt `{room, video}`; diğerleri: `answered_elsewhere` | cevaplamayanlara `call_end answered_elsewhere` |
| bitiş | `call.state ended {reason}` | `call.state ended {reason}` | çaldıysa `call_end {reason}` |
| bağlantı geri geldi (`ready` sonrası) | çalıyorsa `call.state ringing`; cevaplanmışsa ve aramanın cihazı odada değilse `call.state active` (4.2.1) | çalıyorsa `call.ringing`; cevaplanmışsa ve cevaplayan cihaz odada değilse `call.state active` (4.2.1) | — |

Kurallar:

- Arayan çalarken odaya girebilir (karar 0053 §B.3), aranan ancak `call.accept`'ten sonra.
- 4.2.1: `call:ID` odasını yalnızca her tarafın konuştuğu cihaz kullanabilir; aynı kişinin başka
  bir cihazı `not_found` alır. (4.2.0'da arayanın ikinci cihazı `active` gelince odaya girip
  aramayı başlatan cihazı odadan atıyordu.)
- 4.2.1: aynı cihazdan gelen ikinci `call.accept` aynı yanıtı alır. Bu, çift dokunmada da
  bağlantıyla birlikte yanıt kaybolduğunda da geçerlidir; eski bağlantı kapandıysa yeni
  bağlantıdan gelen istek de aynı cihazınki sayılır. Aynı oturumun hâlâ açık başka bir
  bağlantısı (ikinci tarayıcı sekmesi) `conflict` alır.
- Bir bağlantı koptuğunda odadaki yeri ve araması 30 sn (`voice.resume_seconds`) tutulur.
- Meşgul: bir tarafın sunucuda süren (çalan ya da cevaplanmış) bir araması varsa
  `call.start` `conflict` alır. Ses odasında olmak meşguliyet sayılmaz.

## 2. Uygulamadaki durum makinesi

Uygulamada aynı anda tek arama vardır: `AppState.call` (`CallInfo`). Alanları: hesap, arama
numarası, karşı taraf, görüntülü mü, gelen mi, `state` (`ringing` / `active`), `elsewhere`
(başka cihazımda başlatılmış; 4.2.1), `answering` (Yanıtla'ya basıldı ama sunucu henüz
onaylamadı; 4.2.1), `answerVideo` (kamerayla mı yanıtlandı), `since` / `seen` (bayatlık
denetimi).

```mermaid
stateDiagram-v2
    [*] --> GelenCaliyor: call.ringing / push 'ring'
    [*] --> GidenCaliyor: startCall → call.start ok (erken, sessiz voice.join)
    [*] --> BaskaCihazdan: call.state ringing (elsewhere)
    GelenCaliyor --> Yanitlaniyor: Yanıtla (answering=true, bir kez)
    Yanitlaniyor --> Yanitlaniyor: bağlantı yok / yanıt kayboldu → ready'de yeniden call.accept
    Yanitlaniyor --> Gorusmede: call.accept ok → voice.join(call:ID)
    Yanitlaniyor --> [*]: call.accept reddedildi → bildirim (sunucunun nedeni)
    GelenCaliyor --> [*]: Reddet → call.decline (bağlantı yoksa ready'de)
    GelenCaliyor --> [*]: ended / answered_elsewhere / push call_end / 60 sn bekçi
    GidenCaliyor --> Gorusmede: call.state active (odada değilse voice.join)
    GidenCaliyor --> [*]: İptal → call.end; ended {declined, missed, …}
    BaskaCihazdan --> [*]: active / answered_elsewhere / ended (bu cihaz hiç katılmaz)
    Gorusmede --> [*]: Kapat → önce call.end, sonra voice.drop; ended; bağlantı onarılamadı (callLost)
    Gorusmede --> [*]: mikrofon yok → call.end + "mikrofon" bildirimi (4.2.1)
```

Bayatlık korumaları (4.2.0, karar 0061 §A.3): bitişi kaçırılmış bir arama yeni aramayı
engellemez (`_callIsStale`); sunucunun `ready`'den sonra yeniden bildirmediği çalan arama
6 sn sonra düşer (`_callAfterReady`); çalan arama en geç 60 sn'de kendiliğinden kapanır
(`_watchRinging`).

4.2.1 eklemeleri:

- `acceptCall` yalnızca bir kez çalışır (`answering`). Ekranda Yanıtla düğmelerinin yerine
  "Bağlanıyor…" ve dönen bir gösterge çıkar.
- Her beklemeden (`await`) sonra aramanın hâlâ aynı arama olduğu denetlenir: yanıt yoldayken
  Reddet'e basılırsa odaya katılınmaz.
- Bağlantı yokken Reddet: ekran hemen kapanır, ret `ready`'den sonra gönderilir. Sunucu
  `ready`'den sonra aramayı yeniden çaldırırsa bu gösterilmez (`_declined`).
- `elsewhere` arama `active` gelince düşer (4.2.0 sunucusu da `active`'i her cihaza yollar).
- İki kişi birbirini aynı anda ararsa sunucu önce geleni kabul eder; ötekinin `call.start`'ı
  `conflict` alır. Gelen arama zaten çaldığı için hata gösterilmez ve kart yanıtlanabilir.
- Arama düğmesine iki kez basmak tek bir `call.start` gönderir. Kapatıp hemen yeniden
  aramak, `call.end`'in gitmesini bekler.
- Cevaplanmış bir aramada cihaz odada değilken `call.state active` gelirse (bağlantı geri
  geldiğinde) odaya katılınır.

## 3. Push yolu (uygulama kapalı)

Sunucu, açık bağlantısı olmayan oturumların telefonlarına imzalı (`mac`, §36) `call` push'u
yollar. Android yerel arama ekranını gösterir (ayrı inceleme). Bildirime dokunulunca ya da
düğmesine basılınca `handleCallPush` çalışır: imza tutarsa arama `_pushCall` olarak kurulur
ve bağlantı açılır. Bir düğmeye basıldıysa `_pushAction` `ready`'de yürütülür (Reddet arka
planda, arayüz açılmadan da gelebilir: `launched: true`). Sunucu `ready`'den hemen sonra
`call.ringing`'i yeniden gönderir; bu, push'tan kurulan aramayı onaylar. Push'la gelen bitiş
(`call_end`) çalan aramayı kapatır. Uygulama ekranındaki kart göründüğünde yerel bildirim
Dart'tan kaldırılır (`_callGone`).

## 4. Senaryolar ve test durumu

"Sunucu" sütunu `crates/magnupd/tests/voice.rs`'deki testlerdir (gerçek bir magnupd'ye iki-üç
WebSocket istemcisi bağlanır). "Uygulama" sütunu `app/test/call_scenarios_test.dart`'tır
(sahte sunucuyla `AppState`). "Arayüz" testleri `app/test/call_layout_test.dart`'tadır.

| # | Senaryo | Sunucu | Uygulama | Durum |
|---|---|---|---|---|
| S1 | Arayan cevaplanmadan iptal eder | `s_cancel_decline_…` | S1 | geçiyor |
| S2 | Aranan reddeder | `s_cancel_decline_…`, `one_to_one_calls` | S2/S4, Arayüz "decline" | geçiyor |
| S3 | Sesli yanıt / görüntülü yanıt / görüntülü aramaya sesli yanıt | `s_cancel_decline_…` | S3 | geçiyor |
| S4 | Kimse açmaz (cevapsız, 45 sn) | `one_to_one_calls` (süre 1 sn) | S2/S4 | geçiyor |
| S5 | Aranan başka bir aramada ya da ses odasında | `s_busy_and_calling_each_other` | S5 | geçiyor |
| S6 | İkisi aynı anda birbirini arar | `s_busy_and_calling_each_other` | S6 | geçiyor (düzeltildi: yanlış "başka görüşmede" hatası) |
| S7 | Arananın iki cihazı var: biri açınca öteki susar | `s_two_devices_on_either_side`, `call_push_values_…` | S7 (iki test) | geçiyor |
| S8 | Arayanın iki cihazı var | `s_two_devices_on_either_side` | S8 | geçiyor (düzeltildi: ikinci cihaz aramayı ele geçiriyordu) |
| S9 | Çalarken bir tarafın bağlantısı kopar, geri gelir | `s_dropped_connections_…`, `s_answer_again_…` | S9 (üç test) | geçiyor (düzeltildi: kaybolan yanıt, çevrimdışıyken Reddet) |
| S10 | Görüşmede bağlantı kopar (30 sn içinde ve sonrasında) | `s_dropped_connections_…`, `a_dropped_connection_resumes_its_place` | `call_flow_test` | geçiyor |
| S11 | Cevaplanır ama cevaplayan odaya hiç gelmez | `s_an_answered_call_nobody_joins_ends` | — | geçiyor (düzeltildi: karşı taraf sonsuza dek bekliyordu) |
| S12 | Arayan uzaktayken arama cevaplanır | `s_dropped_connections_…` | S12 | geçiyor (yeni: `ready` sonrası `active`) |
| S13 | Önceki aramanın bitişi kaybolmuşken yeni arama | — | S13, `call_flow_test` | geçiyor |
| S14 | Engellenmiş kişi, "Beni kim arayabilir" | `who_may_call_and_blocking` | S14/S15 | geçiyor |
| S15 | Çevrimdışı kişi (push var / yok) | `calls_reach_closed_apps_…`, `apps_hear_when_call_pushes_cannot_ring` | S15 | geçiyor |
| S16 | 45 sn çalma sınırı | `one_to_one_calls`, `calls_reach_closed_apps_…` | `call_flow_test` | geçiyor |
| S17 | Yanıtla'ya iki kez basmak | `s_cancel_decline_…`, `s_answer_again_…` | S17 | geçiyor (düzeltildi: ikinci basış aramayı düşürüyordu) |
| S18 | Arka arkaya hızlı aramalar | `calling_too_often_is_limited` | S18 (iki test) | geçiyor (düzeltildi: kapatıp hemen aramak reddediliyordu) |
| S19 | Yanıtladıktan sonra Reddet | `s_cancel_decline_…` | S19 (iki test) | geçiyor (düzeltildi: yanıt yoldayken Reddet'e basılsa da odaya katılıyordu) |
| S20 | 4.1 istemci ↔ 4.2.1 sunucu; 4.2.1 istemci ↔ 4.1/4.2.0 sunucu | `caps` göndermeyen test istemcileri | S20, S8 (eski sunucunun `active`'i) | geçiyor |
| S21 | Çalarken uygulama arka plana gider / öne gelir | — | — | gerçek cihazda denenmeli |
| S22 | Mikrofon izni yok | — | — | kod düzeltildi (arama biter, neden söylenir); gerçek cihazda denenmeli |

## 5. Ekranlar (4.2.1)

- **Telefonda gelen arama** (pencere 600 dp'den darsa) tam ekran gösterilir: üstte arama
  türü ve sunucu, ortada büyük resim ve ad, altta adları yazılı büyük düğmeler. Düğmeler:
  Reddet (kırmızı); görüntülü aramada "Kamerasız yanıtla" ve "Görüntülü yanıtla", sesli aramada
  "Yanıtla". Düğmenin yuvarlağı ve altındaki ad birlikte dokunma alanıdır. Orta bölüm sığmazsa
  küçülür, düğmeler ekrandan taşmaz. Yanıtlanınca "Bağlanıyor…" yazar.
- **Geniş pencerede gelen arama** ve **giden arama** üstte bir kart olarak gösterilir (en fazla
  460 dp genişlik, kenarlardan 12 dp; durum çubuğu payı bırakılır).
- **Görüşme düğmeleri** (telefonda): sığmayanlar (ekran paylaşımı, sesi kapatma, odak) "Daha
  fazla" menüsüne gider; Kapat her zaman görünür. 4.2.0'da 360 dp ve altındaki telefonlarda
  düğme sırası taşıyor, Kapat düğmesi kesiliyordu.
- Testler 320×568, 360×640, 412×915, 768×1024 ve 1280×800 boyutlarında yapıldı; yazı ölçeği
  1,0 ve 1,6; Türkçe ve İngilizce; sağdan sola; sesli ve görüntülü. Hiçbirinde taşma yok;
  düğmeler ekranda, en az 44 dp, üstleri kapalı değil ve doğru işi yapıyor (140 test).

## 6. 4.2.0 sorununun kök nedenleri

Proje sahibinin bildirimi: "Gelen aramada yanıtla düğmesi yok, arama cevaplanmıyor."

1. **Sorun sabit genişlikli kartta değildi.** Kart 320–412 dp genişlikte, yazı ölçeği 2,0'da
   bile düğmeleri ekranda gösteriyordu (ölçüldü). Ancak ad 90 dp'ye sıkışıyordu; telefon
   görünümü yine de tam ekran arama ekranıyla değiştirildi.
2. **Çift dokunma aramayı düşürüyordu.** Yanıtla'ya ikinci kez basmak (ya da yanıt
   beklenirken öteki yanıt düğmesine basmak) ikinci bir `call.accept` gönderiyordu. Sunucu
   ikincisini `conflict` ile reddedince uygulama aramayı siliyordu. Odaya katılma sürerken
   `call` boş kalıyor, Kapat düğmesi hiçbir şey yapmıyordu. Telefonda öne gelen uygulamanın
   bağlantısı yeniden kurulurken Yanıtla hiçbir geri bildirim vermiyordu (yanıt, bağlantı
   gelince gönderilmek üzere bekletiliyordu); kullanıcı bu yüzden tekrar tekrar basıyordu.
3. **Arayanın ikinci cihazı aramayı ele geçiriyordu.** Masaüstünden arama yapılınca telefon
   da "aranıyor" kartı gösteriyordu. Karşı taraf açınca sunucu `active`'i her cihaza
   yolluyordu; telefon odaya giriyor, sunucu da "aynı kişi tek odada" kuralıyla masaüstünü
   odadan atıyordu. Görüşme cepteki telefona geçiyordu.
4. **Cevaplanan ama kimsenin katılmadığı arama bitmiyordu.** Cevaplayan uygulamayı hemen
   kapattıysa arayan tek başına "bağlanıyor"da kalıyordu.
5. **Telefonda görüşme düğmeleri taşıyordu**: 360 dp ve altında Kapat düğmesi kesiliyordu.

Gerçek cihazda bakılması gerekenler: Android'in yerel arama ekranı ve kilit ekranı (ayrı
inceleme), arka plan / ön plan geçişinde çalmanın bildirimden karta devri, mikrofon izni
reddedildiğinde akış, Windows WNS arama bildiriminin düğmeleri.
