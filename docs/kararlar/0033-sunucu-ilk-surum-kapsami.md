# 0033: magnupd ilk sürüm kapsamı (V0.1-KAPSAM'ı genişletir)

**Durum:** Kabul edildi
**Tarih:** 2026-12-18

## Karar
V0.1-KAPSAM'daki sunucu maddelerine (hesap, kanal, mesaj, kalıcı geçmiş, özel mesaj, yetkiler, varlık, sesli odalar) proje sahibinin seçimiyle şunlar eklendi:
- **Avatar ve profil** (görünen ad, hakkımda, avatar) — Magnup kullanıcıları birbirini görür.
- **Tepki, yanıtla, yazıyor, mesaj düzenle/sil.**
- **Resim ve dosya paylaşımı** (HTTP ile yükleme; boyut ve kota sınırları ayarlanabilir).
- **Okundu bilgisi ve cihazlar arası eşleme** (bir cihazda okunan diğerinde de okunmuş görünür; okunmamış sayıları sunucudan gelir).
- **Sesli odalar ilk teslimde** (önce metin, sonra ses ayrı teslim önerisi yerine).

V0.1-KAPSAM'da "v0.1'de yok" listesindeki "dosya yükleme, mesaj düzenleme/silme/tepki" bu kararla v0.1'e alındı.

## Sonuçları
- İlk teslim büyüdü; aşamalı geliştirilir: belgeler → sunucu çekirdeği → sohbet → medya → istemci → ses → kurulum. Ayrıntı: [TUR-5.md](../TUR-5.md).
