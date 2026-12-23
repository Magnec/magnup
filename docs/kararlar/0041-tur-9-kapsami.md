# 0041 — Tur 9: kararlı ses/görüntü, profesyonel mobil, kanal yönetimi, yeni üye karşılama

Tarih: 2026-12-19 · Durum: Kabul edildi (proje sahibi seçti)

Proje sahibinin sözü: "sesli goruntulu konuşmada hala sorunlar var stabil çalışmıyor … peer to peer olmamış hiç sorunsuz olmalı bu özellik … web mobilde ve uygulamada tasarım olarak cok kötü … bir kanal silindiğinde herseyi silinsin sunucuda vs hiç iz bırakmasın.. Ayrıca kanallar düzenlenebilir olsun. mobil kısmı profesonel olsun". Ek: "sunucu ayarlarında eposta doğrulama kısmını kaldıran birseyde olabilsin.. yeni biri kayıt oldu sunucuya girdi varsayılan kanal vs olsun bir onboarding ekranı olsun". Ayrıca: "magnup protokolunda sinyal kaliteside gorunmuyor irc gorunuyor".

## Kararlar

| Konu | Karar |
|---|---|
| Ses ve görüntünün yolu | **Sunucu üzerinden (SFU) kalır.** Eşler arası (P2P) yapılmaz: 3+ kişilik odalarda, ekran paylaşımında ve NAT arkasındaki telefonlarda SFU daha kararlı. Sorunlar yol yüzünden değil, hatalar yüzündendi; hatalar düzeltildi. |
| Test telefonu | Android + Chrome (app.magnup.com) |
| Kanal silme izi | **Yalnızca "X kanalı sildi".** Kanalın mesajları, dizileri, arama dizini, diskteki dosyaları, tepkileri, anketleri, sabitlenenleri, okunma işaretleri, hatırlatıcıları, zamanlanmış mesajları, şikâyetleri, izinleri, yasakları, webhook'ları ve kanalın adını (eski adları dahil) geçen denetim satırları silinir. Denetim kaydında yalnızca kimin sildiği kalır; kanalın adı bile kalmaz. |
| Kanal düzenleme | Kanal ayarlarından ad değiştirme (mesajlar, üyeler ve izinler kalır) ve kategori seçme. Masaüstünde kanala sağ tıklayınca "Kanal ayarları". |
| "Sıkış" | "Çıkış" demekmiş: profil menüsüne onaylı "Çıkış yap" eklendi. |
| E-posta doğrulaması | Sunucu ayarı: açık (varsayılan) ya da kapalı. Kapalıyken kayıt olan kişi kod beklemeden girer; kodunu beklerken kalmış olanlar da giriş yapınca içeri alınır. Panelde (Ayarlar) ve uygulamada (Sunucu ayarları → Güvenlik) değiştirilir. |
| Varsayılan kanallar | Yeni üye kayıt olunca bu kanallara kendiliğinden katılır (en çok 10; yoksa açılır). Aynı iki yerden ayarlanır. |
| Yeni üye tanıtımı | Bir sunucuya ilk kez girene (hesabı 3 günden yeni) beş adımlık tanıtım: hoş geldin ve katıldığın kanallar, kanallar ve odalar, mesaj yazmak, sesli/görüntülü konuşma, kişiler ve profil. Her sunucu ve hesap için bir kez; profil menüsündeki "Nasıl kullanılır?" ile yeniden açılır. Telefonda tam ekran. |
| Bağlantı döngüsü | Web istemcisi 20 saniyede bir `ping` gönderir; sunucu `hello`'dan önce bile yanıtlar. (Tarayıcı WebSocket ping çerçevelerini sayfaya göstermediği için sunucunun 75 sn'lik boşta kalma zamanlayıcısı bağlantıyı kesiyordu; "2 saniye sonra yeniden bağlanılacak" döngüsü buydu.) |
| Sinyal kalitesi | Magnup bağlantılarında da IRC'deki gibi alt çubukta Ping ve çubuklar: istemci 20 saniyede bir `ping` gidiş-dönüşünü ölçer. Sesli odada ayrıca bağlantı kalitesi simgesi (gecikme, paket kaybı, giden/gelen hız, kişi başına görüntü). |
| Önbellek | Web uygulaması `no-cache` + ETag ile sunulur (her açılışta güncellik denetlenir, değişmediyse 304); yalnızca yazı tipleri ve simgeler 1 gün önbellekte kalır. Eski sürümün tarayıcıda takılı kalması bitti. Caddyfile kurulmadan önce `caddy validate` ile denetlenir. |
| Sürüm | 1.1.0 |

## Neden

- Kullanıcı telefondan bağlanan kişinin ekranı ve kamerayı görmediğini bildirdi. Kök nedenler: tarayıcıda aynı akış kimliği (msid) iki kez gidiyordu ve sunucu etiketleri kanal türüne bakmadan eşliyordu (1.0.1'de düzeltildi); web bağlantısı her 75 saniyede kopup ses oturumunu düşürüyordu (bu turda düzeltildi). P2P'ye geçmek bunları çözmezdi, yeni sorunlar getirirdi.
- "Hiç iz bırakmasın" isteği KVKK'nın veri azaltma ilkesiyle de uyumlu. Kimin sildiğini tutmak, kötüye kullanımda yöneticinin hesap sorabilmesi için gerekli; kanalın adı tutulmaz.
- Doğrulamayı kapatma seçeneği, e-posta gönderimi kurulmamış ya da küçük, kapalı topluluk sunucuları için gerekli; açık sunucularda varsayılanın açık kalması istenmeyen hesapları azaltır.
