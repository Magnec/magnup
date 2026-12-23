# Tur 9: Kararlı ses/görüntü, profesyonel mobil, kanal yönetimi

**Durum:** Tamamlandı (19.12.2026), sürüm 1.1.0
**Karar:** [0041](kararlar/0041-tur-9-kapsami.md)

## İstenenler

Proje sahibi, 1.0.1'i kurduktan sonra telefondan (app.magnup.com, Android + Chrome) ve Ubuntu masaüstü uygulamasından denedi:

1. Sesli/görüntülü konuşma kararsız: telefondaki kişi ekranı ve kamerayı görmüyor. "hiç sorunsuz olmalı".
2. Web mobilde ve uygulamada tasarım kötü: yazma yeri minnacık, ekrana oturmuyor, sesli odada avatarlar ve düğmeler alakasız duruyor.
3. Kanal silinince sunucuda hiçbir iz kalmasın.
4. Kanallar düzenlenebilsin.
5. Çıkış yapılabilsin.
6. Sunucu ayarlarında e-posta doğrulaması kapatılabilsin.
7. Yeni üyeye varsayılan kanallar ve neyi nasıl yapacağını anlatan bir tanıtım.
8. Yeni giren kişi "sunucusuna bağlanılıyor… 2 saniye sonra yeniden bağlanılacak" döngüsünü gördü.
9. Magnup bağlantısında da IRC'deki gibi sinyal kalitesi görünsün.

## Yapılanlar

### Ses ve görüntü
- **Bağlantı döngüsü (8) ve sesin düşmesi (1):** Tarayıcılar WebSocket ping çerçevelerini sayfaya göstermez; konuşulmayan bir web bağlantısı sunucunun 75 saniyelik boşta kalma zamanlayıcısına takılıp kapanıyor, istemci yeniden bağlanıyor, bu sırada ses oturumu da düşüyordu. Artık web istemcisi 20 saniyede bir `ping` gönderiyor; sunucu `hello`'dan önce bile yanıtlıyor.
- 1.0.1'deki akış kimliği (msid) ve etiket düzeltmeleri telefonla yeniden denendi: telefon karşı tarafın kamerasını ve ekranını alıyor (önce de sonra da katılsa), kendi kamerası karşıya ulaşıyor.
- **Kalite göstergesi:** sesli odada çubuk simgesi; dokununca yol (doğrudan / TURN), gecikme, paket kaybı, giden ve gelen hız, kişi başına görüntü kare hızı ya da "gelmiyor".
- Telefonda ve mobil tarayıcıda ekran paylaşımı düğmesi gizli (mobil tarayıcılar ekran paylaşımını desteklemiyor); izlemek her yerde çalışıyor.
- Yapı sunucu üzerinden (SFU) kaldı (karar 0041).

### Sinyal kalitesi (9)
Masaüstünde Rust çekirdeği, webde tarayıcı 20 saniyede bir `ping` gönderip gidiş-dönüşü ölçüyor; alt çubukta "Ping: 183 ms" ve dolu çubuklar IRC'deki gibi görünüyor.

### Mobil tasarım (2, 5)
- Telefonda üst çubuk kalktı; çekmecenin altında profil (durum, Hesabım, Ayarlar, **Çıkış yap**) ve bildirim zili.
- Kanal başlığı 56 px, menü düğmesi okunmamış rozetiyle; sabitlenenler "Daha fazla" menüsünde.
- Yazma alanı yeniden yapıldı: "+" alt sayfası (dosya, eklentiler, sonra gönder, titret ve animasyonlar, şarkı), hap biçimli çok satırlı kutu, emoji, tek yuvarlak düğme (boşken mikrofon, yazı varken gönder), yanıt ve düzenleme bantları.
- Sesli oda: kişiler yığılmış kartta, tam genişlikte "Sese katıl", eşit aralıklı denetimler, dikey ekranda 4:3 görüntü kutuları, az kişide eşit bölünmüş şerit.
- Paneller telefonda kenarsız ve tam genişlik.
- Masaüstünde de profil menüsü aynı (Çıkış yap dahil).

### Kanallar (3, 4)
- **Düzenleme:** kanal ayarlarında "Kanal adı" + "Adı değiştir" (mesajlar, üyeler, izinler ve zamanlanmış mesajlar kanalla gider; herkes "X kanalın adını #a → #b olarak değiştirdi" görür) ve kategori seçimi. Masaüstünde kanala sağ tıklayınca "Kanal ayarları".
- **Silme:** kanal ayarlarının altında "Kanalı sil"; adını yazarak onaylanır. Sunucu tek bir işlemde kanalın bütün izlerini siler (liste: karar 0041), dosyaları diskten kaldırır. Denetim kaydında adı olmadan yalnızca kimin sildiği kalır. İstemcilerde pencere kapanır, sunucu penceresine "#x kanalı silindi." düşer.
- Sahneleme sunucusunda denendi: silinen kanalın mesajları, arama dizini ve denetim satırları dahil hiçbir tabloda kalıntı yok.

### Yeni üyeler (6, 7)
- **E-posta doğrulaması ayarı:** panel → Ayarlar'da onay kutusu (e-posta gönderimi kurulmamışsa uyarı), uygulamada Sunucu ayarları → Güvenlik → "Yeni üyeler" bölümünde anahtar. Kapalıyken kayıt olan kişi kod beklemeden girer; kodunu bekleyip kalmış olanlar giriş yapınca içeri alınır.
- **Varsayılan kanallar:** aynı iki yerden; yeni üye kayıt olunca hepsine katılır, eksik olan açılır (en çok 10).
- **Tanıtım:** sunucuya ilk kez giren (hesabı 3 günden yeni) kişiye beş adım: hoş geldin ve katıldığı kanallar/odalar (kurallar varsa onlar da), kanallar ve odalar, mesaj yazmak, sesli/görüntülü konuşma, kişiler ve profil. Metinler cihaza göre değişir (telefonda "☰ menü", masaüstünde "Ctrl+K"). Son adımda "Profilimi düzenle". Profil menüsündeki "Nasıl kullanılır?" ile yeniden açılır.

### Web önbelleği
`magnupd` web uygulamasını `no-cache` ve ETag ile sunuyor (değişmediyse 304); yalnızca yazı tipleri ve simgeler 1 gün önbellekte. Aynı kural app.magnup.com'un Caddyfile'ında. `kur-site.sh` yeni Caddyfile'ı yerine koymadan önce `caddy validate` ile denetliyor; geçersizse eskisi kalıyor.

### Küçük düzeltmeler
- Sunucu Bilgisi'nde Magnup adresi "chat.magnup.com:443 (TLS)" yerine doğrudan adres olarak görünüyor.

## Protokol
`ping`, `auth.register`'ın doğrulamasız yanıtı, `channel.update rename/category`, `channel.renamed`, iz bırakmayan `channel.delete`, `server.safety email_verify/default_channels`: [PROTOCOL.md](../protokol/PROTOCOL.md).

## Denetim
- `cargo clippy --workspace --all-targets` uyarısız; bütün testler geçiyor. Yeni testler: `channels_are_renamed_and_deleted_without_a_trace`, `servers_without_email_checks_and_default_channels`, web önbelleği (304).
- `flutter analyze` temiz.
- Playwright ile telefon öykünmesi (412×880, Android Chrome) ve masaüstü tarayıcıda: doğrulamasız kayıt → varsayılan kanallar → tanıtım; kanal yeniden adlandırma ve silme; sesli odada kamera/ekran alışverişi.

## Kurulum
Güncelleme her zamanki gibi `magnup-guncelle.sh 1.1.0` ile (bkz. [SUNUCU-KURULUM.md](SUNUCU-KURULUM.md)). Veritabanı şeması değişmedi (v10); yeni ayarlar ilk açılışta varsayılanlarıyla (doğrulama açık) gelir.
