# 0038: Magnup sunucularında roller (IRC rolleri kalkıyor)

**Durum:** Kabul edildi

**Tarih:** 18.12.2026

## Bağlam
Magnup sunucuları IRC'nin kanal rollerini (kurucu, sop, aop, op, voice) ve IRC'ye özgü menüleri ("Ban listesi", "Profil (whois)", "Kanal bilgisi (kurucu)") devralmıştı. Proje sahibi: "aop sop vs bunların olmaması gerekiyor, sunucuya göre tasarım, buton vs görünmesi gerekiyor."

## Seçenekler
1. Sunucu rolleri + kanal yöneticisi.
2. Yalnızca sunucu rolleri (Discord gibi).
3. Özel roller (renk ve izinler).

## Karar
Proje sahibinin seçimi: **1. seçenek.**

- **Sunucu rolleri:** Sahip, Yönetici, Moderatör (yeni), Üye.
- **Kanal rolleri:** yalnızca Kanal yöneticisi ve Üye. Kanalı açan kişi o kanalın yöneticisi olur, başkalarını da yönetici yapabilir.
- **Yetkiler (güçlüden zayıfa):** Sahip > Yönetici > Moderatör > Kanal yöneticisi > Üye.
  - Sahip ve yöneticiler her şeyi yapabilir.
  - Moderatörler her kanalda moderasyon yapar: konu, sabitleme, susturma, atma, yasaklama, başkasının mesajını silme.
  - Kanal yöneticisi aynı yetkilere yalnızca kendi kanalında sahiptir.
  - Kimse kendisiyle aynı ya da daha güçlü birine işlem yapamaz.
- **Kanal açma:** Yönetim panelinde seçilir: "Herkes" (varsayılan) ya da "Moderatör ve üstü".
- **Eski veriler:** Kurucu, sop, aop ve op kanal yöneticisi olur; voice üye olur.
- **Üye listesi:** Önce çevrimiçi olanlar rollerine göre gruplanır (Sahip, Yönetici, Moderatör, Kanal yöneticisi, Çevrimiçi), sonra Çevrimdışı.
- **Arayüz:** Magnup sunucularında IRC'ye özgü menüler gösterilmez. Yerlerine Magnup'a özgü olanlar gelir: Profil, Özel mesaj, Ara, Sustur, Kanaldan at, Yasakla, Yönetici yap/kaldır, Yasaklılar. IRC ağlarında her şey eskisi gibi kalır.

## Sonuçları
- **Protokol:** `Member.role` artık `"manager"` ya da `"member"`; `User.role` değerlerine `"moderator"` eklendi.
- **Uyumluluk:** Bu, `magnup/1` içinde anlamı değişen bir alan. Sunucu ve uygulama aynı sürümde (0.9.1) birlikte güncellenir; henüz dışarıda başka istemci olmadığı için yeni protokol sürümü açılmadı.
- **Veritabanı:** sürüm 5. Eski roller dönüştürülür.
