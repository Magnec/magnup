# 0019: Geliştirme istemciden başlar, ilk tur klasik IRC bağlantısı

**Durum:** Kabul edildi
**Tarih:** 2026-12-17

## Bağlam
Önerilen sıra protokolden başlayıp sunucu ve istemciyi ince dilimler halinde birlikte ilerletmekti. Proje sahibi istemciden başlamayı ve ilk turda istemciyle bir IRC sunucusuna bağlanmayı seçti.

## Karar
- İlk tur: Magnup uygulaması klasik bir IRC sunucusuna bağlanır, kanala girer, mesaj gönderir ve alır.
- Bu tur kendi sunucumuza ihtiyaç duymaz.
- Magnup protokolü ve sunucusu ilk turdan sonra başlar; sonraki her özellik protokol, sunucu ve istemciden birlikte geçer.

## Sonuçları
- İlk turda yazılan Rust IRC kütüphanesi (`magnup-irc`) ve çekirdek (`magnup-core`) uygulamanın kalıcı parçalarıdır, atılmaz.
- Çoklu hesap yapısı (Thunderbird modeli) ilk turdan doğru kurulur, çünkü Magnup sunucuları da aynı listeye eklenecek.
- Ayrıntılar: [ILK-TUR.md](../ILK-TUR.md)
