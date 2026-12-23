# Tur 14: oyun uyarıları, sunucu kimliği, profesyonel yönetim paneli (1.5.0)

Karar: [0046](kararlar/0046-oyun-uyarilari-sunucu-kimligi-panel.md) · Durum: Tamamlandı (1.5.0)

| # | İş | Kim | Durum |
|---|---|---|---|
| 1 | Sunucu kimliği: sunucu tarafı (ayarlar, resim işleme, ServerInfo, `server.updated`, panel API'si) | ana oturum | Tamam (d5523e1) |
| 2 | Yönetim paneli baştan: tasarım, pano, kullanıcılar, Marka ve eksik sayfalar (+ gereken sunucu API'leri) | geliştirici | Tamam (birleştirildi; ayrıntı [PANEL.md](PANEL.md)) |
| 3 | Oyun uyarıları: sunucu (`game.alert`, çevrimdışına özel mesaj + telefon, bekleme hatırlatması) | ana oturum | Tamam (c1a6408) |
| 4 | Oyun uyarıları: uygulama (şerit, ses, sistem bildirimi, "Masan bekliyor" göstergesi, ayar) | ana oturum | Tamam (0427eba) |
| 5 | Sunucu kimliği: uygulama (sunucu simgesi, afiş, ana sayfa, giriş ekranı, sekme simgesi) | ana oturum | Tamam (0427eba) |
| 6 | Belgeler (PROTOCOL, site), detay kontrolü, bağımsız inceleme, testler, 1.5.0 paketleri | ana oturum | Tamam |

## Uygulanırken netleşenler

- **Bekleyen masa:** karardaki "kendiliğinden kapanmaz" şöyle uygulandı: masayı açan bağlıyken
  masa açık kalır; bağlantısı yoksa eskisi gibi 30 dakika hareketsizlikte kapanır (sunucu
  yeniden başlayınca masalar zaten gider; sahibi gitmiş masalar lobide birikmesin diye).
- **Çevrimdışı not sıklığı:** aynı masa için aynı kişiye en çok 10 dakikada bir özel mesaj
  (süresiz oyunda her hamlede not düşmesin).
- **Uyarılar sunucuda tek yerden çıkar:** her masa yayınında önceki hâliyle karşılaştırılır
  (oturan, durum, sıra), böylece botların, sürenin ve dış oyunların değişiklikleri de uyarı üretir.
- **Davet uyarısı** yalnızca özel masalarda (`@kişi`); kanal masalarında kart zaten kanalda.
- **"Masan bekliyor"** geniş ekranda üst çubuğun boş ortasında, zil simgesinin solunda;
  telefonda üst çubuğun altında. Uygulama açılınca açık masalar hemen yüklenir.
- **Web sekmesi:** sekme başlığı sunucu adını, simgesi sunucu logosunu gösterir (sayfa
  sunucudan gelirken yerleştirilir).
- **Tanıtım turu** ilk adımında sunucunun logosunu ve karşılama metnini kullanır.

## Detay kontrolü (DETAY-KONTROL.md)

- **Durumlar:** masa yokken gösterge çıkmaz; panelde boş, yükleniyor, hata durumları her sayfada var (geliştirici raporu, PANEL.md). Askıdaki hesap giriş yapınca gerekçe ve bitiş tarihiyle Türkçe bir cümle görür.
- **Ekranlar:** şerit ve gösterge masaüstünde (1600) ve telefonda (390) denendi. Şerit artık üst çubuğun altında, uzun başlık iki satıra iner. Panelin her sayfasının masaüstü, telefon, açık ve koyu görüntüsü alındı.
- **Erişilebilirlik:** şerit ve gösterge "azaltılmış hareket"te kıpırdamaz. Göstergenin ipucu var, dokunma alanı büyütüldü, kapatma düğmesi tam boy. Panelde pasif düğmeler okunur renge geçti.
- **Canlı kullanım:** sayfa yenilenince açık masalar hemen yüklenir. Çevrimdışı not 10 dakikada bir sınırlı. Davet uyarısı geldiğinde aynı davetin özel mesaj bildirimi ayrıca çıkmaz.
- **Metin:** davet kartı "karta dokun" yerine "gel, birlikte oynayalım" (masaüstünde dokunma yok). Askı mesajı uygulamanın diliyle "sen" diye konuşur.
- **Yan etkiler:** PROTOCOL (§9.2, §20.2, §23), OYUN-API, PANEL.md, site (TR+EN: sunucu kimliği, yönetim paneli, oyun uyarıları, yol haritası, panel görseli) güncellendi. Testler: sunucu kimliği, oyun uyarıları, askıya alma, istatistik, yedekler.
- **Son bakış:** bağımsız tasarım incelemesi yapıldı. Bulgular düzeltildi ya da aşağıya yazıldı. `flutter analyze`, tüm Rust testleri ve clippy temiz.

### İncelemede çıkıp bilerek bırakılanlar
- Paneldeki ve uygulamadaki saatler aynı kaynaktan ve tarayıcının saat dilimiyle gösteriliyor. İncelemedeki 3 saatlik fark, ekran görüntülerinin farklı saat dilimli tarayıcılarda alınmasından.
- Panel yöneticiye "siz" diye konuşuyor (önceki turlardan beri böyle). Uygulama kullanıcıya "sen" diyor.
- "Arkadaşlarını çağır" kutusu deneme sunucusunda 127.0.0.1 gösteriyor. Alan adı olan sunucuda alan adı çıkar; alan adı yoksa zaten ayrı bir uyarı var.
- Paneldeki ham yollar ve komutlar (yedek klasörü, geri yükleme adımları) şimdilik açıkta. "Gelişmiş" bölmesi sonraki tura.
- Ses dakikası grafiği yok: sunucu ses süresini kaydetmiyor.
- Duyuru herkese özel mesaj ve telefon bildirimi olarak gidiyor. Uygulamada canlı duyuru şeridi sonraki tura.
