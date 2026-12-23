# 0011: v0.1'de istemci-sunucu bağlantısı WebSocket

**Durum:** Kabul edildi
**Tarih:** 2026-12-17

## Bağlam
Protokol mesajlarının (içerik) sunucuya hangi yoldan (taşıma) gideceği. Hedef mimaride QUIC ana yol, WebSocket yedek olarak planlanmıştı.

## Seçenekler
| Seçenek | Artı | Eksi |
| --- | --- | --- |
| **Önce WebSocket + TLS** | Her ağda çalışır, Flutter ve Rust'ta çok olgun, hata ayıklaması kolay; zaten yedek olarak gerekli | Wi-Fi/mobil veri geçişinde yeniden bağlanma gerekir |
| Baştan QUIC + WebSocket yedeği | Hedef mimari ilk günden | İlk sürüm uzar, bazı ağlarda QUIC engelli |

## Karar
v0.1'de WebSocket + TLS. QUIC v0.2 veya v0.3'te eklenir.

## Sonuçları
- Protokol mesajları taşımadan bağımsız tasarlanır; QUIC eklemek sadece taşıma katmanını değiştirir.
- Bu karar ses/görüntü kalitesini etkilemez: medya WebRTC ile UDP üzerinden ayrıca akar, WebSocket sadece kontrol mesajlarını taşır.
