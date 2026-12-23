# 0008: Bot script dili Lua

**Durum:** Onay bekliyor
**Tarih:** 2026-12-16

## Bağlam
Eggdrop scriptleri Tcl ile yazılıyordu. Magnup botları (`magnup-bot`) için gömülü bir script dili gerekiyor.

## Öneri
Lua (Rust'ta `mlua` ile güvenli sanal ortamda gömülür). Hafif, oyun modcularının bildiği bir dil. Script API'si Eggdrop'u bilenlere tanıdık gelecek şekilde tasarlanır (`bind("pub", "-", "!seen", fn)` gibi).

Alternatif: Rhai (Rust'a özgü script dili). Daha az bilinir.

## Bekleyen
Proje sahibinin onayı. Bu karar bot aşamasına kadar acil değil.
