# 0035 — Tak-çalıştır kurulum, web kurulum ekranı ve yönetim paneli

Durum: kabul edildi (18.12.2026, proje sahibi)

## Sorun
0.7.0 kurulumu alan adı, e-posta parametresi, SMTP ayarı ve komut satırı istiyordu. Proje sahibinin sözüyle: "tak çalıştır olmalı her şey, sunucusuna kuran adam bununla mı uğraşacak."

## Karar
1. **Tek satır kurulum:** `curl -fsSL https://magnup.com/kur | sh`. Parametre yok. Betik programı indirir, servisi kurar, güvenlik duvarını açar ve sonunda tek bir adres yazar: `http://SUNUCU_IP/kurulum#ANAHTAR`.
2. **Web kurulum ekranı:** magnupd'nin kendisi sunar. Tek kullanımlık kurulum anahtarı adresi önce açanın sunucuyu ele geçirmesini önler. Adımlar: sunucu adı → alan adı (DNS canlı kontrol, sertifika otomatik) → yönetici hesabı (e-posta doğrulaması yok) → e-posta → kayıt kuralları → bitti.
3. **E-posta, kullanıcı seçer:**
   - *Bu sunucudan doğrudan:* magnupd alıcının posta sunucusuna kendisi bağlanır, DKIM imzasını kendisi atar.
   - *Postfix:* Kurulum ekranından istenir, root yardımcı servisi kurar. İmzayı yine magnupd atar, Postfix kuyruk ve yeniden denemeyi üstlenir.
   - *Harici servis:* Brevo, Zoho vb. SMTP bilgileri.
   - *Şimdilik e-postasız.*
   25 portu açık mı, kurulum ekranı kendisi dener. SPF, DKIM, DMARC ve ters DNS kayıtları kopyala düğmesiyle gösterilir ve canlı kontrol edilir.
4. **Yönetim paneli (`/yonetim`):** Genel bakış, kullanıcılar, davetler, kanallar, ayarlar, e-posta. Sunucu sahibi ve yöneticiler kendi hesaplarıyla girer.
5. **Dağıtım** (yerini [0036](0036-site-ayri-proje.md) aldı): `magnup.com` bu sunucuyu gösterir. magnupd o alan adında tanıtım/indirme sayfasını, `/kur` betiğini ve `/indir/...` dosyalarını sunar.
6. Değişebilen ayarlar (ad, kayıt kuralı, alan adları, e-posta) veritabanında tutulur. `magnupd.toml` yalnızca başlangıç ayarlarıdır. Alan adı değişince sunucu kendini yeniden başlatır.
7. Kurulum bitmeden uygulamadan kayıt alınmaz. Sunucu sahibi yalnızca kurulum ekranında belirlenir.

## Sonuç
Kuran kişi DNS'te tek bir A kaydı açar, gerisini tarayıcıdan yapar. Postfix betiği (`mail-setup.sh`) bu kararla kaldırıldı.
