# 0012: Sesli odalar v0.1'de, görüntü v0.2'de

**Durum:** Kabul edildi
**Tarih:** 2026-12-17

## Bağlam
Ses ve görüntü başta v0.1 dışında bırakılmıştı. Proje sahibi takılmadan sesli/görüntülü sohbetin özellikle önemli olduğunu belirtti.

## Karar
- Sesli odalar v0.1'de (SFU + TURN).
- Görüntülü odalar ve ekran paylaşımı v0.2'de.
- Sunucu ve protokol baştan tüm özelliklere göre tasarlanır, özellikler sırayla eklenir.

## Takılmayı önleyen tasarım ilkeleri
- SFU mimarisi (herkes sesini bir kez gönderir, sunucu dağıtır)
- Opus ses kodeği
- Uyarlanabilir kalite; görüntüde simulcast (v0.2), ses her zaman öncelikli
- TURN sunucusu (kısıtlı ağlardaki kullanıcılar için)
- Sunucu Almanya'da (bkz. 0014)
- Uygulamada ping ve paket kaybı göstergesi

## Sonuçları
- Bire bir arama (telefon kilitliyken çalması) push ve CallKit'e bağlı olduğu için push ile birlikte gelir. v0.1'de sesli odalara uygulama açıkken girilir.
