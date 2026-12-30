# Yönetim paneli

Karar: [0046](kararlar/0046-oyun-uyarilari-sunucu-kimligi-panel.md) · Tur: [14](TUR-14.md)

Magnup sunucusunun web yönetim paneli `https://SUNUCU/dashboard` adresindedir. Sunucu sahibi ve rollerinde **Yönetici** izni olanlar kendi hesaplarıyla girer (iki adımlı giriş açıksa kod da sorulur; askıya alınmış hesap giremez). Panel tek bir dosyadır (`crates/magnupd/web/panel.html`), sunucunun içine gömülüdür; dışarıdan hiçbir şey (yazı tipi, kütüphane, CDN) yüklemez. Grafikler elle yazılmış SVG'dir.

## Görünüm

- **Sol menü** (5.4) dokuz bölümdür: Genel bakış, Kişiler, Kanallar, Topluluk, Oyunlar, Destek, Eklentiler, Sistem, Ayarlar. Bölümün sayfaları üstte sekme olarak durur. Üstte sunucunun logosu ve adı, altta giren kişi; adına basınca dil ve çıkış. Bekleyen şikâyet sayısı menüde rozet olarak görünür.
- **Arama** (5.4): üstteki kutu ya da `Ctrl+K`. Sayfaları başka adlarıyla da bulur (“smtp” → E-posta) ve kişileri arar; tamamen klavyeyle kullanılır.
- **Telefon düzeni** (900 px altı): menü soldan açılan bir çekmeceye dönüşür (☰ düğmesi, Esc ya da boşluğa dokunma kapatır); tablolarda az önemli sütunlar gizlenir; pencereler alttan açılır. 390 px genişlikte denendi.
- **Açık/koyu tema** cihazın ayarını izler (`prefers-color-scheme`). Marka rengi turuncu `#FF643D`, koyu temada lacivert zemin. Yazı tipi Manrope sunucunun içindedir (`/panel/fonts/`). Bütün sayfalardaki yazıların karşıtlığı `tools/e2e/panel_nav.py` ile ölçülür.
- Her sayfada başlık ve açıklama, kartlar, **yükleniyor iskeletleri**, **boş durum** kutuları, hata durumunda “Yeniden dene”, sağ altta biriken **bildirimler** (başarı/hata/bilgi).
- Geri alınamayan her işlem (silme, askıya alma, oturum kapatma, yeniden başlatma…) **onay penceresi** ister; hesap ya da kanal silmek için adının yazılması gerekir. Tarayıcının `confirm()`/`prompt()` pencereleri kullanılmaz.
- Klavye: pencerelerde odak tuzağı, Esc kapatır, Ctrl+Enter onaylar; grafiklerde ok tuşlarıyla günler arasında gezilir; tablolarda başlıklar kayarken üstte kalır.

## Sayfalar

### Genel bakış (`#genel`)
- **Uyarılar** (en ciddisi üstte): disk dolmak üzere, son e-posta gönderilemedi, bekleyen şikâyet, e-posta ayarsız, alan adı yok, sesli oda sunucusu kapalı, yedek yok ya da bir haftadan eski. Her biri ilgili sayfaya götürür.
- **Özet** (7 / 30 / 90 gün): mesaj, aktif kişi, yeni üye, oyun; her biri önceki dönemle karşılaştırılır. **Şu an sunucuda:** çevrimiçi kişiler, sesli odadakiler, açık masalar, içerideki ve kapıdaki misafirler. Son yönetim işlemleri, depolama, çalışma süresi, sürüm ve son yedek.
- **Grafik:** seçilen ölçü gün gün (mesaj, aktif kişi, yeni üye, oyun, konuşma dakikası). Üzerine gelince ya da ok tuşlarıyla gün gün değer; altta “Verileri tablo olarak göster”.
- Durum kartı (adres, kayıt, e-posta, sesli odalar, kanallar, etkinlikler) ve “Arkadaşlarını çağır”.
- Günler tarayıcının saat dilimine göre sayılır (`tz`).

### Kullanıcılar (`#kullanicilar`)
- **Arama** (ad, görünen ad, e-posta; Türkçe harf duyarsız), **durum** süzgeci (Hepsi, Aktif, Çevrimiçi, Askıda, Doğrulanmamış; sayılarıyla), **rol** süzgeci (Sahip, her rol, rolü olmayanlar), **sıralama** (katılma, son görülme, ad, mesaj sayısı; sütun başlığına tıklayınca yön değişir), **sayfalama** (25/50/100).
- Satıra tıklayınca sağdan **kişi ayrıntısı** açılır: profil (e-posta, katılma, davet eden, son görülme, mesaj sayısı ve son mesaj, kanal sayısı, yüklediği dosyalar, hakkında), roller, **oturumlar ve cihazlar** (cihaz adı, IP adresi, son kullanım, şu an bağlı mı; tek tek “Oturumu kapat”), oyun puanları ve rütbeleri, hakkındaki şikâyetler, onunla ilgili denetim kayıtları.
- **Düzenle** (5.3): kullanıcı adı, görünen ad, hakkında, e-posta, profil resmini kaldırma. Yalnız rütbece altındakiler; e-postayı yalnız sunucu sahibi değiştirir. Uçtan uca şifreleme kullananın kullanıcı adı değişmez (eski şifreli mesajları ada bağlıdır). Ad ya da adres değişince kişiye mail gider, her değişiklik eski ve yeni değeriyle denetim kaydına yazılır.
- İşlemler: rolleri düzenle (anında kaydedilir; sahip, başka birini sahip yapabilir), hesabı onayla, **parola sıfırlama kodu gönder** (uygulamadaki “Parolamı unuttum” ekranında kullanılır, 30 dk geçerli), tüm oturumları kapat, **askıya al / askıyı kaldır**, sil.
- **Toplu işlem:** satırlar seçilince altta çubuk çıkar: rol ver, rol al, askıya al, askıdan çıkar, onayla, sil (“SİL” yazarak). Olmayanlar (ör. sahip) sebebiyle birlikte bildirilir.

#### Askıya alma
- Süre: 1 saat, 1 gün, 3 gün, 7 gün, 30 gün, süresiz ya da seçilen tarih; gerekçe en çok 300 karakter.
- Askıya alınan kişinin **bütün oturumları silinir, açık uygulamaları hemen bağlantıyı keser**; süre dolana ya da askı kaldırılana kadar giriş yapamaz. Uygulamada şu hata görünür: “Hesabınız bu sunucunun yöneticileri tarafından askıya alındı. Gerekçe: … Askı 27 Aralık 2026 19:29 (Türkiye saati) tarihinde kalkacak.” (Protokolde `suspended` hata kodu.)
- Mesajları silinmez. Sunucu sahibi askıya alınamaz; yöneticiler yalnızca kendilerinden düşük roldekileri askıya alabilir ve askısını kaldırabilir (4.1).
- Her askı ve kaldırma denetim kaydına yazılır (`user.suspend`, `user.unsuspend`).

### Roller (`#roller`)
Rol listesi (renk, “ayrı göster”, izin sayısı, yukarı/aşağı taşıma) ve seçilen rolün düzenleyicisi: ad, renk, simge, izinler gruplar halinde açma/kapama düğmeleriyle. Rol oluşturma ve silme pencereyle.

### Davetler (`#davetler`)
Davet oluştur (kaç kişi, geçerlilik), yeni kodu ve hazır davet mesajını kopyala; kod listesi durumuyla (geçerli / kullanıldı / süresi doldu), iptal onaylı.

### Şikâyetler (`#sikayetler`)
Açık / sonuçlanan / reddedilen / hepsi. Her şikâyette sebep, şikâyet edilen (Kullanıcılar sayfasında açılır), kanal, alıntı, not. “Sonuçlandır” ne yapıldığını sorar; “Reddet” onaylıdır.

### Marka (`#marka`)
- **Logo:** sürükle-bırak ya da seç; kare kırpılır, 512 × 512 PNG. **Afiş:** en az 600 × 200 (önerilen 1920 × 640), tarayıcıda boyutu önceden denetlenir. En çok 10 MB; kaldırma onaylı. Resimler yüklenince hemen kaydedilir.
- **Renk:** 11 hazır renk, renk seçici, `#RRGGBB` kutusu ya da “renk yok”.
- **Metinler:** kısa açıklama (160) ve karşılama metni (600), sayaçlı.
- **Canlı önizleme:** sunucu listesi (simge), kanal listesinin tepesi (afiş ya da renk geçişi, ad, açıklama) ve giriş ekranı (arka plan, logo, karşılama). Renk ve metinler “Kaydet” ile kaydedilir; değişiklik bağlı herkese `server.updated` ile gider.

### Kanallar (`#kanallar`)
Bütün kanallar: tür (Yazılı, Sesli oda, Telsiz, Forum, Sahne), üye, mesaj, konu; yeni gelenlerin otomatik girdikleri işaretli. Silmek için kanal adını yazmak gerekir.
- **Kanal oluştur** (3.1): ad, tür (her biri tek satırlık açıklamayla), "Herkesi ekle"; tür **Telsiz** ise "Sesler ne kadar saklansın?" (1 saat – 7 gün ya da süresiz, varsayılan 24 saat). Paneli kullanan kişi kanalın yöneticisi olarak katılır (`rpc channel.join`).
- Telsiz kanallarında türün yanında **saklama süresi rozeti**; tıklayınca süre değiştirilir (`rpc channel.update {ptt_ttl}`), kanaldaki seslere de uygulanır. Ayrıntı: [TELSIZ.md](TELSIZ.md).

### Kurallar ve duyurular (`#kurallar`)
- **Kurallar** (en çok 6000 karakter): kaydedince herkes yeniden kabul eder (kabul zorunluluğu Güvenlik sayfasında).
- **Duyuru gönder:** en çok 2000 karakter, herkese ya da yalnızca çevrimiçi olanlara. Sunucunun sistem hesabından (“Magnup”) her kişiye **özel mesaj** olarak gider (“📢 Duyuru” başlıklı), telefonlara bildirim düşer. Gönderilmeden önce önizleme ve onay; son 30 duyuru listelenir.

### Etkinlikler (`#etkinlikler`)
Yaklaşan / geçmiş. Etkinlik oluştur ve düzenle (başlık, başlangıç, isteğe bağlı bitiş, yer: kanal/sesli oda önerili ya da serbest, açıklama), iptal et / iptali geri al, sil. Katılan ve “belki” diyenler görünür. Katılanlara 15 dakika önce hatırlatma gider (değişmedi).

### Radyo (`#radyo`)
İstasyon ekle/düzenle (ad, yayın adresi, isteğe bağlı “şu an çalıyor” adresi), sırala, kaldır, **yayını panelde dene** (▶). Değişiklikler “Kaydet” ile toplu kaydedilir, herkesin uygulamasına `radio.changed` ile gider. En çok 20 istasyon.

### Emoji (`#emoji`)
Arama, sürükle-bırak ile ekleme (önizleme, addan otomatik kısa ad), silme. En çok 300.

### Oyunlar (`#games`)
Sekmeler (adreste `?t=`): genel bakış (`overview`), canlı masalar (`live`), **turnuvalar
(`tournaments`, 2.0)**, ayarlar (`settings`), bilgi yarışması (`quiz`), sıralama
(`leaderboard`), dış oyunlar (`external`).

- **Turnuvalar** (karar 0048 §E, [TURNUVA.md](TURNUVA.md)): tablo (oyun, ad ve ödül rolü,
  biçim, oyuncu sayısı, durum ya da kazanan, tarih) ve satır başına **Ayrıntı**, **Başlat**
  (kayıt aşamasında, en az iki oyuncuyla), **İptal** (onaylı). **Turnuva aç** penceresi: ad,
  oyun (iki kişilikler), süre (satranç saati ya da hamle süresi), biçim (eleme, lig, İsviçre
  usulü; açıklamalı), başlangıç (tarih-saat), en çok oyuncu, İsviçre'de tur sayısı, ligde
  çift devre, gelmeyen için süre, ödül rolü, duyuru kanalı, açıklama. **Ayrıntı**: puan durumu
  (puan, O-G-B-M, Buchholz/SB) ve turlar; takılan maç için **Sonucu gir** (kazanan ya da
  ligde/İsviçre'de berabere).
- **Ayarlar** 2.0'da: 101 Okey ve Dama için hamle süresi; "Bilgisayar oyuncular" artık okey,
  101 okey ve damayı kapsar; **Üyeler turnuva açabilir** anahtarı (varsayılan kapalı).
- **3.0 (karar 0050 §B–D):** Turnuva aç penceresinde okey ve 101 okey de var: seçilince
  biçimler "Masa elemesi", "Puan ligi", "İsviçre usulü masalar" adını alır; **El sayısı (her
  masada)**, 101 için okeyi değiştirme / katlamalı açma / göstergeyi gösterme kutuları (eşli
  101 turnuvada yok), lig ve İsviçre'de tur sayısı; "Gelmeyenin yerine bilgisayar oynar".
  Dörtlü turnuvanın **Ayrıntı**sı: puan durumu (puan ya da vardığı tur, masa, 1., Buchholz,
  oyun puanı; sıralama puanı kuralı altta) ve her turun masaları (oyuncular sırasıyla, kazanılan
  puan, üst tura çıkanlarda ➜, bilgisayar sayısı); takılan masa için **Sonucu gir**: her
  oyuncuya 1.–4. sıra seçilir (eşit sıra verilebilir). **Ayarlar**: Dama artık hamle süresi
  yerine **Varsayılan saat** (satrançtaki seçenekler, varsayılan 5+3); satranç saatlerine 5+3
  eklendi.

### Misafirler (`#guests`, 5.2, 5.4)

Hesabı olmayanların girişi (karar 0064 ve 0066, [MISAFIR.md](MISAFIR.md)). Sahip ve yöneticiler görür. Ana anahtar ve
dört sekme: **Ne görür, ne yapar** (hazır düzeyler, tek tek izinler, canlı önizleme), **Şu an içeride** (kapıda
bekleyenler, içeridekiler, eskiler; çıkar, yasakla, mesajlarıyla sil), **Giriş yolları** (davet, bağlantı,
düğme, süre ve kişi sınırları, kimlerin çağırabileceği), **Bağlantılar** (iptal). Üstte **girişi kapat ve herkesi
çıkar**. Kaydedince içeridekilere de
hemen uygulanır.

### Botlar ve webhook'lar (`#botlar`)
Bot ve webhook oluşturma pencereyle; anahtar/adres yalnızca bir kez gösterilir, örnek kodla. Yeni anahtar/adres ve silme onaylı.

### Dosyalar ve depolama (`#dosyalar`)
- Göstergeler: Magnup'ın kullandığı toplam yer, mesaj ekleri, veritabanı, diskte boş yer.
- **Klasörlere göre** (mesaj ekleri, veritabanı, yedekler, profil resimleri, emoji, marka, IRC resimleri, dışa aktarımlar) yığılmış çubuk ve liste; **türlere göre ekler** (resim, video, ses, belge, arşiv, diğer); en çok yükleyenler.
- **Yüklenen dosyalar:** arama, tür süzgeci, sıralama (en büyük / en yeni / en eski), sayfalama; resimlerde küçük önizleme; aç ve sil (onaylı; dosya eklendiği mesajdan da kalkar).
- Bir günden uzun süredir hiçbir mesaja bağlı olmayan dosyalar varsa “Temizle” önerilir.

### Yedekler (`#yedekler`)
- “Şimdi yedek al”: SQLite'ın çevrimiçi yedeğiyle `VERİ/backups/magnup-YYYYAAGG-SSDDSS-manual.db` (UTC) dosyası; sunucu çalışırken alınır. Elle alınan yedekler döndürülmez (hiçbir yedeği silmez); yöneticiler en çok 10 tane alabilir, sahibin aldığı onuncudan sonra en eski elle alınmışın yerine geçer (4.1).
- Ayarlar (yalnızca sahip, 4.1): **otomatik yedek** (kapalı, 6/12/24/48 saatte bir, haftada bir; varsayılan kapalı) ve **saklanacak yedek sayısı** (1–100, varsayılan 7; otomatik yedeklerin eskileri silinir).
- Kurulum betiğiyle kurulan sunucularda systemd zamanlayıcısı ayrıca her gece
  `/var/backups/magnupd/magnupd-YYYY-AA-GG.db` yedeği alır (14 gün saklanır). Panel bunları
  indirmez, yalnızca sayısını ve en yenisinin zamanını gösterir; "son yedek" göstergesi ve
  "yedek yok / eski" uyarısı ikisinin en yenisine bakar.
- Liste, indir, sil. **İndirme ve silme yalnızca sunucu sahibine açıktır** (yedekte parola özetleri ve e-postalar var). Yedek almayı yöneticiler de yapabilir.
- **Geri yükleme panelden yapılmaz.** Sunucuda: `systemctl stop magnupd` → `magnupd.db` (ve varsa `-wal`, `-shm`) dosyalarını kenara al → yedeği veri klasörüne `magnupd.db` adıyla kopyala → `systemctl start magnupd`. Yüklenen dosyalar (`files/`) yedeğe dahil değildir. Komut satırından da yedek alınabilir: `magnupd backup HEDEF.db`.

### Sistem (`#sistem`)
Sürüm, protokol, işletim sistemi; çalışma süresi, bellek (RSS) ve iş parçacığı, veritabanı boyutu ve SQLite sürümü, bağlı istemci/kişi/oturum; adres, TLS kipi, veri klasörü, disk doluluğu, sesli odalar ve TURN; veri sayıları ve klasör boyutları. **Sunucu günlüğü:** sunucunun bellekte tuttuğu son 1000 satır (yeniden başlatınca sıfırlanır), hatalar/uyarılar/hepsi süzgeci, arama, 5 saniyede bir canlı yenileme. Sahip için “Yeniden başlat”.

### Denetim kaydı (`#denetim`)
Arama (hedef ve ayrıntı), kişi ve işlem süzgeci, “Daha fazla” ile geriye doğru sayfalama, saklama süresi (30–730 gün; 4.1'den beri yalnızca sahip değiştirir). Otomatik yedek gibi sunucunun kendi işleri “Sunucu” olarak görünür.

### Güvenlik (`#security`)
Yeni gelenler yazmadan önce: koşul yok / kuralları kabul / bekleme / ikisi, bekleme süresi; yöneticiler için iki adımlı giriş zorunluluğu. Kural metni Kurallar ve duyurular sayfasında.
2.0: **Passkey'leriniz** kartı (ekle: önce parola, sonra tarayıcı/güvenlik anahtarı; liste, son kullanım, kaldır) ve sahip için **Android uygulaması** (passkey için tanınan imza sertifikalarının SHA-256 parmak izleri, en çok 5). Alan adı yoksa kart passkey'in kullanılamadığını söyler. Ayrıntı: [GUVENLIK.md](GUVENLIK.md).

### Saklama (`#retention`, 2.0)
Mesaj saklama süresi: sunucu geneli (süresiz / 30 gün / 90 gün / 1 yıl), "Özel mesajlara da uygula", kanal bazında ("Sunucuya uy" ya da kendi süresi). Her kanalda mesaj sayısı, sabitlenmiş sayısı, en eski mesaj ve süreli mesaj süresi görünür. Süre kısaltılırken onay istenir. Son temizlik (ne zaman, kaç mesaj/dosya) sayfanın altında. Yalnızca sahip değiştirir. Silme dakikalık işte; sabitlenenler kalır. Ayrıntı: [GUVENLIK.md §2](GUVENLIK.md).

**Toplu silme** kartı (3.0): "Kanalda kısa bir satır bırak" (varsayılan açık). Toplu silme uygulamada kanal menüsünden yapılır; izin Roller'deki **Toplu mesaj silme**. Denetim kaydında "kanalda mesajları toplu sildi: 1.240 mesaj · son 24 saat" gibi görünür. Ayrıntı: [TOPLU-SILME.md](TOPLU-SILME.md).

### E-posta (`#eposta`) ve Genel ayarlar (`#ayarlar`)
Önceki işlevler aynen, kartlara bölünmüş: gönderim yöntemi, SMTP, DNS kayıtları, deneme e-postası; sunucu adı, kayıt kuralı, e-posta doğrulaması, varsayılan kanallar, alan adı ve sertifika (değişirse onay ve yeniden başlatma), web istemcisi adresleri, bildirim ağ geçidi, IRC profil resimleri (4.1: son yüklemeden kaç gün saklanacakları, varsayılan 90).

3.2'den beri **e-posta ayarlarını yalnızca sunucu sahibi değiştirir** (yöneticiler görür, Kaydet kapalı): gönderim yolunu seçen her sıfırlama kodunu okuyabilir. Aynı nedenle Sistem → Kayıtlar'da e-posta gönderilemeyince yazılan kodlar yöneticilere `••••••` görünür; kişi ayrıntısındaki "Parola sıfırlama kodu gönder" ve "Oturumu kapat" yalnızca rütbece altındakiler için çalışır (sahibin hesabında yalnızca sahip). Ayrıntı: [GUVENLIK.md → 3.2 denetimi](GUVENLIK.md).

## Sunucu tarafı

Yeni kod ayrı dosyalarda (birleştirme kolay olsun diye), hepsi `admin.rs` içinde `#[path]` ile bağlı:

| Dosya | İçerik |
|---|---|
| `src/admin_users.rs` | kullanıcı listesi/ayrıntı, askıya alma, oturum kapatma, parola sıfırlama kodu, toplu işlem, Türkçe askı metni |
| `src/admin_system.rs` | genel bakış istatistikleri, sistem bilgisi, bellekteki günlük (`LogRing`), denetim kaydı |
| `src/admin_backup.rs` | yedek alma, otomatik yedek (dakikalık iş, 10 dakikada bir bakar), indirme, silme |
| `src/admin_content.rs` | etkinlikler, radyo, duyurular, depolama ve yüklemeler |

Her uç nokta `admin_user` ile yetki denetler, her değişiklik `audit::log` ile denetim kaydına yazılır, hata mesajları Türkçedir. Uç noktaların tam listesi: [PROTOCOL.md §23](../protokol/PROTOCOL.md).

Diğer değişiklikler:
- **Veritabanı şeması 15:** `users.suspended_at`, `suspended_until`, `suspend_reason`, `suspended_by`; `sessions.ip`; `messages(ts)` dizini (günlük grafikler için).
- Askı denetimi: `auth.login`, oturum bağlama (`auth.resume`, doğrulama sonrası giriş), panel girişi ve HTTP yükleme anahtarları.
- İstemci adresi: sunucu artık bağlantının adresini alır (`into_make_service_with_connect_info`); aynı makinedeki ya da özel ağdaki bir ters vekilin arkasındaysa `X-Forwarded-For` / `X-Real-IP` kullanılır. Adres, oturumun son kullanıldığı adres olarak saklanır.
- Ayarlara `backups = {keep, every_hours}` eklendi.
- Protokole `suspended` hata kodu eklendi.

Testler: `tests/server.rs` içinde `panel_suspension_users_and_sessions`, `panel_stats_overview`, `panel_backups`.

## 1.6 eklemeleri (karar 0047)

- **Gelişmiş:** Sistem ve Yedekler sayfalarında ham yollar, PID, protokol adı, sunucu günlüğü
  ve geri yükleme komutları varsayılan olarak gizli. Sayfa başlığındaki **Gelişmiş** düğmesi
  açar/kapar; seçim tarayıcıda hatırlanır.
- **Ses süresi:** sunucu sesli odalarda geçen süreyi kaydeder (`voice_sessions`, şema 16;
  birebir aramalar sayılmaz). Genel bakışta "Sesli odalarda geçen süre" grafiği, tabloda
  "Ses (dk)" sütunu, kişi ayrıntısında toplam süre. `GET /api/admin/stats` her güne
  `voice_minutes` ekler; `GET /api/admin/users/{id}` `user.voice_seconds` verir.
- **Duyuru** artık çevrimiçi herkese anında şerit olarak da düşer (`server.announce`).

## 2.0 eklemeleri: güvenlik ve gizlilik (karar 0048 §G)

- **Saklama** sayfası (`#retention`) ve Güvenlik'te passkey kartları (yukarıda).
- **Giriş ekranı:** sunucunun alan adı varsa ve tarayıcı destekliyorsa "Passkey ile giriş
  yap"; iki adımlı kod istenince "Kod yerine passkey kullan".
- **Denetim kaydı:** `retention.update` (saklama süresini değiştirdi), `retention.prune`
  (sunucunun kendisi; silinen mesaj/dosya sayısı), `channel.disappear` (süreli mesajlar),
  `passkeys.android`.
- Uç noktalar (`src/admin_privacy.rs`): `GET/POST /api/admin/retention`,
  `POST /api/admin/passkey/begin` (girişten önce), `POST /api/admin/login` artık
  `passkey: {challenge, credential}` alır (parolasız ya da kod yerine),
  `GET/POST /api/admin/passkeys`, `POST /api/admin/passkeys/finish`,
  `DELETE /api/admin/passkeys/{id}`, `POST /api/admin/passkeys/android`;
  `GET /.well-known/assetlinks.json`.

## 2.0 topluluk sayfaları (karar 0048 §D)

Ayrıntılar: [TOPLULUK.md](TOPLULUK.md). Uç noktalar: [PROTOCOL.md §26.7](../protokol/PROTOCOL.md).
Menüde **Topluluk** grubuna Karşılama, Otomatik moderasyon ve Ödüller; **Sunucu** grubuna
Mesaj kalıpları ve Keşif eklendi. Kaydet düğmesi uzun sayfalarda altta sabit durur.

### Karşılama (`#welcome`)
Karşılama adımları anahtarı (yalnızca açıldıktan sonra katılanlar görür), “Kuralları kabul
etmeden yazamasın” (Güvenlik sayfasındaki doğrulama ayarını değiştirir), ilgi alanı rolleri
(simge, açıklama, kaç kişide olduğu; yönetim izni olan ve sizden yüksek roller seçilemez;
“en çok N rol”), kendini tanıt kanalı, karşılama mesajı (gönderilmesin / kanala / özelden;
`{kişi}`, `{sunucu}`, `{kanal}`). Sağda yeni üyenin göreceğinin canlı önizlemesi ve
karşılamayı henüz bitirmemiş üye sayısı. Denetim: `welcome.settings`.

### Otomatik moderasyon (`#automod`)
Varsayılan kapalı. Üstte ana anahtar; göstergeler (son 7 günde engellenen, açık kural,
muafiyet). Yedi kural kartı: küfür süzgeci (hazır liste, sunucunun kelimeleri, izin verilen
kelimeler), davet/reklam bağlantıları, bağlantı yasağı (kanal seçimi), yeni üye bekleme
süresi, toplu etiketleme, tekrar ve hızlı mesaj, büyük harf seli. Her kartta “Engelledikten
sonra”: kişiyi uyar, yöneticilere bildir, susturma süresi. Muaf roller ve kanallar, kayıt
kanalı. Altta son 100 engellenen mesaj. Denetim: `automod.settings`, her olay
`automod.block` (yapan: Sunucu).

### Ödüller (`#rewards`)
Kural listesi (ölçü, eşik, rol, altına düşünce geri alınır mı, haber, kaç kişiye verildi),
**Ödül ekle/düzenle** penceresi (ölçü, oyun ve rütbe kısayolları, eşik, rol, geri alma,
haber verme), **Şimdi uygula**, silme (verilen roller kalır). Yönetim izni olan roller
listelenmez. Denetim: `reward.settings`, `reward.delete`, `reward.give`, `reward.take`.

### Mesaj kalıpları (`#templates`)
Sunucu kalıpları: ad (`/snippet ad`), metin, son düzenleyen; ekle, düzenle, sil. Uygulamanın
yöntemlerini kullanır (`/api/admin/rpc` → `template.*`, `scope: "server"`). Denetim:
`template.create|update|delete`.

### Keşif (`#discovery`)
Listede görün anahtarı ve durum (son bildirim, ne zamandan beri listede, adres, hata),
kategori, diller (en çok 5), etiketler (en çok 8), kısa açıklama (300), gelişmiş: dizin
adresi. Sağda uygulamadaki kartın önizlemesi. Kaydet dizine hemen bildirir. Alan adı/HTTPS
yoksa uyarı. Sunucu dizin kipindeyse altta **Dizin yönetimi**: kayıtlı sunucular (gizle,
öne çıkar, yasakla, sil) ve şikâyetler (sonuçlandır, reddet). Denetim:
`discovery.settings`, `directory.entry`, `directory.report`.

### Etkinlikler (`#events`)
Oluştururken **Tekrar** (her gün/hafta/ay, aralık, tekrar sayısı ya da son tarih).
Tekrarlayan etkinlikler listede “🔁 Her hafta, 10 kez · 3/10” rozetiyle görünür; düzenleme,
iptal ve silme “Yalnızca bu tekrar / Bu ve sonraki tekrarlar / Serinin tamamı” sorar
(uygulamanın `event.*` yöntemleri `/api/admin/rpc` üzerinden).

Sunucu tarafı: `src/admin_community.rs` (uç noktalar), `src/api_community.rs`,
`src/community.rs`, `src/directory.rs`; şema 19.

## 2.0 botlar ve geliştiriciler (karar 0048 §F)

Ayrıntılar: [BOT-MAGAZASI.md](BOT-MAGAZASI.md), [LUA.md](LUA.md). Uç noktalar:
[PROTOCOL.md §29](../protokol/PROTOCOL.md). Menüde **Eğlence ve araçlar** grubuna Mağaza ve
Betikler eklendi.

### Mağaza (`#store`, katalog `#store?catalog`)
- **Hazır botlar:** altı kart (Seviye, Haber Beslemesi, Duyuru Zamanlayıcı, Çekiliş ve Kura,
  Moderasyon Yardımcısı, Sayaç ve İstatistik): açıklama, komutlar, kullandığı yetkiler,
  **Ekle** / **Kapat** (onaylı; ayarlar ve veriler kalır) ve **Ayarlar**. Ayarlar penceresi
  sunucunun verdiği şemadan çizilir (sayı, metin, seçim, kanal, rol, saat, tarih, günler,
  liste); üstünde botun durumu: seviye sıralaması ve “Geçmiş mesajlardan başlat / XP'yi
  sıfırla”, beslemelerin son denetimi ve **Şimdi denetle**, süren çekilişler ve **Şimdi
  bitir**, son 50 uyarı (silme), her duyurunun sıradaki zamanı ve **Şimdi gönder**.
  Altta “Sunucuda zaten var”: anket, hatırlatıcı, zar, karşılama, rol ödülleri, otomatik
  moderasyon.
- **Topluluk kataloğu:** üçüncü taraf uyarısı, arama, kartlar (geliştirici, “Üçüncü taraf”,
  komutlar, yetkiler, ana sayfa ve kaynak kodu), **Ekle** → yetkileri ve kanal seçimini
  gösteren onay → anahtar, webhook adresi ve kurulum notu bir kez gösterilir. Kurulan
  topluluk botları listesi. Dizin kipinde altta **Katalog yönetimi** (onayla, reddet, gizle,
  sil). Katalog alınamazsa “Yeniden dene”.
- Denetim: `store.*`, `catalog.install`, `catalog.review`.

### Betikler (`#scripts`, yalnızca sahip)
Solda betik listesi (açık/kapalı, satır, hata sayısı) ve sınırlar; sağda düzenleyici: ad,
satır numaralı kod alanı (Tab iki boşluk, Ctrl+S kaydeder), betiğin kaydettikleri (olaylar,
komutlar, zamanlayıcılar) ya da yükleme hatası, izinler (verebileceği roller, izin verilen
siteler), Kaydet, Sil (adı yazılarak), açık/kapalı anahtarı. **Dene:** olay türü ve örnek
değerle kuru çalıştırma; yapacakları listelenir. **Günlük:** son 300 satır, Yenile, Temizle.
Yöneticiler sayfayı açınca “Betikleri yalnızca sunucu sahibi yönetebilir” görür.
Denetim: `script.*`.

### Botlar ve webhook'lar (`#bots`)
Her botun satırında yetkileri (“hepsi (2.0 öncesi bot)” ya da liste) ve kökeni: **Mağaza**,
**Betik** (bunlar için yalnızca “Yönet” düğmesi; anahtar ve silme yok) ya da **Topluluk botu ·
üçüncü taraf** (kaynak kodu bağlantısı). Kalkan düğmesi **Yetkiler** penceresini açar: on bir
yetki onay kutusu ve okuyabileceği kanallar. Bot oluşturma penceresinde “Yetkiler” bölümü
(varsayılanlar işaretli). Denetim: `bot.scopes`.

Kalem düğmesi adını değiştirir (5.1): kullanıcı adı (sohbette görünen) ve görünen ad. Anahtar ve webhook
adresi aynı kalır. `POST /api/admin/bots/{id}/name`, `POST /api/admin/webhooks/{id}/name`.

Sunucu tarafı: `src/admin_store.rs` (uç noktalar), `src/api_store.rs`, `src/api_scripts.rs`,
`src/scripts.rs`, `src/catalog.rs`; şema 24.

## Güvendeyim (`#guvendeyim`, 3.1)

Karar [0051 §A](kararlar/0051-surum-3-1-kapsami.md) · Ayrıntılar: [YAKINDAKILER.md](YAKINDAKILER.md#2-güvendeyim)

"Sunucu" grubunda. Deprem, sel, yangın gibi bir durumda üyelere "Güvende misiniz?" diye sorulur.

- **Yoklama başlat:** başlık (100), isteğe bağlı not (300: bölge, toplanma yeri), süre (siz
  bitirene kadar, 1 saat, 6 saat, 1 gün, 3 gün, 7 gün). Aynı anda tek yoklama; süren varken düğme
  kapalı. Başlayınca uygulamayı açık olan herkese hemen gösterilir.
- **Süren yoklama:** üç kutu (Güvende / Yardım lazım / Yanıtlamadı, yüzdeleriyle), renkli çubuk,
  yanıt tablosu (önce "yardım lazım"; kişi, yanıt, not, saat, konum). İnternetsiz gelen yanıtta
  "Yakındakiler · N aktarma" etiketi. Konum, OpenStreetMap'te açılan bir bağlantıdır (±doğruluk).
  "Yanıtlamayanlar" açılır listesi (en çok 300 ad, sayı tam). Sayfa açıkken 10 saniyede bir
  yenilenir (pencere açıkken ve sekme arka plandayken yenilemez).
- **Yoklamayı bitir:** onay sorar; sonra yanıt verilemez, internetsiz verilmiş olanlar yine gelir.
- **Önceki yoklamalar:** son 20; "Ayrıntı" ile aynı görünüm (`#guvendeyim?id=…`).
- Panel uygulamaların yöntemlerini kullanır (`safety.*`, `POST /api/admin/rpc`); panele giren sahip
  ya da yönetici olduğu için konumları görür. Denetim kaydı: `safety.start`, `safety.end`.
