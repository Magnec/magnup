# 0065 — Sürüm 5.3: e-posta tasarımları, kullanıcı düzenleme, VIP, masa bağlantısı

Tarih: 2026-12-27 · Karar veren: proje sahibi · Durum: **Uygulandı (5.3.0)**

## Proje sahibinin sözü

- "yönetici kullanıcıları duzenleyebilsin. ve Mailler html bir sablon kullansın. html sablon bu uygulamın ruhuna uygun olsun."
- "3 tasarımda olsun sistemde yönetici görererk istediğini seçebilsin şimdi bununla beraber kullanıcı duzenleme olayınıda yapalım"
- "irc deki gibi +v benzer birsey verelim istiyorum +v magnupda vip plus gibi olsun çevrimiçi listesinde ust kısımda dursunlar"
- "oyunda yada oyundan önce masa ve oyun linki paylasılabilsin … linki tıklayan giriş yapmış kişi ise hemen otursun giriş yapmamışsa misafir yada giriş yapmış sekilde oturabilsin masalara"

"Seçilen" sütunundakiler uygularken verilen kararlardır; proje sahibi isterse değişir.

## A. E-posta tasarımları

| Konu | Seçilen | Neden |
| --- | --- | --- |
| Tasarımlar | Meraklı maskot (varsayılan), Gece, Sohbet | Üçü de proje sahibinin logosu ve görseliyle; önce tuvalde gösterildi |
| Kim seçer | Her yönetici | Görünüş; gönderim ayarı değil (o yalnız sahibin, karar 0052 §C) |
| Resimler | Mailin içinde (`cid:`) | Uzaktan resim çoğu programda kapalı gelir ve okuyanı izler |
| Düz yazı | Her mailde, HTML ile aynı içerik | Düz yazı okuyanlar, ekran okuyucular, spam süzgeçleri |
| Önizleme | Sunucunun çizdiği gerçek mail, betiksiz kapalı çerçevede | "Görerek seçsin" |
| Sunucunun adı Magnup değilse | Sunucunun kendi logosu ve adı | Mail o topluluğun maili |

## B. Kullanıcı düzenleme

| Konu | Seçilen | Neden |
| --- | --- | --- |
| Alanlar | Kullanıcı adı, görünen ad, hakkında, e-posta, resmi kaldırma | Parola elle yazılmaz; sıfırlama kodu yeterli |
| Kim kimi | Yalnız rütbece altındakileri; sahibin hesabını yalnız sahip | Oturum kapatma ve sıfırlama ile aynı kural |
| E-posta adresi | Yalnız sunucu sahibi | Adresi değiştiren, sıfırlama koduyla hesabı alabilir |
| Uçtan uca şifreleme kullananın adı | Değişmez | Eski şifreli mesajlar ve güvenlik numaraları ada bağlı; ad değişirse eski mesajlar açılmaz |
| Haber | Ad ya da adres değişince eski ve yeni adrese mail; denetim kaydında eski ve yeni değer (adresler kısmen gizli) | Habersiz el değiştirme olmasın |

## C. VIP (+)

Kanal bazında bir işaret; kanalı yönetebilen verir ve alır (üye menüsü, `/vip`, `/devip`, `/voice`, `/devoice`).
Üye listesinde yöneticilerin altında, diğer çevrimiçilerin üstünde ayrı grup; adın yanında + işareti. Hiçbir
izin vermez (IRC'deki "yalnız sesi olan yazar" kuralı için kanalın yazma izni zaten var). Yönetici de
taşıyabilir. Misafire verilmez. Rol sütununa eklenmedi, ayrı alan oldu: eski uygulamalar rolü tanımayıp bozulmaz.

## D. Masa bağlantısı

| Konu | Seçilen | Neden |
| --- | --- | --- |
| Adres | Masa başına tek, `/table#ANAHTAR` | Anahtar `#` sonrasında: vekil sunucu ve kayıtlar görmez |
| Kim paylaşır | Masada oturan herkes (misafir ve bot hariç) | Seyirci yabancı çağırmasın |
| Hesabı olan tıklayınca | Hemen oturur; oyun sürüyorsa bilgisayarın yerine geçer; boş yer yoksa izler | Sahibinin sözü; insanın yerine kimse geçemez |
| Hesabı olmayan | Kimin çağırdığını görür; giriş yapar ya da kayıt olur ve oturur; masa misafire açıksa adını yazıp oturur | Sahibinin sözü |
| Misafire açma | Masayı açan, oyun başlamadan, panel izin veriyorsa; masa puansız olur | Karar 0064: puanlı oyun ortasında puansıza dönmez |
| Başka kanaldaki masa | Bağlantıyla görülür, kanalın adı söylenmez | Paylaşan masayı açtı, kanalı değil |
| Oyun ortasında oturan | O oyun ona ve puanlara sayılmaz | Hazır eli kazanmak puan getirmesin |
| Masadan çıkarılan | Bağlantıyla geri gelemez | Çıkarmanın anlamı kalsın |
| Turnuva masası | Bağlantısı yok | Yerler kurayla belli |
| Bağlantının ömrü | Masa kapanınca biter; sunucu yeniden başlayınca masalarla birlikte gider | Masalar bellekte yaşar |

Yan bulgu: başkasının oyun geçmişinde, izleyenin göremediği kanalın adı görünebiliyordu; artık görünmez.

Bilinen sınır: bağlantı telefonda tarayıcıda açılır, Android uygulamasında açılmaz (her sunucunun adresi ayrı).
Uygulamadaki sohbette yazan bağlantıya dokununca masa uygulamanın içinde açılır.
