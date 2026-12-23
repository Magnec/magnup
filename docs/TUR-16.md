# Tur 16: Sürüm 2.0

Durum: Tamam (2.0.0 paketlendi) · Hedef sürüm: 2.0.0 · Karar: [0048](kararlar/0048-surum-2-0-kapsami.md)

| # | İş | Kim | Durum |
|---|---|---|---|
| A | Küçük işler (`/oper ad`, cilalar, IRC eski geçmiş, pencere boyutu) | ana oturum | Tamam |
| B | Masaüstü güncelleme bildirimi ve tek tıkla kurulum | ana oturum | Tamam |
| C | İngilizce adresler (site, sunucu `/dashboard`, panel içi), `CHANGELOG.md` + `/changelog` | ana oturum | Tamam |
| D | Topluluk: sunucu keşfi, ekran sesi + gürültü engelleme, tekrarlayan etkinlik, kalıplar, otomatik moderasyon, rol ödülleri, hoş geldin akışı | geliştirici (dal `tur16-community`) | Birleştirildi |
| E1 | Oyunlar: pişti, batak, King | geliştirici (dal `tur16-cards`) | Birleştirildi |
| E2 | Oyunlar: 101 okey, dama, turnuvalar (eleme/lig/İsviçre), oyuna çağır, seyirci sohbeti | geliştirici (dal `tur16-tourney`) | Birleştirildi |
| F | Bot mağazası + katalog, Lua betikleri, botlara yeni yetkiler | geliştirici (dal `tur16-bots`) | Birleştirildi |
| G | QR doğrulama, oturum onarımı, süreli mesajlar, passkey, mesaj saklama | geliştirici (dal `tur16-security`) | Birleştirildi |
| H | Birleştirme, belgeler, site (TR+EN), DETAY-KONTROL, bağımsız inceleme, 2.0.0 paketleri | ana oturum | Tamam |

Şema numaraları (çakışmasın diye önceden dağıtıldı): 19 topluluk, 20 kart oyunları, 21 turnuva,
22 botlar/Lua, 23 güvenlik.

## Birleştirme notları

- Güvenlik (şema 23) ve topluluk (şema 19) birleştirildi; PROTOCOL'de topluluk §26, güvenlik §27.
- Şema numaraları: geliştirme veritabanları 23'te olduğu için bot/Lua bloğu `< 24` oldu; kart oyunları
  ve turnuva blokları birleştirilirken sıradaki numaralara taşınır: turnuva 25 oldu (PROTOCOL §28), kart oyunları şema değiştirmedi (PROTOCOL §20.2); bot/Lua 26 oldu (PROTOCOL §29). Son şema: 26. Üretimdeki 18'den
  yükseltmede bütün bloklar sırayla çalışır.
- Ortak target klasöründe çalışma alanı crate'leri aynı karmayı aldığı için derlemeden önce
  `touch crates/*/src/lib.rs` gerekiyor.

- Otomatik moderasyon uyarısı uygulamada (sunucu sekmesi + bildirim) ✓
- Sitede `/servers` sayfası, resmi sunucuda dizin modu ✓

## Cila listesi (birleştirme sonrası)

- Telefonda Ayarlar → Profil formu dar bir sütuna sıkışıyor (topluluk geliştiricisi gördü). ✓
- Telefonda Ayarlar bölüm çipleri "Ses"e kadar kaydırılamıyor. ✓
- Telefonda süreli mesaj çipi küçük dokunma alanı; seçici açılmadı (⋮ menüsünden açılıyor). ✓
- Saklama sayfasındaki son iki düzeltmenin ekran görüntüsü yeniden alınacak.
- Telefonda "Masan bekliyor" hapı açık pencerelerin üstünde kalıyor (turnuva geliştiricisi gördü).
- 101 okey telefon yatay görünümde perlere az yer kalıyor.
- Masadaki ses düğmeleri tarayıcıda gerçek sesle denenmedi.

## Bağımsız inceleme (2.0)

Düzeltilenler: kanal sınırlı botların kanal belirtmeden arama yapması; `dm` yetkisi olmadan
zamanlanmış özel mesaj; RSS ve Lua `http_get` yönlendirmelerinde yerel adres denetimi ve DNS
yeniden bağlama; dizinin kendi ağını yoklatma ve sınırsız cevap; süreli mesaj sayacının webhook,
turnuva duyurusu, arama notu ve karşılama mesajlarında işlememesi; turnuvada bir turun iki kez
eşlenmesi ve üyenin kendi maç sonucunu girmesi; /servers sayfasında resim adresiyle CSS kaçışı;
güncelleme paketinin ortak /tmp klasörüne inmesi; dizin kanıtında belirtecin açıkta görünmesi
(artık özeti); kayıt ve panel passkey isteklerinde adres sınırı; hesap başına en çok 3 açık
passkey isteği; onarım sınırlarının yanlış sayılması; katalog cevabı 1 MiB, bağlantılar yalnız
http(s).

Kalanlar (düşük): yazıyor bilgisinin kanal sınırlı botlara gitmesi; saklama süresinin her dakika
kanal taraması.

## Temizlik (kullanıcı onayıyla)

2.0.0 dışındaki bütün eski paketler (0.x–1.6), `target/debug`, eski sürüm klasörleri, `dist/` içindeki
eski APK/AAB/deb dosyaları, depodaki eski arşivler, Python önbellek dosyaları (artık `.gitignore`'da),
birleştirilmiş dallar ve geçici test/ekran görüntüsü klasörleri silindi. Kalan: 2.0.0 paketleri,
`target/release` ve Android derleme önbellekleri.
