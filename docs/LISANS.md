# Magnup lisansı

Magnup **özgür yazılımdır**. Kodunu kullanabilir, inceleyebilir, değiştirebilir ve paylaşabilirsiniz.
Tek şart: değiştirilmiş sürümler de aynı şekilde açık kalmalı.

## Hangi bölüm hangi lisansla

| Bölüm | Lisans |
|---|---|
| Sunucu (`magnupd`), uygulamalar (Linux, Android, web), yönetim paneli, site | **GNU AGPL 3.0** ya da daha sonraki sürümü |
| Bot ve oyun SDK'ları (`magnup.js`, `magnup.py`, `magnup-oyun.js`) | **MIT** |
| Protokol belgesi ve belgeler | **CC BY 4.0** |
| Yazı tipleri (Manrope, Inter, JetBrains Mono) | SIL OFL 1.1 |

## Ne anlama geliyor

- **Kendi sunucunuzu kurabilirsiniz.** Magnup'u değiştirmeden çalıştırmak için hiçbir şey yapmanız
  gerekmez.
- **Değiştirirseniz paylaşırsınız.** Değiştirilmiş bir Magnup'u dağıtırsanız ya da ağ üzerinden
  başkalarına hizmet olarak çalıştırırsanız (örneğin kendi sohbet sunucunuz), değiştirilmiş kaynak
  kodunu kullanıcılarınıza aynı lisansla sunmak zorundasınız. Sunucu yapılandırmasındaki
  `source_url` ayarını kendi kaynağınıza çevirin; panel ve uygulamalar "Kaynak kodu" bağlantısını
  oradan gösterir.
- **Botlarınız ve oyunlarınız sizindir.** SDK'lar MIT lisanslıdır ve botlar sunucuyla ağ üzerinden
  konuşur. Kendi bot ve oyunlarınızı istediğiniz lisansla, kapalı bile yayımlayabilirsiniz.
- **Garanti yoktur.** Yazılım olduğu gibi sunulur.

## Marka

Magnup'un kodu Magnec ve Ümit Altun'a aittir ve yukarıdaki lisanslarla açıktır. "Magnup" adı ve
logosu ise **Magnec'in tescilli markasıdır; tüm hakları saklıdır** ve lisansın kapsamında değildir. Değiştirilmiş bir sürümü başka bir adla ve
başka bir logoyla yayımlayın. Değiştirilmemiş Magnup'u dağıtırken ya da bir ürünün "Magnup ile
uyumlu" olduğunu söylerken adı kullanabilirsiniz.

## Android ve Google kütüphaneleri

Android uygulaması bildirimler için Firebase Cloud Messaging'i, QR kod taramak için ML Kit'i kullanır.
Bunlar Google'ın kapalı kaynak kütüphaneleridir. Lisansa AGPL'nin 7. bölümüne göre bir ek izin
eklendi: Magnup bu kütüphanelerle birleştirilip dağıtılabilir; Magnup'un kendi kodu yine AGPL'dir.

## Kaynak kodu {#source}

Kaynak kodu GitHub'da: **[github.com/Magnec/magnup](https://github.com/Magnec/magnup)**. En son sürümün arşivi: **[magnup_source.tar.gz](/download/magnup_source.tar.gz)**. İçinde
sunucu, uygulamalar, panel, site, SDK'lar, belgeler ve lisans metinleri var (`LICENSE`,
`LISANSLAR.md`). Bağımlılıkların lisansları `docs/UCUNCU-TARAF.md` dosyasında. Dosyanın SHA-256
özeti [/download/versions.json](/download/versions.json) içinde.

Sorular için: dev@magnup.com
