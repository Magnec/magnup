# Sunucu rehberi

Kendi Magnup sunucunu kurmak, işletmek ve güncel tutmak için gereken her şey. Kurulum tek komut;
gerisi tarayıcıda.

## Ne gerekiyor?

- **Bir sanal sunucu:** Debian 12/13 ya da Ubuntu 22.04/24.04, amd64. Küçük bir topluluk için 2 GB RAM
  fazlasıyla yeter. Aylık birkaç avroluk bir sunucu yeterli.
- **Bir alan adı:** sunucunun IP adresine giden bir A kaydı (ör. `chat.ornek.com`).
- **Açık portlar:** TCP 22, 80, 443; ses ve görüntü için UDP ve TCP 50000; TURN için UDP ve TCP 3478.
  Kurulum sunucunun kendi güvenlik duvarını açar. Barındırma firmanın panelinde ayrı bir güvenlik
  duvarı varsa orada da aç.

## Kurulum

Sunucuda root olarak:

```bash
curl -fsSL https://magnup.com/install | sh
```

Betik programı indirir, servisi ve gece yedeğini kurar, güvenlik duvarını açar. Sonunda şöyle bir
adres yazar:

```
http://SUNUCU_IP/setup#ANAHTAR
```

Bu adresi tarayıcıda aç ve adımları izle:

1. **Sunucu adı.**
2. **Alan adı:** ekran eklenecek A kaydını gösterir ve gelip gelmediğini kontrol eder. Sertifika
   otomatik alınır, sunucu kendini HTTPS'e geçirir.
3. **Yönetici hesabı:** sunucunun sahibi olur.
4. **E-posta:** bu sunucudan doğrudan, Postfix, harici servis ya da şimdilik e-postasız (aşağıda).
5. **Kayıt kuralı:** davetle, açık ya da kapalı; yeni gelenlerin gireceği kanallar.

Adresteki anahtar tek kullanımlıktır; adresi senden önce açan biri sunucuyu ele geçiremez.
Kaybedersen sunucuda `cat /var/lib/magnupd/setup-token` gösterir.

Kurulumdan sonra sunucu web uygulamasını kendi adresinde sunar: `https://ALAN_ADIN/` tarayıcıda
uygulamayı açar.

## Yönetim paneli

`https://ALAN_ADIN/dashboard` adresinde, sahip ve yöneticilerin kendi hesaplarıyla girdiği panel:

- **Genel bakış:** kullanıcı, kanal ve mesaj sayıları, grafikler, uyarılar.
- **Kullanıcılar:** arama, rol verme, askıya alma, e-postası doğrulanmamış hesabı onaylama, parola
  sıfırlama kodu gönderme.
- **Davetler:** davet kodu ve paylaşılacak hazır mesaj.
- **Roller, Şikâyetler, Denetim kaydı, Güvenlik:** özel roller ve izinler, gelen şikâyetler,
  yöneticilerin yaptığı her işlem, yöneticilere iki adımlı giriş zorunluluğu.
- **Marka:** sunucunun logosu, afişi, rengi ve karşılama metni.
- **Oyunlar, Mağaza, Lua betikleri:** oyunları açıp kapatma, hazır botlar, sunucunun içinde
  çalışan küçük betikler ([Lua rehberi](/lua)).
- **Keşif:** sunucunu herkese açık [sunucu listesine](/servers) ekleme.
- **Yedekler** ve **Sistem.**

## E-posta

Magnup yeni hesaplara doğrulama kodu, unutulan parolalar için sıfırlama kodu gönderir. Kodlar 30
dakika geçerlidir.

| Yöntem | Ne zaman |
|---|---|
| Bu sunucudan | 25 portu açıksa. Ek kurulum yok; Magnup postayı imzalayıp (DKIM) alıcıya kendisi teslim eder. |
| Postfix | 25 portu açıksa ve kuyruk istiyorsan. Panelden seçince Postfix kurulur. |
| Harici servis | 25 portu kapalıysa (birçok bulut firması kapatır): Brevo, Zoho ya da barındırma firmanın SMTP'si. |
| E-postasız | Hesapları panelden onaylarsın ya da e-posta doğrulamasını kapatırsın. |

İlk iki yöntemde postaların gereksiz klasörüne düşmemesi için panelin gösterdiği **SPF, DKIM, DMARC**
kayıtlarını DNS'e ekle ve **ters DNS**'i barındırma firmanın panelinde alan adına ayarla. Panel her
kaydı canlı kontrol eder ve deneme e-postası gönderebilir.

Alıcı sunucu ilk e-postayı geçici olarak geri çevirirse (greylisting) Magnup 1, 3, 6 ve 10 dakika
sonra kendisi yeniden dener. Her başarısız deneme nedeniyle birlikte sunucu kaydına yazılır.

## Telefon ve Windows bildirimleri

Uygulama kapalıyken bildirimler için sunucun uyandırma sinyallerini Magnup'ın ağ geçidine
(`https://push.magnup.com`) gönderir; ağ geçidi bunları Google'a (Android) ve Microsoft'a (Windows)
iletir. Panelde **Ayarlar → Telefon bildirimleri**. Sinyaller mesaj içeriği taşımaz. Boş bırakırsan
yalnızca UnifiedPush kullanan telefonlar bildirim alır.

## Destek merkezi ve köprüler

5.0 ile gelir, ikisi de kapalı kurulur. Açmak için panelde **Destek → Destek'i aç**; köprüler de aynı
sayfadaki **Ayarlar**'da. Dosyadan açmak istersen `/etc/magnupd/magnupd.toml` içinde:

```toml
[support]
enabled = true          # müşterilerle yazışma: site balonu, e-posta, Telegram, WhatsApp Business…

[bridges]
networks = ["telegram", "matrix", "slack", "discord"]   # kullanıcıların kendi hesapları ve kanal eşleme
```

Sonra `systemctl restart magnupd magnup-omni`. Panelde yapılan seçim dosyadakinin yerine geçer. Destek açılınca uygulamada, yöneticinin kenar
çubuğunda **Destek** görünür ve ilk çalışma alanı oradan kurulur. Telegram köprüsü ayrıca
[my.telegram.org](https://my.telegram.org) adresinden alınan `telegram_api_id` ve `telegram_api_hash`
ister. WhatsApp kişisel hesap köprüsünü (`"whatsapp"`) WhatsApp yasaklar, numara kapatılabilir.

## Güncelleme

Aynı komutu yeniden çalıştır; ayarlar ve veriler korunur, veritabanı gerekirse kendiliğinden yükseltilir:

```bash
curl -fsSL https://magnup.com/install | sh
```

Sürüm notları [değişiklikler](/changelog) sayfasında. Güncellemeden önce elle yedek almak istersen
panelde **Yedekler → Şimdi yedek al**.

## Yedekler

Kurulum her gece veritabanını `/var/backups/magnupd/` içine yedekler ve 14 günlük yedek tutar. Yüklenen
dosyalar `/var/lib/magnupd/files/` içindedir. Sunucunun başına bir şey gelirse diye yedekleri başka
bir makineye de al:

```bash
rsync -a root@SUNUCU_IP:/var/backups/magnupd/ ~/magnup-yedek/db/
rsync -a root@SUNUCU_IP:/var/lib/magnupd/files/ ~/magnup-yedek/files/
# Destek merkezi açıksa: müşteri dosyaları ve kanal sırlarının anahtarı
rsync -a root@SUNUCU_IP:/var/lib/magnupd/support-files/ ~/magnup-yedek/support-files/
rsync -a root@SUNUCU_IP:/var/lib/magnupd/support.key ~/magnup-yedek/
```

## Dosyalar

| Yer | Ne |
|---|---|
| `/etc/magnupd/magnupd.toml` | Başlangıç ayarları (portlar). Diğer ayarlar veritabanında. |
| `/var/lib/magnupd/magnupd.db` | Veritabanı |
| `/var/lib/magnupd/files/`, `avatars/` | Yüklenen dosyalar ve avatarlar |
| `/var/lib/magnupd/acme/` | Sertifikalar |
| `/var/lib/magnupd/dkim.pem` | E-posta imza anahtarı |
| `/var/backups/magnupd/` | Gece yedekleri (14 gün) |

## Komut satırı

```bash
journalctl -u magnupd -f        # canlı kayıt
C="--config /etc/magnupd/magnupd.toml"
runuser -u magnupd -- magnupd $C setup-url                  # kurulum / panel adresi
runuser -u magnupd -- magnupd $C invite create --uses 5
runuser -u magnupd -- magnupd $C user set-role ayse admin   # owner | admin | moderator | member
runuser -u magnupd -- magnupd $C user reset-password ayse
```

## Ters vekil arkasında

Aynı makinede başka siteler de varsa Magnup'ı Caddy ya da nginx arkasında çalıştırabilirsin.
`/etc/magnupd/magnupd.toml`:

```toml
data_dir = "/var/lib/magnupd"
public_url = "https://chat.ornek.com"
[http]
listen = "127.0.0.1:8080"
[tls]
mode = "proxy"
```

Caddy için: `chat.ornek.com { reverse_proxy 127.0.0.1:8080 }`. Ses ve görüntü için 50000, TURN için
3478 portları (UDP ve TCP) yine doğrudan açık olmalı.

## Kaynak kodu yükümlülüğü

Magnup AGPL-3.0 lisanslıdır. Sunucu, panelde ve uygulamalarda bir "Kaynak kodu" bağlantısı gösterir
(varsayılan: [GitHub]({{c:github}})). `magnupd`'yi **değiştirip** çalıştırıyorsan yapılandırmanın en
üstüne kendi kaynağının adresini yazmalısın: `source_url = "https://ornek.com/kaynak"`. Ayrıntılar
[lisans](/license) sayfasında.

## Sorun giderme

- **Sertifika alınmıyor:** A kaydının sunucunun IP'sine gittiğini ve 80/443 portlarının açık olduğunu
  kontrol et (barındırma firmasının güvenlik duvarı dahil).
- **Ses ya da görüntü bağlanmıyor:** 50000 ve 3478 portlarının (UDP ve TCP) açık olduğundan emin ol.
- **E-posta gitmiyor:** panelin **E-posta** bölümündeki kontrollere ve `journalctl -u magnupd`
  kayıtlarına bak. 25 portu kapalıysa harici servis seç.
- **Panel adresini unuttum:** `runuser -u magnupd -- magnupd --config /etc/magnupd/magnupd.toml setup-url`.
- Çözemediğin bir sorun için [GitHub'da]({{c:github}}/issues) kayıt aç.
