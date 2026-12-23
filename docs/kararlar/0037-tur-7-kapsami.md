# 0037: Tur 7 kapsamı (0.9.0)

**Durum:** Kabul edildi

**Tarih:** 18.12.2026

## Bağlam
Site yayında; yol haritasındaki "Sırada" bölümünün ve daha önce konuşulan Discord/Slack eksiklerinin hangilerinin bu turda yapılacağına karar verilmesi gerekiyordu.

## Seçenekler
Görüntülü görüşme ve ekran paylaşımı; eski mesajlara kaydırma ve arama; TURN; konuşma dizileri, sabitlenen mesajlar, özel emoji, bot ve webhook; Android, Windows ve macOS sürümleri.

## Karar
Proje sahibinin seçimi: **dördü de bu turda**, platform olarak **şimdilik yalnızca Linux**.

1. **Görüntülü görüşme:**
   - Sesli odada kamera (ızgara görünüm).
   - Ekran paylaşımı.
   - Özel mesajdan birebir arama, karşı tarafa çalan bildirimle.
2. **Kısıtlı ağlar (güncellendi, 18.12.2026):** İnceleme sırasında ses motorunun (str0m) bağlantıyı TCP üzerinden de kabul edebildiği (ICE-TCP) görüldü ve proje sahibine soruldu. Seçimi: **ikisi birden**.
   - Önce ICE-TCP: sesli oda portu TCP'den de dinlenir.
   - Ardından TURN: `magnupd`'nin içinde, ek program yok, kurulumla kendiliğinden açılır.
3. **Kaydırma ve arama:**
   - Yukarı kaydırınca eski mesajlar yüklenir.
   - Arama, kullanıcının üye olduğu kanallar ve kendi özel mesajlarıyla sınırlı.
4. **Discord/Slack özellikleri:**
   - Konuşma dizileri (thread).
   - Sabitlenen mesajlar.
   - Sunucuya özel emoji.
   - Bot hesapları ve webhook.

## Sonuçları
- Protokole yeni metotlar ve olaylar eklenir (`magnup/1` içinde, eski istemcileri bozmadan).
- Kurulum betiği TURN portlarını güvenlik duvarında açar.
- Windows, macOS ve mobil sürümler sonraki turlara kalır.
- Sitedeki yol haritası tur bitince güncellenir: görüntülü, ekran paylaşımı ve TURN "Bugün"e taşınır.
