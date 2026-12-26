# Köprüler (5.0, K7)

Karar: [0062](kararlar/0062-omnichannel-5-0.md). Protokol: PROTOCOL §42. Servis tarafı:
[OMNI-IC-PROTOKOL.md](OMNI-IC-PROTOKOL.md) "Köprüler".

İki ayrı şey yapar:

1. **Hesaplarım.** Kişi kendi Telegram, WhatsApp, Matrix ya da Slack hesabını bağlar, sohbetlerini
   Magnup'taki **Köprüler** sayfasından okur ve yanıtlar. Yalnız kendisi görür.
2. **Bağlı kanallar.** Bir kanalı yöneten kişi, kendi botuyla o kanalı bir Discord ya da Slack
   kanalıyla eşler. Bir tarafta yazılan öbür tarafta yazanın adıyla görünür; düzenleme ve silme de gider.

Varsayılan kapalıdır. Sunucu sahibi hangi ağların açılacağını tek tek yazar.

## Kurulum (sunucu sahibi)

`/etc/magnupd/magnupd.toml`:

```toml
[support]
omni_listen = "127.0.0.1:8092"   # magnup-omni ile konuşulan yerel adres (destek kapalı olsa da)
omni_token = "…"                  # openssl rand -base64 33

[bridges]
networks = ["telegram", "matrix", "slack", "discord"]
telegram_api_id = 0               # https://my.telegram.org → API development tools
telegram_api_hash = ""
history_days = 7                  # hesap bağlanınca kaç günlük geçmiş gelsin
```

Aynı jeton `/etc/magnup-omni/token` dosyasına yazılır, sonra `systemctl restart magnupd magnup-omni`.

- **Telegram** her uygulamadan kendi `api_id`'sini ister; olmadan Telegram seçeneği görünmez.
- **WhatsApp** (`"whatsapp"`) bu tür bağlantıya izin vermiyor; numara kapatılabilir. Yalnız sahibi
  açıkça yazarsa açılır, her kullanıcı bağlamadan önce riski onaylar. Resmi sunucuda kapalıdır.
  Ayrı yardımcı program `magnup-wa-bridge` gerekir (sunucu paketinde gelir).

## Ağ ağ

| Ağ | Nasıl girilir | Gelen | Gelmeyen |
| --- | --- | --- | --- |
| Telegram | Telefon, Telegram'a gelen kod, varsa parola | Kişiler, gruplar | Yayın kanalları, gizli sohbetler |
| WhatsApp | Telefonla QR okutma | Kişiler, gruplar | Durumlar, kanallar; tek seferlik içerik yalnız "1×" diye görünür |
| Matrix | Sunucu, kullanıcı adı, parola | Şifresiz odalar | Şifreli odalar (listede görünür, köprülenmez) |
| Slack | Kendi Slack uygulamasının `xoxp-` ve `xapp-` jetonları | Kanallar, özel mesajlar | — |
| Discord | Yalnız bot; kişisel hesap yok (Discord yasaklıyor) | Eşlenen kanal | Özel mesajlar |

- Dosyalar adıyla görünür (📎 ad); içerikleri aktarılmaz. Discord'dan gelen eklerin bağlantısı da yazılır.
- Konu (thread) yanıtları eşlenen kanallarda iki yönde de aktarılmaz.
- Slack bağlantısı Socket Mode ile, Discord Gateway ile kurulur: sunucuya dışarıdan ek kapı açılmaz.
- Slack hesabı kaldırılınca jetonlar yalnız buradan silinir; istenirse Slack'teki uygulama da silinmelidir.
  Telegram, WhatsApp ve Matrix'te oturum karşı ağda da kapatılır.

## Güvenlik ve gizlilik

- **Uçtan uca şifreli değildir.** Sohbetin üstünde her zaman yazar. Sunucu ve karşı ağ okuyabilir.
- Hesabın odaları ve mesajları yalnız sahibine verilir; başkasının numarası "bulunamadı" yanıtı alır.
  Yöneticiler de uygulamadan göremez. Sunucu makinesine erişen kişi veritabanını okuyabilir.
- Oturumlar ve bot jetonları `support.key` ile şifreli saklanır ve satırına bağlıdır; uygulamaya geri
  verilmez. Kodlar ve parolalar diske yazılmaz, bir kez kullanılır.
- WhatsApp anahtarları `/var/lib/magnup-omni/whatsapp/` içinde, yalnız servisin okuyabildiği
  dosyalardadır; hesap kaldırılınca silinir.
- Uçtan uca şifreli kanal eşlenemez; eşlenmiş kanal şifrelenirse eşleme biter.
- Eşlenen kanala dışarıdan gelen `@everyone` buradaki herkesi çağırmaz, buradan giden de oradakini
  çağırmaz. Dışarıdan gelen kişi buradaki aynı adlı kişinin resmini almaz, yanında ağın adı yazar.
- Matrix sunucusunun adresi yalnız https ve genel internet adresi olabilir; sunucunun kendi ağına
  bağlanılamaz, yönlendirme izlenmez.
- Kişi dakikada sınırlı sayıda mesaj gönderebilir (hızlı gönderim karşı ağda hesabı kapattırabilir).
- Oda başına en yeni 2 000 mesaj tutulur.

## Sınırlar

Kişi başına 8 hesap, 10 bot; bot başına 50 eşleme. Köprülenen sohbetler telefona push göndermez
(telefonda o ağın kendi uygulaması zaten çalar); uygulama açıkken bildirim gelir, gruplar baştan sessizdir.

## Sınananlar ve sınanmayanlar

Matrix, Slack, Discord ve WhatsApp yardımcısının konuşması sahte sunucularla uçtan uca sınandı
(`crates/magnup-omni/tests/bridges_e2e.rs`). WhatsApp yardımcısı gerçek WhatsApp'tan QR kod aldı.
**Gerçek hesapla giriş hiçbir ağda denenmedi**; Telegram için yalnız oturum saklama ve dönüşümler sınandı.
