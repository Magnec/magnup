# 0029: Görsel dil: yazı tipi seçimi, mercan vurgu, "Yakında" öğelerinin gizlenmesi

**Durum:** Kabul edildi
**Tarih:** 2026-12-18

## Bağlam
Proje sahibi ekranların "daha profesyonel" olmasını istedi. Seçimleri (2026-12-18):
- Yazı tipi: "kullanıcı seçebilse nasıl olurdu?" → kullanıcı seçer.
- Vurgu rengi: mercan.
- Henüz yapılmamış özellikler: gizlensin.

## Karar
- **Yazı tipi seçilebilir** (Ayarlar → Görünüm): Manrope (varsayılan, logoyla aynı aile), Inter, Roboto. Klasik görünümün sabit genişlikli yazısı JetBrains Mono. Hepsi uygulamaya gömülü (internet gerekmez), lisansları SIL Open Font License (`app/assets/fonts/*-OFL.txt`).
- **Varsayılan Gece temasının vurgu rengi mercan** (#FF643D, logodaki renk). Diğer hazır temalar kendi renklerinde kalır.
- **"Yakında" öğeleri varsayılan olarak gizli:** üstteki bölüm sekmeleri (Ana Sayfa, Sesli/Görüntülü Odalar, Radyo, Oyunlar, Etkinlikler), soldaki Duyurular/Etkinlikler/Kurallar ve Sesli Odalar bölümü, sağdaki görüntülü oda kartı, dosya ekleme düğmesi, mesaj kutusu simgesi, sol şeritteki henüz çalışmayan simgeler. Ayarlar → Görünüm → "Yakında gelecek özellikleri göster" ile açılabilir.
- **Genel görünüm:** yuvarlatılmış ve tutarlı diyaloglar, menüler, düğmeler, giriş alanları; ince kaydırma çubukları; Ayarlar iki bölmeli (solda bölümler, sağda içerik).
