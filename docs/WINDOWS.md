# Windows uygulaması (4.2, karar 0058)

Magnup'ın Windows uygulaması **Microsoft Store** üzerinden dağıtılır. Paket MSIX'tir; Store
imzalar (SmartScreen uyarısı çıkmaz), güncellemeler de Store'dan gelir. Paket **GitHub
Actions**'ta Windows makinesinde derlenir; Partner Center'a elle yüklenir. macOS sonraya
bırakıldı.

İçindekiler: [Proje sahibinin yapacakları](#proje-sahibinin-yapacaklari) ·
[Derleme (CI)](#derleme-ci) · [Partner Center'a yükleme](#partner-centera-yukleme) ·
[Uygulamanın davranışı](#uygulamanin-davranisi) · [Bildirimler (WNS)](#bildirimler-wns) ·
[Passkey (Windows Hello)](#passkey-windows-hello) ·
[Sınırlamalar](#sinirlamalar) · [Yalnız Windows'ta denenebilecekler](#yalniz-windowsta-denenebilecekler) ·
[Dosyalar](#dosyalar)

## Proje sahibinin yapacakları

Hiçbiri gizli bilgi sohbete, depoya ya da e-postaya yazılarak yapılmaz. Gizli olan tek şey
WNS istemci sırrıdır (4. adım); o yalnız push sunucusundaki dosyaya girer.

1. **Partner Center şirket hesabı (Magnec adına).** <https://partner.microsoft.com/dashboard>
   → Windows & Xbox (Apps and games) programına **şirket** hesabı olarak kayıt. Microsoft
   şirket doğrulaması ister (şirket adı, adres, yetkili kişi; birkaç gün sürebilir).
2. **"Magnup" adını ayır.** Apps and games → New product → **MSIX or PWA app** → ad:
   `Magnup`. Paketteki görünen ad (`msix_config.display_name`) bu adla aynı olmalı.
3. **Paket kimliği.** Ürün → Product management → **Product identity** sayfasında üç değer
   var; gizli değildir:

   | Partner Center | GitHub depo değişkeni |
   |---|---|
   | `Package/Identity/Name` (ör. `12345Magnec.Magnup`) | `MSIX_IDENTITY_NAME` |
   | `Package/Identity/Publisher` (ör. `CN=1A2B3C4D-…`) | `MSIX_PUBLISHER` |
   | `Package/Properties/PublisherDisplayName` (ör. `Magnec`) | `MSIX_PUBLISHER_DISPLAY_NAME` |

   GitHub'da depo → Settings → Secrets and variables → Actions → **Variables** sekmesi →
   New repository variable (Secrets değil, Variables). `app/pubspec.yaml`'daki
   `msix_config` değerleri yer tutucudur; CI gerçeklerini bu değişkenlerden alır.
4. **WNS kimlik bilgileri** (uygulama kapalıyken bildirim ve arama için). Ürün → Product
   management → **WNS/MPNS** → sayfadaki bağlantı uygulamanın Azure'daki kaydına (App
   Registration) götürür:
   - **Package SID**: `ms-app://S-1-15-2-…` (WNS/MPNS sayfasında yazar).
   - **İstemci sırrı**: Azure portalda o uygulama kaydı → Certificates & secrets → New client
     secret → **Value** (bir kez gösterilir). Süresi en çok 24 ay; dolmadan yenisi alınıp
     dosyaya yazılır (takvime not).

   İkisini push sunucusunda (`push.magnup.com`, resmi sunucu) bir dosyaya koy:

   ```sh
   sudo install -m 640 -o root -g magnup-push /dev/null /etc/magnup-push/wns.json
   sudo nano /etc/magnup-push/wns.json
   ```

   ```json
   {"package_sid": "ms-app://S-1-15-2-…", "client_secret": "…"}
   ```

   ```sh
   sudo systemctl restart magnup-push
   journalctl -u magnup-push -n 20 --no-pager   # "WNS açık: ms-app://S-1-15-2-…" görünmeli
   ```

   Dosya yoksa ağ geçidi çalışmaya devam eder, yalnız Windows'a bildirim gitmez ("WNS
   kapalı"). Sır hiçbir zaman günlüğe yazılmaz. Microsoft WNS kimlik doğrulamasını Entra
   ID'ye taşırsa dosyaya `"token_uri"` ve `"scope"` eklenerek uç nokta değiştirilebilir
   (varsayılan: `https://login.live.com/accesstoken.srf`, `notify.windows.com`).
5. **Sıra: önce ağ geçidi.** 4.2 sunucuları Windows kanallarını ağ geçidine
   `"kind": "wns"` ile yollar; eski ağ geçidi bunu tanımaz, kanalı FCM'e verir, FCM
   reddeder ve sunucu kanalı unutur. Bu yüzden önce site paketi (`./package-site.sh` →
   sunucuda `install-site.sh`, magnup-push hizmetine `--wns` ekler), sonra sunucular
   güncellenir (PROTOCOL §37).
6. **Store sayfası** (her gönderimde): açıklama (tr, en), ekran görüntüleri, gizlilik
   politikası adresi, yaş derecelendirmesi. Store, `runFullTrust` yetkisinin nedenini sorar:
   "Flutter ile yazılmış Win32 masaüstü uygulaması, MSIX ile paketlendi; sohbet, sesli ve
   görüntülü arama." Mikrofon ve kamera yetkileri aramalar içindir.

## Derleme (CI)

`.github/workflows/windows.yml` ("Windows (Microsoft Store)"):

- **Ne zaman:** `v*` etiketi gönderilince (ör. `v4.2.0`) ya da Actions → Windows
  (Microsoft Store) → **Run workflow** ile elle. Etiket `app/pubspec.yaml` sürümüyle aynı
  olmalı, değilse iş durur.
- **Adımlar:** Rust (stable, MSVC) → `cargo build --release -p magnup-ffi --target
  x86_64-pc-windows-msvc` (`magnup_ffi.dll`) → Flutter **3.50.3** (Linux, Android ve web
  derlemeleriyle aynı) → `flutter build windows --release` (CMake dll'i `magnup.exe`'nin
  yanına koyar) → paket klasörü denetlenir → `dart run msix:create --store` →
  `dist/Magnup-<sürüm>-x64.msix` çalıştırmanın **artifact**'ı olur (30 gün).
- **Paket kimliği:** depo değişkenleri (yukarıda 3.) yoksa elle çalıştırmada yer
  tutucularla bir **deneme paketi** (`…-x64-test.msix`) çıkar, Store kabul etmez; etiket
  çalıştırması durur.
- **Gizli bilgi gerekmez:** paket imzasızdır, Store imzalar.
- **MSIX sürümü:** pubspec'teki `4.2.0+31` → `4.2.0.0` (Store dördüncü sayının 0 olmasını
  ister; derleme numarası kullanılmaz). Her gönderimde sürüm büyümeli.
- **Ayrıca:** aynı iş akışında "Tests on Windows" işi Windows'ta `cargo test` (istemci
  kasaları ve ağ geçidi; sunucu kasası Windows programı olmadığı için Linux'ta) ve
  `flutter test` çalıştırır. `.github/workflows/test.yml` her gönderimde Linux'ta bütün
  Rust testlerini, clippy'yi, `flutter analyze`/`flutter test`'i ve çeviri denetimini
  çalıştırır.
- **Firebase yok:** `firebase_core` Android bildirimleri için bağımlılık; Windows eklentisi
  Firebase C++ SDK'sını (~1 GB) indirip bağlardı. `app/windows/CMakeLists.txt` o eklentinin
  klasörünü atlar, yerine aynı adlı boş bir kayıt (`app/windows/stubs/`) derler. `jni`
  (Android yardımcısı) da makinede JDK olsa bile derlenmez.

Kendi Windows bilgisayarında derlemek (isteğe bağlı): Visual Studio 2022 ("Desktop
development with C++"), Rust (rustup, MSVC), Flutter 3.50.3; sonra

```powershell
cargo build --release -p magnup-ffi
cd app
flutter build windows --release
dart run msix:create --store --identity-name … --publisher … --publisher-display-name …
```

`flutter run -d windows` paketsiz çalışır: WNS ve "Windows açılınca başlat" paket kimliği
istediği için orada "Yalnızca Microsoft Store sürümünde" yazar; geri kalanı çalışır.

## Partner Center'a yükleme

1. GitHub → Actions → çalıştırma → Artifacts → `magnup-windows-msix` indir, zip'ten
   `.msix`'i çıkar.
2. Partner Center → Magnup → **Start submission** (ya da güncelleme için yeni gönderim) →
   **Packages** → `.msix`'i sürükle. Partner Center kimliği ve sürümü denetler.
3. Fiyat/erişilebilirlik, Store sayfası, yaş derecelendirmesi doldurulur → **Submit to the
   Store**. Sertifikasyon genellikle 1–3 iş günü.
4. Yayına girince mevcut kullanıcılar güncellemeyi Store'dan alır.

Sonra otomatikleştirilebilir (yapılmadı): Microsoft Store Developer CLI (`msstore`) ya da
Store submission API, Entra ID uygulama kaydıyla (kiracı kimliği, istemci kimliği, sır →
GitHub **secrets**). Etiket çalıştırması paketi doğrudan gönderime yükleyebilir.

## Uygulamanın davranışı

- **Tepsi (bildirim alanı):** pencere kapatılınca uygulama tepside çalışmaya devam eder
  (Ayarlar → Bildirimler → Windows → "Pencere kapatılınca çalışmaya devam et"; kapatılırsa
  pencereyi kapatmak uygulamadan çıkar). Simgeye tıklamak pencereyi açar; sağ tık menüsü:
  **Aç**, **Durum** (Çevrimiçi / Uzakta / Rahatsız etme), **Çıkış**. Okunmamış mesaj varken
  tepsi simgesinde ve görev çubuğu düğmesinde kırmızı nokta, ipucunda sayı görünür.
- **Windows açılınca başlat:** MSIX'teki başlangıç görevi (`MagnupStartup`), kapalı başlar;
  Ayarlar'dan açılır. Oturum açınca uygulama pencere açmadan tepside başlar. Kullanıcı
  Windows Ayarlar → Uygulamalar → Başlangıç'tan kapattıysa uygulama yeniden açamaz (Windows
  kuralı); Ayarlar bunu söyler.
- **Tek örnek:** ikinci kez başlatmak (Başlat menüsü, bir toast) çalışan uygulamayı öne
  getirir; `magnup://` bağlantıları ona geçer.
- **Güncellemeler:** Store'dan; uygulama içi güncelleyici yalnız Linux'ta.
- **Dosyalar:** ayarlar ve geçmiş `%APPDATA%\Magnec\Magnup` (MSIX bunu paketin kendi
  klasörüne yönlendirir, kaldırınca silinir); parolalar Windows Kimlik Bilgileri
  Yöneticisi'nde (`flutter_secure_storage`).
- **Oyun sayfaları:** WebView2 ile uygulamanın içinde (Windows 10/11'de hazır gelir).
- **Video ve sesli mesaj:** media_kit (mpv), paketin içinde.

## Bildirimler (WNS)

```
uygulama açık (tepside de) ── bağlantılar açık ──► uygulamanın kendi Windows bildirimleri
uygulama kapalı:
Magnup sunucusu ──{token: kanal, kind: wns, lang, server…}──► push.magnup.com ──► WNS ──► Windows toast'ı
```

- Uygulama her açılışta Windows'tan **kanal adresi** (`https://*.notify.windows.com/…`)
  ister ve her Magnup sunucusuna `push.register {kind: "wns", call_key}` ile bildirir
  (kanallar 30 günde bir yenilenir). Ayarlar → Windows → "Uygulama kapalıyken bildirimler"
  ile kapatılabilir.
- Uygulama açıkken bağlantılar açık olduğundan sunucu bir şey göndermez; uygulama kendi
  bildirimini gösterir.
- **Uygulama tamamen kapalıyken** (Çıkış, ya da bilgisayar açıldı ve başlangıç kapalı)
  paketli bir Win32 uygulaması push gelince kod çalıştıramaz (Android'deki gibi mesajı
  sunucudan çekmek mümkün değil). Bu yüzden ağ geçidi WNS'e Windows'un kendisinin gösterdiği
  **toast** yollar:
  - **Mesaj:** içeriksiz "Yeni mesaj" (hesabın dilinde; sözcükler ağ geçidinin, sunucunun
    değil) ve sunucunun adı; sunucu başına bir tane (yenisi eskisinin yerine geçer).
    Tıklayınca uygulama açılır (`magnup://open`).
  - **Arama:** gelen arama toast'ı (arayan, sesli/görüntülü, sunucu), **Yanıtla** ve
    **Reddet**. Düğmeler uygulamayı `magnup://call?…&mac=…&action=…` ile başlatır;
    uygulama yalnız `mac` kendi arama anahtarlarından biriyle tutarsa yanıtlar ya da
    reddeder (PROTOCOL §36, §37). Reddet pencereyi açmaz. Arama bitince (`call_end`) toast
    kalkar.
- Microsoft'un gördüğü: mesajda yalnız sunucu adı ve "Yeni mesaj"; aramada arayanın adı,
  sunucunun adresi ve `mac`. Mesaj içeriği asla geçmez.
- Neden arka plan görevi değil: paketli Win32 uygulamada push ile uyanan arka plan görevi
  COM sunucusu, ayrı giriş noktası ve Windows App SDK gerektirir; toast yolu aynı sonucu
  (kullanıcı haberdar olur, tıklayınca uygulama açılıp mesajları alır) çok daha az
  hareketli parçayla verir.
- Ağ geçidi: kanal adresi yalnız `https://*.notify.windows.com` olabilir (SSRF'e karşı),
  yönlendirme izlenmez, kanal başına FCM'deki sınırlar geçerli (5 saniyede bir uyandırma,
  dakikada 20 arama iletisi), WNS erişim anahtarı önbellekte tutulur, 401'de yenilenir.

## Passkey (Windows Hello)

4.2'den (karar 0061 D.8) Windows uygulamasında passkey ile giriş ve passkey ekleme var, Android ve
web'deki gibi. Sunucu ve protokol aynı (PROTOCOL §27.4).

- **Nerede:** giriş ekranında "Passkey ile giriş yap" (kullanıcı adı boşsa Windows bu sunucu için
  kayıtlı passkey'leri listeler; iki adımlı girişte kodun yerine de), Hesabım → Passkey'ler →
  "Passkey ekle" (önce parola, iki adımlı giriş açıksa kod). Önerilen ad "Windows bilgisayar".
- **Ne açılır:** Windows'un kendi penceresi: Windows Hello (yüz, parmak izi, PIN), bir güvenlik
  anahtarı (USB/NFC, FIDO2) ya da telefonla (Windows 11'de QR). Kullanıcı doğrulaması her zaman
  istenir.
- **Nasıl:** C++ çalıştırıcısındaki `runner/passkeys_win.*`, `magnup/passkeys` kanalında.
  `webauthn.dll` çalışma anında yüklenir (`LoadLibraryExW`, yalnız System32); yoksa (Windows 10
  1903 öncesi) `available` 0 döner ve uygulama passkey düğmelerini göstermez, Hesabım "bu cihazda
  passkey eklenemiyor" der. Arayüz sürümü `WebAuthNGetApiVersionNumber` ile okunur: sürüm 3 ve
  üstünde "mümkünse bulunabilir (resident) anahtar" (`bPreferResidentKey`), altında sunucu
  istemedikçe istenmez. Windows çağrıları kullanıcı bitirene kadar bekler; bu yüzden ayrı bir
  iş parçacığında (COM STA, tarayıcıların yaptığı gibi) çalışır, sonuç pencereye mesajla döner.
  Aynı anda tek istek ("busy").
- **Alan adı kuralı (güvenlik):** Windows, bir masaüstü uygulamasının hangi alan adı için passkey
  istediğini denetlemez. Kuralı uygulama uygular (`app/lib/core/passkey.dart`
  `bindPasskeyOptions`): sunucunun gönderdiği `rpId`/`rp.id` bağlı sunucunun adı ya da üst alan
  adı olmalı, değilse istek Windows'a hiç gitmez. Böylece bir sunucu başka bir sunucunun passkey'ini
  isteyip girişi oraya aktaramaz.
- **İstemci verisi:** Dart tarafı `clientDataJSON`'u tarayıcının yazdığı gibi kurar
  (`{"type","challenge","origin","crossOrigin":false}`); köken bağlanılan adrestir
  (`https://chat.ornek.org`, varsa portuyla), sunucudan gelen bir değer değil. Sunucu
  (webauthn-rs) onu kendi genel adresiyle karşılaştırır; uygulamada yazılan adres sunucunun genel
  adresinden farklıysa (ör. başka bir ad ya da port) passkey doğrulanmaz; web uygulamasındaki
  kuralla aynı.
- Linux masaüstünde passkey yok (değişmedi).

## Sınırlamalar

- **Yakındakiler** (Bluetooth, Wi-Fi Direct) yok: Android'e özel.
- **Passkey** Windows 10 sürüm 1903 ve sonrasında (yukarıda). Daha eskide düğmeler görünmez.
- **QR tarama** (güvenlik numarası) yok; numara elle karşılaştırılır.
- **Telsizde genel kısayol** yok: pencere arkadayken bas-konuş tuşu (Linux'taki X11/portal
  yolu) Windows'ta yapılmadı; pencere öndeyken çalışır.
- **Bilgisayar sesini paylaşma** yalnız ses kartı "Stereo Karışımı" girişini sunuyorsa
  (Windows ses ayarlarında gizli olabilir).
- **"Şimdi çalan"** (Linux'ta MPRIS) yok.
- Uygulama 30 günden uzun hiç açılmazsa kanalı yenilenmez; o sürede kapalıyken bildirim
  gelmeyebilir.
- Arama toast'ını Windows gösterdiği için uygulama doğrulamadan önce görünür: kanal
  adresini bilen bir sunucu sahte bir "arıyor" toast'ı gösterebilir; ama düğmeler `mac`
  tutmadan bir şey yapmaz (Android'deki kural).
- Paket yalnız x64 (ARM64 Windows'ta öykünmeyle çalışır).
- macOS sonra (Apple Developer Program, Developer ID, notarization).

## Yalnız Windows'ta denenebilecekler

Bu tur Linux'ta yazıldı; şunlar CI'da ve gerçek bir Windows'ta denenmeli:

- [ ] `flutter build windows --release` CI'da geçiyor (C++ çalıştırıcı, C++/WinRT köprüsü,
      firebase_core yerine stub, media_kit/WebRTC/WebView2 eklentileri).
- [ ] `dart run msix:create --store` paketi üretiyor; Partner Center kabul ediyor
      (kimlik, sürüm, yetkiler, başlangıç görevi, protokol, toast etkinleştirici).
- [ ] Paket kurulunca uygulama açılıyor (`magnup_ffi.dll` yükleniyor), giriş, mesaj,
      sesli/görüntülü arama, ekran paylaşma, dosya seçme, sesli mesaj kaydı ve oynatma.
- [ ] Pencereyi kapatınca tepside kalıyor; menü (Aç, Durum, Çıkış); okunmamış noktası
      tepside ve görev çubuğunda; Explorer yeniden başlayınca simge geri geliyor.
- [ ] "Windows açılınca başlat" açılıp kapanıyor; oturum açınca tepside başlıyor.
- [ ] İkinci başlatma çalışanı öne getiriyor.
- [ ] Uygulamanın kendi toast'ları (tepsideyken mesaj) görünüyor, tıklayınca doğru pencere.
- [ ] WNS kanalı alınıyor (Ayarlar'da "Windows bildirim servisi"), sunucuya kaydoluyor.
- [ ] Uygulama kapalıyken: "Yeni mesaj" toast'ı; tıklayınca açılıyor.
- [ ] Uygulama kapalıyken arama toast'ı çalıyor; Yanıtla aramayı açıyor, Reddet pencere
      açmadan reddediyor; arayan kapatınca toast kalkıyor (`X-WNS-Match` ile silme).
- [ ] WACK (Windows App Certification Kit) paketi geçiriyor.
- [ ] Passkey: `runner/passkeys_win.cpp` CI'da derleniyor (`<webauthn.h>`, Windows SDK).
- [ ] Hesabım → Passkey'ler → "Passkey ekle": Windows Hello penceresi açılıyor, passkey
      ekleniyor (listede "Windows bilgisayar"); aynı passkey ikinci kez "zaten var" diyor.
- [ ] Kullanıcı adı yazıp passkey ile giriş; kullanıcı adı boşken giriş (Windows listeden
      seçtiriyor); iki adımlı girişte kodun yerine passkey.
- [ ] Pencereyi iptal etmek sessizce dönüyor (hata yazmıyor).
- [ ] Bir güvenlik anahtarıyla (FIDO2, PIN'li) ekleme ve giriş.
- [ ] Portlu genel adresli bir sunucuda (`https://…:8443`) ekleme ve giriş.

## Dosyalar

- Uygulama: `app/windows/` (çalıştırıcı: `runner/windows_shell.*` tepsi/bağlantılar/kanal,
  `runner/winrt_bridge.*` WNS ve başlangıç görevi, `runner/passkeys_win.*` passkey
  (Windows Hello), `runner/main.cpp` tek örnek;
  `CMakeLists.txt` dll ve eklenti ayarları), `app/lib/core/windows_shell.dart`,
  `app/lib/core/windows_ops.dart`, `app/lib/core/passkey_io.dart` (passkey, Windows kısmı),
  `app/pubspec.yaml` → `msix_config`.
- Ağ geçidi: `crates/magnup-push/src/wns.rs`, `main.rs`; `site/install-site.sh` (`--wns`).
- Sunucu: `crates/magnupd/src/api_push.rs` (`kind: "wns"`).
- Protokol: `protokol/PROTOCOL.md` §13, §10.3, §37.
- CI: `.github/workflows/windows.yml`, `.github/workflows/test.yml`.
