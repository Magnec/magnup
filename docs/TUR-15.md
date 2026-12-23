# Tur 15: komutlar ve botlar, webhook biçimleri, oyunlar, şifrelemenin ikinci aşaması

Durum: Tamamlandı (1.6.0) · Karar: [0047](kararlar/0047-tur-15-komutlar-botlar-sifreleme.md)

| # | İş | Kim | Durum |
|---|---|---|---|
| 1 | Webhook: AzuraCast, Discord, Slack biçimleri; kartların sunucu tarafı (`extra.embeds` doğrulama) | ana oturum | Tamam |
| 2 | Paket adları (`magnup_server`, `magnup_client`, `magnup_site`), güncelleme betiği | ana oturum | Tamam |
| 3 | Komutlar: menü, yerleşik komutlar, bot komutları, etkileşimler, düğme/menü, kart gösterimi, panel → Komutlar | geliştirici (dal `tur15-bots`) | Tamam (birleştirildi) |
| 4 | Geliştirici belgeleri TR+EN, Python ve JS kütüphaneleri, testli örnek botlar, site `/botlar` | geliştirici (dal `tur15-bots`) | Tamam (birleştirildi) |
| 5 | Canlı duyuru şeridi, panel "Gelişmiş", ses süresi ve grafiği, radyoda çalan şarkı | ana oturum | Tamam (radyoda çalan şarkı 1.3'ten beri vardı) |
| 6 | Oyun iyileştirmeleri (okey ıstakası, satranç ön hamle ve ok, tavla onay, hamle listesi, simgeler, Android'de dış oyun) | geliştirici (dal `tur15-games`) | Tamam (birleştirildi; Android WebView cihazda denenmedi) |
| 7 | Şifreli dosya/resim/sesli mesaj | geliştirici (dal `tur15-e2ee`) | Tamam (birleştirildi; sesli mesaj elle denenmedi) |
| 8 | İleri gizlilik (X3DH + Double Ratchet, cihaz başına), şifreli geçmiş yedeği, güvenlik numarası; `SIFRELEME.md` | geliştirici (dal `tur15-e2ee`) | Tamam (birleştirildi; sesli mesaj elle denenmedi) |
| 8b | IRC operatör desteği: `/oper`, operatör komutları, oper paneli, kişi menüsü ([IRC-OPER.md](IRC-OPER.md)); sitede kullanılmayan iki görsel silindi | ana oturum | Tamam |
| 9 | Birleştirme, DETAY-KONTROL, bağımsız inceleme, site (TR+EN), testler, 1.6.0 paketleri | ana oturum | Tamam |

## Uygulanırken netleşenler

- **Radyoda çalan şarkı** 1.3'ten beri vardı (sunucu AzuraCast'in "şimdi çalıyor" adresini kendisi
  okuyor); webhook yalnızca kanala kart düşürüyor.
- **Duyuru** çevrimiçi herkese şerit olarak, ayrıca herkese özel mesaj olarak gider (kayıt); aynı
  duyurunun özel mesaj bildirimi şeritle birlikte ayrıca çıkmaz. `/duyuru` komutu da aynı yolu kullanır.
- **Şema:** 16 ses oturumları, 17 komutlar (+ süreli yasak), 18 şifreleme. Üçü birbirinden bağımsız.
- **`/oyun`** ile açılan masa, açanın ekranında kendiliğinden açılır.
- **Masa görünümüne `rev`** (her değişiklikte artar) eklendi: hızlı katılımda geç gelen eski bir
  cevabın yeni durumu ezip ekranı "bekleniyor"da bırakması önlendi (oyun geliştiricisinin gördüğü hata).
- **Komut menüsü:** yazılan harfler önce komut adında, sonra açıklamadaki kelime başlarında aranır.
- **Bekleyen etkileşimler** (botun cevabı beklenirken) yalnızca bellekte; sunucu yeniden başlarsa
  düşer, kullanıcı "Bot yanıt vermedi" görür.
- **Karardan farklar** ayrıntısıyla: komutlar/botlar → `BOT-API.md` (webhook'lar yalnızca bağlantı
  düğmesi, bot komutları botun bulunduğu kanallarda); şifreleme → `SIFRELEME.md` "Karar 0047 §7'den
  farklar" (hesap imza anahtarı, gövde bir kez şifrelenir, BMP önizleme, QR okuyucu yok).

## Detay kontrolü (DETAY-KONTROL.md)

- **Testler:** Rust tümü (49 birim, 37 sunucu, ses, web), clippy temiz; `flutter analyze` temiz,
  `flutter test` 37/37 (şifreleme protokol vektörleri, çok cihaz, sıra dışı/kayıp mesaj, yedek).
  Örnek botlar (Python ve JS) gerçek sunucuya karşı testte çalışıyor; belgedeki kod örneklerle aynı.
- **Canlı deneme:** `/` menüsü ve süzme, `/oyun xox` (masa açılır, rakip katılınca oyun başlar),
  AzuraCast kartı (kapak resmiyle), duyuru şeridi; geliştiriciler: komut/bot ekranları, oyunlar (masaüstü,
  dikey ve yatay telefon), şifreli resim, güvenlik numarası, yeni cihazda geçmiş yedeği.
- **Denenemeyenler:** Android'de topluluk oyunu (WebView) ve şifreli sesli mesaj gerçek cihazda;
  IRC operatör paneli gerçek bir IRC ağında (burada oper verilen sunucu yok).

### Bağımsız incelemede çıkıp bilerek bırakılanlar
- Bot "yanıt vermedi" satırına "Tekrar dene" düğmesi, aynı grup mesajlardaki "bu cihaz eklenmeden önce"
  notunun tek satıra indirilmesi, satrançta "Ön hamle" yazısı, tekrarda "kim terk etti", okey araç
  simgelerinin büyütülmesi, panel Komutlar sayfasının telefonda kart görünümü (şimdi yana kaydırılan
  tablo), webhook kartında üstteki metin satırı (bildirimler ve IRC için gerekli): sonraki tura.
- Telefondaki güvenlik numarası ekran görüntüsü masaüstündekinden farklı bir kişi çiftine aitti; numara
  hesaplaması iki yönlü testle doğrulanıyor.
