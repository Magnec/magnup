# 0044: Oyunlar profesyonel olsun (Tur 12)

**Durum:** Kabul edildi · **Tarih:** 2026-12-20

## Bağlam

1.3.0'daki oyunlar çalışıyor ama proje sahibinin sözüyle "hiç profesyonel değil, öylesine
yapılıp geçilmiş": ekranlar çok basit, oyun oynarken konuşulamıyor, web yönetim panelinde
oyunları yönetecek ekran yok. "Basit olmayacak asla, her adımı düşün, UI ve UX profesyonel
olmalı."

## Proje sahibinin seçimleri

| Konu | Seçim |
|---|---|
| Görsel yön | **Gerçekçi masa:** ahşap tavla, yeşil çuha okey masası, gerçek ıstaka, ağır taşlar, ışık ve gölge |
| İletişim | **Masa sohbeti** (oyuncu / izleyici), **masada sesli konuşma**, **hızlı tepki ve hazır sözler** |
| Deneyim | **Süre ve saat**, **animasyon ve ses**, **puan / lig / rütbe**, **geçmiş ve tekrar izleme** |
| Yönetim paneli | **Oyun ayarları**, **canlı masalar**, **bilgi yarışması soruları**, **istatistik ve dış oyunlar** |

## Karar

Tasarım dili ve ayrıntılı bileşen listesi [OYUN-TASARIM.md](../OYUN-TASARIM.md)'de; iş
planı [TUR-12.md](../TUR-12.md)'de. Özet:

- **Masa ekranı** baştan: tam ekran oyun odası (loş oda ışığı, masa malzemesi), oyuncular
  masanın etrafında avatar + ad + rütbe + süre halkası + konuşma göstergesiyle oturur.
  Masaüstünde sağda Sohbet / Hamleler / İzleyiciler paneli, telefonda alttan açılan sayfa.
- **Tahtalar** gerçekçi: ahşap damarlı tavla ve 3B zar, çuha masada iki katlı ıstaka ve
  sürükle-bırak taşlar, açık lisanslı (BSD) vektör satranç taşları ve sürükle-bırak.
  Her hamle animasyonlu ve sesli (sesler projede sentezlenir, lisans sorunu yok).
- **Süre:** satrançta saat (1+0, 3+2, 5+0, 10+0, 15+10, süresiz); tavla/okey/XOX'ta hamle
  süresi (varsayılan 45/30/20 sn). Süre biterse bilgisayar hamle yapar; üst üste 3 kez
  dolarsa oyuncu çekilmiş sayılır. Satrançta süre biten kaybeder.
- **Puan:** oyun başına ELO (başlangıç 1200; ilk 30 oyunda K=32, sonra 16; çok kişilikte
  ikili karşılaştırmaların ortalaması). Rütbeler: Çaylak < 1000 ≤ Bronz < 1150 ≤ Gümüş
  < 1300 ≤ Altın < 1450 ≤ Platin < 1600 ≤ Elmas < 1800 ≤ Usta. Haftalık lig: pazartesiden
  beri kazanılan puan. Bilgisayara karşı oyunlar puanı değiştirmez.
- **Geçmiş ve tekrar:** her oyun hamle hamle (izleyici görünümü) saklanır; profilde ve
  Oyunlar sekmesinde son oyunlar, biten oyun oynat/durdur/ileri/geri ile izlenir.
- **Sohbet:** masaya özel, sunucu belleğinde (masa kapanınca silinir), oyuncu ve izleyici
  sekmeleri; engellenen kişiler gizlenir; satır başına 300 karakter, hız sınırlı.
- **Sesli konuşma:** masaya özel sesli oda (`game:<masa>`), yalnızca oyuncular konuşur,
  izleyiciler dinleyebilir. Masa bir sesli odada açıldıysa o oda kullanılır.
- **Hızlı tepkiler:** 8 emoji + 8 hazır söz, oyuncunun koltuğunun üstünde balon; kişi başına
  2 sn'de bir.
- **Yetkiler:** yeni bitler `GAMES` (29, @everyone: masa açma/oynama) ve `MANAGE_GAMES`
  (30, Moderatör: masayı kapatma, oyuncu çıkarma).
- **Yönetim paneli → Oyunlar:** ayarlar (oyunları aç/kapat, süreler, bilgisayar oyuncusu,
  kişi başı masa sınırı, dış oyun politikası), canlı masalar (izle, kapat, çıkar), bilgi
  yarışması (kategori/soru ekle-düzenle-sil, CSV içe/dışa aktar), istatistik (günlük oyun
  grafiği, en çok oynananlar, skor tablosu sıfırlama), dış oyunlar (onay bekleyenler,
  onayla/kaldır).

## Sonuçları

- Veritabanı şeması 14 (puanlar, oyun kayıtları, sorular, dış oyun onayı).
- Dış oyunlar varsayılan olarak **yönetici onayıyla** yayına girer (1.3.0'da anında
  giriyordu); panelden "herkese açık" yapılabilir.
- Sürüm 1.4.0.
