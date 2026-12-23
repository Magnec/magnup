# 0027: İlk kurulum (onboarding) ve profil

**Durum:** Kabul edildi
**Tarih:** 2026-12-18

## Bağlam
Proje sahibi ilk kurulumda profesyonel bir karşılama istedi: avatar eklensin, bilgiler yazılsın.

## Karar
- **İlk açılışta** (daha önce kurulum yapılmamışsa) adım adım bir karşılama gösterilir:
  1. Hoş geldin
  2. Profil: avatar, takma ad, yedek takma ad, gerçek ad, hakkımda
  3. Görünüm: tema ve Modern / Klasik
  4. Bildirimler: masaüstü bildirimi, ses, önizlemeler, titretme
  5. İlk sunucu: önerilen ağlar (şimdilik Libera.Chat, OFTC) ya da kendi sunucun
  6. Hazırsın: kısa ipuçları
- Her adım atlanabilir. Ayarlar'dan tekrar açılabilir. Zaten sunucusu olan (eski sürümden gelen) kullanıcıya otomatik gösterilmez.
- **Profil** Ayarlar'da ayrı bir sayfadır. Profildeki takma ad ve gerçek ad, yeni sunucu eklerken varsayılan olarak gelir.
- **Avatar** seçilen resimden ortadan kare kırpılıp 256 piksele küçültülür ve uygulamanın veri klasöründe saklanır.
  - **Şimdilik sadece kullanıcının kendi uygulamasında görünür.** IRC'de avatar yoktur.
  - Başka Magnup kullanıcılarının da görmesi sunucu işine ertelendi: bkz. [SUNUCUYA-ERTELENENLER.md](../SUNUCUYA-ERTELENENLER.md).
