# 4.2.3: Android ↔ web görüşmesinde iki taraf da birbirini duymuyor

Tarih: 2026-12-24 · Dal: `v423-audio` · Önceki: [MEDYA-TESTLERI.md](MEDYA-TESTLERI.md),
[ANDROID-ARAMA.md](ANDROID-ARAMA.md), [TUR-25.md](TUR-25.md)

## 1. Şikâyet

Proje sahibinin 4.2.2 raporu (resmi sunucu `chat.magnup.com`, Poco X6 Pro / Android 16 ile Chrome
arasında 1:1 sesli arama): görüşme bağlı görünüyor (yeşil kalite çubukları), **iki taraf da birbirini
duymuyor**; Android'de 4.2.2'nin uyarısı çıkıyor: "Mikrofonunuzun sesi karşıya gitmiyor". Sahibi
"telefonla ilgili değil, web tarafında da aynısı oluyor, sorunu kodda arayın" diyor. 4.2.1'de Android
karşıyı duyuyordu (web o sürümde hiç uzak ses çalmıyordu, 4.2.2'de düzeltildi).

"Mikrofonunuzun sesi karşıya gitmiyor" uyarısının anlamı (`MicHealth`, `voice_signal.dart`): ICE
bağlı, uygulama mikrofonu açık sayıyor, ama telefonun kendi libwebrtc istatistiğinde mikrofon
hattının `outbound-rtp.packetsSent` değeri 12 saniye boyunca artmamış. Yani paketler **telefondan hiç
çıkmıyor**; web'in Android'i duymaması bunun sonucu. Android'in karşıyı da duymaması aynı
tabloya uyuyor: telefonun ses aygıtı (libwebrtc'nin AudioRecord/AudioTrack'i) çalışmıyor.

## 2. Ne yapıldı: gerçek Android, gerçek Chrome, gerçek sunucu

Şimdiye kadar Android tarafı hiç gerçek bir cihazda/emülatörde ölçülmemişti (KVM yoktu). Bu turda:

### 2.1 GitHub Actions'ta Android emülatörü (`.github/workflows/android-e2e.yml`)

- Ubuntu koşucusunda KVM açılır; `magnupd` ve uygulamanın Rust çekirdeği (x86_64, `cargo ndk`)
  derlenir; uygulama **kendi gerçek giriş noktasıyla değil**, `app/integration_test/android_call_e2e.dart`
  ile derlenir. Bu dosya uygulamanın tamamını (AppState, arama akışı, Telecom, flutter_webrtc'nin
  libwebrtc'si ve ses aygıtı, ön plan hizmeti, bildirimler) olduğu gibi çalıştırır; yalnız düğmelere
  basan bir insan yerine kendisi giriş yapar, arar ya da gelen aramayı yanıtlar.
- Koşucuda `tools/e2e/android_call.py`: yerel `magnupd` (medya adresi koşucunun ağ adresi; emülatör
  ona kendi NAT'ı üzerinden ulaşır, yani üretimdeki gibi `srflx` bir aday çiftiyle), başsız Chrome
  (`tools/e2e/client`, sahte mikrofonda konuşmaya benzer sinyal), her durum için yeni iki hesap,
  uygulamanın verisi silinir, izinler verilir, uygulama açılır. Uygulama ayarlarını
  `http://10.0.2.2:8799/config`'ten alır, saniyede bir `getStats` sonucunu geri yollar.
- Durumlar (her biri Telecom açık ve kapalı):
  - `in`: Chrome telefonu arar, uygulama öndeyken yanıtlar;
  - `out`: telefon Chrome'u arar, Chrome hemen yanıtlar;
  - `inbg`: uygulama arka planda (Ana ekran tuşu), arama bildirimi gelir, **bildirimdeki Yanıtla'ya
    dokunulur** (uiautomator ile; sahibinin 4.2.1/4.2.2'deki senaryosu);
  - `kill`: görüşme sürerken telefonun ses sunucusu (`audioserver`) öldürülür; uygulamanın bütün
    AudioTrack/AudioRecord'ları onunla ölür, görüşme kendini toparlamalı.
- Geçme ölçütleri (son 13 s): telefonun ses aygıtı mikrofon karesi veriyor
  (`media-source.totalSamplesDuration` sürenin ≥%80'i), mikrofon hattından paket çıkıyor, Chrome bu
  paketleri alıp çalıyor (`totalSamplesReceived` artıyor), telefon Chrome'un sesini alıyor, çalıyor
  ve içinde enerji var, Chrome'un mikrofonu gönderiyor. Emülatörün mikrofonu sessizdir (bulutta ses
  girişi yok; PulseAudio ile ton verme denendi, emülatörün `pa` sürücüsü açılmadı): sessiz mikrofon
  Opus DTX ile 400 ms'de bir paket gönderir, bu yüzden paket sayısı değil ses aygıtının verdiği
  süre ölçülür.
- `main`'e ve `v*` etiketlerine her gönderimde, ve `ci/android-e2e` dalında çalışır. Bir koşu
  ~25 dk (derleme ~12 dk, 8 durum ~8 dk).

### 2.2 Üretim topolojisi yerelde (`tools/e2e/run.py --proxy`)

Resmi sunucudaki gibi: `magnupd` `tls.mode = "proxy"`, `public_url = https://…`, HTTP 127.0.0.1'de;
önünde **Caddy** TLS'i sonlandırıyor (`tls internal`); medya bu makinenin ağ adresinde (geri döngü
değil). Sayfalar HTTPS üzerinden açılır.

## 3. Sonuçlar

### 3.1 Emülatör koşuları (Magnec/magnup, dal `ci/android-e2e`)

| Koşu | Kod | Sonuç |
|---|---|---|
| 51602899212, 51605093999, 51607164726 | 4.2.2 + test düzeneği | Düzenek hataları (Python paketleri, rapor gövdesi). Chrome telefonun paketlerini alıyordu. |
| 51609655745 | 4.2.2 | `in` (2 durum): telefon Chrome'u duyuyor (≈640 paket/13 s, enerji var), telefonun mikrofonu gönderiyor (DTX). **`out` (2 durum): BAŞARISIZ** — telefon aradı, Chrome yanıtladı, sunucu aramayı 60 s "konuşuldu" saydı, ama telefon hep "aranıyor…"da kaldı (aşağıda §4.1). |
| 51612896498 | + §4.1 düzeltmesi | Geçme ölçütü sessiz mikrofonun DTX'ini "paket yok" saydı (düzenek). |
| 51615189317 | + ölçüt ses aygıtının verdiği süreyle | 4/4 geçti; Telecom günlüğü: **"not supported (connectionservice=false)"** — Telecom hiç devreye girmiyordu (§4.2). |
| 51618004117 | + §4.2 düzeltmesi (Android 14) | 4/4 geçti, Telecom gerçekten kullanıldı (hesap kaydı, bağlantı, etkin). |
| 51619662521 | + arka planda bildirimden yanıt | 6/6 geçti. |
| 51621787792 | + ses sunucusu ölümü | 8/8 geçti (libwebrtc'nin ses aygıtı bu sürümde ses sunucusunun yeniden başlamasından kendiliğinden dönüyor). |
| 51624763284 | + §4.4, **Android 16 (API 36)** | **8/8 geçti.** |

### 3.2 Yerel, üretim topolojisi

- `run.py call_voice --proxy`: iki yönde gizleme %0, aday çifti `host/udp`, kurulum 1,3 s.
- `run.py webui_call --proxy --web …` (gerçek web uygulaması; resmi sunucudaki `main.dart.js` ile
  bayt bayt aynı derleme, md5 `cf3c3e18…`): telefon ve masaüstü genişliğinde, sesli ve görüntülü,
  Yanıtla → `active`, iki yönde ses (web uygulaması ~312 000 örnek/5 s çaldı, gizleme %0).

### 3.3 Ne anlama geliyor

Android uygulaması ile web uygulaması arasındaki ses yolu — uygulamanın arama durum makinesi,
flutter_webrtc/libwebrtc (Android 14 ve 16), RED, sunucunun SFU'su, Telecom açık/kapalı, uygulama
önde/arkada, bildirimden yanıt — **emülatörde ve yerel üretim topolojisinde her durumda iki yönde
çalışıyor.** Sahibinin gördüğü "iki taraf da duymuyor + mikrofon paket göndermiyor" tablosu bu
ortamlarda **yeniden üretilemedi.** Bulunan ve düzeltilen hatalar (§4) gerçek, ama hiçbiri tek
başına "her aramada iki taraf da sessiz" sonucunu vermiyor. Geriye gerçek telefona ve gerçek ağa
özgü olanlar kalıyor (§5).

## 4. Bulunan hatalar ve düzeltmeler

### 4.1 Hemen yanıtlanan aramada arayan "aranıyor…"da kalıyordu

Kanıt: koşu 51609655745, `out` durumları. Sunucu günlüğü: "arama 3 bitti: ended, 60 s konuşuldu";
Chrome yanıtlamış ve odaya girmiş; telefonda `app.call.state` hiç `active` olmadı.

Neden: `startCall` `call.start`'ın cevabını bekliyor; cevap ve karşı tarafın hemen gelen yanıtı
(`call.state active`) aynı olay grubunda geliyor. Olay döngüsü önce olayı işliyor, `await`'ten sonraki
kod (yani `call = c`) daha sonra çalışıyor; olay geldiğinde arama henüz yok sayılıp atılıyordu. Karşı
taraf bir kulaklık/araç düğmesiyle ya da bildirimden çok hızlı yanıtlarsa arayan sonsuza kadar
"aranıyor…" görür; ses gelse bile görüşme ekranı, Telecom durumu ve kapatma bozuk kalır.

Düzeltme (`magnup_ops.dart`): `call.start` yoldayken gelen `active` hatırlanır, arama kurulunca
uygulanır. Test: `call_flow_test.dart` "an answer that arrives before the call.start reply…".

### 4.2 Telecom Android 13+ telefonlarda hiç kullanılmıyordu

Kanıt: koşu 51615189317 logcat'i: `MagnupTelecom: not supported on this phone
(connectionservice=false, MANAGE_OWN_CALLS=true)`; `pm list features`: `android.software.telecom`
var, `android.software.connectionservice` yok.

Neden: `MagnupTelecom.supported` yalnız eski özellik adına bakıyordu; Android 13 bu adı
`FEATURE_TELECOM` (`android.software.telecom`) ile değiştirdi. Emülatör ve birçok yeni telefon
yalnız yenisini bildiriyor: 4.2.2'nin Telecom tümleşmesi (Bluetooth/araç düğmeleri, GSM aramasında
bekletme) bu telefonlarda hiç çalışmıyordu. **Sonuç olarak sahibinin telefonunda da Telecom büyük
olasılıkla devrede değildi**; "Telecom ses yolunu bozuyor" olasılığı bu yüzden de zayıf. Düzeltildikten
sonra Telecom açıkken ses emülatörde (Android 14 ve 16, gelen/giden/arka plan) iki yönde çalıştı.

Düzeltme (`MagnupTelecom.kt`): API 33+ için `FEATURE_TELECOM` da kabul edilir. Telecom'un ne
yaptığı (kayıt, gelen/giden, bağlantı, bekletme, sessize alma, bitiş) artık `MagnupTelecom`
etiketiyle logcat'e yazılır.

### 4.3 Bir kez takılan mikrofon kapısı görüşme boyunca takılı kalıyordu

`MicGate` mikrofonu göndericiye takma/çıkarma adımlarını sırayla çalıştırıyor. Yerel taraf bir
`replaceTrack`'e hiç cevap vermezse (flutter_webrtc'nin Android tarafı bir an meşgul) zincir
sonsuza kadar bekliyordu: sonraki her adım (susturmayı açma, MicHealth'in "yeniden tak" ve "yeniden
aç"ı) onun arkasında kalıyor, mikrofon göndericiye hiç takılmıyor, uyarı "karşıya gitmiyor" diyor
ve hiçbir şey onu düzeltemiyordu — sahibinin gördüğü tabloya uyan, emülatörde tetiklenemeyen bir yol.

Düzeltme (`voice_signal.dart`): her adım en çok 4 s bekler, sonra başarısız sayılıp yeniden denenir.
Test: `voice_signal_test.dart` "a step that never finishes does not block the next ones".

### 4.4 Ses aygıtı ölünce görüşme sessiz kalıyordu (güvenlik ağı)

libwebrtc'nin Android ses aygıtı (`WebRtcAudioTrack`) bir `AudioTrack.write` hatasında çalma
iş parçacığını kalıcı olarak durduruyor (sınıfın bayt kodunda: yazılan ≠ istenen → `keepAlive =
false`, `reportWebRtcAudioTrackError`); kayıt tarafı da benzer biçimde kare vermeyi kesebiliyor.
O zaman ICE bağlı kalır, telefondan kare çıkmaz (paket yok: "karşıya gitmiyor"), gelen ses de
çalınmaz — iki yönde sessizlik, tam olarak şikâyetteki tablo. Mikrofonu yeniden takmak ya da
açmak bunu düzeltmez: gönderme akışı durmadığı sürece ölü AudioRecord yenilenmez. Emülatörde ses
sunucusunu öldürmek bu durumu üretmedi (bu libwebrtc sürümü o durumdan dönüyor), ama üretici ses
katmanlarında (düşük gecikmeli akış, yol/kip değişikliği) olabildiği biliniyor.

Düzeltme (`AudioDeviceWatch`, `voice.dart`): istatistiklerden ses aygıtının mikrofon karesi verip
vermediği (`media-source.totalSamplesDuration`) ve gelen sesin çalınıp çalınmadığı (paket geliyor
ama `totalSamplesReceived` artmıyor) izlenir; ~4 s duran taraf olursa oda yeni bir eş bağlantıyla
yeniden katılınır (sunucu yeri korur; yaklaşık bir saniyelik boşluk). En çok 3 kez, 20 s arayla.
Sessizlikte (DTX) ve susturulmuşken tetiklenmez. Testler: `voice_signal_test.dart`
"AudioDeviceWatch".

### 4.5 Web: arka plan sekmesinde sinyalleşme gecikiyordu (bildirim çalışmasından)

Paralel bildirim çalışmasında bulundu ve `main`'de düzeltildi (bu dala birleştirildi): web
uygulaması sunucu olaylarını 50 ms'lik zamanlayıcıyla işliyordu, Chrome arka plan sekmesinin
zamanlayıcılarını saniyede bire, 5 dakikadan sonra dakikada bire indiriyor. Görüşme sürerken sekme
arkadaysa sunucunun yeniden anlaşma teklifleri (karşı tarafın ses hattının eklenmesi) bir dakikaya
kadar geç cevaplanabiliyordu; o sürede sunucu web'e ses iletmez. Web tarafında "duymuyorum"un bir
yolu buydu. Artık her olay geldiği anda işleniyor.

## 5. Açık kalanlar: sahibinin telefonunda bakılacaklar

Emülatörün kapsamadığı yalnız iki şey kaldı: gerçek ses donanımı/üretici ses katmanı (Xiaomi
HyperOS) ve gerçek mobil/ev ağı.

1. **4.2.3 ile aynı denemeyi yapmak.** §4.3 ve §4.4 sessizliği kendiliğinden onarmalı; hâlâ olursa
   görüşme ekranındaki uyarı ve logcat bunu söyler.
2. **logcat** (bilgisayara bağlayıp `adb logcat -v time > log.txt`, görüşme sırasında): aranacaklar
   `MagnupTelecom` (Telecom ne yaptı), `WebRtcAudioRecordExternal` / `WebRtcAudioTrackExternal`
   (ses aygıtı hataları: "AudioRecord.read failed", "AudioTrack.write failed"), `voice: audio device
   stalled` (4.4 devreye girdi), `audio_send_stream` (`send_codec_spec`).
3. Ayarlar → Telefon → "Android'in arama sistemini kullan" kapalı ve açık ayrı ayrı (4.2.3'te Telecom
   bu telefonda ilk kez gerçekten devreye girecek).
4. Telefon Wi-Fi'de ve mobil veride ayrı ayrı; görüşme ekranındaki bağlantı satırı (yol: `udp`,
   `tcp`, `relay-…`).
5. Bluetooth kulaklık/saat bağlıysa bir kez de bağlı değilken.

## 6. Nasıl çalıştırılır

```bash
# Emülatör (yerelde KVM ve adb ile; CI'da kendiliğinden)
cargo build -p magnupd
cargo ndk -t x86_64 -P 26 -o app/android/app/src/main/jniLibs build -p magnup-ffi
(cd app && flutter build apk --debug --target-platform android-x64 \
    -t integration_test/android_call_e2e.dart --dart-define=E2E_CTRL=http://10.0.2.2:8799)
python3 tools/e2e/android_call.py --apk app/build/app/outputs/flutter-apk/app-debug.apk \
    [--cases in:telecom,out:plain,inbg:telecom,in:plain:kill] --out sonuc

# Üretim topolojisi (Caddy önde, HTTPS, medya ağ adresinde)
python3 tools/e2e/run.py call_voice --proxy
python3 tools/e2e/run.py webui_call --proxy --web app/build/web
```

Gerçek bir telefonda da çalışır (`adb` ile bağlı, emülatör yerine): uygulama ayarları
`10.0.2.2` yerine bilgisayarın adresinden almalı (`--dart-define=E2E_CTRL=http://BİLGİSAYAR:8799`)
ve telefon sunucuya ulaşabilmeli.
