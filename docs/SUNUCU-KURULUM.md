# Magnup sunucusu kurulumu

Karar: [0035](kararlar/0035-tak-calistir-kurulum-ve-web-panel.md). Kurulum tek komut; geri kalan her şey tarayıcıda yapılır.

## Yeni kurulum
Debian 12/13 ya da Ubuntu 22.04/24.04 (amd64) çalışan bir sunucuda root olarak:

```bash
curl -fsSL https://magnup.com/install | sh
```

Betik programı indirir, servisi ve gece yedeğini kurar, güvenlik duvarını açar (TCP 22, 80, 443; ses ve görüntü için UDP/TCP 50000; TURN için UDP/TCP 3478). Sonunda ekrana şöyle bir adres yazar:

```
http://SUNUCU_IP/setup#ANAHTAR
```

Bu adresi tarayıcıda açın. Kurulum ekranındaki adımlar:

1. **Sunucu adı**
2. **Alan adı:** Ekran eklenecek A kaydını gösterir ve kaydın gelip gelmediğini kontrol eder. Sertifika otomatik alınır, sunucu kendini HTTPS'e geçirir.
3. **Yönetici hesabı:** Sunucunun sahibi olur. E-posta doğrulaması istenmez.
4. **E-posta:** Bu sunucudan doğrudan / Postfix / harici servis / şimdilik e-postasız. 25 portunun açık olup olmadığını ekran kendisi gösterir.
5. **Kayıt kuralı** (davetle, açık, kapalı) ve yeni gelenlerin gireceği kanallar.

Adresteki anahtar tek kullanımlıktır; adresi sizden önce açan biri sunucuyu ele geçiremez. Kaybederseniz sunucuda `cat /var/lib/magnupd/setup-token` gösterir.

Sunucu firmanızın panelinde ayrı bir güvenlik duvarı varsa orada da TCP 22, 80, 443 ile UDP ve TCP 50000 ve 3478 açık olmalı.

## Yönetim paneli
`https://ALAN_ADINIZ/dashboard`: sunucu sahibi ya da yöneticilerin kendi hesaplarıyla girdiği sayfa. Bölümler:
- **Genel bakış:** kullanıcı, kanal ve mesaj sayıları, durum
- **Kullanıcılar:** rol verme (sahip/yönetici/üye), e-postası doğrulanmamış hesabı onaylama, silme
- **Davetler:** davet kodu oluşturma; paylaşılacak hazır mesaj
- **Kanallar:** listeleme, silme (1.1'den itibaren silinen kanalın sunucuda hiçbir izi kalmaz; denetim kaydında yalnızca kimin sildiği yazar)
- **E-posta:** yöntem seçimi, gerekli DNS kayıtları (SPF, DKIM, DMARC, ters DNS) ve canlı kontrolleri, deneme e-postası
- **Roller:** özel roller, ayrıntılı izinler, sıralama; kullanıcılara rol verme
- **Şikâyetler, Denetim kaydı, Güvenlik:** gelen şikâyetler, yöneticilerin yaptığı her işlem, doğrulama seviyesi, kurallar, yöneticilere iki adımlı giriş zorunluluğu
- **Ayarlar:** ad, kayıt kuralı, **e-posta doğrulaması (açık/kapalı, 1.1)**, **yeni üyelerin gireceği kanallar**, alan adları, web istemcisine izin verilen adresler, telefon bildirimleri ağ geçidi. E-posta doğrulaması kapalıyken kayıt olan kişi kod beklemeden girer; aynı iki ayar uygulamada Sunucu ayarları → Güvenlik'te de var.

## Resmi sunucuyu tek komutla güncellemek

İndirilen paketlerin (`magnup_server-…`, `magnup_site-…`, `magnup_client-…-android…`, `magnup_client-….deb`; 1.5 ve öncesinin eski adları da tanınır) bulunduğu klasörde, kendi bilgisayarında:

```bash
./magnup-update.sh              # ilk seferde sunucu adresini sorar ve hatırlar
./magnup-update.sh --dry-run    # ne yapacağını gösterir, hiçbir şey değiştirmez
```

Sırayla: masaüstü uygulamasını kurar → Android paketlerini senin anahtarınla imzalar → imzalı APK'ları site paketine koyar → sunucuda veritabanını yedekler (son 5 yedek kalır), sunucuyu ve siteyi kurar, geçici dosyaları siler → `https://chat…/api/info` ile sürümü doğrular → indirilen paketleri siler. İmzalı AAB ve APK'lar `~/Magnup-releases/SÜRÜM/` içinde kalır (eski `~/Magnup-yayin` klasörü varsa orası kullanılır). Seçenekler: `--help` (`--server`, `--port`, `--skip-deb`, `--skip-android`, `--skip-site`, `--keep`, `--yes`, `--dry-run`; 4.1'in Türkçe seçenek adları bir sürüm daha uyarıyla çalışır). Betik paketleri bu klasörde, kendi klasöründe ve İndirilenler klasöründe arar (`xdg-user-dir DOWNLOAD`; yoksa `~/Downloads`, `~/İndirilenler`).

## Web istemcisi ve telefonlar (1.0)
- Sunucu web uygulamasını kendi adresinde sunar: `https://ALAN_ADINIZ/` tarayıcıda açılınca uygulama gelir, sunucu kendiliğinden eklenir. Davet bağlantıları (`/invite/KOD`) doğrudan kayıt ekranını açar. Yönetim paneli `/dashboard`'de kalır.
- app.magnup.com'daki web uygulaması da varsayılan olarak bağlanabilir; panelde **Ayarlar → Web istemcisi** listesinden değiştirilir.
- Android telefonlara bildirim: içeriksiz uyandırma, Google servisli telefonlar için `https://push.magnup.com` üzerinden (panelde **Ayarlar → Telefon bildirimleri**). Boş bırakılırsa yalnızca UnifiedPush kullanan telefonlar bildirim alır. Ayrıntı: [ANDROID.md](ANDROID.md).

## E-posta yöntemleri
| Yöntem | Ne zaman |
|---|---|
| Bu sunucudan | 25 portu açıksa. Ek kurulum yok; magnupd postayı imzalayıp alıcının sunucusuna kendisi teslim eder. |
| Postfix | 25 portu açıksa, kuyruk/yeniden deneme isteniyorsa. Panelden seçilince Postfix otomatik kurulur. |
| Harici servis | 25 portu kapalıysa (birçok bulut firması kapatır). Brevo, Zoho vb. bilgileri girilir. |
| E-postasız | Kodlar sunucu kaydına yazılır, hesaplar panelden onaylanır. Ya da Ayarlar'dan e-posta doğrulaması kapatılır (1.1). |

İlk iki yöntemde postaların spam'e düşmemesi için panelin gösterdiği DNS kayıtları eklenmelidir. Ters DNS alan adı panelinde değil, sunucu firmasının panelinde ayarlanır (Hetzner: Sunucu → Networking → IPv4 → Reverse DNS).

## Güncelleme
Aynı komutu yeniden çalıştırın; ayarlar ve veriler korunur:
```bash
curl -fsSL https://magnup.com/install | sh
```
Paketle de güncellenebilir: `tar xzf magnup_server-SÜRÜM-linux-amd64.tar.gz && cd magnup_server-SÜRÜM-linux-amd64 && ./install.sh`

## Dosyalar
| Yer | Ne |
|---|---|
| `/etc/magnupd/magnupd.toml` | Başlangıç ayarları (portlar). Diğer ayarlar veritabanında. |
| `/var/lib/magnupd/magnupd.db` | Veritabanı |
| `/usr/share/magnupd/web/` | Web istemcisi |
| `/var/lib/magnupd/files/`, `avatars/` | Yüklenen dosyalar ve avatarlar |
| `/var/lib/magnupd/acme/` | Sertifikalar |
| `/var/lib/magnupd/dkim.pem` | E-posta imza anahtarı |
| `/var/backups/magnupd/` | Gece yedekleri (14 gün) |

## Komut satırı (isteğe bağlı)
```bash
journalctl -u magnupd -f        # canlı kayıt
C="--config /etc/magnupd/magnupd.toml"
runuser -u magnupd -- magnupd $C setup-url                  # kurulum / panel adresi
runuser -u magnupd -- magnupd $C invite create --uses 5
runuser -u magnupd -- magnupd $C user set-role ayse admin   # owner | admin | moderator | member
runuser -u magnupd -- magnupd $C user reset-password ayse
```

## Yedekleri dışarı almak
```bash
rsync -a root@SUNUCU_IP:/var/backups/magnupd/ ~/magnup-yedek/db/
rsync -a root@SUNUCU_IP:/var/lib/magnupd/files/ ~/magnup-yedek/files/
rsync -a root@SUNUCU_IP:/var/lib/magnupd/support-files/ ~/magnup-yedek/support-files/   # destek merkezi açıksa
rsync -a root@SUNUCU_IP:/var/lib/magnupd/support.key ~/magnup-yedek/                    # kanal sırlarının anahtarı
```

## Ters vekil arkasında (ör. aynı makinede başka siteler)
`/etc/magnupd/magnupd.toml`:
```toml
data_dir = "/var/lib/magnupd"
public_url = "https://chat.ornek.com"
[http]
listen = "127.0.0.1:8080"
[tls]
mode = "proxy"
```
**Kaynak kodu bağlantısı (AGPL-3.0, karar 0049):** sunucu, panelde ve uygulamalarda "Kaynak kodu"
bağlantısı gösterir. Varsayılanı `https://github.com/Magnec/magnup`. `magnupd`'yi **değiştirip**
çalıştırıyorsanız yapılandırmanın en üstüne kendi kaynağınızı yazmak zorundasınız:
`source_url = "https://ornek.com/magnupd-kaynak"`.

Caddy için örnek: `chat.ornek.com { reverse_proxy 127.0.0.1:8080 }`. Ses ve görüntü için 50000 (UDP ve TCP) ile TURN için 3478 (UDP ve TCP) portları yine doğrudan açık olmalı. Resmi sunucuda magnup.com sitesi bu şekilde çalışır (`site/`, karar 0036).

### Destek merkezi (5.0)

Omnichannel destek merkezi ([OMNICHANNEL.md](OMNICHANNEL.md), karar 0062) **varsayılan olarak
kapalıdır**. Açmak için yönetim panelinde (`/dashboard`) **Destek → Destek'i aç** (yalnız sunucu sahibi).
Çalışma alanını kimlerin açacağı ve köprüler de oradaki **Ayarlar**'dadır. Panelde bir seçim yapılınca
aşağıdaki dosya değerlerinin yerine o geçer. Dosyadan ayarlamak isterseniz:

```toml
[support]
enabled = true
create = "admins"   # çalışma alanını kim açar: "admins" (Yönetici izni olanlar ve sahip) ya da "everyone"
max_owned = 3       # create = "everyone" iken bir hesabın sahibi olabileceği en fazla alan
```

`create` için bu iki değerden başka bir şey yazılırsa `"admins"` sayılır.

Dış kanalları (Telegram, e-posta, WhatsApp Business…) ve köprüleri ayrı servis `magnup-omni`
çalıştırır. `install.sh` onu, WhatsApp yardımcısı `magnup-wa-bridge`'i ve ikisinin paylaştığı jetonu
kendisi kurar: jeton bir kez üretilir, `/etc/magnup-omni/token` ile `magnupd.toml` dosyasına yazılır ve
`[support]`, `[bridges]` bölümleri **kapalı** olarak eklenir. Size kalan `enabled = true` yazıp
`systemctl restart magnupd magnup-omni` demektir. Dosyada önceden `[support]` bölümü varsa kurulum
ona dokunmaz; o zaman aşağıdaki iki satırı elle ekleyin ve aynı jetonu `/etc/magnup-omni/token`
dosyasına (sahip `root:magnup-omni`, izin `640`) koyun ([OMNI-IC-PROTOKOL.md](OMNI-IC-PROTOKOL.md)):

```toml
omni_listen = "127.0.0.1:8092"   # yalnız yerel; genel dinleyicide ve Caddy'de bu yollar yok
omni_token = "…"                  # en az 32 karakter: openssl rand -base64 33
```

Çalışma alanlarına sınır koymak için (isteğe bağlı; `0` sınırsız):

```toml
[support.quota]
agents = 0            # alan başına temsilci (yönetici ve sahip dahil)
inboxes = 0           # kanal
files_mb = 5120       # müşteri dosyalarının toplamı (MB)
conversations = 0     # ayda konuşma: aşılınca alan uyarılır, müşteri mesajı reddedilmez
ai_calls = 0          # ayda yapay zekâ isteği
```

Yönetim panelinde (`/dashboard`) **Destek** sayfası alanları, kullanımlarını ve `magnup-omni` servisinin
çalışıp çalışmadığını gösterir; bir alana ayrı sınır verilebilir, alan durdurulabilir (salt okunur olur).
Müşteri dosyaları veri klasöründe `support-files/` altındadır: yedeğe onu da katın.

Kanal sırları (bot jetonu, posta parolaları) veri klasöründeki `support.key` ile şifreli saklanır.
**Bu dosyayı yedekleyin ve kimseyle paylaşmayın:** kaybolursa sırlar açılamaz, kanalların
bilgilerini yeniden girmek gerekir. Bot ve webhook hesapları
çalışma alanlarına hiçbir zaman katılamaz.

Yapay zekâ yardımcısı `[support]` içinde `ai = false` ile bütünüyle kapatılır; her çalışma alanı kendi
servisini ve anahtarını girer. Yerel bir modele bağlanılacaksa adresi `ai_private_urls` listesine yazılır.

### Başka ağlara köprüler (5.0)

Kullanıcıların kendi Telegram, Matrix, Slack hesaplarını bağlaması ve kanalların Discord ya da Slack ile
eşlenmesi. Varsayılan kapalı; `[bridges] networks` ile açılır, `omni_listen` ve `omni_token` ister
([KOPRULER.md](KOPRULER.md)). Bağlı WhatsApp hesaplarının anahtarları `/var/lib/magnup-omni` klasöründe
kalır; yalnız bu servis okur.

### TURN'ün TLS hâli (4.2)

Bazı ağlar (şirket, otel, bazı mobil operatörler) yalnız 443'teki HTTPS'e izin verir; orada
görüşme ancak TLS üzerinden TURN ile kurulur ([GORUSMELER-4-2.md](GORUSMELER-4-2.md) §4).

- `tls.mode = "auto"` (magnupd 443'ü kendisi tutuyor): bir şey yapmanız gerekmez. magnupd TLS'ten
  sonra gelen ilk bayta bakar; TURN bağlantılarını TURN sunucusuna, gerisini web sunucusuna verir.
  Uygulamalara `turns:ALANADI:443` adresi kendiliğinden gider.
- Ters vekil 443'ü tutuyorsa (`tls.mode = "proxy"`, resmi sunucu gibi): TURN-TLS için ayrı bir port
  açılır ve alan adının sertifikası verilir:

  ```toml
  [voice]
  turn_tls_port = 5349
  turn_tls_cert = "/etc/magnupd/tls/chat.ornek.com.crt"
  turn_tls_key = "/etc/magnupd/tls/chat.ornek.com.key"
  ```

  Caddy sertifikaları kendi klasöründe tutar (Debian paketinde
  `/var/lib/caddy/.local/share/caddy/certificates/acme-v02.api.letsencrypt.org-directory/chat.ornek.com/`).
  magnupd kullanıcısının okuyabilmesi için bu iki dosya bir yere kopyalanır (Caddy yenileyince de;
  örneğin günlük bir `systemd` zamanlayıcısıyla) ya da magnupd kullanıcısına okuma izni verilir.
  magnupd dosya değişince sertifikayı kendisi yeniden okur. Güvenlik duvarında `5349/tcp` açılır.
  En sıkı ağlar 5349'u da kapatır; onlar için TURN-TLS de 443'te olmalıdır. İki yol var: magnupd'yi
  `tls.mode = "auto"` ile 443'ün sahibi yapmak (öbür siteler başka bir makineye ya da başka bir IP
  adresine), ya da Caddy'nin katman 4 eklentisiyle (`caddy-l4`) 443'e gelen TLS bağlantılarından
  ALPN göndermeyenleri (TURN istemcileri göndermez, tarayıcılar `h2`/`http/1.1` gönderir)
  magnupd'nin TURN-TLS portuna aktarmak. İkisi de isteğe bağlıdır; 5349 çoğu ağda yeter.
