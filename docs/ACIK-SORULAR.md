# Açık sorular

Karara bağlanmamış konular. Karar verildiğinde buradan silinir ve `kararlar/` altına yazılır.

## Acil (ilk tur için)
- [x] ~~Uygulama paket kimliği~~ → `com.magnup.app` (Android, karar 0040)
- [x] ~~**Elle test için Türk IRC ağı**~~ → irc.ayna.org (karar 0050)
- [x] ~~**Onboarding'de önerilen ağlar**~~ → irc.ayna.org ilk sırada (TLS 6697), sonra Libera.Chat ve OFTC (karar 0050)

## v0.1 için
- [x] ~~**Radyo:**~~ → 1.3.0'da radyo var (karar 0043). Eski not: Proje sahibi "kendi yayınımız, sunucuyla birlikte" seçeneğini işaretledi ama bir AzuraCast yayın adresi de verdi (`https://station.frigbo.com/listen/frigbo/radio.mp3`). Frigbo radyosu şimdi uygulamada çalsın mı, yoksa radyo Magnup sunucusuna kadar "Yakında" mı kalsın? Cevap bekleniyor.
- [x] ~~Push bildirimleri~~ → 1.0.0 (push.magnup.com)
- [x] ~~Kayıtta e-posta~~ → sunucu ayarı (1.1.0, e-posta doğrulaması açılıp kapatılabilir)
- [x] ~~Web yönetim paneli~~ → 0.8.0
- [x] ~~Hetzner: Nürnberg mü, Falkenstein mı?~~ → Hetzner Cloud CX23, Almanya ([0031](kararlar/0031-barindirma-ovh-vps2.md))
- [x] ~~Yasal yükümlülükler (5651, KVKK) bir hukukçuyla değerlendirilsin~~ → değerlendirildi (proje sahibi, karar 0050)
- [ ] Ekip: Kim geliştirecek? Sürelerin gerçekçi olması buna bağlı.

## Onay bekleyen öneriler
- [ ] [0020](kararlar/0020-rust-flutter-koprusu.md): Rust-Flutter köprüsü olarak sade C arayüzü + JSON
- [ ] [0006](kararlar/0006-seffaf-telemetri.md): Telemetri şeffaf ve isteğe bağlı (proje sahibi: beklesin)
- [x] ~~[0008](kararlar/0008-bot-script-dili-lua.md): Bot script dili Lua~~ → 2.0'da Lua 5.4 betikleri, yalnız sunucu sahibi, kapalı kutuda ([LUA.md](LUA.md))

## Teknik takip

- [x] ~~Telefonda okey ıstakası dar~~ → 1.6'da iki katlı ıstaka
- [x] ~~Satrançta ön hamle ve ok çizimi; tavlada geri al / onayla; tekrar izleyicide hamle listesi; çizim simgeler~~ → 1.6
- [x] ~~Yerel mesaj geçmişi şifresiz~~ → 1.3.0'da AES-256-GCM, anahtar anahtarlıkta ([0043](kararlar/0043-tur-11-kapsami.md))
- [x] ~~IRC'de 500 satırdan eski geçmiş~~ → 2.0
- [ ] Flutter 3.47'den itibaren `package:flutter/material.dart` yerine `material_ui` paketi öneriliyor (şimdilik sadece bilgi notu; eski içe aktarma çalışıyor).
- [x] ~~Varsayılan pencere boyutu~~ → 2.0: ekrana göre açılır, son boyutu hatırlar
- [x] ~~Simulcast ve bant genişliği tahmini~~ → 1.3.0 (karar 0043). Android gönderici tek katman.
- [x] ~~Şifreli dosya/resim/sesli mesaj~~ → 1.6
- [x] ~~İleri gizlilik ve güvenlik numarası~~ → 1.6; QR ile doğrulama 2.0 (Android)
- [x] ~~Dış oyun sayfalarını masaüstü ve Android uygulamasının içinde açmak~~ → 3.0 (karar 0050 §E): Linux'ta WebKitGTK (`webview_all`), Android'de WebView
- [x] ~~Dört kişilik oyunlarla (okey, 101 okey) turnuva~~ → 3.0 ([0050](kararlar/0050-surum-3-0-kapsami.md) §B): masa elemesi, puan ligi, İsviçre usulü masalar ([TURNUVA.md](TURNUVA.md) §2.1)
- [x] ~~Damada satrançtaki gibi ön hamle ve satranç saati~~ → 3.0 (0050 §C): satrançtaki saatler, varsayılan 5+3
- [x] ~~101 okeyde masadaki okeyi gerçek taşla değiştirip almak ve "katlamalı" açma gibi yöresel kurallar~~ → 3.0 (0050 §D): okeyi değiştirme, katlamalı açma, eşli 101, göstergeyi gösterme; masa seçeneği, varsayılan kapalı ([OYUN-TASARIM.md](OYUN-TASARIM.md) §12)

- [x] ~~King ve batakta seçilen kurallar~~ → proje sahibi onayladı (karar 0050)
- [x] ~~Android'de ekran paylaşımında ses~~ → 3.0 (karar 0050 §H): Android 10+, izin veren uygulamalar, mikrofonla aynı parçada ([TOPLULUK.md](TOPLULUK.md) §2). Firefox ve Safari ekranı hâlâ sessiz paylaşır.
- [x] ~~Passkey ile kullanıcı adı yazmadan giriş (keşfedilebilir kimlik bilgisi)~~ → 3.0 (karar 0050 §F); web uygulamasında otomatik doldurma yok, panelde var ([GUVENLIK.md](GUVENLIK.md) §3)
- [x] ~~Lua betiklerinin bot mesajlarını ve özel mesajları görmesi~~ → 3.0: `{bots = true}` ve zincir sınırıyla; yalnız betiğin kendi botuna yazılan özel mesajlar ([LUA.md](LUA.md) §3.1–3.2, karar 0050 §G)
- [x] ~~"Yazıyor" bilgisinin okuma izni sınırlı botlara gitmesi; saklama süresinin her dakika baştan taraması~~ → 3.0 ([PERFORMANS.md](PERFORMANS.md), karar 0050 §I)
- [x] ~~RSS okuyucuda DNS yeniden bağlama koruması~~ → 2.0 incelemesi: her yönlendirme yeniden denetlenir, bağlantı denetlenen adrese yapılır

## Sonraya
- [ ] Protokolün adı (çalışma adı WRP idi; Magnup'a uygun yeni ad gerekebilir)
- [x] ~~Lisanslar~~ → [0049](kararlar/0049-lisans.md): AGPL-3.0-or-later; SDK'lar MIT; belgeler CC BY 4.0
- [x] ~~Merkezi servisler (push ağ geçidi, dizin) açık kaynak mı?~~ → evet, AGPL-3.0 (0049)
- [x] Kaynak kodunun herkese açık deposu: https://github.com/Magnec/magnup (karar 0055)
- [ ] Telif sahibinin tam adı (`AUTHORS`), marka tescili (TÜRKPATENT, EUIPO), dışarıdan katkı için CLA gerekip gerekmediği (0049)
- [ ] Serileştirme: Protobuf mu, CBOR mu? (öneri: Protobuf)
- [x] ~~Uçtan uca şifreleme kapsamı~~ → özel mesajlar, kurtarma şifresiyle (0043)
- [x] ~~Mesaj saklama süresi~~ → 2.0: sunucu sahibi seçer, varsayılan süresiz ([GUVENLIK.md](GUVENLIK.md))
- [ ] Şirket yapısı: şirket mi, dernek/vakıf mı?
- [x] ~~Yol haritası~~ → [YOL-HARITASI.md](YOL-HARITASI.md) (karar 0050)
