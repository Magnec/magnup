# 0016: v0.1'de veritabanı SQLite

**Durum:** Kabul edildi
**Tarih:** 2026-12-17

## Karar
- v0.1'de sunucu veritabanı SQLite (`magnupd` içinde gömülü, ayrı kurulum yok).
- Veritabanı erişimi `sqlx` ile yazılır; PostgreSQL desteği büyük sunucular için sonra eklenir.

## Gerekçe
Tek dosya kurulum kararıyla (0015) doğal uyum. Küçük ve orta sunucular için yeterli.
