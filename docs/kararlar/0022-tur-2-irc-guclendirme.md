# 0022: Tur 2: önce IRC tarafı güçlendirilir

**Durum:** Kabul edildi
**Tarih:** 2026-12-17

## Bağlam
Arayüzdeki "Yakında" özelliklerin çoğu (sesli/görüntülü oda, radyo, oyunlar, etkinlikler, duyurular, kurallar) klasik IRC ile yapılamaz; kendi Magnup sunucumuzu ve protokolümüzü gerektirir. Sıradaki tur için iki yol sunuldu: Magnup sunucusuna başlamak ya da önce IRC tarafını güçlendirmek.

## Karar
- **Tur 2:** IRC tarafı güçlendirilir: masaüstü bildirimleri, yerel mesaj geçmişi, kanal listesi (`/list`), yoksayma listesi. Ayrıntılar: [TUR-2.md](../TUR-2.md).
- **Tur 3 ve sonrası:** Magnup sunucusu ve protokolü. İlk hedef yazılı sohbet, sesli odalar onun üstüne gelir.

## Teknik seçimler (bu turun içinde)
- Mesaj geçmişi Rust çekirdeğinde, SQLite (`rusqlite`, gömülü derleme) ile tutulur; iş mantığı Rust'ta kalır (karar 0002).
- Bildirimler için `flutter_local_notifications` paketi: Linux'ta ek sistem kütüphanesi gerektirmez (D-Bus), ileride Android, iOS, macOS ve Windows'ta da aynı kod çalışır.
- Yoksayma listesi hesap ayarlarıyla birlikte saklanır ve filtreleme Rust çekirdeğinde yapılır.
