# Android uygulaması

Kararlar: [0039](kararlar/0039-tur-8-kapsami.md) (kapsam), [0040](kararlar/0040-android.md) (uygulama kimliği, bildirimler, arka plan).

- Uygulama kimliği: `com.magnup.app`. Google Play'e bir kez yüklendikten sonra değişmez.
- En düşük sürüm: Android 8 (API 26). Hedef: API 36, derleme: API 37.
- Kod: masaüstüyle aynı Flutter uygulaması (`app/`). Rust çekirdeği (`magnup-ffi`) `cargo-ndk` ile `libmagnup_ffi.so` olarak derlenir ve APK'nın içine girer.

## Nasıl çalışıyor

### Bildirimler (içerik gitmez)

```
 Magnup sunucusu ──(boş "uyan")──► push.magnup.com ──► Google FCM ──► telefon
        │                              (ya da doğrudan UnifiedPush dağıtıcısına)
        │                                                              │
        └──────────── /api/push/pending (TLS, telefonun kendi anahtarı) ◄┘
```

1. Telefon giriş yaptığı her Magnup sunucusuna bir **uyandırma adresi** bildirir (`push.register`):
   - Google servisli telefonlarda FCM jetonu,
   - diğerlerinde UnifiedPush adresi (ntfy gibi bir dağıtıcı uygulamadan).
   Sunucu karşılığında telefona yalnızca ona özel bir **anahtar** verir.
2. Kullanıcının o anda açık bağlantısı yokken özel mesaj, adının geçtiği bir mesaj ya da kendi mesajına yanıt gelirse sunucu mesajı o telefonun kuyruğuna koyar ve **içeriksiz** bir uyandırma gönderir. Aynı telefona 10 saniyede en fazla bir uyandırma gider; arada gelenler kuyrukta birikir.
   - FCM: sunucu `{"token": "..."}` gövdesini `push.magnup.com`'a yollar, ağ geçidi Firebase'e "uyan" der. Firebase anahtarı yalnızca bu ağ geçidinde durur.
   - UnifiedPush: sunucu doğrudan telefonun adresine gönderir; gövde Web Push şifrelemesiyle (RFC 8291) şifrelenir.
3. Telefon uyanır, sunucuya kendi anahtarıyla sorar (`POST /api/push/pending`, başlık `Authorization: Push <cihaz>.<anahtar>`), mesajları alır ve bildirimi kendisi gösterir. Uygulama kapalıyken de çalışır: FCM için Firebase'in arka plan işleyicisi, UnifiedPush için `main(['--unifiedpush-bg'])`.

Google ya da UnifiedPush dağıtıcısı kimin ne yazdığını görmez. Bunun bedeli, bildirimin birkaç saniye geç görünebilmesi.

### Gelen arama (4.0, karar 0053 §B.5)

Aramada telefon hemen çalmalı; sunucuya sormaya zaman yok. Bu yüzden **arama push'u içerik
taşır** (tek istisna): `{"type":"call","call_id","from","from_name","video","server"}`, arama
bitince `{"type":"call_end","call_id"}`. FCM'de bunlar veri mesajının alanlarıdır (hepsi metin:
`"video":"true"`), UnifiedPush'ta şifreli gövdedeki JSON. Google'ın ya da dağıtıcının gördüğü
yalnızca arayanın kullanıcı adı ve görünen adıdır (Ayarlar → Bildirimler → Telefon bunu yazar).

```
 push (call) ──► CallPushReceiver (FCM) ─┐
            └──► MagnupPushService (UP) ─┴► IncomingCall: tam ekran bildirim, zil, titreşim
                                                   │ Yanıtla / Reddet / dokunma
                                                   ▼
                         MainActivity (kilit ekranının üstünde) ── call.launch / call.action ──► Flutter
                                                   │
                                  bağlan → call.accept / call.decline (Reddet: uygulama geri çekilir)
```

- Bildirim **Flutter başlamadan**, yerel kodla gösterilir: FCM için `firebase_messaging`'in
  alıcısının yanında kendi alıcımız (`CallPushReceiver`), UnifiedPush için eklentinin servisi
  yerine `MagnupPushService` (eklentinin belgelediği yol: manifestte `tools:node="remove"`).
  Diğer push'lar eskisi gibi Flutter'a gider.
- Kanal: **"Gelen aramalar"** (`magnup_calls`, yüksek önem, telefonun zil sesi, titreşim,
  kilit ekranında açık). Bildirim Android 12+ `CallStyle` biçiminde; zil `FLAG_INSISTENT` ile
  yanıtlanana kadar tekrarlar; 45 saniyede kendiliğinden kalkar (`setTimeoutAfter`).
- Uygulama öndeyken yerel bildirim gösterilmez; uygulamanın kendi çalma kartı çalar.
  Uygulama arkadayken bağlantı üzerinden gelen arama da aynı yerel bildirimle çalar
  (aynı `call_id` için tek bildirim).
- Uygulama push'tan açılınca bağlanır, `ready`'den sonra `call.accept` / `call.decline`
  gönderir. `call_end` push'u, `call.state` olayı ya da 45 saniye çalmayı durdurur.
- Bunlar `docs/GORUSMELER-UYGULAMA-4-0.md` içinde ayrıntılı; push'u gönderen sunucu ve
  ağ geçidi tarafı sunucu geliştiricisinin işidir (PROTOCOL §10.3).
- **4.2.1** ([ANDROID-ARAMA.md](ANDROID-ARAMA.md)): kilitli/uyuyan telefonda tam ekran amaç
  uygulamayı değil, yerel arama ekranını (`IncomingCallActivity`: arayan, büyük **Yanıtla** ve
  **Reddet**) açar; Flutter'ın başlamasını beklemez. Bildirimin **Reddet** düğmesi bir yayın
  alıcısıdır (`CallActionReceiver`): kilit açtırmaz, uygulamayı açmaz; Dart çalışmıyorsa ekransız
  başlatılır. Bildirime dokunmak onu artık kaldırmaz (uygulamanın çalma kartı gelene kadar çalar).
  Ses tuşu arama ekranında zili susturur. "Hep bağlı kal" açıkken servis, süreç öldürülünce,
  telefon yeniden başlayınca ya da uygulama güncellenince Dart'ı ekransız başlatır (`BootReceiver`,
  `AppEngine.startDart`).

### Arama push'unun doğrulanması (4.1, PROTOCOL §36)

Telefon her sunucuya aynı push adresini verdiği için push'taki `server` alanı yalnızca bir
iddiadır. 4.1'den beri:

- Uygulama her hesap için rastgele bir **arama anahtarı** (32 bayt) üretir, `push.json`'da
  push anahtarlarının yanında saklar ve `push.register`'da `call_key` olarak gönderir.
  4.1 sunucusu `call_mac: true` döner ve o telefona giden her arama push'una (`call` ve
  `call_end`) `mac` ekler: anahtarla HMAC-SHA256
  (`magnup-call-v1|type|call_id|from|video|server`).
- Flutter tarafı anahtarları `call.keys` yöntemiyle yerel tarafa da verir (uygulamanın özel
  `SharedPreferences`'ı, `magnup_call_keys`); böylece `CallPushReceiver` ve
  `MagnupPushService` uygulama kapalıyken de doğrular. `IncomingCall.handlePush` yalnızca
  `mac`'ı bir anahtarla tutan push'ta çalar; hesap, tutan anahtardan bulunur. `call_end`
  yalnızca aynı hesap için gösterilen bildirimi kaldırır.
- `mac`'sız ya da yanlış `mac`'lı push çalmaz. `server` alanı 4.1 öncesi bir sunucudaki
  (hiç `call_mac` dönmemiş) hesaba uyuyorsa, çalışan uygulama o hesaba bağlanır; gerçek
  arama bağlantı üzerinden `call.ringing` olarak gelir. Uygulama kapalıyken eski sunucuların
  aramaları push'la çalmaz (sunucu güncellenince çalar).
- Ağ geçidi (`magnup-push`) `mac` alanını geçirir (`CALL_KEYS`). Eski ağ geçidi bilinmeyen
  alanı 400 ile reddettiği için **önce `push.magnup.com` güncellenir**, sonra sunucular.

Sunucu tarafı: `crates/magnupd/src/api_push.rs`, `webpush.rs`. Ağ geçidi: `crates/magnup-push`. Uygulama: `app/lib/core/mobile.dart`.

### Arka planda bağlantı

- **Varsayılan:** uygulama arkaya geçtikten 45 saniye sonra Magnup bağlantıları kapanır; sunucu böylece telefonu uyandırması gerektiğini bilir. Uygulamaya dönünce bağlantılar yeniden açılır.
- **"Arka planda hep bağlı kal"** (Ayarlar → Bildirimler → Telefon): kalıcı, sessiz bir bildirimle ön plan hizmeti çalışır, bağlantılar açık kalır. IRC için gereklidir (IRC sunucuları telefonu uyandıramaz). Açılırken pil iyileştirmesinden muaf tutma izni istenir.
- **Sesli odadayken** her durumda ön plan hizmeti çalışır (mikrofon türü), ekran kapalıyken ses akmaya devam eder.
- **Görüşmede arka plana geçince** (4.0) kamera kapanır ve diğerlerine bildirilir, dönünce yeniden açılır; gelen görüntüler de alınmaz (`voice.layers` "off"). Bu yüzden ön plan hizmetine kamera türü eklenmedi.
- **Ağ değişince** (Wi-Fi ↔ mobil) `MainActivity` varsayılan ağı izler ve uygulamaya `net.changed` der; görüşme ICE'yi yeniden kurar, gerekirse sunucu bağlantısını hemen yeniler.

### Görüşmede ses yolu (4.0)

- Sesli bire bir arama **telefon kulaklığından**, görüntülü arama ve odalar **hoparlörden** başlar. Kamera açılınca hoparlöre geçer.
- Arama ekranındaki düğme: yalnızca kulaklık ve hoparlör varsa ikisi arasında geçer; Bluetooth ya da kablolu kulaklık varsa liste açılır.
- Bluetooth kulaklık bağlanınca ses ona geçer, ayrılınca önceki varsayılana döner. Yönlendirmeyi flutter_webrtc'nin AudioSwitch katmanı yapar; seçim uygulamada (`pickRoute`).
- Telefon kulaklığıyla sesli aramada **yakınlık sensörü** ekranı karartır (`PROXIMITY_SCREEN_OFF_WAKE_LOCK`).

### Telefon düzeni

Genişlik 800 pikselin altındayken tek bölme: soldan açılan çekmecede sunucu şeridi ve kanal listesi, sağdan üye listesi. Dizi (thread) ve arama tam ekran açılır, geri tuşu kapatır.

## Derleme

### Gerekenler (bir kez)

```bash
# Rust hedefleri ve cargo-ndk
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk

# Java 17+ ve Android SDK komut satırı araçları
sudo apt install openjdk-17-jdk unzip
mkdir -p ~/Android/Sdk/cmdline-tools && cd ~/Android/Sdk/cmdline-tools
wget https://dl.google.com/android/repository/commandlinetools-linux-13114758_latest.zip
unzip commandlinetools-linux-*.zip && mv cmdline-tools latest
export ANDROID_HOME=~/Android/Sdk
yes | $ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager --licenses
$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager "platform-tools" "platforms;android-37.0" "build-tools;35.0.0" "ndk;27.0.12077973"
flutter config --android-sdk ~/Android/Sdk
```

### Derlemek

```bash
./build-android.sh          # dist/magnup_client-<sürüm>-android-arm64.apk, -armv7.apk, -x86_64.apk ve dist/magnup_client-<sürüm>-android.aab
./build-android.sh --apk    # yalnızca APK'lar
```

Telefonların neredeyse hepsi `arm64` kullanır; sitede önce o gösterilir.

## İmzalama anahtarı (senin bilgisayarında)

Anahtar sohbete, belgeye ya da git'e **yazılmaz**. İki yol var:

**A) Hazır paketi imzalamak (Android SDK gerekmez).** `./package-android.sh` →
`magnup_client-SÜRÜM-android.tar.gz`: içinde APK'lar, AAB, `apksigner.jar` ve `sign.sh`. Bu
paketler geçici bir hata ayıklama anahtarıyla imzalı gelir ve **öyle dağıtılmamalı**
(sonradan gerçek anahtarla imzalanan sürüm, eskisinin üstüne kurulamaz).

```bash
sudo apt install openjdk-17-jdk-headless zip     # bir kez
tar xzf magnup_client-1.6.0-android.tar.gz && cd magnup_client-1.6.0-android
./sign.sh
```

Anahtar yoksa önce oluşturur (`~/.magnup/magnup-upload.jks`, parolayı sen seçersin; eski
sürümlerin oluşturduğu `~/.magnup/magnup-yukleme.jks` varsa o kullanılır), sonra her dosyayı
imzalar ve `signed/` klasörüne yazar. AAB'deki geçici imzayı çıkarıp
yalnızca seninkini bırakır. Sitede yayın için `signed/` içindeki arm64 ve armv7 APK'larını
site paketinin `www/download/` klasörüne koy; `install-site.sh` indirme listesini kurarken
kendisi günceller. `package-site.sh` geçici anahtarlı APK'ları pakete koymaz.

**B) Kendi bilgisayarında derlerken.**

```bash
./android-sign.sh
```

- `~/.magnup/magnup-upload.jks` dosyasını oluşturur (parolayı sen girersin; eski `~/.magnup/magnup-yukleme.jks` varsa onu kullanır) ve `app/android/key.properties` dosyasını yazar. İkisi de git dışında.
- Sonunda SHA-256 parmak izini gösterir; Firebase'e ve Google Play'e gerekirse bunu girersin.
- **Anahtarı ve parolayı yedekle** (ör. şifreli bir USB bellek ve bir parola yöneticisi). Google Play'de "Play App Signing" açık olduğu için bu anahtar yalnızca yükleme anahtarıdır; kaybolursa Play Console'dan sıfırlama istenebilir, ama sitedeki APK'lar için aynı anahtarla imzalamak gerekir.

`key.properties` yoksa derleme hata ayıklama anahtarıyla imzalanır: kendi telefonunda denemek için olur, dağıtmak için olmaz.

## Firebase (FCM) kurulumu

Google servisli telefonlara bildirim için. Yapılmazsa uygulama yalnızca UnifiedPush ile bildirim alır.

1. <https://console.firebase.google.com> → **Proje ekle** → ad: `magnup` (Google Analytics gerekmez).
2. Proje ayarları → **Genel** → **Uygulama ekle** → Android → paket adı `com.magnup.app`. `google-services.json` dosyasını indirmen istenecek: indir, ama projeye **koyma**; içinden şu dört değeri al.
3. Depo kökünde `firebase.json` adında bir dosya oluştur (git dışında, `.gitignore`'da):

   ```json
   {
     "FIREBASE_API_KEY": "google-services.json → client[0].api_key[0].current_key",
     "FIREBASE_APP_ID": "client[0].client_info.mobilesdk_app_id",
     "FIREBASE_SENDER_ID": "project_info.project_number",
     "FIREBASE_PROJECT_ID": "project_info.project_id"
   }
   ```

   Bu değerler uygulamanın içine girer ve gizli değildir (her Android uygulamasında açıkça bulunur); yine de sohbete yazmana gerek yok.
4. `./build-android.sh` dosyayı görünce FCM'i açar.
5. Ağ geçidi anahtarı: Proje ayarları → **Hizmet hesapları** → **Yeni özel anahtar oluştur**. İnen JSON dosyası **gizlidir**: sohbete yazma, git'e koyma. Doğrudan sunucuya kopyala:

   ```bash
   scp indirilen-anahtar.json root@magnup.com:/etc/magnup-push/firebase.json
   ssh root@magnup.com 'chown root:magnup-push /etc/magnup-push/firebase.json && chmod 640 /etc/magnup-push/firebase.json && systemctl restart magnup-push'
   ```

   (`/etc/magnup-push` klasörünü site paketi kurulumu oluşturur.)

## push.magnup.com

- DNS: `push.magnup.com` için resmi sunucunun IP'sini gösteren bir **A** kaydı.
- Site paketi (`./package-site.sh`) `magnup-push` programını içerir; `install-site.sh` onu kurar, systemd hizmeti yapar ve Caddy'ye `push.magnup.com` bloğunu ekler. Firebase anahtarı konmadıysa hizmet başlamaz, kurulum bunu söyler.
- Ne yapar: `POST /v1/wake {"token": "..."}` → Firebase'e içeriksiz yüksek öncelikli bir veri mesajı. Hiçbir şey saklamaz. Aynı jetona 5 saniyede bir, bir adresten dakikada 600 istek sınırı vardır. Telefon artık yoksa 410 döner; sunucular o adresi unutur. 4.0'dan beri gelen arama da buradan geçer: `{"token", "call": {type, call_id, from, from_name, video, server…, mac}}` (`mac` 4.1, PROTOCOL §36) → yüksek öncelikli veri mesajı (`ttl` 60 s, `collapse_key` `call<ID>`; jeton başına dakikada 20); bu mesaj arayanın adını taşır (PROTOCOL §10.3).
- 4.2'den beri Windows uygulamasının bildirimleri de buradan Windows bildirim servisine (WNS) gider: `{"token": <kanal adresi>, "kind": "wns", …}`; kimlik bilgileri `/etc/magnup-push/wns.json` (isteğe bağlı). Ayrıntı: [WINDOWS.md](WINDOWS.md), PROTOCOL §37.
- Başka sunucular: her `magnupd` varsayılan olarak bu ağ geçidini kullanır (panelde Ayarlar → Telefon bildirimleri). Boş bırakılırsa yalnızca UnifiedPush çalışır.

## Google Play

1. <https://play.google.com/console> → geliştirici hesabı (bir kerelik 25 dolar, kimlik doğrulama birkaç gün sürebilir).
2. **Uygulama oluştur** → ad "Magnup", varsayılan dil Türkçe, ücretsiz.
3. Gerekenler:
   - Gizlilik politikası adresi: `https://magnup.com/gizlilik`
   - Veri güvenliği formu: hesap bilgileri (kullanıcı adı, e-posta) ve mesajlar kullanıcının seçtiği sunucuda saklanır; Magnup'un resmi sunucusu dışında üçüncü tarafla paylaşılmaz; iletimde şifrelenir; kullanıcı hesabını ve verilerini silebilir (uygulama içinden).
   - İçerik derecelendirme anketi (sohbet uygulaması: kullanıcılar arası iletişim var).
   - Hedef kitle: 13 yaş ve üzeri.
   - Uygulama erişimi: incelemeciler için chat.magnup.com'da bir deneme hesabı.
   - İzin açıklamaları: mikrofon/kamera (sesli ve görüntülü odalar), ön plan hizmeti türleri "mikrofon" (sesli oda) ve "uzaktan mesajlaşma" (kullanıcı açarsa sürekli bağlantı).
   - **Kendi aramalarını yönetme** (`MANAGE_OWN_CALLS`, 4.2.2): Magnup aramaları Android'in arama sistemine (Telecom) "self-managed" olarak kaydolur (Bluetooth/araçtan yanıtlama, telefon görüşmesinde bekletme); normal izin, kullanıcıya sorulmaz. Ayrıntı: [ANDROID-ARAMA.md](ANDROID-ARAMA.md) §4.
   - **Tam ekran bildirim** (`USE_FULL_SCREEN_INTENT`, 4.0): Play Console'da "Tam ekran amaç" beyanı → kullanım: **arama** (gelen sesli/görüntülü aramalar). Android 14+ bu izni yalnızca arama ve alarm uygulamalarına kendiliğinden verir; verilmezse arama yine üst bildirim olarak çalar, Ayarlar → Bildirimler → Telefon'daki satır kullanıcıyı sistem sayfasına götürür.
4. **Test → Dahili test** ile başla: `dist/magnup-<sürüm>.aab` dosyasını yükle, kendini test kullanıcısı ekle.
5. Sorun yoksa **Üretim**'e yükselt.

## Sitede APK

`./build-android.sh` sonra `./package-site.sh`: APK'lar sitenin `/download/` klasörüne girer ve `versions.json` listesinde görünür. İndirme sayfası telefonla açılınca APK'yı önerir. Kullanıcının "bilinmeyen kaynaklardan yükleme" iznini vermesi gerekir; sayfa bunu anlatır.

## İzinler (4.0'da eklenenler)

| İzin | Neden | Ne zaman istenir |
|---|---|---|
| `USE_FULL_SCREEN_INTENT` | Gelen arama kilit ekranında tam ekran çalsın | Manifestte; Android 14+ kullanıcı Ayarlar'dan kapatabilir/açabilir |
| `BLUETOOTH_CONNECT` (zaten vardı, Yakındakiler için) | Görüşmede Bluetooth kulaklık listelensin (Android 12+) | İlk görüşmede bir kez sorulur |
| `WAKE_LOCK` (zaten vardı) | Yakınlık sensörüyle ekran karartma | — |
| `POST_NOTIFICATIONS` (zaten vardı) | Gelen arama bildirimi | Uygulama açılışında |

## Denemeler ve sınırlar

- Ortamımda emülatör yok: APK derlenir ve paket içeriği doğrulanır; telefon düzeni masaüstünde dar pencereyle denenir. Bildirim akışı sunucu tarafında uçtan uca test edilir (`phone_notifications_without_content`, `passes_contentless_wakeups_to_fcm`). Gerçek telefonda ilk denemeyi sen yaparsın; sonuçlara göre düzeltirim.
- Android'de genel kısayol (bas-konuş) yok; uygulama içindeki bas-konuş düğmesi çalışır.
- Android'de ekran paylaşımı bu sürümde yok (izleme var).
