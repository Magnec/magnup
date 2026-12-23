# 0018: GitHub'da magnup organizasyonu, özel monorepo

**Durum:** Kabul edildi
**Tarih:** 2026-12-17

## Karar
- GitHub'da `magnup` adında bir organizasyon (kişisel hesap değil).
- Repo şimdilik özel (private); sunucu açık kaynak yapılırken herkese açılır.
- Tek repo: protokol, sunucu, çekirdek, uygulama ve dokümanlar bir arada.
- GitHub Actions ile her değişiklikte derleme ve test.

## Sonuçları
- [ ] Proje sahibi organizasyonu ve repoyu açacak, bu çalışma oturumuna bağlayacak.
- Özel repolarda Actions dakika kotası sınırlı; macOS/iOS derlemeleri kotayı daha hızlı tüketir. Büyüdükçe takip edilecek.
