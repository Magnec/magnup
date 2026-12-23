# 0042 — Tur 10: aramalar, engelleme, kanal yazma izinleri, ekran paylaşımı

Tarih: 2026-12-19 · Durum: Kabul edildi (proje sahibi seçti)

Proje sahibinin sözü (özet): daha önce hiç konuşmamış iki kişiden biri diğerini arayınca kabul edildiğinde hiçbir şey olmuyor; kullanıcı kendi ayarlarından aramalara izin verip vermeyeceğini seçebilsin; kişi engelleme olsun; kullanıcılar birbirinin profil görselini göremiyor; mobilde menü ve + simgeleri görünmüyor; yeni kanal açılınca üyeler onu ancak kanal listesine bakınca görüyor; ekran paylaşımı randımanlı değil, "dünyadaki örnekleri nasıl çalışıyorsa google meet vs ona göre yapalım.. bu proje cok önemli"; görsele tıklayınca yeni sekme yerine pencere; tepki listesi bu kadar uzun olmasın, tıklayınca görünsün; tepki listesi soluk duruyor. Ek: "discordaki gibi kanala kimlerin yazabileceğini salt okunur vs ayarlama imkanıda yapalım". Ayrıca Android'de sesli odaya girerken çökme bildirdi.

## Kararlar

| Konu | Karar |
|---|---|
| Arama kabulü | WhatsApp/Discord gibi: kabul edince (arayanda da aramayı başlatınca) iki kişinin özel sohbet penceresi açılır, görüşme orada görünür. |
| Beni kim arayabilir? | Kullanıcı Hesabım → "Beni kim arayabilir?" ayarından seçer: **Herkes (varsayılan)**, Yalnızca konuştuklarım (bana özel mesajla yazdığım kişiler; arama kayıtları sayılmaz), Kimse. İzin yoksa arayan "X şu an arama kabul etmiyor" görür. |
| Engelleme | **Discord gibi.** Engellenen kişi bana özel mesaj gönderemez, beni arayamaz, titretemez/animasyon gönderemez; yazıyor göstergesi ve telefon bildirimi gelmez. Kanallardaki mesajları "Engellediğin kişinin mesajı · Göster" diye katlanır. Engellendiğini öğrenmez (mesajı "iletilemedi", titretmesi "çevrimdışı" gibi görünür). Ben de engelini kaldırmadan ona yazamam/arayamam. Hesabım'da engellenenler listesi. |
| Yeni kanal görünürlüğü | **Açarken seçilir:** kanal açma ekranında "Herkesi ekle" anahtarı (açık gelir). Açıksa kanalı görebilen herkes hemen üye olur ve listesinde görür; kapalıysa yalnızca açan üye olur, diğerleri kanal listesinden katılır. |
| Kimler yazabilir? | Discord gibi: **Herkes**, **Salt okunur** (yalnızca kanalı yönetenler), **Seçili roller**. Kanal açarken ve kanal ayarlarında seçilir. Altta kanal izinleridir (@herkes için Mesaj gönder ve Dizide yanıt reddedilir, seçili rollere izin verilir); izin tablosunun geri kalanı değişmez. Kanalı yöneten herkes her durumda yazabilir. Okuyanlar tepki vermeye devam eder. Yazamayan kişi yazma kutusu yerine "Bu kanal salt okunur…" / "Bu kanalda yalnızca X rolündekiler yazabilir" görür. |
| Ekran paylaşımı | **Meet gibi otomatik.** En fazla 1080p yakalanır. Varsayılan "yazı için keskin": 1080p korunur, saniyede 15 kareye kadar, 2 Mbit/sn; paylaşırken tek düğmeyle "video için akıcı" moda geçilir: saniyede 30 kare, 720p'ye kadar, 3,5 Mbit/sn. Tarayıcıda içerik ipucu (detail/motion) verilir. Sunucu ekran için anahtar kare isteğini en fazla 1,5 saniyede bir, kayıpta hafif PLI ile iletir. |
| Görseller | Uygulama içi pencerede açılır: yakınlaştırma (tekerlek, iki parmak, çift dokunma), sürükleme, mesajdaki görseller arasında ok/kaydırma, Esc ile kapatma, "yeni sekmede aç / indir" düğmesi. |
| Tepkiler | Mesaj çubuğunda hazır emoji yok. Tepki düğmesine basınca sık kullanılan 8 emoji (son kullanılanlar önde) açılır; yanındaki düğme sunucu emojileri ve kategorili tam listeyi açar. Mesaj çubuğu kısaldı: Tepki, Yanıtla, Dizi, Düzenle (kendi mesajında) ve "⋯" (Sabitle, Kaydet, Sil, İlet, Hatırlat, Kopyala, Şikâyet). |
| Sürüm | 1.2.0 (veritabanı v11) |

## Bulunan hatalar ve nedenleri

- **Arama kabul edilince bir şey olmuyordu:** daha önce yazışmamış iki kişi için özel sohbet penceresi yoktu; görüşme o pencerede gösterildiği için ekranda hiçbir şey belirmiyordu.
- **Profil görselleri:** Profil sayfasında seçilen resim yalnızca seçildiği anda bağlı olan sunuculara yükleniyordu. İlk kurulumda, sunucu eklenmeden önce seçilen resim hiçbir zaman sunucuya gitmiyordu: kişi kendini görüyor, başkaları görmüyordu. Artık her bağlanışta, sunucuda resim yoksa yüklenir.
- **Mobilde boş simgeler:** 1.1'de yazı tipleri bir gün önbellekte tutuluyordu. Flutter simge yazı tipini her sürümde yalnızca kullanılan simgelerle aynı adla yeniden üretir; eski kopya yeni simgeleri (menü, +, emoji) boş gösteriyordu. Yazı tipleri artık önbelleğe alınmıyor (ETag ile değişmediyse yine hızlı).
- **Ekran paylaşımı siyah:** izleyicide gelen görüntü, gönderenin kamera ve ekran kanallarını birlikte içeren ortak akışa bağlanıyordu. Tarayıcı bir video öğesinde yalnızca ilk görüntü kanalını oynatır; kamera kapalıyken ekran kutusu siyah kalıyordu (veri geliyordu). Artık her gelen kanal kendi akışında.
- **Ekran şeridi:** masaüstünde kişi kutuları alanı paylaşıp büyüyor, paylaşılan ekran ince bir şeride sıkışıyordu. Ekran varken kişi şeridi alanın beşte biriyle sınırlı, oda sohbet sütununun yaklaşık %70'ini alıyor.
- **Tepki listesi soluk:** seçici devre dışı bir menü öğesinin içine konmuştu; Flutter devre dışı öğeyi soluk çizer.
- **Android çökmesi:** sesli odaya girerken arka plan hizmeti, mikrofon izni sorulmadan "mikrofon" türüyle başlatılıyordu; Android 14+ (targetSdk 36) buna izin vermeyip uygulamayı kapatıyor. Hizmet artık bağlantı kurulunca başlıyor, izin yoksa mikrofon türünü istemiyor, reddedilirse çökmeden normal bağlantı bildirimine geçiyor.

## Neden

- Engellemenin karşı tarafa söylenmemesi, engellenen kişinin başka yollarla ısrar etmesini zorlaştırır (Discord, Instagram, WhatsApp aynı yolu izler).
- Yazma izni için ayrı bir sistem kurulmadı: kanal izinleri zaten var; "Kimler yazabilir?" onların üstünde kolay bir seçim. Gelişmiş kullanıcı İzinler sekmesinde aynı şeyi ayrıntılı görür.
- Ekran paylaşımında eşzamanlı çoklu katman (simulcast) bu turda yapılmadı; bant genişliği düşük izleyiciler için gelecekte eklenebilir (ACIK-SORULAR.md).
