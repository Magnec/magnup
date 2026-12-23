# Topluluk özellikleri (2.0)

Karar: [0048 §D](kararlar/0048-surum-2-0-kapsami.md) · Tur: [16](TUR-16.md) · Protokol: [PROTOCOL.md §26](../protokol/PROTOCOL.md) · Panel: [PANEL.md](PANEL.md)

Bu belge 2.0 ile gelen sohbet ve topluluk özelliklerini anlatır: önce kullanıcının ve
yöneticinin gözünden, sonra teknik ayrıntılarla.

| Özellik | Nerede |
|---|---|
| Sunucu keşfi | Uygulama: **Sunucu ekle → Sunucu keşfet**; panel: **Keşif** (`#discovery`) |
| Ekran paylaşımında ses, gürültü/yankı engelleme | Uygulama: **Ayarlar → Ses → Ses işleme**, sesli oda |
| Tekrarlayan etkinlikler | Uygulama: **Etkinlikler**; panel: **Etkinlikler** (`#events`) |
| Mesaj kalıpları | Uygulama: yazma kutusu **+ → Kalıplar**, `/snippet`; panel: **Mesaj kalıpları** (`#templates`) |
| Otomatik moderasyon | Panel: **Otomatik moderasyon** (`#automod`), varsayılan kapalı |
| Rol ödülleri | Panel: **Ödüller** (`#rewards`) |
| Karşılama akışı | Panel: **Karşılama** (`#welcome`); uygulamada yeni üyeye “Hoş geldin” şeridi |

---

## 1. Sunucu keşfi

### Kullanıcı için
- **Sunucu ekle → Sunucu keşfet** (masaüstü), web ve telefonda **Magnup sunucusu ekle →
  “Adresi bilmiyor musun? Sunucu keşfet”**.
- Arama (ad, açıklama, etiket; Türkçe harf duyarsız), kategoriler (sayılarıyla), dil
  süzgeci, sıralama: **Popüler** (öne çıkanlar, sonra şu an çevrimiçi olan), **En
  kalabalık**, **En yeni**.
- Her kartta afiş (yoksa sunucu renginde geçiş), logo (yoksa baş harf), ad, kısa açıklama,
  kategori, en çok üç etiket, çevrimiçi/üye sayısı ve **Katıl**. Karta dokununca ayrıntı:
  tüm etiketler, diller, kayıt kuralı (herkes / davetle / kapalı), **Şikâyet et**.
- **Katıl** sunucuyu listeye ekler ve giriş/kayıt ekranını açar; davetle kayıt olunan
  sunucularda bunu söyleyen bir bildirim çıkar. Zaten ekli sunucuda düğme **Ekli** olur,
  kaydı kapalı sunucuda **Kapalı**.
- **⋮ → Dizin adresi…**: varsayılan `https://chat.magnup.com`; kendi dizinini işleten
  topluluklar değiştirebilir (cihazda saklanır).
- Boş, yükleniyor ve “Liste alınamadı · Yeniden dene” durumları vardır.

### Sunucu sahibi için (panel → Keşif)
- **Listede görün** anahtarı, kategori, en çok 5 dil, en çok 8 etiket, 300 karakterlik
  kısa açıklama (boşsa Marka sayfasındaki açıklama). Ad, logo, afiş, renk ve kayıt kuralı
  sunucunun kendi bilgilerinden gelir. Sağda uygulamadaki kartın canlı önizlemesi.
- Kaydedince sunucu dizine **hemen** bildirilir; sonuç (listede / hata metni / “dizin
  yöneticileri gizledi”) sayfada görünür. Sonra saatte bir canlılık bildirir; üç saat
  bildirmeyen sunucu listeden düşer, 30 gün sonra silinir.
- Alan adı ve HTTPS olmayan sunucu listelenemez (sayfada uyarı).
- Anahtar kapatılınca kayıt dizinden silinir.

### Dizin yöneticisi için
`[directory] enabled = true` olan sunucunun Keşif sayfasının altında **Dizin yönetimi**
çıkar: kayıtlı sunucular (listede / gizli / yasaklı / sessiz, şikâyet sayısı) ve
şikâyetler. İşlemler: gizle/göster, öne çıkar, **yasakla** (yeniden kaydolamaz), kaydı sil;
şikâyeti sonuçlandır/reddet. Gizlemek ya da yasaklamak açık şikâyetleri kapatır. Hepsi
denetim kaydına yazılır.

### Teknik
- Dizin, aynı `magnupd`'nin bir kipidir (`/api/directory…`; §26.6). chat.magnup.com'da
  `magnupd.toml`'a şu eklenir:
  ```toml
  [directory]
  enabled = true
  ```
- **Kimlik doğrulama:** sunucu bir belirteç ister (`challenge`; adres başına saatte en çok 20),
  belirtecin SHA-256 özetini kendi `/api/directory-proof` adresinde yayımlar (belirtecin
  kendisini değil: o sayfayı okuyan biri sunucunun yerine kayıt olamaz), sonra `announce` der.
  Dizin özeti o adresten (yönlendirme izlemeden) okur ve belirteçle karşılaştırır: adresi kim yönetiyorsa sunucu odur. Dizin
  `/api/info`'dan ad, resimler (yalnızca aynı adresin altındakiler), renk, sürüm ve kayıt
  kuralını alır ve rastgele bir **anahtar** verir. Sonraki canlılık bildirimleri ve
  çıkış bu anahtarla **HMAC-SHA256 imzalıdır** (`X-Magnup-Signature: t=…,s=…`, 10 dakika
  zaman penceresi). Başka biri bir sunucunun kaydını değiştiremez; anahtar kaybolursa
  sunucu adresini yeniden kanıtlar ve kaydı devralır.
- Üye ve çevrimiçi sayıları sunucunun bildirdiğidir (doğrulanamaz); dizin bunları makul
  sınırlarda tutar (çevrimiçi ≤ üye).
- Şikâyetler: adres başına saatte 10; uygulama düz metin gövdeyle gönderir (tarayıcıda ön
  istek gerekmez). Liste herkese açıktır (`Access-Control-Allow-Origin: *`).
- Kod: `crates/magnupd/src/directory.rs` (dizin ve listeleme tarafı),
  `admin_community.rs` (panel), `app/lib/ui/discover_page.dart`.
- Geliştirme: `allow_http` (dizin listelenen sunucuları HTTP ile okur) ve
  `listing_allow_http` (HTTPS'siz sunucu listelenebilir). Yalnızca deneme içindir.

## 2. Ekran paylaşımında ses, gürültü ve yankı engelleme

**Ayarlar → Ses → Ses işleme:**
- **Gürültü engelleme**, **Yankı engelleme**, **Otomatik ses düzeyi** (üçü de varsayılan
  açık). Değişiklik sesli odadayken de hemen uygulanır: mikrofon yeni ayarlarla yeniden
  açılır ve gönderilen ses parçası değiştirilir (bağlantı kopmaz).
- WebRTC'nin kendi işlemesi kullanılır (`echoCancellation`, `noiseSuppression`,
  `autoGainControl`; masaüstü ve Android'de libwebrtc'nin eski `goog…` adları da
  gönderilir). Ek kütüphane yoktur.

**Ekran paylaşımında ses**, platforma göre (flutter_webrtc 1.x):

| Platform | Ekran | Ses |
|---|---|---|
| Tarayıcı (Chrome, Edge) | ✓ | ✓ Paylaşım penceresinde “Sekme sesini/Sistem sesini paylaş” seçilirse. Magnup sesi işlemeden ister (`echoCancellation/noiseSuppression/autoGainControl: false`, `systemAudio: "include"`, `suppressLocalAudioPlayback: false`). |
| Tarayıcı (Firefox, Safari) | ✓ | ✗ Tarayıcı ekran sesini vermiyor; ekran sessiz gider. |
| Linux masaüstü | ✓ (X11'de seçici, Wayland'da masaüstünün penceresi) | ✓ “Bilgisayarın sesi”: PulseAudio/PipeWire'ın **Monitor** kaynağı ayrı bir ses parçası olarak gider (1.2'den beri; işlemesiz). Monitor kaynağı yoksa seçenek kapalıdır. |
| Android | ✓ (MediaProjection; 3.0'dan beri sesli oda düğmesinden, telefonda da) | ✓ **Android 10+**, “Telefon sesiyle” seçilirse (3.0'dan beri, karar 0050 §H): AudioPlaybackCapture ile yalnızca **izin veren uygulamaların** sesi (çoğu müzik, video, oyun; Netflix gibi bazıları izin vermez; aramalar ve bildirimler hiç gitmez). **Mikrofonla aynı ses parçasında** (`audio`) gider, ayrı `screenaudio` parçası olmaz; mikrofon kapalıyken de telefonun sesi gider. Android 9 ve öncesinde ekran sessiz gider; ayarlarda bu yazar. |

Ekran sesi masaüstünde ve tarayıcıda mikrofondan ayrı bir parçadır (`screenaudio`), kişi
bazında ses düzeyi ondan bağımsızdır. Android'de ayrı parça yapılamıyor:

- **Neden?** flutter_webrtc Android'de bütün yerel ses parçalarını tek bir mikrofon
  kaydından (WebRTC'nin `JavaAudioDeviceModule`'ü) üretir; başka bir ses kaynağından parça
  yaratmanın yolu yok. İkinci bir bağlantı (ikinci `PeerConnectionFactory`) ise Dart
  tarafından kurulamıyor.
- **Nasıl?** `ScreenAudio.kt`: ekran paylaşımının MediaProjection'ıyla
  `AudioPlaybackCaptureConfiguration` (USAGE_MEDIA, USAGE_GAME, USAGE_UNKNOWN) kuran bir
  `AudioRecord` (48 kHz, tek kanal) telefonun sesini okur; flutter_webrtc'nin "capture
  post-processing" kancasıyla (`AudioProcessingController.capturePostProcessing`) WebRTC'nin
  kendi işlemesinden **sonra** mikrofon sesine karıştırılır (yankı ve gürültü engelleme
  müziği bozmasın diye). Gecikme en çok ~100 ms tutulur.
- **Sessize alma:** telefon sesi paylaşılırken mikrofon parçası açık kalır, “sessize al”
  yalnızca karışımdaki mikrofon payını sıfırlar (`screenAudio.mic`); böylece telefonun sesi
  sürer. Sunucu tarafında kişi yine “sessiz” görünür. Moderatörün susturması sunucuda
  uygulanırsa telefonun sesi de durur.
- **İzinler:** paylaşımdan önce sistemin onay penceresi, sonra ön plan hizmeti
  `mediaProjection` türüyle (Android 14'ün istediği sıra), mikrofon izni (sesli oda için
  zaten verilmiş olur).
- MediaProjection nesnesi flutter_webrtc'de dışarı açık değil; yansıtmayla (reflection)
  alınır. flutter_webrtc'nin iç alan adları değişirse telefon sesi “paylaşılamadı” uyarısı
  verir, ekran yine gider.
- Gerçek cihazda denenmedi (bu ortamda Android cihaz yok); derleme denendi.

## 3. Tekrarlayan etkinlikler

- Oluştururken **Tekrar**: her gün / her hafta / her ay, aralık (2 haftada bir gibi) ve
  bitiş: **tekrar sayısı** (2–100) ya da **bitiş tarihi** (en çok iki yıl). Aylık tekrar
  ayın aynı günüdür; o gün yoksa ayın son günü (31 Ocak → 28 Şubat → 31 Mart).
- Her tekrar ayrı bir etkinliktir: katılım yanıtı ve 15 dakika önceki hatırlatma tekrar
  başınadır. Kartta “🔁 Her hafta, 10 kez · 3/10” görünür; ayrıca değiştirilmiş tekrar
  “ayrıca düzenlendi” diye işaretlenir.
- **Düzenle / İptal et / Sil** bir tekrarda sorar: **Yalnızca bu tekrar**, **Bu ve
  sonraki tekrarlar**, **Serinin tamamı**. Saat değişikliği seçilen tekrarları aynı
  miktarda kaydırır (ayrıca düzenlenmiş olanlar hariç); başlık, açıklama ve yer hepsine
  uygulanır.
- İlk tekrar silinince kural bir sonrakine geçer; tek tekrar kalırsa sıradan etkinlik olur.
- Tekrar kuralının kendisi düzenlenmez (seriyi silip yeniden oluşturun).
- Etkinlikler listesi her seriden önümüzdeki beş haftayı (en az bir sonrakini) gösterir;
  panel hepsini.
- Günler oluşturanın saat dilimine göre sayılır (`tz`); yaz saati uygulanan bölgelerde
  saat değişiminden sonraki tekrarlar bir saat kayabilir (Türkiye'de yaz saati yok).

## 4. Mesaj kalıpları

- **Kişisel kalıplar**: yalnızca sahibi görür, tüm cihazlarında aynıdır (sunucuda
  saklanır). En çok 100.
- **Sunucu kalıpları**: herkes kullanır; **Sunucuyu yönet** izni olanlar (yöneticiler)
  uygulamadan ya da panelden (Mesaj kalıpları) düzenler. En çok 200.
- Yazma kutusunda **+ → Kalıplar**: arama, kalıba dokununca metin imlecin olduğu yere
  gelir (göndermeden önce düzenlenebilir); “Yeni kalıp”, düzenle, sil.
- **`/snippet ad`** kalıbı doğrudan gönderir (önce kişisel, sonra sunucu kalıbı; tek eşleşme
  varsa adın başı yeter: `/snippet sel`). **`/snippet`** tek başına listeyi yalnızca sana
  görünen bir kartla gösterir. Komut, Komutlar sayfasından kapatılıp sınırlanabilir.
- Ad 1–32 karakter, boşluksuz; metin en çok 2000 karakter.

## 5. Otomatik moderasyon

Panel → **Otomatik moderasyon**, **varsayılan kapalı**. Ana anahtar ve her kuralın kendi
anahtarı vardır.

| Kural | Ne yakalar | Ayar |
|---|---|---|
| Küfür süzgeci | Hazır Türkçe (ve birkaç İngilizce) liste + sunucunun kelimeleri | hazır liste aç/kapa, kelimeler (`kelime*` ile başlayanlar), izin verilen kelimeler |
| Davet ve reklam bağlantıları | discord.gg, discord.com/invite, t.me, chat.whatsapp.com, guilded.gg, başka sunucuların `/invite/` sayfaları | izin verilen siteler (bu sunucunun davetleri her zaman serbest) |
| Bağlantı yasağı | Seçilen kanallarda her web bağlantısı | kanallar, izin verilen siteler |
| Yeni üye bekleme süresi | Hesabı N dakikadan yeni olanların bağlantı, dosya ve @etiketleri (yazabilirler) | dakika (varsayılan 30) |
| Toplu etiketleme | Tek mesajda N kişiden fazlası (`@herkes` bir kişi sayılır) | en çok (varsayılan 5) |
| Tekrar ve hızlı mesaj | Bir dakikada aynı mesaj N kez; 10 saniyede N mesaj | 3 kez / 6 mesaj |
| Büyük harf seli | En az 12 harfli mesajın %70'i büyük harf | oran, en kısa mesaj |

**Harf oyunları:** küçük harfe çevirme, Türkçe harflerin sadeleştirilmesi (ş→s, ı→i…),
rakam ve simge benzerleri (`1→i, 0→o, 3→e, 4/@→a, 5/$→s, 7→t, 9→g, !/|→i`), harf
tekrarlarının teke indirilmesi (`siiiik`), aralarına nokta/boşluk/tire konmuş tek
harflerin birleştirilmesi (`s.i.k.t.i.r`, `a m k`). Sıradan kelimeleri yakalamamak için
sadeleşince başka bir kelimeye dönüşen kısa kelimeler (göt/“got”, piç/“pic”, sik/“sık”,
sikiş/“sıkış”) listede yoktur; birim testleri “sıkıntı”, “sikke”, “Amasya”, “trafik
sıkıştı”, “elimi sıktım”, “Amina” gibi örneklerin geçtiğini denetler.

**Eylemler** (kural başına): mesaj her zaman **engellenir** (saklanmaz, kimse görmez;
gönderen “Mesajın gönderilmedi: … .” hatasını görür) + **kişiyi uyar** (Magnup
hesabından özel mesaj) + **sustur** (5 dk – 1 hafta, bütün kanallarda) + **yöneticilere
bildir** (çevrimiçi moderatörlere `automod.alert`, kayıt kanalına bir satır).

**Muafiyet:** sunucu sahibi, kanalda mesajları yönetenler (moderatörler, kanal
yöneticileri), botlar, seçilen roller ve kanallar. Özel mesajlara karışılmaz.

**Kayıt:** sayfanın altında son 100 olay (zaman, kişi, kanal, kural, ayrıntı, yapılan,
mesajın ilk 300 karakteri); her olay denetim kaydında `automod.block` (yapan: Sunucu).
Kayıtlar denetim kaydı kadar saklanır.

## 6. Rol ödülleri

Panel → **Ödüller**: “şu eşiğe ulaşana şu rol” kuralları (en çok 50).

| Ölçü | Değer |
|---|---|
| Mesaj sayısı | silinmemiş mesajlar (kanal ve özel) |
| Oyun puanı | puanlı oyunlardaki en yüksek puan, bir oyunda ya da hepsinde; rütbe kısayolları (Bronz 1000 … Usta 1800) |
| Üyelik süresi | hesabın açılışından bu yana gün |
| Seste geçen süre | sesli odalarda geçen süre (`voice_sessions`), saat olarak girilir |

- On dakikada bir denetlenir; **Şimdi uygula** hemen çalıştırır ve kaç kişiye verilip
  alındığını söyler.
- **Kişiye haber ver**: “🏅 Tebrikler! 500 mesaja ulaştın ve **Müdavim** rolünü
  kazandın.” özel mesajı.
- **Eşiğin altına düşünce geri al** (isteğe bağlı): yalnızca ödülün verdiği rol alınır;
  kişide elle verilmiş aynı rol varsa ona dokunulmaz, başka bir ödül de aynı rolü
  veriyorsa kalır.
- Yönetim izni olan roller (yönetici, mesaj yönetme, atma, yasaklama, susturma, rol/kanal/
  sunucu yönetme…) ödül olamaz; yönetici kendi rolünden yüksek rolü ödül yapamaz.
- Ödülü silmek verilmiş rolleri geri almaz. Denetim kaydı: `reward.give`, `reward.take`.

## 7. Karşılama akışı

Panel → **Karşılama**:
- **Karşılama adımları** anahtarı: açıldıktan sonra katılan üyeler uygulamada “Hoş
  geldin” şeridini ve **Başla** düğmesini görür. Önceden üye olanlara sorulmaz.
- **Kuralları kabul etmeden yazamasın** (Güvenlik sayfasındaki ayarla aynı şey).
- **İlgi alanı rolleri**: simge, kısa açıklama; “en çok N rol”. Yönetim izni olan roller
  seçilemez. Üye seçtiği rolleri kendine verir; bu roller “rolü olan kurallardan muaftır”
  kuralını **aşmaz**, rol seçmek için önce kuralları kabul etmek gerekir.
- **Kendini tanıt kanalı**: yeni üye bu kanala kendiliğinden katılır; akışın sonunda oraya
  götürülür.
- **Karşılama mesajı**: gönderilmesin / kanala / özelden; `{kişi}` (etiketler),
  `{sunucu}`, `{kanal}`. Sağda yeni üyenin göreceğinin önizlemesi.

Uygulamada akış: sunucunun karşılama metni → kurallar (gerekirse “Okudum, kabul
ediyorum”) → ilgi alanı rolleri → “Bitir ve #tanışma kanalına git”. **Sonra** ile
kapatılabilir; şerit akış bitene kadar kalır. Kurallar beklerken şerit yazma kutusunun
yerinde durur.

---

## Veritabanı (şema 19)

| Tablo / sütun | İçerik |
|---|---|
| `events.series`, `events.recur`, `events.detached` | seri kimliği (ilk tekrarın id'si), kural (ilk tekrarda JSON), ayrıca düzenlendi |
| `templates` | `owner` (NULL = sunucu), `name`, `lname` (arama için sadeleştirilmiş), `text` |
| `automod_log` | zaman, kişi, kanal, kural, ayrıntı, eylemler, alıntı |
| `role_rewards`, `reward_grants` | ödül kuralları; hangi ödülün kime rol verdiği |
| `users.welcome_done` | karşılamayı bitirme zamanı (geçişte mevcut üyeler için doldurulur) |
| `directory_servers`, `directory_challenges`, `directory_reports` | yalnızca dizin kipinde |

Otomatik moderasyon, karşılama ve keşif ayarları `settings` tablosunda `community`
anahtarında (JSON) durur; dizin anahtarı `directory_key`, kayıt sırasındaki belirteç
`directory_proof`.

## Kod

| Dosya | İçerik |
|---|---|
| `crates/magnupd/src/community.rs` | ayarlar, metin eşleme (küfür, bağlantı, davet, büyük harf, etiket), yollar ve dakikalık işler |
| `crates/magnupd/src/directory.rs` | dizin ve listeleme |
| `crates/magnupd/src/api_community.rs` | kalıplar, karşılama, otomatik moderasyon uygulaması, rol ödülleri |
| `crates/magnupd/src/api_events.rs` | tekrarlayan etkinlikler |
| `crates/magnupd/src/admin_community.rs` | panel uç noktaları |
| `crates/magnupd/web/panel.html` | panel sayfaları |
| `app/lib/ui/discover_page.dart`, `templates_ui.dart`, `welcome_ui.dart`, `events_ui.dart`, `settings_page.dart` | uygulama |
| `app/lib/core/community_prefs.dart`, `voice.dart` | ses işleme ayarları, dizin adresi |

## Testler

- Rust birim: küfür süzgeci (yakaladıkları ve geçirdikleri), davet/bağlantı, büyük harf,
  etiket, dizin adresleri, imza, liste temizliği, takvim hesabı ve seri tarihleri.
- Uçtan uca (`tests/server.rs`): `community_templates`, `community_recurring_events`,
  `community_automod`, `community_welcome`, `community_role_rewards`,
  `community_directory` (iki sunucu: dizin ve listelenen).
- Flutter: `test/community_test.dart` (tekrar metni, mikrofon kısıtları).

## Bilinen sınırlar

- Otomatik moderasyon şifreli özel mesajlara ve özel mesajlara hiç bakmaz; düzenlenen
  mesajlar denetlenmez (yalnızca gönderim).
- “Engelle” ile “sil” aynı eylemdir: süzgeç mesaj saklanmadan önce çalıştığı için ayrı bir
  silme adımına gerek yoktur.
- Dizindeki üye/çevrimiçi sayıları sunucunun beyanıdır.
- Android'de ekran sesi yalnızca Android 10+ ve izin veren uygulamalar için, mikrofonla aynı
  parçada gider (yukarıda, §2).

## Resmi dizin ve sitedeki liste

- chat.magnup.com dizini yayınlar: `magnup-update.sh`, yapılandırmada `chat.magnup.com` geçiyorsa ve
  `[directory]` bölümü yoksa `/etc/magnupd/magnupd.toml` dosyasına bir kez `[directory] enabled = true`
  ekler ve sunucuyu yeniden başlatır.
- Site: **magnup.com/servers** (ve `/en/servers`) listeyi tarayıcıda doğrudan
  `https://chat.magnup.com/api/directory` adresinden okur (CORS açık). Arama, dil, sıralama ve kategori
  çipleri var; her kartta "Sunucuyu aç" sunucunun kendi web uygulamasına gider. Sayfanın kaynağı
  `site/servers.part.html`; `site/build_doc.py` onu belge sayfalarının çerçevesine koyar.
