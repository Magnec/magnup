# Detay kontrol listesi

Proje sahibi (2026-12-20): "ince detayları her zaman düşünelim."

Her tur bitmeden bu liste madde madde geçilir. Sonuç tur belgesindeki "Detay kontrolü"
bölümüne yazılır: geçenler kısaca, geçmeyenler nedeniyle birlikte "Açık kalanlar"a.

## 1. Durumlar
- [ ] **Boş:** hiç veri yokken ne görünüyor? Kullanıcıya ne yapacağını söylüyor mu (bir düğme, bir cümle)?
- [ ] **Yükleniyor:** iskelet ya da gösterge var mı? Ekran zıplıyor mu?
- [ ] **Hata:** bağlantı koptu, sunucu reddetti, izin yok: anlaşılır Türkçe bir cümle ve bir çıkış yolu var mı?
- [ ] **Uç değerler:** çok uzun ad/metin, tek kişi, çok kişi (8+), sıfır, çok büyük sayı.
- [ ] **Giriş yapılmamış / yetkisiz:** düğmeler gizli mi, yoksa basınca ne olacağı açık mı?

## 2. Ekranlar
- [ ] **Telefon dikey (390 × 844):** taşma, harf ortasından kırılan kelime, kesilen yazı yok.
- [ ] **Telefon yatay ve tablet (1024 × 768).**
- [ ] **Masaüstü (1280 ve 1440 genişlik).**
- [ ] **Android:** durum çubuğu ve alt gezinme çubuğuyla çakışma yok (SafeArea), klavye açılınca alan kapanmıyor.
- [ ] Geniş ekranda boşa kalan alan yok; dar ekranda sıkışan alan yok.

## 3. Erişilebilirlik
- [ ] Yazı karşıtlığı en az 4.5:1 (büyük yazı 3:1).
- [ ] Dokunma alanı en az 44 × 44 px.
- [ ] Her düğmenin ekran okuyucu etiketi ya da ipucu (tooltip) var.
- [ ] Klavyeyle kullanılabiliyor (Tab sırası, Enter, Esc), odak görünüyor.
- [ ] "Azaltılmış hareket" açıkken animasyonlar kısalıyor.
- [ ] Bilgi yalnızca renkle verilmiyor.

## 4. Canlı kullanım
- [ ] Bağlantı kopup gelince ekran doğru duruma dönüyor.
- [ ] Aynı hesap iki cihazdaysa ikisi de tutarlı.
- [ ] Zamanlayıcılar (süre, sayaç) doğru ve sekme arka plandayken bozulmuyor.
- [ ] Bilgisayar oyuncular ya da botlar devredeyken akış bozulmuyor.
- [ ] Hız sınırları ve çift tıklama: aynı işlem iki kez gitmiyor.

## 5. Metin
- [ ] Türkçe yazım ve noktalama doğru; aynı şeye her yerde aynı ad (ör. "masa", "sunucu").
- [ ] Platforma uygun ipucu (telefonda klavye kısayolu anlatılmaz).
- [ ] Eskimiş bilgi yok ("yakında" denen şey çıktıysa metin güncellendi).
- [ ] İngilizce karşılığı gereken yerlerde (site, protokol) güncellendi.

## 6. Yan etkiler (bir özellik eklendiğinde ya da değiştiğinde)
- [ ] `docs/`: tur belgesi, karar, gerekirse açık sorular.
- [ ] `protokol/PROTOCOL.md` ve `docs/OYUN-API.md`.
- [ ] **magnup.com:** özellik listesi, yol haritası, SSS, gizlilik metni (yeni veri saklanıyorsa), ekran görüntüleri. Türkçe ve İngilizce.
- [ ] Yönetim paneli: ayarı ya da yönetimi gerekiyorsa orada.
- [ ] İzinler ve roller: yeni işlem bir izne bağlı mı?
- [ ] Testler: sunucu kuralı değiştiyse testi var.
- [ ] Sürüm numarası ve paketler.

## 7. Son bakış
- [ ] Değişen her ekranın telefon ve masaüstü görüntüsü alındı, gözle bakıldı.
- [ ] Ekran görüntüleri üzerinden bağımsız tasarım incelemesi (ayrı geliştirici); P1 bulguları düzeltildi.
- [ ] `flutter analyze` ve tüm Rust testleri temiz.
