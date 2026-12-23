# Tur 12: profesyonel oyunlar (1.4.0)

Tarih: 2026-12-20 · Karar: [0044](kararlar/0044-oyunlar-profesyonel.md) · Tasarım:
[OYUN-TASARIM.md](OYUN-TASARIM.md) · Durum: Tamamlandı (1.4.0)

Proje sahibinin sözü: "oyunlar hiç profesyonel değil öylesine yapılıp geçilmiş.. ekranlar
profesyonel olsun her konuda, ayrıca oyun oynarken konuşamıyorlar… web dashboardda oyunları
yönetecek ekran yok… basit olmayacak asla, her adımı düşün."

## İş planı

| # | İş | Kim |
|---|---|---|
| 1 | Sunucu: süre/saat, ELO ve rütbe, haftalık lig, oyun kayıtları ve tekrar, masa sohbeti, tepkiler, masa sesli odası, satrançta SAN, oyun ayarları, yeni yetkiler, yönetim API'si, soru veritabanı, dış oyun onayı, şema 14 | Ana çalışma |
| 2 | Ortak oyun takımı (`game_kit.dart`), sesler, oyun odası ekranı (plakalar, panel, tepkiler, ses, sonuç perdesi) | Ana çalışma |
| 3 | Tavla tahtası (ahşap, 3B zar, sürükle-bırak, animasyon) | Ana çalışma |
| 4 | Satranç tahtası (vektör taşlar, sürükle-bırak, saat, SAN hamle listesi, terfi) | Geliştirici |
| 5 | Okey masası (çuha, iki katlı ıstaka, sürükle-bırak dizme, çekme/atma animasyonu) | Geliştirici |
| 6 | Mini oyunlar (XOX, Taş Kağıt Makas, Zar, Bilgi Yarışması) yeniden | Ana çalışma |
| 7 | Oyunlar sekmesi (lobi), profil oyun geçmişi, tekrar izleyici | Ana çalışma |
| 8 | Web yönetim paneli → Oyunlar | Geliştirici |
| 9 | Bağımsız tasarım incelemesi (ekran görüntüleri üzerinden), düzeltmeler | Geliştirici + ana çalışma |
| 10 | Belgeler, testler, 1.4.0 paketleri | Ana çalışma |

## Ne yapıldı

### Sunucu (magnupd, şema 14)
- **Süre:** satranç saati (1+0 … 30+0, artışlı; süresi biten kaybeder) ve diğer oyunlarda hamle
  süresi (tavla 45, okey 30, XOX/TKM/zar 20 sn varsayılan). Süre dolunca bilgisayar o hamleyi
  oynar; üst üste 3 kez kaçıran çekilmiş sayılır.
- **Puan:** oyun başına Elo (herkes 1200 ile, Gümüş rütbesinde başlar; ilk 30 oyunda K 32, sonra 16); rütbeler
  Çaylak → Bronz → Gümüş → Altın → Platin → Elmas → Usta. Bilgisayarlı oyunlar puanlanmaz.
- **Haftalık lig:** pazartesi 00:00 UTC'den beri; galibiyet 3, beraberlik 1.
- **Kayıt ve tekrar:** her oyunun izleyici görünümü hamle hamle saklanır (en çok 800 kare);
  `game.history`, `game.replay`, `game.profile`.
- **Masa sohbeti ve tepkiler** (`game.chat`, `game.react`), hız sınırlarıyla; masa sesli odası
  (`game:<id>`; kanal sesli ya da sahneyse onun odası).
- **Yönetim:** `GAMES` ve `MANAGE_GAMES` izinleri, `game.close` / `game.kick`, oyun ayarları,
  soru veritabanı (`quiz_questions`), dış oyun onay politikası, `/api/admin/games`.
- Satranç geçmişi artık SAN (`e4`, `Nf3`, `O-O`, `exd8=Q#`).

### İstemci
- Ortak oyun takımı (`game_kit.dart`): ceviz, çuha, fildişi, abanoz; sentezlenmiş sesler;
  hareket süreleri; azaltılmış hareket desteği.
- Oyun odası (`game_screen.dart`, `game_room.dart`): oyuncu plakaları (süre halkası, rütbe,
  konuşma dalgası, tepki balonları), "Sıra sende · 0:24" etiketi, yan panelde Sohbet /
  Hamleler / Masa, telefonda alt sayfa, alt çubukta tepkiler, hazır sözler ve ses (katıl,
  sustur, ayrıl), sonuç perdesi (puan değişimi, rütbe, rövanş, tekrar izle, yeni masa).
- Tavla: ahşap tahta, sürükle-bırak ya da dokun-dokun, yasal hanelerin parlaması, pul kayma ve
  kırılma animasyonu, yuvarlanan zarlar, kullanılan zarın solması, toplama tepsisi.
- Satranç: vektör taşlar (cburnett, BSD), sürükle-bırak, son hamle ve şah vurgusu, terfi seçimi,
  alınan taşlar ve malzeme farkı, beraberlik teklifi bandı, figürinli hamle listesi.
- Okey: çuha masa, iki katlı ıstaka, serbest dizme ve üç sıralama, taş çekme/atma uçuşları,
  bilgisayar hamlelerinin sırayla gösterilmesi, bitirme penceresi.
- Mini oyunlar: XOX (kendini çizen X/O, kazanma çizgisi), Taş Kağıt Makas (birlikte dönen
  kartlar), Zar (çuhada yuvarlanan zarlar), Bilgi Yarışması (süre halkası, renkli cevaplar,
  puan tablosu).
- Lobi: oyun salonu başlığı, kendi tahtasını gösteren oyun kartları, açık masalar (koltuklar,
  puanlar, süre), haftalık lig kürsüsü, puanım, son oyunlarım ve tekrar izleme; masa açma
  penceresinde süre ve kategori; profil kartında oyunlar ve "Oyuna davet et".
- Tekrar izleyici: oynat/durdur, adım, hız, kaydırıcı.

### Web yönetim paneli → Oyunlar
Genel bakış (göstergeler, günlük grafik), canlı masalar (kapat, oyuncu çıkar, sohbet önizleme),
ayarlar, bilgi yarışması soruları (CSV içe/dışa aktarma, toplu silme), sıralama ve sıfırlama,
dış oyunlar (onayla, yayından kaldır, sil).

### Kontroller
- Rust testleri (tüm çalışma alanı) geçti; yeni testler: satranç saati, hamle süresi ve
  çekilme, sohbet/tepki kuralları, bilgisayarlar sırayı geri verince sürenin yeniden başlaması,
  puan/geçmiş/tekrar/yönetim API'si.
- Tarayıcıda iki hesapla tavla, satranç, okey (bilgisayarlarla), XOX, TKM, zar ve bilgi
  yarışması oynandı; masaüstü ve telefon boyutu.
- Ekran görüntüleri üzerinden bağımsız tasarım incelemesi yapıldı; P1 bulguları düzeltildi
  (tavla hane karşıtlığı, okeyde yinelenen At/Bitir, okey sarısının okunurluğu, sıra etiketinde
  kalan süre, XOX'ta X'in görünürlüğü, sonuç perdesinin konumu, telefonda okey plakaları, lobi
  başlıkları).

## Açık kalanlar
- Telefonda okey ıstakasındaki taşlar dar ekranda küçük (15 taş 358 px'e sığıyor); yatay
  ekran ya da kaydırılabilir ıstaka düşünülebilir.
- Satrançta ön hamle (premove) ve ok çizimi yok.
- Tavlada "Geri al / Onayla" adımı yok; her adım hemen sunucuya gider.
- Tekrar izleyicide hamle listesi paneli yok.
- Taş Kağıt Makas ve Bilgi Yarışması kartlarında sistem emojisi kullanılıyor; çizim simgeleri
  ileride.
