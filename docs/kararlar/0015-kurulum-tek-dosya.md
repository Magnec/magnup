# 0015: Sunucu kurulumu: tek dosya + kurulum scripti, Docker isteğe bağlı

**Durum:** Kabul edildi
**Tarih:** 2026-12-17

## Bağlam
Kendi sunucusunu kurmak isteyenler için tak-çalıştır bir kurulum hedefleniyor.

## Seçenekler
| Seçenek | Artı | Eksi |
| --- | --- | --- |
| **Tek dosya (`magnupd`) + `install.sh` + systemd** | Docker bilmeden kurulur; sesli odaların UDP port aralığıyla sorun yok, gecikme daha düşük | HTTPS ve TURN'ü gömmek için ek kod |
| Docker Compose ana yol | Self-host topluluğunda yaygın, izole | Ses için ağ ayarı zahmetli; kullanıcının Docker bilmesi gerekir |

## Karar
- **Ana yol:** `curl -fsSL https://magnup.com/install.sh | sh`
- `magnupd` içine gömülü: SQLite veritabanı, Let's Encrypt ile otomatik HTTPS, TURN sunucusu.
- Yönetim: `magnup update`, `magnup backup`, `magnup restore`, `magnup admin ...`
- **Ek seçenek:** Resmi Docker imajı + `docker-compose.yml`. İmajı GitHub Actions her sürümde otomatik üretir; kullanıcı hazır imajı indirir.
- `install.sh`, Docker kuruluysa hangi yolla kurulacağını sorabilir.
- Bizim Hetzner sunucumuz da ana yolla (Docker'sız) çalışır.
