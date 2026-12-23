# 0023: Kanal yönetimi, IRC servisleri ve uygulama içi bildirimler

**Durum:** Kabul edildi
**Tarih:** 2026-12-18

## Bağlam
Proje sahibi IRC'deki yönetim özelliklerinin hepsinin uygulamada olmasını istedi: whois, kanal sahibini öğrenme, AOP/SOP işlemleri, kick/ban, ban listesi, kanal modları, kullanıcıya +o/+v verme, konu ayarlama. Ayrıca bildirimlerin uygulama içinde de görünmesini ve tıklanınca ilgili yere gitmesini istedi.

## Karar
- **IRC servisleri:** Kanal sahibi ve erişim listeleri ağın ChanServ servisine bağlıdır; Anope ve Atheme'de komutlar farklıdır. Proje sahibi hangisini kullandığını bilmediği için ikisinde de çalışan ortak komutlar kullanılır: `INFO`, `OP`, `DEOP`, `VOICE`, `DEVOICE` ve `AOP`/`SOP`/`VOP` `ADD`/`DEL`/`LIST`. Atheme'de bu xOP komutları ağın ayarına bağlıdır; çalışmazsa servis yanıtı kullanıcıya gösterilir.
- **Servis yanıtları** (ChanServ, NickServ vb. bildirimleri) ayrı pencere açmaz; o anda açık olan pencerede gösterilir. Kanal ayarlarındaki "Bilgi" sekmesi `INFO` yanıtından kurucuyu (founder) ayıklar.
- **Ban maskesi:** Kullanıcının adresi biliniyorsa `*!*@adres`, bilinmiyorsa `nick!*@*` kullanılır.
- **Uygulama içi bildirimler:** Masaüstü bildirimiyle aynı olaylar (özel mesaj, adınızın geçmesi, kanaldan atılma) uygulama içinde sağ üstte baloncuk olarak çıkar ve üst menüdeki zil simgesinde birikir. Tıklanınca ilgili pencere açılır.

## Radyo
Proje sahibinin cevabı netleştiriliyor (bkz. ACIK-SORULAR.md).
