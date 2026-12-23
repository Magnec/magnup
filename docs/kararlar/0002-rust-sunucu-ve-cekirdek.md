# 0002: Sunucu ve istemci çekirdeği Rust ile yazılır

**Durum:** Kabul edildi
**Tarih:** 2026-12-15

## Bağlam
Projenin çıkış fikri Rust ile kendi iletişim motorumuzu yazmaktı. Performans, bellek güvenliği ve tek dilin hem sunucuda hem istemcide kullanılabilmesi hedefleniyor.

## Karar
- Sunucu (`magnupd`) Rust ile yazılır.
- İstemcinin tüm iş mantığı (protokol, IRC, bağlantı yönetimi, yerel veritabanı, şifreleme) ortak bir Rust çekirdeğinde (`magnup-core`) olur. Arayüz bu çekirdeği kullanır, iş mantığı içermez.
- Protokol tanımları tek bir crate'te durur ve hem sunucu hem istemci onu kullanır.

## Sonuçları
- Async çalışma zamanı olarak `tokio`, TLS için `rustls` kullanılır.
- Çekirdek ileride WASM'e derlenip web istemcisinde de kullanılabilir.
