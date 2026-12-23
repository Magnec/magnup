# 0026: Tema sistemi, tema paylaşımı ve klasik görünüm

**Durum:** Kabul edildi
**Tarih:** 2026-12-18

## Bağlam
Proje sahibi arayüzün "tek düze" olmamasını, birkaç hazır tema olmasını, kullanıcıların kendi renklerini yapabilmesini ve temaların paylaşılabilmesini istedi. mIRC tarzı kullanmak isteyenler için de bir seçenek istendi.

## Karar
- **Renkler tek bir paletten gelir.** Uygulamadaki tüm renkler (arka plan, panel, metin, vurgu, bağlantı, seslenme, rol renkleri...) bir `Palette` nesnesinden okunur. Tema değişince bütün ekran yeniden çizilir; açık pencereler ve yazılan metin kaybolmaz.
- **Hazır temalar:** Gece (varsayılan), Gündüz (açık), Gece Yarısı (tam siyah, OLED), Messenger (açık mavi, MSN dönemini hatırlatan ama marka taklidi olmayan), Orman, Gün Batımı, Klasik (beyaz zemin, mIRC renkleri).
- **Tema yapımı:**
  - Kolay mod: bir ana renk ve zemin tonu (koyu / açık / siyah) seçilir, gerisi otomatik üretilir.
  - Gelişmiş mod: her renk tek tek seçilir.
  - Değişiklikler canlı uygulanır; "Vazgeç" eski temaya döner.
- **Kullanıcı adı renkleri** temaya göre otomatik seçilir (açık temada koyu, koyu temada açık tonlar) ki okunabilsin.
- **Tema paylaşımı:** Tema kısa bir metin koduna çevrilir: `magnup-tema:1:<ad>:<renkler>` (renkler sabit sırada onaltılık; ad base64url). Bir IRC satırına sığar.
  - Kod panoya kopyalanabilir veya açık pencereye tek tıkla gönderilebilir.
  - Sohbette tema kodu içeren mesaj, Magnup'ta renk örnekli bir **tema kartı** olarak görünür: "Dene" / "Kaydet". Magnup kullanmayanlar düz metin görür.
  - Kodun sürüm numarası (`1`) ileride yeni renkler eklenince eski kodların çalışmaya devam etmesi içindir.
- **Klasik görünüm (mIRC tarzı):** Renk temasından bağımsız bir görünüm modu.
  - Mesajlar tek satır: `[12:34] <@MaviS> merhaba`; avatar yok.
  - Katılma/ayrılma/mod olayları `*** ...` satırları.
  - Kullanıcı listesi önekli (`~ & @ % +`), avatarsız, sade.
  - İsteğe bağlı sabit genişlikli yazı tipi.
  - Ayarlardan ya da `/tema klasik` / `/tema modern` komutuyla değişir.
  - mIRC'nin logo, simge veya adı kullanılmaz; sadece kullanım tarzı.
- **Yazı boyutu** ayarı (%85 – %130).

## Sonuçlar
- Yeni tema eklemek sadece bir palet tanımıdır.
- Paylaşılan tema kodları sadece renk içerir; çalıştırılabilir bir şey içermez, güvenlidir.
