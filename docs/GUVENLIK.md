# Güvenlik ve gizlilik (2.0)

Sürüm: 2.0.0 · Karar: [0048 §G](kararlar/0048-surum-2-0-kapsami.md) · Şifreleme ayrıntıları:
[SIFRELEME.md](SIFRELEME.md) · Panel: [PANEL.md](PANEL.md) · Protokol:
[PROTOCOL.md §27 "Security and privacy"](../protokol/PROTOCOL.md)

2.0 ile gelenler:

1. **Süreli mesajlar** (özel mesajlarda ve kanallarda)
2. **Mesaj saklama süresi** (yönetim paneli → Saklama)
3. **Passkey ve güvenlik anahtarı** ile giriş (web uygulaması, panel, Android)
4. **Oturum onarımı:** açılamayan şifreli mesaj kendiliğinden yeniden istenir
5. **QR ile güvenlik numarası** (Android, kamerayla)

---

## 1. Süreli mesajlar

### Kullanıcı için

- **Açmak:** konuşmanın üstündeki ⋮ menüsü → **Süreli mesajlar…** Seçenekler: kapalı,
  5 dakika, 1 saat, 1 gün, 1 hafta.
- **Kim açabilir:** özel mesajda iki taraftan biri; kanalda kanalı yönetme izni olanlar
  ("Kanalı yönet"). Kanal ayarları → Genel'in altında da görünür ve değiştirilir.
- Açıkken konuşmanın başlığında turuncu bir **süre simgesi** (⏱ 1 sa) durur; her süreli
  mesajın sonunda küçük bir saat vardır, üstüne gelince "… sonra silinir" yazar.
- Değiştirildiğinde konuşmaya bir sistem satırı düşer: "⏱ Deniz süreli mesajları açtı:
  yeni mesajlar 1 saat sonra silinir." Bu satırın kendisi silinmez.
- **Yalnızca yeni mesajlar** etkilenir. Süre açıkken yazılan mesaj, sonradan süre kapatılsa
  da kendi süresi dolunca silinir.
- Süre dolunca mesaj **sunucudan ve herkesin cihazından** silinir: metin, dosyalar,
  resimler, sesli mesajlar, tepkiler, arama dizinindeki kaydı; şifreli mesajlarda cihazın
  şifreli deposu ve şifreli geçmiş yedeği de. Silinen mesajın yerinde "silindi" yazısı
  kalmaz.
- Süreli mesajlar **ekran görüntüsünü ya da kopyalamayı engellemez**; seçim penceresi
  bunu söyler.

### Teknik

- Ayar: `channel_privacy.disappear` / `dm_privacy.disappear` (saniye). Mesaj kaydedilirken
  `messages.expires = ts + süre` yazılır; mesajın `expires` alanı (ms) istemciye gider.
- **Dakikalık iş** (`api_privacy::run_due`): `expires ≤ şimdi` olan en çok 2000 mesaj
  silinir. Silme **kalıcıdır** (satır gider; dosyalar diskten, `msg_fts` kaydı, tepkiler ve
  oylar cascade ile). Konuşmadaki herkese `message.deleted {…, expired: true}` gider;
  uygulama satırı tamamen kaldırır.
- Uygulama sunucuyu beklemeden de temizler: her 5 saniyede süresi dolan satırları ekrandan
  ve şifreli depodan çıkarır (`sweepDisappearing`, `E2ee.sweepExpired`); kapalı bir
  dizüstü açıldığında da mesaj görünmez.
- **Şifreli mesajlar:** sunucu süreyi bilir (zarf açık değil ama satır onun). Cihaz açtığı
  mesajı depoya `x` (bitiş) ile koyar. **Şifreli geçmiş yedeği:** süreli mesajlar ayrı
  parçalara konur; parça `e2ee.history.put {…, expires}` ile içindeki son mesajın bitişini
  bildirir, sunucu parçayı o an siler (`e2ee_history.expires`). Geri yüklemede süresi
  geçmiş kayıtlar atlanır (sunucu henüz silmemiş olsa bile).
- Sistem satırı: sunucunun yazdığı bir mesaj, `extra.system = {kind: "disappear",
  seconds}`; metni Türkçe. Eski uygulamalar onu düz mesaj olarak gösterir.
- Kanaldaki değişiklik denetim kaydına yazılır (`channel.disappear`).

---

## 2. Mesaj saklama süresi

### Sunucu sahibi için

Yönetim paneli → **Saklama** (`/dashboard#retention`, yalnızca sahip değiştirir; yöneticiler
görür):

- **Sunucu geneli:** süresiz (varsayılan), 30 gün, 90 gün, 1 yıl.
- **Özel mesajlara da uygula** (varsayılan kapalı): açıkken aynı süre özel mesajlara da
  uygulanır.
- **Kanal bazında:** her kanal "Sunucuya uy" ya da kendi süresi (süresiz dahil).
- Süre kısaltılırken onay istenir ("Geri alınamaz"). Kaydetmek denetim kaydına
  `retention.update` olarak yazılır.

Kurallar:

- **Sabitlenen mesajlar hiçbir zaman silinmez.**
- Bir konu dizisinin ilk mesajı, dizide saklama süresi içinde yanıt varsa kalır.
- Silme dakikalık işte, bir seferde en çok 2000 mesajla yapılır (dosyalar ve arama dizini
  dahil). Bir temizlik bitince denetim kaydına **tek** bir `retention.prune` satırı düşer
  (silinen mesaj ve dosya sayısıyla; uzun temizliklerde saatte bir).
- Kullanıcılar kanal ayarlarında görür: "Bu sunucuda mesajlar 90 gün saklanır; daha eskiler
  kendiliğinden silinir. Sabitlenen mesajlar kalır." (süresizse "Mesajlar süresiz saklanır.")
- Saklama süresiyle silinen mesajlar için istemcilere olay gönderilmez (çoğu zaten
  ekranda değildir; geçmiş yeniden yüklenince görünmez).

### Teknik

- Sunucu geneli: ayarlarda `privacy.retention_days`, `privacy.retention_dms`.
  Kanal: `channel_privacy.retention_days` (NULL = sunucuya uy, 0 = süresiz).
- `conv.settings {target}` → `{disappear, retention_days, retention_source}`.
- Panel uç noktaları: `GET/POST /api/admin/retention`.

---

## 3. Passkey ve güvenlik anahtarı (WebAuthn)

### Kullanıcı için

- **Eklemek:** Hesabım → **Passkey'ler** → Yönet → Passkey ekle. Önce parola sorulur, sonra
  cihaz parmak izi, yüz ya da ekran kilidiyle (ya da güvenlik anahtarıyla) onaylanır.
  Panelde: Güvenlik → Passkey'leriniz.
- **Giriş:** giriş ekranında **Passkey ile giriş yap**. Kullanıcı adı alanı boşsa telefon
  ya da tarayıcı bu sunucu için sakladığı passkey'leri gösterir, seçilen passkey hesabı
  kendisi söyler (3.0'dan beri, karar 0050 §F). Kullanıcı adı yazılıysa yalnızca o hesabın
  passkey'leri sorulur (eski yol). Parola gerekmez; passkey kişiyi doğruladığı için iki
  adımlı giriş de sorulmaz.
- **Panelde otomatik doldurma:** tarayıcı destekliyorsa (Chrome, Edge, Safari; "conditional
  mediation") kullanıcı adı alanına tıklayınca passkey'ler öneri listesinde de görünür.
- **İki adımlı giriş:** açıksa parola sonrası kod penceresinde **Passkey kullan** düğmesi
  vardır; kod yerine geçer. Panelde "Kod yerine passkey kullan".
- **PIN'li güvenlik anahtarları** (FIDO2, ör. YubiKey) passkey gibi çalışır.
- **Nerelerde:** web uygulaması (tarayıcının kendi WebAuthn'u), yönetim paneli, Android
  (Credential Manager). **Linux masaüstünde yok:** Flutter'ın Linux'ta WebAuthn desteği
  yok; masaüstünde parola ve kod sürer. Hesabım bunu söyler.
- Bir hesapta en çok 10 passkey. Kaldırmak: listede çöp kutusu.

### Teknik

- Doğrulama sunucuda **webauthn-rs 0.6** ile (Rust, saf RustCrypto; kendi kriptografimiz
  yok). Passkey her zaman **kullanıcı doğrulaması ister** (`userVerification: required`),
  bu yüzden tek başına giriş sayılır ve ikinci adımın yerine geçer.
- **RP kimliği = sunucunun alan adı** (`public_url`'nin alanı). WebAuthn IP adreslerinde
  çalışmaz: **alan adı olmayan sunucuda passkey yok**; `/api/info` özelliklerinde
  `passkeys` görünmez, uygulama düğmeleri göstermez, Hesabım/panel "alan adı gerekir" der.
  `localhost` geliştirme için kabul edilir; başka her yerde `https` gerekir.
- Akış (uygulama): `auth.passkey.begin {login}` → `{challenge, options}` →
  `navigator.credentials.get` / Credential Manager → `auth.login {login, passkey:
  {challenge, credential}}` (parolasız) ya da `auth.login {login, password, passkey}`
  (kod yerine). Ekleme: `account.passkey.begin {password, code?}` (iki adımlı giriş açıksa `code` gerekir, 4.1) → `create` →
  `account.passkey.finish {challenge, credential, name}`. Ayrıca `account.passkey.list`,
  `account.passkey.delete`; `account.status` → `passkeys` (sayı).
- Bekleyen istekler bellekte (5 dakika, tek kullanımlık, güvenilmez bir kimlikle); aynı
  cevap ikinci kez `expired` alır. İmza sayacı güncellenir.
- **Kullanıcı adı yazmadan giriş** (3.0, karar 0050 §F; PROTOCOL.md §27.4.1):
  `auth.passkey.begin {}` (ad yok) → izin listesi boş seçenekler (webauthn-rs
  `start_discoverable_authentication`, `conditional-ui` özelliği) → cevaptaki
  `userHandle` (hesabın `users.webauthn_id`'si) ve kimlik bilgisi kimliği **birlikte** tek
  bir kayıtlı passkey'e uymalı; sonra imza o passkey'in açık anahtarıyla doğrulanır.
  `auth.login {passkey}` (ad ve parola yok). Panel: `POST /api/admin/passkey/begin {}`,
  `POST /api/admin/login {passkey}`.
- **Yeni passkey'ler keşfedilebilir istenir** (`residentKey: "preferred"`). Telefonlar ve
  tarayıcıların parola yöneticileri zaten keşfedilebilir passkey yapar; yeri olmayan bir
  güvenlik anahtarı sıradan kimlik bilgisi yapar, o da kullanıcı adıyla çalışır.
- **Sınırlar:** adlı isteklerde hesap başına en çok 3 bekleyen istek (eskisi düşer); adsız
  isteklerde IP başına 3 bekleyen istek ve sunucuda toplam 1000 (en eskisi düşer), ayrıca
  IP başına 10 dakikada 30 istek (`rate_limited`). Panelin başlatma ucu IP başına 10
  dakikada 20 istek (adlı ve adsız birlikte). Toplam bekleyen istek 5000.
- Adlı yolda `auth.passkey.begin` bir hesabın passkey'i olup olmadığını söyler
  (`not_found`); kullanıcı adları sunucuda zaten herkese açık. Adsız yolda bu bilgi yok.
- **Web uygulamasında otomatik doldurma yok:** Flutter'ın web metin alanı yalnızca odakta
  geçici bir `<input>` oluşturur ve `autocomplete="webauthn"` taşımaz; bu yüzden web
  uygulamasında yalnızca düğme var (boş adla). Panel düz HTML olduğu için orada var.
- **Android:** Credential Manager, alan adında `/.well-known/assetlinks.json` ister. Sunucu
  bunu kendisi sunar: paket `com.magnup.app` ve izin verilen imza sertifikalarının SHA-256
  parmak izleri; aynı parmak izlerinden `android:apk-key-hash:…` kökenleri doğrulamada
  kabul edilir. Resmî uygulamanın parmak izi `passkeys.rs` → `MAGNUP_ANDROID_CERTS`
  içine yazılmalı (**şu an boş**: imza anahtarı proje sahibinin bilgisayarında,
  `android-sign.sh` çıktısındaki SHA-256 buraya girer). O zamana kadar sahip panelde
  (Güvenlik → Android uygulaması) kendi parmak izini ekleyebilir.
- Şema: `passkeys (id, user_id, name, data, created, last_used)`, `users.webauthn_id`
  (rastgele UUID kullanıcı tanıtıcısı).
- Uygulama: `app/lib/core/passkey*.dart` (web: `package:web` ile `navigator.credentials`;
  Android: `passkeys_android`, BSD-3). Panel: `panel.html` içinde `pkGet` / `pkCreate`.

---

## 4. Oturum onarımı

### Kullanıcı için

Şifreli bir mesaj bu cihazda açılamazsa (cihazın oturum durumu bozulmuş, tek kullanımlık
anahtar kaybolmuş) satırda **"Bu mesaj açılamadı, yeniden isteniyor…"** yazar. Gönderenin
cihazı açıksa birkaç saniye içinde mesaj kendiliğinden açılır. Gönderen çevrimdışıysa
cihazı açıldığında tekrar denenir; olmazsa "Bu mesaj açılamadı. Gönderenin cihazı yeniden
gönderemedi" kalır.

### Teknik

1. Alıcı cihaz zarfı açamaz; mesaj v2 ise, **bu cihaz için zarf varsa** ve mesaj 30 günden
   yeni ise `e2ee.repair {id, device}` gönderir.
2. Sunucu denetler (mesaj v2 özel mesaj, istek sahibi konuşmada, cihaz onun, mesajda o
   cihaza zarf var) ve gönderenin bağlantılarına `e2ee.repair {id, target, device, user,
   sender}` iletir.
3. Mesajı gönderen cihaz (`sender` = kendi cihazı) mesajın içeriğini kendi deposundan alır,
   istek sahibinin cihazını **hesap imza anahtarıyla doğrular**, yeni bir tek kullanımlık ön
   anahtar alır, **yeni X3DH oturumu** kurar (o cihazla gönderimde ilk sıraya koyar),
   gövdeyi yeni bir içerik anahtarıyla ve **aynı ek doğrulanmış veriyle** mühürler, tek
   zarfla `e2ee.resend {id, device, e2ee}` gönderir.
4. Sunucu bunu mesajın `extra.e2ee.r[cihaz]` alanına koyar (geçmiş yeniden yüklenince de
   bulunur) ve cihazın sahibine `e2ee.resent {id, target, device, e2ee}` gönderir.
5. Alıcı önce asıl zarfı, olmazsa `r[kendi cihazı]`'nı dener; açılınca normal mesaj gibi
   önbelleğe ve yedeğe girer.

Döngü ve kötüye kullanıma karşı:

- Alıcı: mesaj başına en çok **3 istek**, aralarında en az **10 dakika**; 10 dakikada en çok
  20 istek. Sunucu reddederse o mesaj için bir daha sormaz.
- Gönderen: mesaj+cihaz başına **bir kez** cevap, saatte en çok 30; yalnızca **kendi
  gönderdiği** ve deposunda duran mesajlar için, yalnızca karşı tarafın ya da kendisinin
  imzalı cihazlarına.
- Sunucu: istek için mesaj+cihaz başına günde 3, kişi başına saatte 30; yeniden gönderim
  için mesaj+cihaz başına günde 3, kişi başına saatte 60; mesaj başına en çok 20 ek zarf;
  zarf yalnızca asıl mesajda zarfı olan cihaza, tek zarf.
- Bir cihaz sonradan eklendiyse (mesajda zarfı yoksa) onarım istenmez: eski mesajlar
  şifreli geçmiş yedeğinden gelir. Böylece sunucu sahte bir "yeni cihaz" ile eski mesajları
  isteyemez (cihazlar zaten hesap imzasıyla denetlenir).

Signal'den fark: Signal "oturumu sıfırla" ile gönderenden *bir sonraki* mesajı yeni
oturumla bekler; Magnup açılamayan *o* mesajı yeniden ister (içerik gönderen cihazın
deposunda olduğu için).

---

## 5. QR ile güvenlik numarası (Android)

Kilit → Güvenlik numarası → **QR kodu tara**. Kamera açılır (ilk seferde izin sorulur);
karşındakinin aynı ekranındaki QR okutulur:

- **Eşleşti:** iki ad ve iki hesap anahtarı tutuyor; konuşma "Doğrulandı" olarak işaretlenir.
- **Eşleşmiyor:** doğru kişinin, doğru konuşmanın kodu mu? Değilse biri araya girmiş olabilir.
- **Güvenlik kodu değil:** başka bir QR okundu.

Elle karşılaştırma (60 hane) aynen durur. Teknik: QR `magnup-guvenlik:1:o:anahtarı:ben:
anahtarım` (karşı ekranda önce kendisi); `E2ee.checkSafetyCode` adları ve anahtarları
karşılaştırır. Kütüphane: `mobile_scanner` 7.x (BSD-3; Android'de CameraX + ML Kit barkod
okuyucu, uygulamaya gömülü model, telefon başına ~2–3 MB). Kamera izni yalnızca bu ekranda
istenir.

---

## Karar 0048 §G'den farklar ve notlar

- **Güvenlik anahtarı = PIN'li FIDO2 anahtarı.** Yalnızca dokunma isteyen eski U2F anahtarları
  (kullanıcı doğrulaması yok) desteklenmiyor: bunlar tek başına giriş sayılamaz, webauthn-rs
  de varsayılan olarak kabul etmiyor.
- **Passkey kullanıcı adıyla başlardı**; 3.0'dan beri adsız giriş de var (karar 0050 §F),
  yukarıda.
- **Android passkey** sunucuda resmî uygulamanın parmak izi tanımlanana kadar yalnızca
  sahibin eklediği parmak izleriyle çalışır.
- **Saklama süresinde özel mesajlar** ayrı bir anahtarla (varsayılan kapalı); kararda
  yalnızca "sunucu geneli ve kanal bazında" deniyordu.
- **Saklama silmeleri istemcilere olay göndermez**; süreli mesajlar gönderir.
- Passkey'in **diğer web adreslerinden** (Ayarlar → web istemcisi adresleri) kullanımı yok:
  passkey sunucunun alan adına bağlıdır.

## Testler

- Rust (`crates/magnupd/tests/server.rs`): `disappearing_messages_and_retention`,
  `e2ee_session_repair_relay`, `passkeys_login_second_step_and_panel` (gerçek bir yazılım
  doğrulayıcıyla: CBOR, P-256 imza; kayıt, parolasız giriş, kod yerine passkey, panel,
  yanlış köken, ikinci kullanım, assetlinks.json), `passkeys_discoverable_login` (adsız
  giriş: boş izin listesi, `residentKey`, yanlış ya da eksik `userHandle`, verilen adın
  uyması, IP başına bekleyen istek sınırı, panelde adsız giriş, yönetici olmayanın paneli
  açamaması); `passkeys.rs` birim testi.
- Dart (`app/test/e2ee_devices_test.dart`): oturum onarımı (yeniden kurulan oturum,
  sınırlar), vazgeçme, süreli mesajların depodan/yedekten silinmesi, QR kodu
  karşılaştırma.
- Tarayıcı: Chrome sanal doğrulayıcısıyla panelde ve web uygulamasında passkey ekleme ve
  giriş.

**Not (3.0, adsız passkey sınırları):** adsız passkey isteklerinin sınırları IP adresine göredir (adres başına 3 açık istek, 10 dakikada 30). `magnupd` bir vekil sunucunun (Caddy, nginx) arkasındaysa vekilin gerçek adresi `X-Forwarded-For` ile iletmesi gerekir; yoksa herkes aynı adresten geliyor görünür ve sınırı paylaşır. Sunucu kurulum betiğindeki Caddy ayarı bunu zaten yapar.

---

## 3.2 denetimi

Tarih: 2026-12-22 · Karar: [0052 §C](kararlar/0052-surum-3-2-kapsami.md) · Testler:
`crates/magnupd/tests/server.rs` sonundaki `security_*` testleri ve birim testleri.

Sunucunun (`magnupd`, `magnup-push`), yönetim panelinin, çekirdeğin ve uygulamanın savunma
gözüyle gözden geçirilmesi. Gelen kutusu kodu bu sırada yeniden yazıldığı için ayrıca
incelenmedi (aşağıda "Kalanlar").

### Bakılanlar

- **Yetki:** her istek türünde üyelik ve kanal izinleri (`VIEW`, `SEND`, `MANAGE_*`, `PURGE`…),
  rütbe koruması (rol verme, atma, yasaklama, mesaj silme, toplu silme), özel kanallar, özel
  mesajlar (geçmiş, arama, iletme, hatırlatma, anket, tepki, sabitleme), şifreli mesajların
  düzenlenmesi ve cihaz/geçmiş yedeği uçları, oyun masaları ve oyun bileti, bot kapsamları,
  bildirim kuyruğu (`/api/push/pending`), yönetim paneli uçları (sahip / yönetici ayrımı).
- **Kimlik doğrulama:** Argon2 parola özeti, bilinmeyen kullanıcıda da özet (zamanlama),
  doğrulama ve sıfırlama kodları (30 dakika, tek kullanım, 5 yanlışta yanar), oturum
  anahtarları (256 bit, veritabanında SHA-256), iki adımlı giriş, passkey (adlı ve adsız).
- **Girdiler:** SQL (hepsi parametreli; biçimlenen yerlerde yalnızca sabitler), dosya yolları
  (yükleme kimlikleri, yedek adları, web dosyaları), yükleme boyutu ve kotası, resim
  işleme sınırları, WebSocket çerçeve boyutu ve istek hızı, arama sorgusu (FTS5 sözdizimi
  kullanıcıdan gelmez), RSS ayrıştırma.
- **Web:** panelde `innerHTML` ile basılan kullanıcı verisi (`esc` ile), çerezsiz oturum
  (Bearer anahtarı, CSRF yok), CORS, çerçeve içinde gösterme.
- **Dışarıya istekler (SSRF):** bot ve betik `http_get`, RSS, dizin, radyo, UnifiedPush.
- **Lua betikleri:** kum havuzu, bellek / komut / süre sınırları (yalnızca sahip yazar).
- **Kayıtlar ve dosyalar:** kayıtlarda gizli bilgi, anahtar dosyalarının izinleri, systemd
  birimi.
- **Uygulama:** anahtarların saklanması (işletim sisteminin anahtarlığı), dış bağlantıların
  açılması (yalnızca http/https; bot kartları sunucuda süzülür), Android bildirgesi (dışa açık
  tek etkinlik, `magnup:` bağlantıları), oyun sayfası çerçevesi.
- **Bağımlılıklar:** `cargo audit` (aşağıda).

### Bulunanlar ve düzeltmeler

1. **Yönetici, sahibin (ya da üstündeki birinin) hesabını ele geçirebiliyordu (yüksek).**
   Panelde "Parola sıfırlama kodu gönder" rütbeye bakmıyordu; e-posta ayarlıysa kod sahibin
   adresine gider ama e-posta "yok" ise ya da gönderilemezse kod **sunucu kaydına** yazılır
   ve panelin Sistem → Kayıtlar sayfasını her yönetici okuyabiliyordu. Yöneticiler e-posta
   ayarını da değiştirebildiği için ("E-postasız" seçip) kodu her durumda kayda
   düşürebiliyordu; herkesin kendi isteyebildiği sıfırlama kodu için de aynısı.
   Düzeltme: sıfırlama kodu ve oturum kapatma yalnızca kendine ya da rütbece altındakilere
   (sahibin hesabında yalnızca sahip); **e-posta ayarlarını yalnızca sahip** değiştirir
   (panelde düğme yöneticide kapalı); kayıtlarda `… kodu: 123456` yöneticilere `••••••`
   olarak görünür, arama da gizlenmiş metinde yapılır (yoksa arama kodu ele verirdi).
2. **Parola ve iki adımlı kod denemeleri yalnızca bağlantı başına yavaşlıyordu (yüksek).**
   Her yeni WebSocket bağlantısı sayacı sıfırlıyordu; panel girişinde hiç sınır yoktu. Parolayı
   bilen biri altı haneli kodu birçok bağlantıyla deneyebilirdi. Düzeltme: bir adresten
   **15 dakikada 20 yanlış parola** (uygulama ve panel birlikte) sonrası o adresten giriş
   bekletilir (`rate_limited` / 429); bir hesaba **15 dakikada 10 yanlış kod** sonrası kod
   alınmaz (girişte, panelde, iki adımlıyı kapatma / yeni kurtarma kodu / hesap silmede);
   uygulama içinde yeniden sorulan parola (passkey ekleme, iki adımlıyı kapatma, hesap
   silme) de hesap başına aynı sınırda (çalınmış bir oturumla parola tahmini). Adres sınırı
   için de vekil sunucunun gerçek adresi `X-Forwarded-For` ile iletmesi gerekir (yukarıdaki
   passkey notu gibi); iletmeyen bir vekilin arkasında herkes tek adres sayılır.
3. **Parola özeti sınırsız aynı anda çalışabiliyordu (orta, hizmet dışı bırakma).** Her
   Argon2 özeti ~20 MiB bellek ister; çok sayıda bağlantıdan aynı anda giriş denemesi belleği
   bitirebilirdi. Düzeltme: aynı anda en çok çekirdek sayısının iki katı kadar özet; gerisi
   sırada bekler.
4. **UnifiedPush adresiyle iç ağa istek (orta, SSRF).** Kayıtta yalnızca adresin yazısı
   denetleniyordu (`127.0.0.1`, `.local`…); iç ağa çözülen bir alan adı geçiyordu ve sunucu her
   bildirimde oraya POST atıyordu. Düzeltme: gönderirken ad çözülür, yerel / özel bir adrese
   çıkıyorsa gönderilmez; bağlantı denetlenen adrese gider (DNS yeniden bağlama yok).
   Geliştirme sunucusunda (http) değişiklik yok.
5. **Okumayan bağlantının kuyruğu sınırsız büyüyordu (orta).** Olayları okumayan bir istemci
   için sunucu belleği durmadan doluyordu. Düzeltme: bağlantı başına en çok 10 000 bekleyen
   çerçeve; aşılınca bağlantı kapanır, uygulama yeniden bağlanıp kaldığı yerden alır.
6. **Kayıtla e-posta yağdırma (düşük).** Her seferinde başka bir kullanıcı adıyla kayıt
   başlatınca aynı adrese sınırsız doğrulama kodu gidiyordu. Düzeltme: bir adrese dakikada bir
   kod.
7. **Çerçeve içinde gösterme (düşük).** Panel ve web uygulaması başka bir sitenin çerçevesinde
   açılabiliyordu (görünmez katmanla tıklatma). Düzeltme: HTML sayfalarında
   `X-Frame-Options: DENY` ve `frame-ancestors 'none'`; her cevapta `X-Content-Type-Options:
   nosniff`.
8. **IRC profil resmi sınırı `X-Forwarded-For` başlığına güveniyordu (düşük).** Başlığı
   herkes yazabildiği için adres başına sınır aşılabiliyordu. Düzeltme: başlık yalnızca
   aynı makinedeki / ağdaki vekilden gelirse sayılır (sunucunun genel kuralı).
9. **Kurulum anahtarı sabit zamanlı karşılaştırılmıyordu (düşük).** Düzeltildi.
10. **RSS ayrıştırıcısında bilinen açık (düşük).** `quick-xml` 0.38 → 0.41 (çok öznitelikli
    etiketlerde ikinci dereceden süre, RUSTSEC-2026-0194/0195). Beslemeyi uzaktaki site
    belirlediği için güncellendi.
11. **systemd birimi:** `UMask=0027` (yeni dosyalar başkalarınca okunamaz; veri klasörü
    zaten 750). Mevcut kurulumlar betik yeniden çalışınca alır.

### Bilerek değişmeyenler

- **Dosya bağlantıları anahtar gibidir:** `/media/f/<kimlik>/<ad>` adresi tahmin edilemez
  (128 bit) ve oturum istemez; bağlantıyı bilen dosyayı açar (Discord, Slack'in eski hâli
  gibi). Özel mesajdaki dosya bağlantısı paylaşılırsa açılır. Uygulamaların resimleri
  başlıksız yüklemesi buna dayanır; değiştirmek 3.0/3.1 uygulamalarını bozar.
- **Oturumların süresi yok:** uygulama oturumları ve bot anahtarları kapatılana kadar geçerli
  (Hesabım → Oturumlar, panelden kapatma, parola sıfırlama hepsini kapatır).
- **Hesap başına parola kilidi yok:** yalnızca adres başına. Hesap başına kilit, başkasının
  hesabını (ör. sahibin) yanlış parolalarla kilitlemeye yarardı; passkey ve iki adımlı giriş
  önerilir.
- **Kayıtta kod:** e-posta yoksa kodlar kayda yazılmaya devam eder (sahip okur); yöneticiler
  gizlenmiş görür.
- **Oyun tekrarları** (`game.replay`) masa özel olsa da kimliğini bilen herkese açık (yalnızca
  hamleler; mesaj yok).
- **`e2ee.claim`** herhangi bir cihazın tek kullanımlık ön anahtarlarını tüketebilir (Signal'deki
  gibi; anahtar bitince imzalı ön anahtarla devam edilir, gizlilik bozulmaz).
- **Doğrudan e-posta gönderiminde MX adresi** alıcının alan adından gelir; iç ağa işaret eden bir
  MX kaydı sunucuyu iç ağdaki 25. porta bağlatabilir (yalnızca doğrulama e-postası gider). Düşük
  etkili; ayrı bir iş olarak not edildi.

### `cargo audit` (2026-12-22)

| Paket | Durum |
|---|---|
| `quick-xml` 0.38 | **Güncellendi** (0.41). |
| `zip` 2.6 (RUSTSEC-2026-0367/0368/0369/0429/0545/0548) | Etkilemiyor: yalnızca dışa aktarma ZIP'i **yazılıyor**, hiç ZIP açılmıyor. 9.x büyük API değişikliği; ayrı güncelleme. |
| `libsqlite3-sys` 0.35 (RUSTSEC-2026-0459) | Etkilemiyor: açık, güvenilmeyen birinin yazdığı veritabanı + `-wal` dosyasını açmayı gerektirir; sunucu yalnızca kendi dosyasını açar. Düzeltme `rusqlite` 0.41 ister (iki büyük sürüm). |
| `hickory-proto` / `hickory-resolver` 0.25 (DNSSEC, ayrıştırma) | DNSSEC kullanılmıyor; yanıt ayrıştırmadaki bellek büyütme (RUSTSEC-2026-0491) yalnızca saldırganın DNS sunucusundan gelen yanıtla, sınırlı. 0.26 API değişikliği; ayrı güncelleme. |
| `rsa` 0.9 (Marvin, RUSTSEC-2023-0071) | Etkilemiyor: RSA yalnızca DKIM **imzası** için; şifre çözme yok. |
| `crypto-bigint` 0.5 (RUSTSEC-2026-0387) | `p256` üzerinden; Web Push'ta tek kullanımlık anahtarlarla. Düşük. |
| `curve25519-dalek` 4.1 (RUSTSEC-2026-0620) | Etkilemiyor: AVX-512 arka ucu yalnızca gece derleyicisinde. |
| `chrono`, `rustls-pemfile` | Bakımsız uyarısı; açık değil. |

Flutter paketleri için yayımlanmış bir güvenlik duyurusu bulunamadı (`flutter pub get` uyarı
vermedi; bkz. teslim raporu).

### Kalanlar

- ~~**Gelen kutusu** (`api_inbox.rs` ve uygulamadaki karşılığı) bu sürümde yeniden yazılıyor; yeni
  kod ayrıca denetlenmeli~~ → bağımsız incelemede denetlendi ([TUR-19.md](TUR-19.md) →
  "Bağımsız inceleme (3.2)"): her istek yalnız kişinin kendi satırlarına dokunuyor; ayrıldığın
  kanal ve engellediğin kişi listede, sayıda ve aramada görünmüyor; arama sorgusu en çok 200
  karakter; bot kapsamları kutuyu da kapsıyor.
- **`X-Forwarded-For` sağdan okunur** (bağımsız inceleme): vekil sunucu eklediği adresi sona
  koyar (nginx `$proxy_add_x_forwarded_for`); soldaki değer istemcinin yazdığıdır. Önceden ilk
  değer alındığı için nginx arkasında her denemede başka bir adres yazarak adres başına giriş
  sınırı aşılabiliyordu. Artık yerel / özel olmayan en sağdaki adres alınır (hepsi özelse en
  sağdaki). Varsayılan kurulumda (`magnupd` TLS'i kendi yapar, vekil yok) ve SUNUCU-KURULUM'daki
  Caddy örneğinde (Caddy güvenmediği istemcinin başlığını silip tek adres yazar) değişiklik yok. İki dış vekil zinciri (CDN + nginx) arkasında adres CDN'inki görünür.
- `zip`, `hickory`, `rusqlite` büyük sürüm güncellemeleri (yukarıda; şu an etkilemiyor).

## 4.1: giriş, kod ve oturum sınırları

- **Adres başına sınırlar IPv6'da /64 ağına göre sayılır** (IPv4'e eşlenmiş adresler IPv4
  adresi olarak): parola denemeleri, adsız ve adlı passkey istekleri ve diğer adres başına
  sınırlar. Bir deneme denetlenmeden önce sayılır, parola doğruysa geri alınır; aynı anda
  gönderilen denemeler de 15 dakikada 20 sınırına takılır.
- **E-postayla gelen kodlar** (parola sıfırlama, e-posta doğrulama): yeni kod istense de
  hesap başına 15 dakikada 10, günde 30 yanlış kod; sonra o hesap için kod alınmaz ve yeni kod
  gönderilmez. Yanlış kodlar adres başına parola denemeleriyle birlikte de sayılır. Bot ve web
  kancası hesapları parola sıfırlayamaz, parolayla giriş yapamaz.
- **Yarım kalmış kayıt** aynı ad ve adresle yeniden başlatılırsa ilk parola kalır; yalnızca yeni
  kod gönderilir. `silinmis-` ile başlayan adlar kayıtta alınamaz. Kayıt kapatılınca bekleyen
  kayıtlar silinir; kayıt yalnız davetle olunca davetsiz bekleyenler silinir. Davet, onu yapan
  kişi artık etkin değilse ya da davet etme yetkisi kalmadıysa geçmez.
- **Oturum sonu:** çıkış aynı anahtarı kullanan bütün bağlantıları kapatır. Oturumu kapatılan,
  parolası sıfırlanan, askıya alınan ya da silinen kişinin bağlantıları, oyun sayfaları ve
  görüşmeleri hemen biter (görüşmede 30 saniyelik geri dönüş beklemesi yok). Yakındakiler
  sertifikası onu isteyen oturuma bağlanır: oturum kapatılınca, parola sıfırlanınca, askıya
  alma ya da silmede geçersiz olur (cihazın kendi çıkışında kalır). Oyun bileti onu isteyen
  oturumla biter ve kimlik doğrulama yöntemlerini kullanamaz.
- **İki adımlı giriş:** bir kod yalnızca bir kez kullanılır. İki adımlı giriş açıksa passkey
  eklemek parola ile kodu da ister (uygulama ve panel). "Yöneticiler iki adımlı giriş
  kullansın" kuralı panelin her isteğinde ve `/announce`'ta da uygulanır; bu kuralı ve denetim
  kaydının saklama süresini (en az 7 gün) yalnızca sunucu sahibi değiştirir.
- **Zamanlanmış mesajlar** gönderilirken yeniden denetlenir: askıdaki ya da silinmiş hesabın
  mesajı gitmez; botun mesajı yalnızca o anki kapsamlarıyla gider, bot anahtarı yenilenince
  bekleyenler silinir.
- **Hesap silme** tek adımda yapılır; passkey'ler, şifreleme cihazları, telefon kayıtları ve
  bekleyen zamanlanmış mesajlar da silinir.
- **Denetim kaydı:** panelde kanal, bot, web kancası, davet ve emoji değişiklikleri yazılır;
  yönetici olmayanlar, okuyamadıkları kanallardaki ve özel konuşmalardaki silinmiş mesajların
  metnini görmez. Web kancası kanalda susturulmuşsa yazamaz.
- **Doğrudan e-posta gönderimi** yalnızca genel adresli posta sunucularına bağlanır.

## 4.1 düzeltmeleri (sunucu)

- **Dış istekler:** UnifiedPush adresleri, dizin eşitlemesi (`directory_url`), bot kataloğu ve
  radyonun "şimdi çalıyor" adresi çözülen adrese göre denetlenir ve bağlantı denetlenen adrese
  gider (`api::store::public_client`). Alan adı olmayan (http) sunucu artık geliştirme sunucusu
  sayılmaz; yerel adresler yalnız `[bots] allow_private_hosts` (ya da dizin testleri için
  `[directory] listing_allow_http`) ile. Özel adres listesi: yerel NAT64 (`64:ff9b:1::/48`),
  iç adresli 6to4, `fec0::/10`, `100::/64`, `2001:db8::/32`, `240.0.0.0/4`, `198.18.0.0/15`,
  `192.0.0.0/24` da.
- **UnifiedPush kaydı:** aynı adresi başka bir hesabın kaydetmesi bu hesabın kaydını silmez.
- **Ses:** konuşma / kamera / ekran izinleri ve sunucu susturması medya iş parçacığında açılan
  hatta uygulanır (istemcinin etiketine güvenilmez); ekran sesi de konuşma hakkı ister. Oyun
  masası sesli odasına izleyici olarak girmek masanın kanalını görmeyi gerektirir; kanaldan
  çıkan / atılan izleyici odadan çıkar. Sonlanan oturumun (iptal, askı, silme) katılımı beklemeden
  biter. Arama sonu yalnız arama odasından çıkarır. Sahnede "dinleyiciye al" ve "susturmayı
  kaldır" daha yüksek rütbe ister.
- **Oyun:** web sayfası bileti, kişi masanın yerini artık göremiyorsa açılmaz ve sayfaya masa
  gönderilmez.
- **Katalog onayı** incelenen sürüme bağlıdır (`updated`); arada değişen kayıt onaylanmaz.
- **Mağaza botları:** `/unwarn` kendine ve eşit / üst rütbeye uygulanmaz; `/member` ve `/stats`
  (günlük özet de) yalnız @herkes'in görebildiği kanalları sayar.
- **HTTP gövdeleri:** sunucu metni işaretleri `Application/JSON` ve `+json` türlerinde de temizlenir.
- Sınırların listesi: [PERFORMANS.md §9](PERFORMANS.md).

## 4.1: parola onayı, arama bildirimi, TURN ve dosyalar

- **Parola onayı:** iki adımlı girişi açmak (`account.2fa.enable`) ve şifreleme anahtarını ya
  da hesap imza anahtarını değiştirmek (`e2ee.setup` ile `replace`) hesap parolasını da ister;
  parolasız istek `password_required` alır, yanlış parola hesap başına parola sınırına sayılır
  (deneme denetlenmeden önce sayılır, doğruysa geri alınır). İlk kurulum ve kurtarma
  parolasının değiştirilmesi (anahtar aynı) parola istemez. 4.1 uygulaması parolayı sorar; daha
  eski uygulamalar bu iki işlemde güncelleme gerektiğini söyleyen bir hata görür.
- **Arama bildirimi doğrulanır** (PROTOCOL §36, [ANDROID.md](ANDROID.md)): uygulama her hesap
  için bir arama anahtarı üretip `push.register` ile verir; sunucu o telefona giden arama ve
  arama sonu bildirimlerine bu anahtarla HMAC-SHA256 (`mac`) ekler. Uygulama (Android yerel
  tarafı dahil) yalnızca `mac`'ı kendi anahtarlarından biriyle tutan bildirimle çalar ya da
  çalmayı durdurur; hesap tutan anahtardan bulunur, bildirimdeki sunucu adresinden değil. 4.1
  öncesi sunucuların bildirimleri çalmaz: uygulama açıksa o sunucuya bağlanır, gerçek arama
  bağlantı üzerinden gelir.
- **TURN kimlik bilgileri** oturuma bağlıdır (`SÜRE:KULLANICI:OTURUM`): oturum kapatılınca,
  hesap askıya alınınca ya da silinince yeni istekler reddedilir ve tahsisler en geç birkaç on
  saniye içinde kaldırılır.
- **TCP bağlantıları:** ICE-TCP ve TURN-TCP bağlantıları iş parçacığı yerine tokio görevi
  olarak çalışır; adres başı tavanlar ve süre sınırları aynı (ilk çerçeve ve boşta kalma süresi
  çerçeve başına uygulanır).
- **Dosyalar:** değiştirilen ya da kaldırılan profil resminin dosyası, başka hesap aynı resmi
  kullanmıyorsa silinir (hesap silmede de); kimsenin kullanmadığı resim dosyaları saatlik
  temizlikte silinir. IRC profil resimleri son yüklemeden `irc_avatar_days` gün (varsayılan
  90, panelde) sonra silinir; uygulama resmi yeniden yükleyince süre baştan başlar.
