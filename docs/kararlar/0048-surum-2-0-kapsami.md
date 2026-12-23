# 0048: Sürüm 2.0 kapsamı

**Durum:** Kabul edildi · **Tarih:** 2026-12-21 · **Sürüm:** 2.0.0

## Bağlam

Proje sahibi (1.6.0 sonrası, eksik özellik listesi üzerine):

> "1 deki her şey yapılsın masaüstü güncelleme bildirimi olsun 3, 4, 5, 6 her şeyi yapalım ve
> dokümante edelim her şeyi proje içinde ve sitede ayrıca sitede bir changelog sayfası olsun.
> birde sitede url yönetim değil de dashboard olsun tüm url'ler ingilizce olsun lütfen sormak
> istediğin her şeyi sor kod yazmadan önce"

Ayrıca (1.6.0 sonrası): "/oper ad ekler misin … bazı sunucularda oper şifresi olmadan da
giriliyor" → yapıldı, bu sürümle çıkar.

Sorulara cevaplar:

| Soru | Cevap |
|---|---|
| Sürümleme | Hepsi tek sürümde: **2.0.0** |
| Eski Türkçe adresler | **Tamamen kaldırılsın** (yönlendirme yok) |
| Panel içi adresler | İngilizce (`/dashboard#users` …) |
| Changelog | `/changelog`, Türkçe + İngilizce, 1.0'dan bugüne; kaynağı `CHANGELOG.md` |
| Masaüstü güncelleme | Haber verir, tek tıkla indirip kurar |
| Sunucu keşfi | magnup.com'da merkezi liste; sahip panelden katılır |
| Sesli odada kayıt | **Hiç olmasın** (listeden çıktı) |
| Yeni oyunlar | Pişti, batak, 101 okey, King, dama (hepsi) |
| Turnuva | Eleme, lig ve İsviçre usulü (üçü de) |
| Bot mağazası | Sunucunun içinde hazır botlar + magnup.com'da topluluk kataloğu |
| Lua betikleri | Yalnızca sunucu sahibi, kapalı kutuda |
| Süreli mesajlar | Özel mesajlarda ve kanallarda |
| Passkey | Web uygulaması, yönetim paneli, Android |
| Mesaj saklama | Varsayılan süresiz; sahip panelden ayarlar |
| Rol ödülleri | Mesaj sayısı, oyun puanı/rozeti, üyelik süresi, seste geçen süre |
| Otomatik moderasyon | Varsayılan kapalı; sahip panelden açar |

## Karar

### A. Küçük işler (listede 1)
- `/oper ad` (parolasız oper girişi) — yapıldı.
- Bot "yanıt vermedi" satırında **Tekrar dene**; satrançta **"Ön hamle"** yazısı; tekrar izlemede
  kimin terk ettiği; okey araç simgeleri 44 px; panel Komutlar sayfası telefonda kart; aynı mesaj
  grubunda "bu cihaz eklenmeden önce" notu tek satır; webhook kartında metin satırı kartın
  özetiyse gösterilmez.
- **IRC'de eski geçmiş:** yukarı kaydırınca 500 satırdan eskisi yüklenir (çekirdekteki
  `loadOlder`; ağ CHATHISTORY destekliyorsa ondan).
- Uygulama ilk açılışta ekranın %80'i kadar (en az 1280×800) açılır, sonra son boyutu hatırlar.

### B. Masaüstü güncelleme bildirimi
- Uygulama günde bir kez `https://magnup.com/download/versions.json`'ı okur. Yeni sürüm varsa
  üstte şerit: "Magnup X.Y.Z çıktı · Neler yeni · Güncelle".
- **Güncelle:** `.deb` indirilir (ilerleme gösterilir), SHA-256 `versions.json`'daki ile
  karşılaştırılır, `pkexec apt-get install -y ./dosya.deb` ile kurulur (sistem parolası sorulur),
  uygulama kendini yeniden açar. pkexec yoksa dosyayı İndirilenler'e koyup kurma komutunu gösterir.
- Ayarlar → Hakkında: "Güncellemeleri denetle" ve "Otomatik denetle" anahtarı.
- Android Google Play'den / imzalı APK'dan güncellenir; web her zaman günceldir.

### C. Adresler İngilizce, changelog
- **Site:** `/install` (kurulum betiği), `/download/` (paketler, `versions.json`), `/protocol`,
  `/game-api`, `/encryption`, `/bots` (TR) ve `/en/bots` (EN), `/changelog` (TR) ve
  `/en/changelog` (EN), `/sdk/`. Eski adresler (`/kur`, `/indir`, `/protokol`, `/oyun-api`,
  `/sifreleme`, `/botlar`) kaldırılır.
- **Sunucu:** yönetim paneli `/dashboard` (eski `/yonetim` kalkar); panel içi sayfalar
  `#overview`, `#users`, `#channels`, `#roles`, `#invites`, `#reports`, `#games`, `#commands`,
  `#bots`, `#events`, `#radio`, `#rules`, `#files`, `#backups`, `#system`, `#audit`, `#security`,
  `#mail`, `#brand`, `#settings`, `#automod`, `#rewards`, `#welcome`, `#discovery`, `#retention`,
  `#scripts`, `#store` … (yazılar Türkçe kalır).
- **Changelog:** depoda `CHANGELOG.md` (TR) ve `CHANGELOG.en.md` (EN), 1.0.0'dan 2.0.0'a her sürüm:
  tarih, öne çıkanlar, ayrıntılar. Site sayfaları bunlardan üretilir; uygulamadaki "Neler yeni"
  bağlantısı buraya gider.

### D. Sohbet ve topluluk (listede 3)
- **Sunucu keşfi:** sunucu sahibi panelde (Keşif) "Listede görün"ü açar: kategori, diller,
  etiketler, kısa açıklama (marka bilgileri kullanılır). Sunucu kendini merkezi dizine bildirir
  (imzalı, saatte bir canlılık); dizin `chat.magnup.com` üzerinde çalışan magnupd'nin
  `directory` kipidir (`/api/directory`). Uygulamada **"Sunucu keşfet"**: arama, kategori,
  çevrimiçi/üye sayısı, logo ve afiş, "Katıl". Kötüye kullanım için dizinde şikâyet ve gizleme.
- **Ekran paylaşımında ses** (masaüstü ve tarayıcı; destekleyen platformlarda) ve **gürültü
  engelleme** ayarı (tarayıcının/WebRTC'nin noise suppression + yankı engelleme; Ayarlar → Ses).
- **Tekrarlayan etkinlikler:** her gün/hafta/ay, bitiş tarihi ya da tekrar sayısıyla; tek bir
  tekrarı iptal etme ya da değiştirme.
- **Mesaj kalıpları:** kişisel kalıplar (yalnızca ben) ve sunucu kalıpları (yöneticiler tanımlar);
  yazma kutusunda kısayol ve `/kalıp` komutu.
- **Otomatik moderasyon** (panel → Otomatik moderasyon, varsayılan kapalı): küfür süzgeci (Türkçe
  liste + sunucunun kelimeleri, harf oyunlarını yakalar), davet/reklam bağlantısı, bağlantı yasağı
  (kanal bazında), yeni üyeye bekleme süresi, toplu etiketleme, tekrar/spam, büyük harf seli.
  Eylemler: mesajı engelle/sil, uyar, sustur (süreli), yöneticilere bildir. Kanal ve rol muafiyeti.
  Her eylem denetim kaydına yazılır.
- **Rol ödülleri** (panel → Ödüller): mesaj sayısı, oyun puanı/rütbesi, üyelik süresi, seste geçen
  süre eşiklerine ulaşana rol kendiliğinden verilir; kişiye bildirim; geri alınabilir mi seçeneği.
- **Hoş geldin akışı** (panel → Karşılama): yeni üyeye kurallar (kabul etmeden yazamaz seçeneği),
  rol seçimi (ilgi alanı rolleri), "kendini tanıt" kanalı, karşılama mesajı (kanala ya da özelden).

### E. Oyunlar (listede 4)
- **Yeni oyunlar:** pişti, batak (eşli/tek), 101 okey, King, dama (Türk daması). Mevcut oyun
  çatısıyla (sunucuda kurallar, saat, botlar, puan/rütbe, tekrar izleme, gerçekçi çizim).
- **Turnuvalar:** eleme, lig, İsviçre usulü. Kayıt süresi, oyun türü ve ayarları, ödül rolü;
  masalar kendiliğinden açılır, gelmeyen hükmen kaybeder, eşleşme ağacı/puan tablosu canlı.
  Yöneticiler ve (izin verilirse) üyeler turnuva açar.
- **Oyuna çağır:** kişinin profilinden ve kişi menüsünden doğrudan özel masa.
- **Seyirci sohbeti ve masada ses:** seyircilerin ayrı sohbeti (oyuncular isterse görür),
  masada sesin aç/kapa ve konuşanı gösterme iyileştirmeleri.

### F. Botlar ve geliştiriciler (listede 5)
- **Bot mağazası** (panel → Mağaza): sunucunun içinde çalışan hazır botlar — moderasyon yardımcısı,
  karşılama, hatırlatıcı, anket, RSS/haber, radyo duyuru, sayaç/istatistik, bilgi yarışması sunucusu.
  Tek tıkla eklenir, ayarları formla yapılır. **Topluluk kataloğu:** magnup.com dizininde
  geliştiricilerin botları (ad, açıklama, kaynak adresi, gereken izinler); panelden "Ekle" bot
  hesabını oluşturup belirteci gösterir.
- **Lua betikleri** (panel → Betikler, yalnızca sahip): sunucunun içinde kapalı kutuda; olaylar
  (mesaj, katılma, komut, zamanlayıcı), komut tanımlama, mesaj gönderme, kart/düğme; dosya ve ağ
  erişimi yok; çağrı başına zaman ve bellek sınırı; hata günlüğü panelde.
- **Botlara yeni yetkiler:** tepki ekleme, kanal açma/düzenleme, rol verme/alma (izinle sınırlı).
- Belgeler: BOT-API (TR+EN) güncellenir; yeni `LUA.md` / `LUA.en.md`; sitede `/bots`, `/lua`.

### G. Güvenlik ve gizlilik (listede 6)
- **QR ile güvenlik numarası:** Android'de kamera ile karşı tarafın QR'ını okuyup doğrulama.
- **Oturum onarımı:** çözülemeyen bir zarf gelince cihaz yeni oturum kurar ve gönderene "yeniden
  gönder" ister (Signal'deki gibi); kullanıcı "Bu mesaj açılamadı, yeniden isteniyor" görür.
- **Süreli mesajlar:** özel mesajda iki taraftan biri, kanalda yönetici açar: 5 dk, 1 saat, 1 gün,
  1 hafta. Süre dolunca sunucudan ve cihazlardan silinir; konuşmada süre simgesi.
- **Passkey / donanım anahtarı** (WebAuthn): web uygulaması, panel ve Android'de giriş ve iki adımlı
  doğrulama; Linux masaüstünde parola + kod devam eder.
- **Mesaj saklama süresi:** panel → Saklama: sunucu geneli ve kanal bazında 30 gün, 90 gün, 1 yıl,
  süresiz (varsayılan). Sabitlenmiş mesajlar silinmez; dakikalık işte silinir; denetim kaydına
  yazılır.

### H. Belgeler ve site
Her özellik proje içinde belgelenir (ilgili `docs/*.md`, `PROTOCOL.md`, `PANEL.md`) ve sitede
(TR+EN) anlatılır; site sayfaları belgelerden üretilir.

## Sonuç

Sürüm **2.0.0**. İş planı ve durum: [TUR-16.md](../TUR-16.md).

## Ek kararlar (birleştirme sırasında, kullanıcıya soruldu)

| Soru | Karar |
|---|---|
| Sunucu keşif dizini nerede çalışsın? | chat.magnup.com üzerinde; 2.0 güncellemesiyle dizin modu açılır. |
| Liste sitede de görünsün mü? | Evet: magnup.com/servers (TR) ve /en/servers (EN), dizinden canlı okunur. |
| Android passkey parmak izi | Koda yazılmaz; sahip panelden girer (Güvenlik → Android uygulaması). |
