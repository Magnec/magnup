# İlk tur: Magnup uygulamasından klasik IRC sunucusuna bağlanma

**Hedef:** Magnup uygulaması herhangi bir IRC sunucusuna bağlanır, kanallara girer, mesaj gönderir ve alır. Kullanıcı birden fazla IRC sunucusunu aynı anda ekleyebilir.

**Bitti sayılma kriteri:** Proje sahibi uygulamayı kendi bilgisayarında açıp en az iki gerçek IRC ağına (örn. Libera.Chat ve bir Türk IRC ağı) aynı anda bağlanıyor, kanallarda sorunsuz sohbet ediyor.

İlgili karar: [0019](kararlar/0019-gelistirme-sirasi-ilk-tur.md)

## Kapsam

### Bağlantı
- Sunucu ekleme: adres, port, TLS açık/kapalı, nick, yedek nick, gerçek ad
- İsteğe bağlı giriş: SASL PLAIN (hesap adı + parola) veya sunucu parolası
- Otomatik girilecek kanallar listesi
- Bağlan / bağlantıyı kes; bağlantı koparsa otomatik yeniden bağlanma (artan bekleme süresiyle)
- Nick kullanımdaysa yedek nick'e geçiş
- Ping/pong, bağlantı durumu ve gecikme göstergesi

### IRCv3 (sunucu destekliyorsa)
- `CAP` müzakeresi
- `sasl`, `server-time`, `message-tags`, `multi-prefix`, `away-notify`, `echo-message`, `account-tag`

### Sohbet
- Kanala girme/çıkma, kanal konusu
- Mesaj (`PRIVMSG`), bildirim (`NOTICE`), eylem (`/me`)
- Özel mesaj (query) pencereleri
- Kullanıcı listesi; IRC önekleri (`~ & @ % +`) Magnup rollerine eşlenir: Founder, SOP, AOP, OP, Voice
- Olaylar: katıldı, ayrıldı, çıktı, nick değiştirdi, atıldı, mod değişti
- mIRC renk ve biçim kodları (kalın, italik, altı çizili, renkler) doğru gösterilir

### Komutlar
`/join`, `/part`, `/msg`, `/query`, `/me`, `/nick`, `/topic`, `/quit`, `/away`, `/raw` (ham IRC satırı)

### Türkçe karakter desteği
Eski Türk IRC ağlarında hâlâ ISO-8859-9 / Windows-1254 kodlamasıyla yazan istemciler var. Gelen satır UTF-8 değilse Türkçe kodlamayla çözülür; sunucu başına kodlama seçilebilir. Böylece "ğ, ş, ı" bozuk görünmez.

### Saklama
- Eklenen sunucular ve ayarlar cihazda saklanır (Linux'ta `~/.local/share/magnup`).
- Parolalar işletim sisteminin güvenli deposunda (Keychain, Keystore, Windows Kimlik Bilgileri, Linux Secret Service).
- Ayarlarda **"Tüm verilerimi sil"** düğmesi: sunucu listesini, ayarları ve anahtarlıktaki parolaları siler. Paket yöneticisi (`apt remove`) kullanıcının ev klasörüne dokunmadığı için, uygulamayı iz bırakmadan kaldırmanın yolu budur.

### Teslim (proje sahibinin kararı, 2026-12-17)
- İlk tur **arayüzlü tam sürüm** olarak teslim edilir; terminal istemcisi sadece geliştirme aracıdır.
- Ubuntu için **`.deb` paketi**: çift tıklayıp kurulur, `sudo apt remove magnup` ile kaldırılır.
- Diğer platformların paketleri sonraki adımlarda.

## Kapsam dışı (sonraki turlar)
- Mesaj geçmişi (`chathistory`), sunucu taraflı log
- DCC dosya/sohbet
- `/list` ile kanal tarama
- Yoksayma listesi, vurgulama/bildirim kuralları
- Bouncer modu

## Yapılacak işler

| # | İş | Nerede | Burada test edilebilir mi |
| --- | --- | --- | --- |
| 1 | IRC satır ayrıştırıcı ve oluşturucu (IRCv3 etiketleri dahil) | `crates/magnup-irc` | Evet |
| 2 | Bağlantı: TCP + TLS, kayıt, CAP, SASL, ping, yeniden bağlanma | `crates/magnup-irc` | Evet |
| 3 | Durum modeli: kanallar, kullanıcılar, roller, olaylar | `crates/magnup-irc` | Evet |
| 4 | Çoklu hesap yöneticisi ve kalıcı ayarlar | `crates/magnup-core` | Evet |
| 5 | Terminal test istemcisi | `crates/magnup-cli` | Evet |
| 6 | Yerel IRC sunucusuna (Ergo) karşı otomatik testler | `crates/magnup-irc/tests` | Evet |
| 7 | Flutter uygulaması: sunucu ekle, kanal listesi, sohbet, kullanıcı listesi | `app/` | Flutter SDK erişimine bağlı |
| 8 | Rust çekirdeği ile Flutter arasında köprü (`flutter_rust_bridge`) | `app/rust` | Flutter SDK erişimine bağlı |

## Test sunucuları
- Otomatik testler: testlerin içine yazılmış sahte IRC sunucusu (`crates/magnup-irc/tests/common/mod.rs`). İlk planda Ergo vardı; çalışma ortamı GitHub'dan indirme yapamadığı için bu yola geçildi. Dış bağımlılık olmadığı için her derlemede ve CI'da çalışır. Gerçek sunucu davranışı elle testte doğrulanacak.
- Elle test: Libera.Chat (`irc.libera.chat:6697`, TLS) ve proje sahibinin seçeceği bir Türk IRC ağı

## İlerleme (2026-12-17)

| # | İş | Durum |
| --- | --- | --- |
| 1 | IRC satır ayrıştırıcı ve oluşturucu | Bitti, testli |
| 2 | Bağlantı: TCP + TLS, kayıt, CAP, SASL, ping, CTCP VERSION/PING yanıtı | Bitti, testli |
| 3 | Durum modeli: kanallar, kullanıcılar, roller, olaylar; mIRC renk kodları; Türkçe kodlama | Bitti, testli |
| 4 | Çoklu hesap yöneticisi, otomatik yeniden bağlanma (2 sn'den 60 sn'ye artan), komut ayrıştırma, hesapları diske kaydetme | Bitti, testli |
| 5 | Terminal test istemcisi (`magnup-cli`) | Bitti |
| 6 | Sahte sunucuya karşı uçtan uca testler | Bitti: 52 test geçiyor |
| 7 | Flutter uygulaması: sunucu ekle, kanal listesi, sohbet, kullanıcı listesi, ayarlar, "Tüm verilerimi sil" | Bitti; Ubuntu 24.04'te derlendi, ekran görüntüleriyle kontrol edildi |
| 8 | Rust-Flutter köprüsü (`crates/magnup-ffi`, bkz. karar 0020) | Bitti, testli |
| 9 | Ubuntu `.deb` paketi (`./derle.sh`) | Bitti; kurma ve kaldırma denendi |
| 11 | Arayüzün ilk mockup'a benzetilmesi (karar 0021), sürüm 0.1.1 | Bitti (2026-12-17) |
| 10 | Proje sahibinin kendi bilgisayarında denemesi | Çalıştı (2026-12-17); ayrıntılı geri bildirim bekleniyor |

### Teknik notlar
- **TLS kütüphanesi:** rustls'in `ring` altyapısı kullanılıyor. rustls bunu yalnızca kuantum sonrası (post-quantum) anahtar değişimini desteklemediği için "eski" olarak işaretliyor. Alternatifi `aws-lc-rs` Android, iOS ve Windows'a derlerken CMake/NASM gerektiriyor. Mobil derlemeler kurulduğunda yeniden değerlendirilecek.
- **Rol eşlemesi:** `~` Founder, `&` SOP, `@` AOP, `%` OP, `+` Voice. Bazı ağlar bu sembolleri farklı kullanabilir; gerekirse sunucu başına ayarlanabilir hale getirilir.
- **Parolalar:** Rust çekirdeği parolaları diske yazmaz; uygulama işletim sisteminin güvenli deposundan okuyup bağlanırken verir.

### Kurulum ve kaldırma (Ubuntu)
```
sudo apt install ./magnup_0.1.1_amd64.deb   # kur
sudo apt purge magnup                        # tamamen kaldır
```
Uygulama içi veriler (sunucu listesi) `~/.local/share/com.magnup.magnup` klasöründe durur; kaldırmadan önce Ayarlar > "Tüm verilerimi sil" ile silinir.

### Anahtarlık (keyring) koruması
Linux'ta parola kütüphanesi, anahtarlık servisi çalışmıyorsa uygulamayı yakalanamayan bir hatayla kapatıyordu (testte yakalandı). Önlem: anahtarlığa sadece parola kaydedilmişse erişilir ve önce D-Bus üzerinden `org.freedesktop.secrets` servisinin varlığı kontrol edilir. Servis yoksa parola sadece uygulama açıkken bellekte tutulur ve kullanıcı uyarılır.

### Demo sunucusu
Gerçek ağ olmadan denemek için: `cargo run -p magnup-irc --example demo_server` (127.0.0.1:6667, `#genel` kanalında konuşan botlar). Uygulamada sunucu olarak `127.0.0.1`, port `6667`, TLS kapalı girin.

### Terminal istemcisini çalıştırma
```
cargo run -p magnup-cli -- irc.libera.chat MaviS --join "#magnup-test"
```
Yazılanlar aktif pencereye gider; `/win #kanal` ile pencere değiştirilir. Diğer komutlar yukarıdaki listede.
