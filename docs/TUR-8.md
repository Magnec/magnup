# Tur 8: Web, Android ve topluluk sunucusu

**Durum:** Tamamlandı (19.12.2026), sürüm 1.0.0. Kapsam: geniş B, tek teslim. Android için ek kararlar: [0040](kararlar/0040-android.md).
**Tarih:** 18.12.2026
**Hedef sürüm:** 1.0.0 (tek teslim)
**Karar:** [0039](kararlar/0039-tur-8-kapsami.md)

Proje sahibinin sözü: "a ve b yi yapalım hepsini eksiksiz birde bas konuş lazım bana göre". Teslim sıralaması sorusuna cevabı: "Hepsi tek teslimde".

## Alınan kararlar

| Konu | Karar |
|---|---|
| Web istemcisi | Flutter web. Hem her `magnupd` kendi web uygulamasını sunar (chat.alanadı), hem magnup.com'da tek merkezi uygulama olur (app.magnup.com) |
| Android bildirimi | magnup.com'da bildirim ağ geçidi; Google servisli telefonlarda FCM, Google'sız telefonlarda UnifiedPush. Bildirimde mesaj içeriği yok, sadece uyandırma |
| Android dağıtımı | Google Play ve sitede APK indirme |
| Bas-konuş | Uygulama öndeyken her zaman; ayrıca genel kısayol: X11'de doğrudan, Wayland'de masaüstünün kısayol izniyle (destekleniyorsa) |
| Kanal izinleri | Discord gibi ayrıntılı: özel roller, her rol ve kişi için izin tablosu, kanala özel izin değişiklikleri |
| Hesap silme | Kullanıcı seçer. Varsayılan: profil, e-posta, avatar ve DM'ler silinir, kanal mesajları "Silinmiş kullanıcı" adıyla kalır. İsterse mesajlarını da siler |
| Teslim | Hepsi tek teslimde |

## B'nin kapsamı
Proje sahibi (19.12.2026): "geniş b olsun tek seferde yapalım". Dar B'ye ek olarak 9. bölümdeki her şey yapılacak.

## Kapsam

### 1. İzinler ve roller (Discord gibi)
- **Özel roller:** ad, renk, simge (isteğe bağlı), sıra, "üye listesinde ayrı göster" seçeneği. Sahip rolü sabit; diğer roller panelden ve uygulamadan düzenlenir.
- **İzin listesi (ilk sürüm):** kanalları görme, mesaj gönderme, dizide yanıt, dosya ekleme, bağlantı önizlemesi, tepki ekleme, emoji kullanma, @herkes bahsetme, mesaj silme (başkalarının), sabitleme, susturma, kanaldan çıkarma, yasaklama, kanal yönetme, rol yönetme, sesli odaya bağlanma, konuşma, kamera, ekran paylaşma, başkasını sesli odada susturma ve odadan çıkarma, davet oluşturma, denetim kaydını görme, sunucu ayarları, yönetici (her şey).
- **Kanala özel izinler:** her kanalda rol ya da kişi için izin ver / reddet / devral. Sıra Discord'daki gibi: @herkes → roller → kişi.
- **Gizli kanal** = @herkes için "görme" reddedilmiş kanal. Duyuru kanalı = @herkes için "mesaj gönderme" reddedilmiş kanal. Bunlar hazır şablon olarak da sunulur.
- **0038 ile geçiş:** Sahip/Yönetici/Moderatör/Üye hazır roller olarak kalır. Kanal yöneticisi, o kanalda kanal yönetme ve moderasyon izinleri verilmiş kişi olarak taşınır. Veritabanı v6.
- **Protokol:** `role.*`, `channel.perms.*` metotları; her istemciye kendi etkin izinleri gönderilir. Arayüz düğmeleri izinlere göre görünür.

### 2. Kanal düzeni
- **Kategoriler:** sürükle-bırak sıralama, katlanabilir, kategoriye izin (kanallar devralır).
- **Kanal sıralaması** sunucu genelinde (bugün her kullanıcıda farklı).

### 3. Moderasyon ve güvenlik
- **Denetim kaydı:** kim ne zaman kimi attı, yasakladı, susturdu, hangi mesajı sildi, rolleri, izinleri ve ayarları değiştirdi. Panelde ve uygulamada filtrelenebilir liste. Saklama süresi ayarlanabilir (varsayılan 90 gün).

### 4. Hesap ve veri (KVKK)
- **Verilerimi indir:** profil, mesajlar, DM'ler, yüklenen dosyalar; ZIP (JSON + dosyalar). Sunucu hazırlar, hazır olunca bağlantı verir.
- **Hesabımı sil:** yukarıdaki karar. Parola ile onay, 7 gün bekleme (geri alınabilir), sonra kalıcı silme.

### 5. Bas-konuş
- Ses ayarlarında: "Ses etkinliği" / "Bas-konuş". Tuş atanabilir (klavye ve fare yan tuşları). Bırakınca kısa gecikme (ayarlanabilir, varsayılan 200 ms). Basma ve bırakma sesi (kapatılabilir).
- Pencere öndeyken uygulama içi tuş dinleme.
- Genel kısayol: X11'de XGrabKey; Wayland'de xdg-desktop-portal GlobalShortcuts (GNOME 48+, KDE). Desteklenmiyorsa ayarlarda açıkça söylenir.
- Android'de ekranda basılı tutulan düğme.

### 6. Web istemcisi
- **Teknik:** Bugün Magnup trafiği Rust çekirdeği (FFI) üzerinden gidiyor. Web için aynı `magnup/1` protokolünü konuşan Dart WebSocket taşıyıcısı yazılır; `dart:io` kullanan dosyalar koşullu içe aktarmayla ayrılır. Web'de IRC yok (tarayıcı TCP açamaz); sunucu ekleme ekranı bunu söyler.
- **Sesli ve görüntülü:** flutter-webrtc tarayıcıda yerel WebRTC kullanır; ekran paylaşımı tarayıcının kendi penceresiyle.
- **Oturum:** jeton tarayıcıda saklanır; "bu cihazda beni hatırla" seçeneği.
- **İki yer:**
  1. `magnupd` web uygulamasını `/` altında sunar (panel `/admin` olarak kalır). Davet bağlantısı tarayıcıda açılınca doğrudan kayıt ekranı gelir.
  2. app.magnup.com: aynı derleme; kullanıcı sunucu adresini yazar. Sunucular buna izin vermek için `allowed_origins` ayarını kullanır (varsayılan: kendi adresi + app.magnup.com).
- Bildirimler: tarayıcı bildirimi (sekme açıkken; Web Push ilk sürümde yok).

**Nasıl yapıldı (uygulama notları):**
- `app/lib/core/plat/` platform katmanı (dosya, tercih, HTTP, sayfa adresi). Tarayıcıda dosya yerine IndexedDB/localStorage kullanılır.
- `core/native_web.dart`: Rust çekirdeğinin yerine geçen Dart WebSocket istemcisi. Komut biçimi FFI ile aynı, `AppState` farkı bilmez.
- `core/web_input.dart` (komut ayrıştırma) ve `core/irc_format.dart` (mIRC biçim kodları) Rust'taki karşılıklarının Dart kopyasıdır; ikisi aynı davranmalı (`app/test/irc_format_test.dart`).
- Sayfa bir `magnupd`'den açıldıysa (`/api/info` cevap verirse) o sunucu kendiliğinden eklenir ve tanıtım atlanır. `/davet/KOD` ile açılırsa kayıt ekranı davet koduyla gelir.
- Web'de sunucu ekleme doğrudan Magnup sunucusu sorar; IRC seçeneği gösterilmez.
- Ekran paylaşımı `getDisplayMedia` ile: ekran, pencere ya da sekme seçimini ve sesi tarayıcının penceresi sorar.
- Dosya ekleme: seçilen dosyanın baytları geçici olarak saklanıp yüklenir (tarayıcıda dosya yolu yok).
- Sunucu tarafı: `webapp.rs`. Web dosyaları `web_dir` (varsayılan `/usr/share/magnupd/web`) klasöründen sunulur; `index.html` önbelleğe alınmaz. Yönetim paneli `/yonetim`'de kalır.
- Başka adresteki web uygulamalarına izin: panelde **Ayarlar → Web istemcisi** (`web_origins`, varsayılan `https://app.magnup.com`). Listede olmayan adresten WebSocket bağlantısı 403 alır; adresi olmayan istemciler (masaüstü) etkilenmez.
- Paketleme: `paketle-sunucu.sh` web derlemesini pakete `web/` olarak koyar, `install.sh` onu `/usr/share/magnupd/web`'e kurar (paket yoksa magnup.com/indir/magnupd-web.tar.gz indirilir). `paketle-site.sh` aynı derlemeyi app.magnup.com için `app/` klasörüne koyar; Caddyfile'da `app.magnup.com` bloğu var.
- Denendi: Chrome'da davetle kayıt ekranı, giriş, sayfa yenilenince oturumun sürmesi, mesaj ve biçimlendirme, dosya ekleme, sesli odaya katılma, ekran paylaşımı.

### 7. Android
- **Uygulama:** aynı Flutter kodu, telefona göre düzen (tek sütun, kaydırmalı çekmece, alt gezinme). Rust çekirdeği Android için derlenir (cargo-ndk), böylece IRC ağları telefonda da çalışır.
- **Sesli ve görüntülü:** ön plan hizmeti; aramalarda tam ekran gelen arama ekranı.
- **Bildirim ağ geçidi (`magnup-push`, magnup.com'da):**
  - `magnupd` → ağ geçidi: yalnızca "bu cihaza uyandırma gönder" (cihaz jetonu, sunucu kimliği). Mesaj içeriği, gönderen, kanal yok.
  - Ağ geçidi → FCM ya da UnifiedPush dağıtıcısı.
  - Telefon uyanır, sunucuya kendisi bağlanır, yeni mesajları çeker ve bildirimi telefonda kendisi oluşturur.
  - Kötüye kullanıma karşı: sunucu başına hız sınırı, imzalı istekler. Ağ geçidi kayıt tutmaz (yalnızca sayaç).
  - Kendi ağ geçidini kurmak isteyenler için açık kaynak, `magnupd` ayarında adres değiştirilebilir.
- **Dağıtım:** imzalı APK (magnup.com/indir) ve Google Play (AAB).

**Nasıl yapıldı** (ayrıntı: [ANDROID.md](ANDROID.md), karar [0040](kararlar/0040-android.md)):
- `com.magnup.app`, Android 8+. Rust çekirdeği arm64/armv7/x86_64 için `cargo-ndk` ile; `derle-android.sh` APK'ları ve AAB'yi üretir, `android-imza.sh` imza anahtarını kullanıcının kendi bilgisayarında oluşturur.
- Bildirim: sunucuda `push.register`/`push.unregister`, `/api/push/pending`, şema 10 (`push_devices`, `push_pending`). Uyandırma içeriksiz; UnifiedPush gövdesi RFC 8291 ile şifreli. FCM için `magnup-push` ağ geçidi (push.magnup.com). Planla farkı: "imzalı istekler" yerine jeton başına ve adres başına hız sınırı; ağ geçidinden geçen istekte zaten içerik yok ve jetonu bilmeyen kimseyi uyandıramaz.
- Arka plan: kullanıcı seçer (karar 0040). Varsayılan bildirimle uyanma; "hep bağlı" seçilirse ve sesli odadayken ön plan hizmeti.
- Telefon düzeni: alt gezinme yerine çekmece (sunucu şeridi + kanallar) ve sağdan üye listesi; dizi ve arama tam ekran; mesaja uzun basınca eylem sayfası.
- Sınırlar (bu sürüm): Android'de ekran paylaşımı ve genel bas-konuş kısayolu yok; uygulama kapalıyken gelen arama tam ekran değil, bildirim olarak görünür.

### 9. Geniş B ek özellikleri
- **Sesli mesaj:** mikrofon düğmesine basılı tut (ya da tıkla-kaydet-gönder), Opus/OGG, en çok 5 dakika; dalga biçimi ve oynatma hızı (1x/1.5x/2x). Dosya ekleriyle aynı depoda.
- **Anket:** soru, 2–10 seçenek, tek ya da çok seçim, isimli ya da isimsiz, bitiş süresi; sonuçlar canlı güncellenir.
- **Mesaj iletme:** mesajı başka kanala ya da DM'e "iletildi" etiketi ve kaynağa bağlantıyla iletme (kaynağı görme izni olmayan kaynağı göremez).
- **Zamanlanmış mesaj:** "daha sonra gönder" (tarih/saat), bekleyen mesajlar listesinde düzenleme ve iptal. Sunucu gönderir.
- **Hatırlatıcı:** mesaja "bana hatırlat" (20 dk, 1 saat, 3 saat, yarın, özel); zamanı gelince Magnup botundan DM.
- **Forum kanalları:** her gönderi başlıklı bir dizi; etiketler, sıralama (son etkinlik / yeni), gönderi kartları.
- **Şikâyet:** mesaj ya da kişi şikâyeti (sebep + açıklama); moderatörler için şikâyetler kutusu (panelde ve uygulamada), işlem kaydı denetim kaydına düşer.
- **Yavaş mod:** kanal başına iki mesaj arası en az süre (5 sn – 6 saat); kanal yönetme izni olanlar etkilenmez.
- **Doğrulama seviyesi:** yok / e-postası doğrulanmış / X dakikadır üye / telefon yok, yerine "kuralları kabul et" ekranı. Kurallar metni panelden.
- **Ekran paylaşırken sistem sesi:** Linux'ta PulseAudio/PipeWire monitör kaynağından ses izi; tarayıcıda tarayıcının "sesi paylaş" seçeneği; Android'de 10+ ile.
- **Kişi bazında ses düzeyi:** sesli odada ve aramada her kişiye 0–200% düzey ve "yalnızca benim için sustur"; cihazda saklanır.
- **Sahne odası:** konuşmacılar ve dinleyiciler; dinleyici "söz iste" der, sahne yöneticisi kabul eder; dinleyicinin mikrofonu kapalıdır.
- **İki adımlı giriş:** TOTP (Google Authenticator, Aegis vb.) ve tek kullanımlık kurtarma kodları; panelde sunucu sahibi "yöneticiler için zorunlu" diyebilir.

### 8. Site
- İndirme sayfası: Linux .deb, Android APK ve Play bağlantısı, web uygulaması bağlantısı.
- Belgeler: izinler, bildirim ağ geçidi, gizlilik metnine bildirim akışı.

## Proje sahibinden gerekenler
- Firebase projesi (FCM için). Kurulum adımlarını belge olarak yazacağım; anahtar dosyası sohbete yazılmaz, sunucuya kendin koyarsın.
- Google Play geliştirici hesabı (bir kerelik 25 dolar) ve mağaza sayfası bilgileri.
- APK imzalama anahtarı: betiğini ben hazırlarım, anahtarı sen kendi bilgisayarında oluşturursun ve saklarsın. Kaybolursa güncelleme yayınlanamaz.
- DNS: app.magnup.com ve push.magnup.com kayıtları.

## Sınırlar ve riskler
- Benim ortamımda Android emülatörü yok. APK derlenir ve otomatik testlerden geçer, ama telefonda ilk deneme senin cihazında olacak.
- Wayland genel kısayolu masaüstüne bağlı (Ubuntu 24.04'teki GNOME 46 desteklemiyor, 25.04+ destekliyor). Desteklenmeyen masaüstünde bas-konuş yalnızca pencere öndeyken çalışır.
- iOS bu turda yok.
- Tek teslim seçildiği için arada kurulabilir sürüm olmayacak. Ara ekran görüntüleri ve taslaklar yine gönderilecek.

## Yapılış sırası (iç)
1. İzin modeli ve veritabanı v6 (sunucu + protokol + testler).
2. Roller, kanal izinleri, kategoriler: panel ve masaüstü arayüzü.
3. Denetim kaydı, verilerimi indir, hesabımı sil.
4. Bas-konuş (masaüstü).
5. Web taşıyıcısı, web derlemesi, magnupd'de sunma, app.magnup.com.
6. Android derlemesi, telefon düzeni, ses ve arama.
7. magnup-push ağ geçidi, FCM ve UnifiedPush.
8. Site ve belgeler, sürüm 1.0.0, paketler.

## Teslim (1.0.0)

- Sunucu: şema 10; yeni modüller `perms`, `audit`, `totp`, `jobs`, `webapp`, `webpush`, `api_roles`, `api_mod`, `api_account`, `api_later`, `api_push`. Yeni program: `magnup-push` (push.magnup.com).
- Uygulama: masaüstü (Linux), tarayıcı (her sunucuda ve app.magnup.com'da), Android (`com.magnup.app`).
- Protokol belgesi güncel: [protokol/PROTOCOL.md](../protokol/PROTOCOL.md) §13–16 ve ilgili bölümler.
- Güvenlik notu (bildirim adresleri): UnifiedPush adresi yalnızca `https://` ve sunucunun iç ağı dışında olabilir; yönlendirmeler izlenmez. Yerel `http://` adresleri yalnızca TLS'siz geliştirme sunucularında kabul edilir. Bir alan adının iç IP'ye çözülmesi engellenmez; bunun etkisi, içerik taşımayan sabit bir POST'un geçerli sertifikalı bir iç https adresine gitmesiyle sınırlı.
- Testler: sunucu 17 birim + 14 uçtan uca + 3 ses + 2 web; ağ geçidi 1; protokol 2; Flutter `irc_format`. Clippy uyarısız, `flutter analyze` temiz.
- Elle denenenler: web istemcisi Chrome'da (kayıt, giriş, mesaj, dosya, ses, ekran paylaşımı), telefon düzeni 412 piksel genişlikte, Android APK'ların içeriği. Gerçek telefonda deneme proje sahibinde.

## 1.0.1 (düzeltme)

- **Ses ve ekran paylaşımı:** odada bir web istemcisi varken kimse kimseyi duymuyordu. Web istemcisi kanal etiketlerini (mikrofon, kamera, ekran, ekran sesi) gönderici kimliğiyle eşliyordu; tarayıcıda izi olmayan göndericinin kimliği boş olduğu için etiketler karışıyordu. Sunucu diğerlerine aynı kimlikli iki kanal öneriyor, tarayıcılar da teklifi tümden reddediyordu ("Duplicate a=msid lines detected"). Düzeltme: istemci kanalları eklenme sırasına göre etiketliyor; sunucu da türe uymayan ya da tekrar eden etiketi düzeltiyor (eski istemciler odayı bozamıyor). Elle denendi: iki web istemcisi karşılıklı ses, ekran görüntüsü ve ekran sesi; masaüstü ile tarayıcı.
- **Titretme ve su balonu:** Magnup sunucularında hiç gitmiyordu (yalnızca IRC'nin CTCP yolu vardı). Yeni `fun.send` metodu ve `fun` olayı; kaydedilmez, karşı taraf çevrimdışıysa "ulaşmadı" yazar. Test: `nudges_and_animations_in_private`.
