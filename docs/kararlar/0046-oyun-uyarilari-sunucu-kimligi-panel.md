# 0046: Oyun uyarıları, sunucu kimliği, profesyonel yönetim paneli

**Durum:** Kabul edildi · **Tarih:** 2026-12-20

## Bağlam

Proje sahibi (1.4.1 sonrası):

> "oyunlarda masa açıp beklediğinde başka bir sayfada olduğunda biri oyuna girince sesli
> uyarı bildirim vs olması lazım ekranda o yok saatlerce bekleyip dururuz. magnup
> sunucusunda discorddaki gibi sunucu logosu background vs oluşturulsun yönetim panelinden
> ayrıca yönetim panelini de profesyonel hale getirelim çok eksiği var.."

Sorulan sorulara cevaplar (hepsi seçildi):

- **Oyun uyarısı ne zaman:** biri masama oturunca; masa dolup oyun başlayınca; başka
  sayfadayken sıra bana gelince; biri beni masaya davet edince.
- **Nasıl:** ekranda şerit + ses; sistem bildirimi; telefona anlık bildirim (uygulama
  kapalıyken); uzun bekleyen masa hatırlatması.
- **Sunucu kimliği:** logo; afiş/arka plan resmi; sunucu rengi; açıklama ve karşılama.
- **Panel:** görünüm baştan; eksik sayfalar; kullanıcı yönetimi; genel bakış panosu.

## Karar

### 1. Oyun uyarıları
- **Sunucu** her uyarıyı `game.alert {id, kind, by?, table}` olayıyla ilgili kişiye gönderir.
  `kind`: `joined` (biri masama oturdu), `ready` (masa doldu, başlatabilirsin), `started`,
  `turn` (sıra sende), `waiting` (masan uzun süredir bekliyor), `invited`.
- **Kişi bağlı değilse** (hiç açık bağlantısı yok) `joined`, `ready`, `started` ve süresiz
  oyunlarda `turn` için sistem hesabından kısa bir özel mesaj bırakılır (`extra.game`) ve
  telefonu uyandırılır (karar 0040'taki yol; içerik Google'a gitmez). Davet zaten özel mesaj
  kartıyla gider.
- **Uygulama** uyarıyı, o masanın ekranında değilsen gösterir: **üstte şerit** (hangi sayfada
  olursan ol; "Masaya git" düğmesi, 12 sn sonra kendiliğinden kapanır), **ses**, uygulama arka
  plandaysa **sistem bildirimi**. Açık bir masan varken her sayfada küçük bir **"Masan bekliyor
  · 1/2"** göstergesi durur.
- **Uzun bekleme:** bekleyen masa 10. ve 30. dakikada masayı açana hatırlatılır ve lobide
  "uzun süredir bekliyor" diye öne çıkar. Masa kendiliğinden kapanmaz (karar gerekirse sonra).
- Ses ve bildirim tercihleri uygulama ayarlarında ("Oyun uyarıları": açık/kapalı, ses).

### 2. Sunucu kimliği (Discord benzeri)
- Ayarlarda `brand = {icon, banner, color, description, welcome}`.
  - **Logo:** kare kırpılır, 512 × 512 PNG; en çok 10 MB yüklenir.
  - **Afiş:** genişliği en çok 1920 px, JPEG; görüntülendiği yerde kırpılarak doldurur.
  - **Renk:** `#RRGGBB`; afiş yoksa onun yerine renk geçişi, vurgu rengi olarak da kullanılır.
  - **Açıklama** (en çok 160 karakter) ve **karşılama** (en çok 600 karakter).
- Herkese açık: `ServerInfo` (`hello` ve `/api/info`) `icon`, `banner`, `color`,
  `description`, `welcome` alanlarını taşır; giriş yapmadan da görünür. Değişince bağlı herkese
  `server.updated {server}` gider.
- Uygulamada: sunucu listesindeki simge, kanal listesinin tepesinde afiş, ana sayfa başlığı,
  giriş ekranı (arka plan + logo + karşılama), davet bağlantısı açılınca; web uygulamasının
  sekme simgesi ve başlığı.
- Panelde **Marka** sayfası: yükle, önizle (sunucu listesi, kanal listesi, giriş ekranı
  önizlemeleri), kaldır.

### 3. Yönetim paneli baştan
- Oyunlar bölümündeki tasarım dili her sayfaya: gerçek simgeler, onay pencereleri (tarayıcının
  `confirm()`'ü yok), boş/yükleniyor/hata durumları, telefon düzeni, klavye ve ekran okuyucu.
- **Genel bakış panosu:** göstergeler ve grafikler (günlük aktif kişi, mesaj, ses dakikası,
  yeni kayıt, depolama), uyarılar (e-posta ayarsız, sertifika, disk, bekleyen şikâyet).
- **Kullanıcılar:** arama, süzme (rol, durum, son görülme), sıralama, sayfalama; kişi detayı
  (profil, roller, oturumlar ve cihazlar, son giriş, mesaj sayısı, şikâyetler, denetim kaydı),
  toplu işlem, **askıya alma** (süreli/süresiz; askıdaki hesap giriş yapamaz, oturumları
  kapanır), parola sıfırlama bağlantısı, oturumları kapatma.
- **Eksik sayfalar:** Marka; Etkinlikler; Radyo; Kurallar ve duyurular; Dosyalar ve depolama
  (en büyük dosyalar, türlere göre kullanım, silme); Yedekler (liste, şimdi yedek al, indir;
  geri yükleme belgeyle anlatılır, panelden yapılmaz); Sistem (sürüm, çalışma süresi, bellek,
  disk, bağlantı sayısı, ses sunucusu, son günlük satırları).
- Panel işi ayrı bir geliştiriciye verilir (proje sahibi daha önce "gerekirse geliştirici oluştur" dedi);
  sunucu kimliğinin sunucu tarafını ve oyun uyarılarını ana oturum yapar.

Sürüm **1.5.0** (protokol ve veritabanı değişir).
