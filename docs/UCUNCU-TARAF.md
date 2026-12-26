# Üçüncü taraf lisansları · Third-party licenses

Magnup'un kullandığı bağımlılıklar ve lisansları. Hepsi AGPL-3.0 ile uyumludur ([karar 0049](kararlar/0049-lisans.md)).
Liste `Cargo.lock`, `app/pubspec.lock` ve `wa-bridge/go.mod`'dan üretilir; bağımlılık değişince yeniden üretilmeli.

Uygulamanın kendisinde **Ayarlar → Hakkında → Lisanslar** Flutter paketlerinin tam lisans metinlerini gösterir.

Yakındakiler (3.1, karar 0051 §A) **yeni bir bağımlılık getirmedi**: zaten listede olan `ring`
(Apache-2.0 AND ISC; Ed25519 imza, SHA-256) ve `base64` (MIT OR Apache-2.0) artık `magnup-proto` ve
`magnup-core`'un da doğrudan bağımlılığı. Android tarafı yalnızca Android'in kendi API'lerini
(Bluetooth LE, L2CAP, Wi-Fi P2P) kullanır; Google Nearby Connections yok.

## Özet

| Lisans | Rust | Flutter |
|---|---|---|
| Toplam | 562 | 147 |

### Rust

- 304 paket: `MIT OR Apache-2.0`
- 93 paket: `Apache-2.0 OR MIT`
- 72 paket: `MIT`
- 18 paket: `Unicode-3.0`
- 14 paket: `Zlib OR Apache-2.0 OR MIT`
- 13 paket: `Unlicense OR MIT`
- 5 paket: `MPL-2.0`
- 5 paket: `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT`
- 4 paket: `Apache-2.0`
- 3 paket: `BSD-3-Clause`
- 3 paket: `Apache-2.0 OR ISC OR MIT`
- 3 paket: `MIT OR Apache-2.0 OR Zlib`
- 2 paket: `MIT OR Apache-2.0 OR BSD-1-Clause`
- 2 paket: `Zlib`
- 2 paket: `MIT OR Zlib OR Apache-2.0`
- 2 paket: `BSD-3-Clause OR Apache-2.0`
- 2 paket: `MIT OR Apache-2.0 OR LGPL-2.1-or-later`
- 2 paket: `ISC`
- 2 paket: `BSD-2-Clause OR Apache-2.0 OR MIT`
- 1 paket: `0BSD OR MIT OR Apache-2.0`
- 1 paket: `(Apache-2.0 OR MIT) AND BSD-3-Clause`
- 1 paket: `MIT AND BSD-3-Clause`
- 1 paket: `Zlib OR MIT OR Apache-2.0`
- 1 paket: `(MIT OR Apache-2.0) AND Apache-2.0`
- 1 paket: `0BSD`
- 1 paket: `Apache-2.0 AND ISC`
- 1 paket: `Apache-2.0 OR BSL-1.0`
- 1 paket: `Apache-2.0 OR GPL-2.0-only`
- 1 paket: `(MIT OR Apache-2.0) AND Unicode-3.0`
- 1 paket: `CDLA-Permissive-2.0`

### Flutter

- 108 paket: BSD-3-Clause (çoğunlukla)
- 26 paket: MIT
- 8 paket: Apache-2.0
- 4 paket: Flutter SDK (BSD-3-Clause)
- 1 paket: MPL-2.0

## Yerel ve gömülü bileşenler

| Bileşen | Lisans | Not |
|---|---|---|
| SQLite (rusqlite `bundled`) | Kamu malı | sunucu ve çekirdek |
| Lua 5.4 (mlua `vendored`) | MIT | sunucu, Lua betikleri |
| WebRTC (flutter_webrtc) | BSD-3-Clause | ses ve görüntü |
| WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`) | LGPL-2.1 / BSD | yalnız Linux, uygulama içi oyun sayfaları (karar 0050 §E); pakete gömülmez, sistemden gelir (`.deb` bağımlılığı) |
| Firebase Cloud Messaging, Google Play services | Google'ın kapalı lisansı | yalnız Android, bildirim; AGPL §7 ek izni ([LISANSLAR.md](../LISANSLAR.md)) |
| Google ML Kit (mobile_scanner) | Google'ın kapalı lisansı | yalnız Android, QR tarama; aynı ek izin |
| apksigner (Android paketiyle gelir) | Apache-2.0 | `NOTICE-apksigner.txt` paketin içinde |
| Manrope, Inter, JetBrains Mono | SIL OFL 1.1 | yazı tipleri |
| cburnett satranç taşları | BSD | `app/assets/chess/LICENSE.txt` |
| MagnupGlyphs (DejaVu Sans alt kümesi) | Bitstream Vera lisansı / kamu malı | `app/assets/fonts/MagnupGlyphs-LICENSE.txt` |

## Rust paketleri

| Paket | Sürüm | Lisans |
|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| aead | 0.5.2 | MIT OR Apache-2.0 |
| aead | 0.6.1 | MIT OR Apache-2.0 |
| aes | 0.8.4 | MIT OR Apache-2.0 |
| aes | 0.9.4 | MIT OR Apache-2.0 |
| aes-gcm | 0.10.3 | Apache-2.0 OR MIT |
| aes-gcm | 0.11.1 | Apache-2.0 OR MIT |
| aes-kw | 0.3.1 | MIT OR Apache-2.0 |
| aho-corasick | 1.1.5 | Unlicense OR MIT |
| android_system_properties | 0.1.7 | MIT OR Apache-2.0 |
| anstream | 1.0.1 | MIT OR Apache-2.0 |
| anstyle | 1.0.15 | MIT OR Apache-2.0 |
| anstyle-parse | 1.0.1 | MIT OR Apache-2.0 |
| anstyle-query | 1.1.6 | MIT OR Apache-2.0 |
| anstyle-wincon | 3.0.12 | MIT OR Apache-2.0 |
| anyhow | 1.0.105 | MIT OR Apache-2.0 |
| arbitrary | 1.5.0 | MIT OR Apache-2.0 |
| arc-swap | 1.9.5 | MIT OR Apache-2.0 |
| argon2 | 0.5.3 | MIT OR Apache-2.0 |
| argon2 | 0.6.0 | MIT OR Apache-2.0 |
| asn1-rs | 0.6.2 | MIT OR Apache-2.0 |
| asn1-rs | 0.7.2 | MIT OR Apache-2.0 |
| asn1-rs-derive | 0.5.1 | MIT OR Apache-2.0 |
| asn1-rs-derive | 0.6.0 | MIT OR Apache-2.0 |
| asn1-rs-impl | 0.2.0 | MIT OR Apache-2.0 |
| async-channel | 1.9.0 | Apache-2.0 OR MIT |
| async-channel | 2.5.0 | Apache-2.0 OR MIT |
| async-compression | 0.4.55 | MIT OR Apache-2.0 |
| async-http-codec | 0.8.0 | Apache-2.0 OR MIT |
| async-imap | 0.10.4 | MIT OR Apache-2.0 |
| async-io | 2.6.0 | Apache-2.0 OR MIT |
| async-net | 2.0.0 | Apache-2.0 OR MIT |
| async-task | 4.8.0 | Apache-2.0 OR MIT |
| async-trait | 0.1.92 | MIT OR Apache-2.0 |
| async-web-client | 0.6.4 | Apache-2.0 OR MIT |
| atomic-waker | 1.1.2 | Apache-2.0 OR MIT |
| autocfg | 1.5.2 | Apache-2.0 OR MIT |
| axum | 0.8.9 | MIT |
| axum-core | 0.5.6 | MIT |
| axum-server | 0.7.3 | MIT |
| base16ct | 0.2.0 | Apache-2.0 OR MIT |
| base16ct | 1.0.0 | Apache-2.0 OR MIT |
| base64 | 0.21.7 | MIT OR Apache-2.0 |
| base64 | 0.22.1 | MIT OR Apache-2.0 |
| base64 | 0.23.1 | MIT OR Apache-2.0 |
| base64ct | 1.8.3 | Apache-2.0 OR MIT |
| bit-vec | 0.9.1 | Apache-2.0 OR MIT |
| bitflags | 2.13.2 | MIT OR Apache-2.0 |
| blake2 | 0.10.6 | MIT OR Apache-2.0 |
| blake2 | 0.11.0 | MIT OR Apache-2.0 |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 |
| block-buffer | 0.12.3 | MIT OR Apache-2.0 |
| block-padding | 0.4.2 | MIT OR Apache-2.0 |
| block2 | 0.6.2 | MIT |
| blocking | 1.7.0 | Apache-2.0 OR MIT |
| bs58 | 0.5.1 | MIT OR Apache-2.0 |
| bstr | 1.14.0 | MIT OR Apache-2.0 |
| bumpalo | 3.20.4 | MIT OR Apache-2.0 |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT |
| byteorder-lite | 0.1.0 | Unlicense OR MIT |
| bytes | 1.12.2 | MIT |
| cbc | 0.2.1 | MIT OR Apache-2.0 |
| cc | 1.14.0 | MIT OR Apache-2.0 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| cfg_aliases | 0.2.2 | MIT |
| chacha20 | 0.10.2 | MIT OR Apache-2.0 |
| chrono | 0.4.46 | MIT OR Apache-2.0 |
| cipher | 0.4.4 | MIT OR Apache-2.0 |
| cipher | 0.5.2 | MIT OR Apache-2.0 |
| clap | 4.6.10 | MIT OR Apache-2.0 |
| clap_builder | 4.6.10 | MIT OR Apache-2.0 |
| clap_derive | 4.6.9 | MIT OR Apache-2.0 |
| clap_lex | 1.1.2 | MIT OR Apache-2.0 |
| cmov | 0.5.4 | Apache-2.0 OR MIT |
| color_quant | 1.1.0 | MIT |
| colorchoice | 1.0.6 | MIT OR Apache-2.0 |
| combine | 4.6.10 | MIT |
| compression-codecs | 0.4.50 | MIT OR Apache-2.0 |
| compression-core | 0.4.34 | MIT OR Apache-2.0 |
| concurrent-queue | 2.5.0 | Apache-2.0 OR MIT |
| const-oid | 0.10.3 | Apache-2.0 OR MIT |
| const-oid | 0.9.6 | Apache-2.0 OR MIT |
| core-foundation-sys | 0.8.7 | MIT OR Apache-2.0 |
| core_detect | 1.0.0 | MIT OR Apache-2.0 |
| cpubits | 0.1.1 | MIT OR Apache-2.0 |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 |
| cpufeatures | 0.3.2 | MIT OR Apache-2.0 |
| crc | 3.4.0 | MIT OR Apache-2.0 |
| crc-catalog | 2.5.0 | MIT OR Apache-2.0 |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 |
| critical-section | 1.2.0 | MIT OR Apache-2.0 |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 |
| crossbeam-epoch | 0.9.21 | MIT OR Apache-2.0 |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 |
| crunchy | 0.2.4 | MIT |
| crypto-bigint | 0.5.5 | Apache-2.0 OR MIT |
| crypto-bigint | 0.7.12 | Apache-2.0 OR MIT |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 |
| crypto-common | 0.2.2 | MIT OR Apache-2.0 |
| crypto-glue | 0.2.3 | MPL-2.0 |
| crypto-primes | 0.7.2 | Apache-2.0 OR MIT |
| ctr | 0.10.1 | MIT OR Apache-2.0 |
| ctr | 0.9.2 | MIT OR Apache-2.0 |
| cts | 0.7.0 | MIT OR Apache-2.0 |
| ctutils | 0.4.9 | Apache-2.0 OR MIT |
| curve25519-dalek | 4.1.3 | BSD-3-Clause |
| curve25519-dalek-derive | 0.1.1 | MIT OR Apache-2.0 |
| darling | 0.24.1 | MIT |
| darling_core | 0.24.1 | MIT |
| darling_macro | 0.24.1 | MIT |
| data-encoding | 2.11.1 | MIT |
| der | 0.7.10 | Apache-2.0 OR MIT |
| der | 0.8.3 | Apache-2.0 OR MIT |
| der-parser | 10.0.0 | MIT OR Apache-2.0 |
| der-parser | 9.0.0 | MIT OR Apache-2.0 |
| der_derive | 0.8.0 | Apache-2.0 OR MIT |
| deranged | 0.5.9 | MIT OR Apache-2.0 |
| derive_arbitrary | 1.5.0 | MIT OR Apache-2.0 |
| digest | 0.10.7 | MIT OR Apache-2.0 |
| digest | 0.11.3 | MIT OR Apache-2.0 |
| dispatch2 | 0.3.1 | Zlib OR Apache-2.0 OR MIT |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 |
| dyn-clone | 1.0.20 | MIT OR Apache-2.0 |
| ecdsa | 0.16.9 | Apache-2.0 OR MIT |
| ecdsa | 0.17.1 | Apache-2.0 OR MIT |
| ed25519 | 2.2.3 | Apache-2.0 OR MIT |
| ed25519-dalek | 2.2.0 | BSD-3-Clause |
| either | 1.19.0 | MIT OR Apache-2.0 |
| elliptic-curve | 0.13.8 | Apache-2.0 OR MIT |
| elliptic-curve | 0.14.3 | Apache-2.0 OR MIT |
| email-encoding | 0.4.4 | MIT OR Apache-2.0 |
| email_address | 0.2.10 | MIT OR Apache-2.0 |
| encoding_rs | 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| enum-as-inner | 0.6.1 | MIT OR Apache-2.0 |
| equivalent | 1.0.3 | Apache-2.0 OR MIT |
| errno | 0.3.15 | MIT OR Apache-2.0 |
| event-listener | 2.5.3 | Apache-2.0 OR MIT |
| event-listener | 5.4.2 | Apache-2.0 OR MIT |
| event-listener-strategy | 0.5.4 | Apache-2.0 OR MIT |
| fallible-iterator | 0.3.0 | MIT OR Apache-2.0 |
| fallible-streaming-iterator | 0.1.9 | MIT OR Apache-2.0 |
| fastrand | 2.5.0 | Apache-2.0 OR MIT |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 |
| ff | 0.13.1 | MIT OR Apache-2.0 |
| ff | 0.14.0 | MIT OR Apache-2.0 |
| fiat-crypto | 0.2.9 | MIT OR Apache-2.0 OR BSD-1-Clause |
| fiat-crypto | 0.3.0 | MIT OR Apache-2.0 OR BSD-1-Clause |
| find-msvc-tools | 0.1.18 | MIT OR Apache-2.0 |
| flagset | 0.4.7 | Apache-2.0 |
| flate2 | 1.1.11 | MIT OR Apache-2.0 |
| fnv | 1.0.7 | Apache-2.0 OR MIT |
| foldhash | 0.1.5 | Zlib |
| foreign-types | 0.3.2 | MIT OR Apache-2.0 |
| foreign-types-shared | 0.1.1 | MIT OR Apache-2.0 |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 |
| fs-err | 3.3.2 | MIT OR Apache-2.0 |
| futures | 0.3.34 | MIT OR Apache-2.0 |
| futures-channel | 0.3.34 | MIT OR Apache-2.0 |
| futures-core | 0.3.34 | MIT OR Apache-2.0 |
| futures-executor | 0.3.34 | MIT OR Apache-2.0 |
| futures-io | 0.3.34 | MIT OR Apache-2.0 |
| futures-lite | 2.7.0 | Apache-2.0 OR MIT |
| futures-macro | 0.3.34 | MIT OR Apache-2.0 |
| futures-rustls | 0.26.0 | MIT OR Apache-2.0 |
| futures-sink | 0.3.34 | MIT OR Apache-2.0 |
| futures-task | 0.3.34 | MIT OR Apache-2.0 |
| futures-util | 0.3.34 | MIT OR Apache-2.0 |
| generic-array | 0.14.7 | MIT |
| getrandom | 0.2.17 | MIT OR Apache-2.0 |
| getrandom | 0.3.4 | MIT OR Apache-2.0 |
| getrandom | 0.4.4 | MIT OR Apache-2.0 |
| ghash | 0.5.1 | Apache-2.0 OR MIT |
| ghash | 0.6.0 | Apache-2.0 OR MIT |
| gif | 0.14.2 | MIT OR Apache-2.0 |
| glass_pumpkin | 2.0.0 | MIT OR Apache-2.0 |
| grammers-client | 0.12.0 | MIT OR Apache-2.0 |
| grammers-crypto | 0.12.0 | MIT OR Apache-2.0 |
| grammers-mtproto | 0.12.0 | MIT OR Apache-2.0 |
| grammers-mtsender | 0.12.0 | MIT OR Apache-2.0 |
| grammers-session | 0.12.0 | MIT OR Apache-2.0 |
| grammers-tl-gen | 0.12.0 | MIT OR Apache-2.0 |
| grammers-tl-parser | 2.0.0 | MIT OR Apache-2.0 |
| grammers-tl-types | 0.12.0 | MIT OR Apache-2.0 |
| group | 0.13.0 | MIT OR Apache-2.0 |
| group | 0.14.0 | MIT OR Apache-2.0 |
| h2 | 0.4.21 | MIT |
| half | 2.7.1 | MIT OR Apache-2.0 |
| hashbrown | 0.12.3 | MIT OR Apache-2.0 |
| hashbrown | 0.15.5 | MIT OR Apache-2.0 |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 |
| hashify | 0.2.9 | Apache-2.0 OR MIT |
| hashlink | 0.10.0 | MIT OR Apache-2.0 |
| heck | 0.5.0 | MIT OR Apache-2.0 |
| hermit-abi | 0.5.3 | MIT OR Apache-2.0 |
| hex | 0.4.3 | MIT OR Apache-2.0 |
| hickory-proto | 0.25.2 | MIT OR Apache-2.0 |
| hickory-resolver | 0.25.2 | MIT OR Apache-2.0 |
| hkdf | 0.12.4 | MIT OR Apache-2.0 |
| hkdf | 0.13.0 | MIT OR Apache-2.0 |
| hmac | 0.12.1 | MIT OR Apache-2.0 |
| hmac | 0.13.0 | MIT OR Apache-2.0 |
| http | 1.6.0 | MIT OR Apache-2.0 |
| http-body | 1.1.0 | MIT |
| http-body-util | 0.1.5 | MIT |
| httparse | 1.10.1 | MIT OR Apache-2.0 |
| httpdate | 1.0.4 | MIT OR Apache-2.0 |
| hybrid-array | 0.4.16 | MIT OR Apache-2.0 |
| hyper | 1.13.1 | MIT |
| hyper-rustls | 0.27.11 | Apache-2.0 OR ISC OR MIT |
| hyper-util | 0.1.22 | MIT |
| iana-time-zone | 0.1.65 | MIT OR Apache-2.0 |
| iana-time-zone-haiku | 0.1.2 | MIT OR Apache-2.0 |
| icu_collections | 2.4.0 | Unicode-3.0 |
| icu_locale_core | 2.4.0 | Unicode-3.0 |
| icu_normalizer | 2.4.0 | Unicode-3.0 |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 |
| icu_properties | 2.4.0 | Unicode-3.0 |
| icu_properties_data | 2.4.0 | Unicode-3.0 |
| icu_provider | 2.4.0 | Unicode-3.0 |
| ident_case | 1.0.1 | MIT OR Apache-2.0 |
| idna | 1.1.0 | MIT OR Apache-2.0 |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT |
| image | 0.25.10 | MIT OR Apache-2.0 |
| image-webp | 0.2.5 | MIT OR Apache-2.0 |
| imap-proto | 0.16.7 | MIT OR Apache-2.0 |
| indexmap | 1.9.3 | Apache-2.0 OR MIT |
| indexmap | 2.15.0 | Apache-2.0 OR MIT |
| inout | 0.1.4 | MIT OR Apache-2.0 |
| inout | 0.2.6 | MIT OR Apache-2.0 |
| ipconfig | 0.3.5 | MIT OR Apache-2.0 |
| ipnet | 2.12.3 | MIT OR Apache-2.0 |
| is_terminal_polyfill | 1.70.2 | MIT OR Apache-2.0 |
| itoa | 1.0.19 | MIT OR Apache-2.0 |
| jiff | 0.2.46 | Unlicense OR MIT |
| jiff | 1.1.1 | Unlicense OR MIT |
| jiff-core | 0.1.8 | Unlicense OR MIT |
| jiff-core | 1.1.1 | Unlicense OR MIT |
| jiff-static | 0.2.46 | Unlicense OR MIT |
| jiff-static | 1.1.1 | Unlicense OR MIT |
| jiff-tzdb | 0.1.10 | Unlicense OR MIT |
| jiff-tzdb | 1.0.0 | Unlicense OR MIT |
| jiff-tzdb-platform | 0.1.3 | Unlicense OR MIT |
| jiff-tzdb-platform | 1.0.0 | Unlicense OR MIT |
| js-sys | 0.3.107 | MIT OR Apache-2.0 |
| kbkdf | 0.1.0-rc.1 | MIT OR Apache-2.0 |
| lazy_static | 1.5.1 | MIT OR Apache-2.0 |
| lettre | 0.11.26 | MIT |
| libc | 0.2.191 | MIT OR Apache-2.0 |
| libm | 0.2.16 | MIT |
| libsqlite3-sys | 0.35.0 | MIT |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| litemap | 0.8.3 | Unicode-3.0 |
| locate-locale | 0.2.0 | MIT OR Apache-2.0 |
| lock_api | 0.4.14 | MIT OR Apache-2.0 |
| log | 0.4.35 | MIT OR Apache-2.0 |
| lru-slab | 0.1.3 | MIT OR Apache-2.0 OR Zlib |
| lua-src | 551.1.1 | MIT |
| luajit-src | 210.7.5+63c8f1a | MIT |
| mail-parser | 0.11.9 | Apache-2.0 OR MIT |
| matchers | 0.2.0 | MIT |
| matchit | 0.8.4 | MIT AND BSD-3-Clause |
| maybe-dangling | 0.1.2 | Zlib OR MIT OR Apache-2.0 |
| md-5 | 0.10.6 | MIT OR Apache-2.0 |
| md5 | 0.8.1 | Apache-2.0 OR MIT |
| memchr | 2.8.4 | Unlicense OR MIT |
| mime | 0.3.18 | MIT OR Apache-2.0 |
| mime_guess | 2.0.5 | MIT |
| minimal-lexical | 0.2.1 | MIT OR Apache-2.0 |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| mio | 1.2.6 | MIT |
| mlua | 0.12.3 | MIT |
| mlua-sys | 0.14.0 | MIT |
| moka | 0.12.16 | (MIT OR Apache-2.0) AND Apache-2.0 |
| moxcms | 0.8.2 | BSD-3-Clause OR Apache-2.0 |
| multiversion_no_op | 1.0.0 | Apache-2.0 OR MIT |
| nix | 0.31.4 | MIT |
| nom | 7.1.3 | MIT |
| nom | 8.0.0 | MIT |
| nu-ansi-term | 0.50.3 | MIT |
| num-bigint | 0.4.8 | MIT OR Apache-2.0 |
| num-bigint | 0.5.1 | MIT OR Apache-2.0 |
| num-bigint-dig | 0.8.6 | MIT OR Apache-2.0 |
| num-conv | 0.2.2 | MIT OR Apache-2.0 |
| num-integer | 0.1.47 | MIT OR Apache-2.0 |
| num-iter | 0.1.46 | MIT OR Apache-2.0 |
| num-traits | 0.2.19 | MIT OR Apache-2.0 |
| objc2 | 0.6.5 | MIT |
| objc2-cloud-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-core-data | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-core-foundation | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-core-graphics | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-core-image | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-core-location | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-core-text | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-encode | 4.1.0 | MIT |
| objc2-foundation | 0.3.2 | MIT |
| objc2-io-surface | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-quartz-core | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-ui-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-user-notifications | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| oid-registry | 0.7.1 | MIT OR Apache-2.0 |
| oid-registry | 0.8.1 | MIT OR Apache-2.0 |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| once_cell_polyfill | 1.70.2 | MIT OR Apache-2.0 |
| opaque-debug | 0.3.1 | MIT OR Apache-2.0 |
| openssl | 0.10.82 | Apache-2.0 |
| openssl-macros | 0.1.2 | MIT OR Apache-2.0 |
| openssl-src | 300.6.1+3.6.3 | MIT OR Apache-2.0 |
| openssl-sys | 0.9.118 | MIT |
| os_info | 3.15.0 | MIT |
| p256 | 0.13.2 | Apache-2.0 OR MIT |
| p256 | 0.14.0 | Apache-2.0 OR MIT |
| p384 | 0.14.0 | Apache-2.0 OR MIT |
| p521 | 0.14.1 | Apache-2.0 OR MIT |
| parking | 2.2.1 | Apache-2.0 OR MIT |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 |
| password-hash | 0.5.0 | MIT OR Apache-2.0 |
| password-hash | 0.6.1 | MIT OR Apache-2.0 |
| pbkdf2 | 0.13.0 | MIT OR Apache-2.0 |
| pem | 3.0.6 | MIT |
| pem-rfc7468 | 0.7.0 | Apache-2.0 OR MIT |
| pem-rfc7468 | 1.0.0 | Apache-2.0 OR MIT |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 |
| phc | 0.6.1 | Apache-2.0 OR MIT |
| pin-project | 1.2.0 | Apache-2.0 OR MIT |
| pin-project-internal | 1.2.0 | Apache-2.0 OR MIT |
| pin-project-lite | 0.2.19 | Apache-2.0 OR MIT |
| pin-utils | 0.1.1 | MIT OR Apache-2.0 |
| piper | 0.2.5 | MIT OR Apache-2.0 |
| pkcs1 | 0.7.5 | Apache-2.0 OR MIT |
| pkcs1 | 0.8.0 | Apache-2.0 OR MIT |
| pkcs5 | 0.8.1 | Apache-2.0 OR MIT |
| pkcs8 | 0.10.2 | Apache-2.0 OR MIT |
| pkcs8 | 0.11.0 | Apache-2.0 OR MIT |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 |
| png | 0.18.1 | MIT OR Apache-2.0 |
| polling | 3.12.0 | Apache-2.0 OR MIT |
| polyval | 0.6.2 | Apache-2.0 OR MIT |
| polyval | 0.7.3 | Apache-2.0 OR MIT |
| portable-atomic | 1.15.0 | Apache-2.0 OR MIT |
| portable-atomic-util | 0.2.8 | Apache-2.0 OR MIT |
| potential_utf | 0.1.6 | Unicode-3.0 |
| powerfmt | 0.2.1 | MIT OR Apache-2.0 |
| ppv-lite86 | 0.2.21 | MIT OR Apache-2.0 |
| primefield | 0.14.0 | Apache-2.0 OR MIT |
| primeorder | 0.13.6 | Apache-2.0 OR MIT |
| primeorder | 0.14.0 | Apache-2.0 OR MIT |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| pxfm | 0.2.2 | BSD-3-Clause OR Apache-2.0 |
| quick-error | 2.0.1 | MIT OR Apache-2.0 |
| quick-xml | 0.41.0 | MIT |
| quinn | 0.11.12 | MIT OR Apache-2.0 |
| quinn-proto | 0.11.19 | MIT OR Apache-2.0 |
| quinn-udp | 0.5.16 | MIT OR Apache-2.0 |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| quoted_printable | 0.5.2 | 0BSD |
| r-efi | 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |
| r-efi | 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |
| rand | 0.10.5 | MIT OR Apache-2.0 |
| rand | 0.8.8 | MIT OR Apache-2.0 |
| rand | 0.9.5 | MIT OR Apache-2.0 |
| rand_chacha | 0.10.1 | MIT OR Apache-2.0 |
| rand_chacha | 0.3.1 | MIT OR Apache-2.0 |
| rand_chacha | 0.9.0 | MIT OR Apache-2.0 |
| rand_core | 0.10.1 | MIT OR Apache-2.0 |
| rand_core | 0.6.4 | MIT OR Apache-2.0 |
| rand_core | 0.9.5 | MIT OR Apache-2.0 |
| rand_pcg | 0.10.3 | MIT OR Apache-2.0 |
| rcgen | 0.13.2 | MIT OR Apache-2.0 |
| rcgen | 0.14.12 | MIT OR Apache-2.0 |
| redox_syscall | 0.5.18 | MIT |
| ref-cast | 1.0.27 | MIT OR Apache-2.0 |
| ref-cast-impl | 1.0.27 | MIT OR Apache-2.0 |
| regex | 1.13.2 | MIT OR Apache-2.0 |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 |
| reqwest | 0.12.28 | MIT OR Apache-2.0 |
| resolv-conf | 0.7.6 | MIT OR Apache-2.0 |
| rfc6979 | 0.4.0 | Apache-2.0 OR MIT |
| rfc6979 | 0.6.0 | Apache-2.0 OR MIT |
| ring | 0.17.14 | Apache-2.0 AND ISC |
| rsa | 0.10.0 | MIT OR Apache-2.0 |
| rsa | 0.9.10 | MIT OR Apache-2.0 |
| rusqlite | 0.37.0 | MIT |
| rustc-hash | 2.1.5 | Apache-2.0 OR MIT |
| rustc_version | 0.4.1 | MIT OR Apache-2.0 |
| rusticata-macros | 4.1.0 | MIT OR Apache-2.0 |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| rustls | 0.23.49 | Apache-2.0 OR ISC OR MIT |
| rustls-acme | 0.14.1 | Apache-2.0 OR MIT |
| rustls-pemfile | 2.2.0 | Apache-2.0 OR ISC OR MIT |
| rustls-pki-types | 1.16.0 | MIT OR Apache-2.0 |
| rustls-webpki | 0.103.17 | ISC |
| rustversion | 1.0.23 | MIT OR Apache-2.0 |
| ryu | 1.0.23 | Apache-2.0 OR BSL-1.0 |
| salsa20 | 0.11.0 | MIT OR Apache-2.0 |
| schemars | 0.9.0 | MIT |
| schemars | 1.2.3 | MIT |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 |
| scrypt | 0.12.0 | MIT OR Apache-2.0 |
| sctp-proto | 0.5.0 | MIT OR Apache-2.0 |
| sec1 | 0.7.3 | Apache-2.0 OR MIT |
| sec1 | 0.8.1 | Apache-2.0 OR MIT |
| self_cell | 1.3.0 | Apache-2.0 OR GPL-2.0-only |
| semver | 1.0.28 | MIT OR Apache-2.0 |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde_cbor_2 | 0.13.0 | MIT OR Apache-2.0 |
| serde_core | 1.0.230 | MIT OR Apache-2.0 |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| serde_path_to_error | 0.1.20 | MIT OR Apache-2.0 |
| serde_spanned | 1.1.3 | MIT OR Apache-2.0 |
| serde_urlencoded | 0.7.1 | MIT OR Apache-2.0 |
| serde_with | 3.25.0 | MIT OR Apache-2.0 |
| serde_with_macros | 3.25.0 | MIT OR Apache-2.0 |
| serdect | 0.4.3 | Apache-2.0 OR MIT |
| sha1 | 0.10.7 | MIT OR Apache-2.0 |
| sha1 | 0.11.0 | MIT OR Apache-2.0 |
| sha2 | 0.10.9 | MIT OR Apache-2.0 |
| sha2 | 0.11.3 | MIT OR Apache-2.0 |
| sharded-slab | 0.1.7 | MIT |
| shlex | 2.0.1 | MIT OR Apache-2.0 |
| signal-hook-registry | 1.4.9 | MIT OR Apache-2.0 |
| signature | 2.2.0 | Apache-2.0 OR MIT |
| signature | 3.0.0 | Apache-2.0 OR MIT |
| simd-adler32 | 0.3.10 | MIT |
| simdutf8 | 0.1.5 | MIT OR Apache-2.0 |
| slab | 0.4.12 | MIT |
| smallvec | 1.16.6 | MIT OR Apache-2.0 |
| socket2 | 0.6.7 | MIT OR Apache-2.0 |
| spin | 0.9.9 | MIT |
| spki | 0.7.3 | Apache-2.0 OR MIT |
| spki | 0.8.1 | Apache-2.0 OR MIT |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 |
| stop-token | 0.7.0 | MIT OR Apache-2.0 |
| strsim | 0.11.1 | MIT |
| subtle | 2.6.1 | BSD-3-Clause |
| syn | 2.0.119 | MIT OR Apache-2.0 |
| syn | 3.0.10 | MIT OR Apache-2.0 |
| sync_wrapper | 1.0.3 | Apache-2.0 |
| synstructure | 0.13.2 | MIT |
| synstructure | 0.14.0 | MIT |
| tagptr | 0.2.0 | MIT OR Apache-2.0 |
| tempfile | 3.27.0 | MIT OR Apache-2.0 |
| thiserror | 1.0.69 | MIT OR Apache-2.0 |
| thiserror | 2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl | 1.0.69 | MIT OR Apache-2.0 |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 |
| thread_local | 1.1.10 | MIT OR Apache-2.0 |
| time | 0.3.55 | MIT OR Apache-2.0 |
| time-core | 0.1.9 | MIT OR Apache-2.0 |
| time-macros | 0.2.32 | MIT OR Apache-2.0 |
| tinystr | 0.8.5 | Unicode-3.0 |
| tinyvec | 1.13.3 | Zlib OR Apache-2.0 OR MIT |
| tls_codec | 0.4.2 | Apache-2.0 OR MIT |
| tls_codec_derive | 0.4.2 | Apache-2.0 OR MIT |
| tokio | 1.54.2 | MIT |
| tokio-macros | 2.7.2 | MIT |
| tokio-rustls | 0.26.6 | MIT OR Apache-2.0 |
| tokio-tungstenite | 0.29.0 | MIT |
| tokio-util | 0.7.20 | MIT |
| toml | 0.9.12+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_datetime | 0.7.5+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_parser | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_writer | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| tower | 0.5.3 | MIT |
| tower-http | 0.6.11 | MIT |
| tower-layer | 0.3.3 | MIT |
| tower-service | 0.3.3 | MIT |
| tracing | 0.1.45 | MIT |
| tracing-attributes | 0.1.32 | MIT |
| tracing-core | 0.1.37 | MIT |
| tracing-log | 0.2.0 | MIT |
| tracing-subscriber | 0.3.24 | MIT |
| try-lock | 0.2.5 | MIT |
| tungstenite | 0.29.0 | MIT OR Apache-2.0 |
| typenum | 1.20.1 | MIT OR Apache-2.0 |
| unicase | 2.10.0 | MIT OR Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| universal-hash | 0.5.1 | MIT OR Apache-2.0 |
| universal-hash | 0.6.1 | MIT OR Apache-2.0 |
| untrusted | 0.9.0 | ISC |
| url | 2.5.9 | MIT OR Apache-2.0 |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT |
| utf8parse | 0.2.2 | Apache-2.0 OR MIT |
| utf_types | 1.0.0 | Apache-2.0 OR MIT |
| uuid | 1.29.3 | Apache-2.0 OR MIT |
| valuable | 0.1.1 | MIT |
| vcpkg | 0.2.15 | MIT OR Apache-2.0 |
| version_check | 0.9.5 | MIT OR Apache-2.0 |
| want | 0.3.2 | MIT |
| wasi | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| wasip2 | 1.0.4+wasi-0.2.12 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| wasm-bindgen | 0.2.130 | MIT OR Apache-2.0 |
| wasm-bindgen-futures | 0.4.80 | MIT OR Apache-2.0 |
| wasm-bindgen-macro | 0.2.130 | MIT OR Apache-2.0 |
| wasm-bindgen-macro-support | 0.2.130 | MIT OR Apache-2.0 |
| wasm-bindgen-shared | 0.2.130 | MIT OR Apache-2.0 |
| web-sys | 0.3.107 | MIT OR Apache-2.0 |
| web-time | 1.1.0 | MIT OR Apache-2.0 |
| webauthn-attestation-ca | 0.6.3 | MPL-2.0 |
| webauthn-rs | 0.6.3 | MPL-2.0 |
| webauthn-rs-core | 0.6.3 | MPL-2.0 |
| webauthn-rs-proto | 0.6.3 | MPL-2.0 |
| webpki-roots | 1.0.12 | CDLA-Permissive-2.0 |
| weezl | 0.1.12 | MIT OR Apache-2.0 |
| which | 8.0.7 | MIT |
| widestring | 1.2.1 | MIT OR Apache-2.0 |
| winapi | 0.3.9 | MIT OR Apache-2.0 |
| winapi-i686-pc-windows-gnu | 0.4.0 | MIT OR Apache-2.0 |
| winapi-x86_64-pc-windows-gnu | 0.4.0 | MIT OR Apache-2.0 |
| windows-core | 0.62.2 | MIT OR Apache-2.0 |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 |
| windows-link | 0.101.0 | MIT OR Apache-2.0 |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |
| windows-registry | 0.101.0 | MIT OR Apache-2.0 |
| windows-result | 0.101.0 | MIT OR Apache-2.0 |
| windows-result | 0.4.1 | MIT OR Apache-2.0 |
| windows-strings | 0.101.0 | MIT OR Apache-2.0 |
| windows-strings | 0.5.1 | MIT OR Apache-2.0 |
| windows-sys | 0.101.0 | MIT OR Apache-2.0 |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 |
| windows_aarch64_gnullvm | 0.52.6 | MIT OR Apache-2.0 |
| windows_aarch64_msvc | 0.52.6 | MIT OR Apache-2.0 |
| windows_i686_gnu | 0.52.6 | MIT OR Apache-2.0 |
| windows_i686_gnullvm | 0.52.6 | MIT OR Apache-2.0 |
| windows_i686_msvc | 0.52.6 | MIT OR Apache-2.0 |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 |
| windows_x86_64_gnullvm | 0.52.6 | MIT OR Apache-2.0 |
| windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 |
| winnow | 0.7.15 | MIT |
| winnow | 1.0.5 | MIT |
| wit-bindgen | 0.57.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| wnaf | 0.14.1 | Apache-2.0 OR MIT |
| writeable | 0.6.4 | Unicode-3.0 |
| x509-cert | 0.3.2 | Apache-2.0 OR MIT |
| x509-parser | 0.16.0 | MIT OR Apache-2.0 |
| x509-parser | 0.18.1 | MIT OR Apache-2.0 |
| yasna | 0.5.2 | MIT OR Apache-2.0 |
| yasna | 0.6.0 | MIT OR Apache-2.0 |
| yoke | 0.8.4 | Unicode-3.0 |
| yoke-derive | 0.8.4 | Unicode-3.0 |
| zerocopy | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
| zerocopy-derive | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
| zerofrom | 0.1.8 | Unicode-3.0 |
| zerofrom-derive | 0.1.8 | Unicode-3.0 |
| zeroize | 1.9.2 | Apache-2.0 OR MIT |
| zeroize_derive | 1.5.0 | Apache-2.0 OR MIT |
| zerotrie | 0.2.5 | Unicode-3.0 |
| zerovec | 0.11.9 | Unicode-3.0 |
| zerovec-derive | 0.11.7 | Unicode-3.0 |
| zip | 2.6.1 | MIT |
| zlib-rs | 0.6.10 | Zlib |
| zmij | 1.0.23 | MIT |
| zopfli | 0.8.4 | Apache-2.0 |
| zune-core | 0.5.5 | MIT OR Apache-2.0 OR Zlib |
| zune-jpeg | 0.5.17 | MIT OR Apache-2.0 OR Zlib |

## Go paketleri (yalnız `magnup-wa-bridge`)

WhatsApp yardımcısı ayrı bir programdır. `go.mod` sürümleri belirler. `libsignal` GPL-3.0 lisanslıdır;
GPL-3.0 ile AGPL-3.0 birlikte dağıtılabilir (iki lisansın 13. maddesi).

| Paket | Sürüm | Lisans |
|---|---|---|
| filippo.io/edwards25519 | v1.2.0 | BSD-3-Clause |
| github.com/beeper/argo-go | v1.1.2 | MIT |
| github.com/coder/websocket | v1.8.16 | ISC |
| github.com/dustin/go-humanize | v1.1.0 | MIT |
| github.com/elliotchance/orderedmap/v3 | v3.1.0 | MIT |
| github.com/google/uuid | v1.6.0 | BSD-3-Clause |
| github.com/mattn/go-colorable | v0.1.14 | MIT |
| github.com/mattn/go-isatty | v0.0.24 | MIT |
| github.com/petermattis/goid | v0.0.0-20261216001037-62aa10022a66 | Apache-2.0 |
| github.com/remyoudompheng/bigfft | v0.0.0-20230129092748-24d4a6f8daec | BSD-3-Clause |
| github.com/rs/zerolog | v1.35.1 | MIT |
| github.com/vektah/gqlparser/v2 | v2.5.27 | MIT |
| go.mau.fi/libsignal | v0.2.3 | GPL-3.0 |
| go.mau.fi/util | v0.12.0 | MPL-2.0 |
| go.mau.fi/whatsmeow | v0.0.0-20261222190848-64f7de68a738 | MPL-2.0 |
| golang.org/x/{crypto,exp,net,sync,sys,text} | `go.mod` | BSD-3-Clause |
| google.golang.org/protobuf | v1.36.12 | BSD-3-Clause |
| modernc.org/{sqlite,libc,mathutil,memory} | `go.mod` | BSD-3-Clause |

## Flutter paketleri

| Paket | Sürüm | Lisans |
|---|---|---|
| _flutterfire_internals | 1.4.0 | BSD-3-Clause (çoğunlukla) |
| archive | 4.7.1 | MIT |
| args | 2.7.0 | BSD-3-Clause (çoğunlukla) |
| async | 2.13.1 | BSD-3-Clause (çoğunlukla) |
| boolean_selector | 2.1.2 | BSD-3-Clause (çoğunlukla) |
| characters | 1.4.1 | BSD-3-Clause (çoğunlukla) |
| cli_util | 0.6.2 | BSD-3-Clause (çoğunlukla) |
| clock | 1.1.3 | Apache-2.0 |
| code_assets | 2.2.0 | BSD-3-Clause (çoğunlukla) |
| collection | 1.19.1 | BSD-3-Clause (çoğunlukla) |
| cross_file | 0.3.5+5 | BSD-3-Clause (çoğunlukla) |
| crypto | 3.0.8 | BSD-3-Clause (çoğunlukla) |
| cryptography | 2.9.0 | Apache-2.0 |
| dart_webrtc | 1.9.0 | MIT |
| dbus | 0.8.1 | MPL-2.0 |
| fake_async | 1.3.3 | Apache-2.0 |
| ffi | 2.2.0 | BSD-3-Clause (çoğunlukla) |
| ffi_leak_tracker | 0.1.2 | BSD-3-Clause (çoğunlukla) |
| file_selector | 1.1.0 | BSD-3-Clause (çoğunlukla) |
| file_selector_android | 0.5.2+11 | Apache-2.0 |
| file_selector_ios | 0.5.3+7 | BSD-3-Clause (çoğunlukla) |
| file_selector_linux | 0.9.4+1 | BSD-3-Clause (çoğunlukla) |
| file_selector_macos | 0.9.5+2 | BSD-3-Clause (çoğunlukla) |
| file_selector_platform_interface | 2.7.0 | BSD-3-Clause (çoğunlukla) |
| file_selector_web | 0.9.5 | BSD-3-Clause (çoğunlukla) |
| file_selector_windows | 0.9.3+6 | BSD-3-Clause (çoğunlukla) |
| firebase_core | 5.3.0 | BSD-3-Clause (çoğunlukla) |
| firebase_core_platform_interface | 8.2.0 | BSD-3-Clause (çoğunlukla) |
| firebase_core_web | 4.3.0 | BSD-3-Clause (çoğunlukla) |
| firebase_messaging | 17.2.0 | BSD-3-Clause (çoğunlukla) |
| firebase_messaging_platform_interface | 4.12.1 | BSD-3-Clause (çoğunlukla) |
| firebase_messaging_web | 4.4.0 | BSD-3-Clause (çoğunlukla) |
| fixnum | 1.1.1 | BSD-3-Clause (çoğunlukla) |
| flutter | 0.0.0 | Flutter SDK (BSD-3-Clause) |
| flutter_local_notifications | 23.2.0 | BSD-3-Clause (çoğunlukla) |
| flutter_local_notifications_linux | 9.0.0 | BSD-3-Clause (çoğunlukla) |
| flutter_local_notifications_platform_interface | 13.0.0 | BSD-3-Clause (çoğunlukla) |
| flutter_local_notifications_web | 2.1.1 | BSD-3-Clause (çoğunlukla) |
| flutter_local_notifications_windows | 4.1.0 | BSD-3-Clause (çoğunlukla) |
| flutter_secure_storage | 11.2.0 | BSD-3-Clause (çoğunlukla) |
| flutter_secure_storage_darwin | 0.4.3 | BSD-3-Clause (çoğunlukla) |
| flutter_secure_storage_linux | 3.0.3 | BSD-3-Clause (çoğunlukla) |
| flutter_secure_storage_platform_interface | 2.1.1 | BSD-3-Clause (çoğunlukla) |
| flutter_secure_storage_web | 2.1.1 | BSD-3-Clause (çoğunlukla) |
| flutter_secure_storage_windows | 4.2.2 | BSD-3-Clause (çoğunlukla) |
| flutter_svg | 2.6.0 | MIT |
| flutter_test | 0.0.0 | Flutter SDK (BSD-3-Clause) |
| flutter_web_plugins | 0.0.0 | Flutter SDK (BSD-3-Clause) |
| flutter_webrtc | 1.8.0 | MIT |
| hooks | 2.2.0 | BSD-3-Clause (çoğunlukla) |
| http | 1.7.0 | BSD-3-Clause (çoğunlukla) |
| http_parser | 4.1.3 | BSD-3-Clause (çoğunlukla) |
| image | 4.13.1 | MIT |
| jni | 1.3.0 | BSD-3-Clause (çoğunlukla) |
| jni_flutter | 1.1.1 | BSD-3-Clause (çoğunlukla) |
| jni_util | 1.0.1 | BSD-3-Clause (çoğunlukla) |
| json_annotation | 4.12.0 | BSD-3-Clause (çoğunlukla) |
| leak_tracker | 11.0.2 | BSD-3-Clause (çoğunlukla) |
| leak_tracker_flutter_testing | 3.0.10 | BSD-3-Clause (çoğunlukla) |
| leak_tracker_testing | 3.0.2 | BSD-3-Clause (çoğunlukla) |
| listen | 1.0.1 | BSD-3-Clause (çoğunlukla) |
| logger | 2.8.0 | MIT |
| logging | 1.3.0 | BSD-3-Clause (çoğunlukla) |
| matcher | 0.12.20 | BSD-3-Clause (çoğunlukla) |
| material_color_utilities | 0.13.0 | Apache-2.0 |
| media_kit | 1.2.6 | MIT |
| media_kit_libs_android_video | 1.3.8 | MIT |
| media_kit_libs_linux | 1.2.1 | MIT |
| media_kit_video | 2.0.1 | MIT |
| meta | 1.19.0 | BSD-3-Clause (çoğunlukla) |
| mobile_scanner | 7.5.1 | BSD-3-Clause (çoğunlukla) |
| objective_c | 9.6.4 | BSD-3-Clause (çoğunlukla) |
| package_config | 3.0.0 | BSD-3-Clause (çoğunlukla) |
| package_info_plus | 10.2.2 | BSD-3-Clause (çoğunlukla) |
| package_info_plus_platform_interface | 4.1.0 | BSD-3-Clause (çoğunlukla) |
| passkeys_android | 2.15.0 | BSD-3-Clause (çoğunlukla) |
| passkeys_platform_interface | 2.11.0 | BSD-3-Clause (çoğunlukla) |
| path | 1.9.1 | BSD-3-Clause (çoğunlukla) |
| path_parsing | 1.1.0 | MIT |
| path_provider | 2.1.7 | BSD-3-Clause (çoğunlukla) |
| path_provider_android | 2.3.2 | BSD-3-Clause (çoğunlukla) |
| path_provider_foundation | 2.6.1 | BSD-3-Clause (çoğunlukla) |
| path_provider_linux | 2.2.3 | BSD-3-Clause (çoğunlukla) |
| path_provider_platform_interface | 2.1.3 | BSD-3-Clause (çoğunlukla) |
| path_provider_windows | 2.3.1 | BSD-3-Clause (çoğunlukla) |
| petitparser | 7.3.0 | MIT |
| platform | 3.2.0 | BSD-3-Clause (çoğunlukla) |
| plugin_platform_interface | 2.1.8 | BSD-3-Clause (çoğunlukla) |
| posix | 6.5.4 | MIT |
| pub_semver | 2.2.1 | BSD-3-Clause (çoğunlukla) |
| qr | 3.0.3 | BSD-3-Clause (çoğunlukla) |
| qr_flutter | 4.1.0 | BSD-3-Clause (çoğunlukla) |
| record | 7.2.0 | BSD-3-Clause (çoğunlukla) |
| record_android | 2.3.0 | BSD-3-Clause (çoğunlukla) |
| record_darwin | 2.0.0 | BSD-3-Clause (çoğunlukla) |
| record_linux | 2.2.0 | BSD-3-Clause (çoğunlukla) |
| record_platform_interface | 2.2.0 | BSD-3-Clause (çoğunlukla) |
| record_use | 1.1.1 | BSD-3-Clause (çoğunlukla) |
| record_web | 2.2.1 | BSD-3-Clause (çoğunlukla) |
| record_windows | 2.4.0 | BSD-3-Clause (çoğunlukla) |
| safe_local_storage | 2.0.7 | MIT |
| scrollable_positioned_list | 0.3.8 | BSD-3-Clause (çoğunlukla) |
| sky_engine | 0.0.0 | Flutter SDK (BSD-3-Clause) |
| source_span | 1.10.2 | BSD-3-Clause (çoğunlukla) |
| stack_trace | 1.12.2 | BSD-3-Clause (çoğunlukla) |
| stream_channel | 2.1.4 | BSD-3-Clause (çoğunlukla) |
| string_scanner | 1.4.1 | BSD-3-Clause (çoğunlukla) |
| synchronized | 3.6.1+3 | MIT |
| term_glyph | 1.2.2 | BSD-3-Clause (çoğunlukla) |
| test_api | 0.7.14 | BSD-3-Clause (çoğunlukla) |
| timezone | 0.11.2 | BSD-3-Clause (çoğunlukla) |
| typed_data | 1.4.0 | BSD-3-Clause (çoğunlukla) |
| unifiedpush_android | 3.5.1 | Apache-2.0 |
| unifiedpush_platform_interface | 4.1.0 | Apache-2.0 |
| unifiedpush_storage_interface | 1.0.0 | Apache-2.0 |
| universal_platform | 1.1.0 | MIT |
| uri_parser | 3.0.2 | MIT |
| url_launcher | 6.3.3 | BSD-3-Clause (çoğunlukla) |
| url_launcher_android | 6.3.35 | BSD-3-Clause (çoğunlukla) |
| url_launcher_ios | 6.4.2 | BSD-3-Clause (çoğunlukla) |
| url_launcher_linux | 3.2.3 | BSD-3-Clause (çoğunlukla) |
| url_launcher_macos | 3.2.6 | BSD-3-Clause (çoğunlukla) |
| url_launcher_platform_interface | 2.3.2 | BSD-3-Clause (çoğunlukla) |
| url_launcher_web | 2.4.3 | BSD-3-Clause (çoğunlukla) |
| url_launcher_windows | 3.1.7 | BSD-3-Clause (çoğunlukla) |
| uuid | 4.7.0 | MIT |
| vector_graphics | 1.3.2 | BSD-3-Clause (çoğunlukla) |
| vector_graphics_codec | 1.2.0 | BSD-3-Clause (çoğunlukla) |
| vector_graphics_compiler | 1.3.9 | BSD-3-Clause (çoğunlukla) |
| vector_math | 2.4.3 | BSD-3-Clause (çoğunlukla) |
| vm_service | 15.4.0 | BSD-3-Clause (çoğunlukla) |
| wakelock_plus | 1.8.2 | BSD-3-Clause (çoğunlukla) |
| wakelock_plus_platform_interface | 1.7.0 | BSD-3-Clause (çoğunlukla) |
| web | 1.1.2 | BSD-3-Clause (çoğunlukla) |
| webrtc_interface | 1.6.0 | MIT |
| webview_all | 1.5.5 | MIT |
| webview_all_android | 1.5.5 | BSD-3-Clause (çoğunlukla) |
| webview_all_linux | 1.5.5 | MIT |
| webview_all_ohos | 1.5.5 | MIT |
| webview_all_web | 1.5.5 | MIT |
| webview_all_windows | 1.5.5 | MIT |
| webview_all_wkwebview | 1.5.5 | BSD-3-Clause (çoğunlukla) |
| webview_platform_interface | 1.5.5 | BSD-3-Clause (çoğunlukla) |
| win32 | 6.4.0 | BSD-3-Clause (çoğunlukla) |
| xdg_directories | 1.1.0 | BSD-3-Clause (çoğunlukla) |
| xml | 7.0.1 | MIT |
| yaml | 3.1.4 | MIT |
