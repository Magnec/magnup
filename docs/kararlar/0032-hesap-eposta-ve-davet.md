# 0032: Magnup hesabı: e-posta doğrulamalı, kayıt davet koduyla

**Durum:** Kabul edildi
**Tarih:** 2026-12-18

## Karar (proje sahibinin seçimleri)
- Hesap **kullanıcı adı + e-posta + parola** ile açılır; e-postaya gelen 6 haneli kodla doğrulanır.
- Parola sıfırlama e-postayla yapılır.
- Kayıt **davet koduyla**. Davet kodunu sunucu sahibi ve yöneticiler üretir (istenirse üyelere de açılabilir). İlk davet kodu kurulumda sunucu komut satırından üretilir; o kodla kaydolan ilk kişi sunucu sahibi olur.

## Teknik ayrıntılar
- Parolalar Argon2id ile saklanır. Oturum jetonları rastgele 32 bayt; veritabanında yalnızca SHA-256 özetleri tutulur. Her cihaz ayrı jeton alır, tek tek kapatılabilir.
- Doğrulama ve sıfırlama kodları 15 dakika geçerli, 5 yanlış denemede iptal.
- E-posta SMTP ile gönderilir (sunucu ayarı). Geliştirme modunda e-posta yerine kod sunucu kaydına yazılır.
- Kullanıcı adı: 3–24 karakter, harf/rakam/`_`/`-`/`.`; büyük-küçük harf duyarsız benzersiz.
