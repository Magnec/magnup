# 0034: Magnup protokolü: WebSocket üzerinde JSON, medya HTTP ile, ses WebRTC ile

**Durum:** Kabul edildi (teknik karar)
**Tarih:** 2026-12-18

## Karar
- Kontrol ve sohbet: `wss://<sunucu>/ws` üzerinde JSON metin çerçeveleri. İstek–yanıt (kimlikli) ve olay (sunucudan itme) olmak üzere iki tür.
- Dosya ve avatar: aynı sunucuda HTTP (`/api/upload`, `/api/avatar`, `/media/...`), oturum jetonuyla.
- Ses: WebRTC (Opus); sinyalleşme WebSocket'ten, medya sunucudaki SFU'ya UDP ile. Kısıtlı ağlar için gömülü TURN.
- TLS: `magnupd` sertifikayı Let's Encrypt'ten kendisi alır (tek dosya ilkesi, 0015); istenirse bir ters vekilin (nginx/Caddy) arkasında düz HTTP de çalışır.
- Belge İngilizce: [protokol/PROTOCOL.md](../../protokol/PROTOCOL.md). Sürüm: `magnup/1`.

## Gerekçe
JSON okunur ve hata ayıklaması kolay; Rust (serde) ve Dart'ta doğal. Taşıma katmanı ayrı tutulduğu için ileride QUIC eklemek (0011) protokolü değiştirmez.
