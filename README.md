# Magnup

Yazılı, sesli ve görüntülü sohbeti tek bir masaüstü ve mobil uygulamada birleştiren, herkesin kendi sunucusunu kurabildiği bağımsız bir iletişim ekosistemi.

mIRC'nin özgürlüğü, Discord'un özellikleri, IRC'nin dağıtık yapısı ve Rust'ın performansı.

## Durum

Sürüm **2.0.0**. Kendi sunucusu (`magnupd`, `magnup/1` protokolü), Linux masaüstü, Android ve tarayıcı
uygulamaları, IRC desteği; kanallar, ses ve görüntü, oyunlar ve turnuvalar, botlar, bot mağazası ve
Lua betikleri, özel mesajlarda uçtan uca şifreleme. Resmi sunucu chat.magnup.com, site magnup.com.
Sürüm geçmişi: [`CHANGELOG.md`](CHANGELOG.md) · [English](CHANGELOG.en.md).

## Klasör yapısı

```
magnup/
├── CALISMA-KURALLARI.md          # Çalışma kuralları (önce bunu okuyun)
├── docs/              # Tüm proje dokümanları (Türkçe)
├── protokol/          # magnup/1 protokol belgesi (İngilizce)
├── site/              # magnup.com sitesi
├── crates/            # Rust kütüphaneleri ve sunucu
└── app/               # Flutter uygulaması
```

Başlangıç noktası: [`docs/README.md`](docs/README.md)

## Geliştirme

Gereken: [Rust](https://rustup.rs) (stable).

```
cargo test                 # tüm testler
cargo run -p magnup-cli -- irc.libera.chat MaviS --join "#magnup-test"
```

| Crate | Ne yapar |
| --- | --- |
| `crates/magnup-irc` | IRC kütüphanesi: ayrıştırma, IRCv3, SASL, TLS, kanal/kullanıcı durumu, mIRC renkleri, Türkçe kodlama |
| `crates/magnup-core` | Uygulama çekirdeği: hesap listesi, otomatik yeniden bağlanma, `/komut` ayrıştırma |
| `crates/magnup-cli` | Geliştirme için terminal istemcisi (ürün değil) |

## Lisans

Magnup özgür yazılımdır: deponun büyük bölümü **AGPL-3.0-or-later** ([`LICENSE`](LICENSE)), bot ve oyun
SDK'ları **MIT**, protokol ve belgeler **CC BY 4.0**. "Magnup" adı ve logosu lisansa dahil değildir.
Ayrıntılar: [`LISANSLAR.md`](LISANSLAR.md) · karar: [`docs/kararlar/0049-lisans.md`](docs/kararlar/0049-lisans.md) ·
katkı: [`CONTRIBUTING.md`](CONTRIBUTING.md).
