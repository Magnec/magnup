# 0064 — Misafir girişi (5.2)

Tarih: 2026-12-27 · Karar veren: proje sahibi · Durum: **Onaylandı (2026-12-27, "onaylıyorum başla"). 5.2.0 ile uygulandı.**

## Proje sahibinin sözü

- "Bir özellik eklemek istiyorum misafir giriş olsun. bu konuyu konuşalım önce"
- "oyunda oynayabilsin panelden neler yapabileceğini belirleyelim ne dersin?"
- "1 ikiside olsun davet ilede girebilir baglantıylada butonda olsun 2 oneri ile devam edelim"

"Karar" sütununda **sahibi** yazanlar proje sahibinin sözüdür; **öneri** yazanlar bu belgeyle onaylandı.

## 1. Ne yapıyoruz

Hesabı olmayan biri adını yazar, tarayıcıdan girer ve yalnız ona açılan yeri görür: bir kanal, bir sesli
oda ya da bir oyun masası. Özellik kapalı gelir, panelden açılır.

| Giriş yolu | Kim için | Nasıl | Karar |
| --- | --- | --- | --- |
| **Davet** | Tek kişi | Adına hazırlanır, bir kez kullanılır; bağlantı kopyalanır ya da e-postayla gider | Sahibi (ayrıntısı öneri) |
| **Bağlantı** | Bir grup | Birden çok kişi kullanır; süresi ve kişi sınırı vardır | Sahibi |
| **Giriş düğmesi** | Herkes | Giriş ekranında "Misafir olarak gir"; yalnız panelde seçilen kanallar ve oyunlar | Sahibi |

Üçü ayrı ayrı açılır. Düğme için hiçbir kanal ya da oyun seçilmemişse düğme görünmez.

## 2. Panel: Misafirler sayfası

### 2.1 Neler yapabilirler

Düğmeyle giren tanınmayan biridir, davetle geleni biri çağırmıştır. Bu yüzden iki ayrı sütun var. Hepsi
panelden değişir; tablo başlangıç değerlerini gösterir (öneri).

| İzin | Davet ve bağlantı | Giriş düğmesi |
| --- | --- | --- |
| Yazma, tepki verme | Açık | Açık, 10 saniyede bir mesaj |
| Sesli odaya girme, dinleme | Açık | Açık |
| Konuşma | Açık | Kapalı |
| Kamera | Açık | Kapalı |
| Ekran paylaşma | Kapalı | Kapalı |
| Dosya, fotoğraf, sesli mesaj | Kapalı | Kapalı |
| Tıklanabilir bağlantı gönderme | Açık | Kapalı |
| Oyun oynama (oyunlar tek tek seçilir) | Açık | Açık |
| Oyun izleme, masa sohbeti | Açık | Açık |
| Yeni masa açma | Kapalı | Kapalı |
| Girmeden önceki mesajları görme | Kapalı | Kapalı |

**Panel üst sınırdır.** Bağlantıyı oluşturan bu izinleri kısabilir, genişletemez.

### 2.2 Giriş ayarları

| Ayar | Başlangıç | Karar |
| --- | --- | --- |
| Misafir girişi (ana anahtar) | Kapalı | Öneri |
| İçeriden onay (bekleme odası): davet ve bağlantı | Açık | Öneri |
| İçeriden onay: oyun masası | Kapalı; masayı açan çıkarabilir | Sahibi |
| İçeriden onay: giriş düğmesi | Kapalı; her an onaylayacak biri olmayabilir | Öneri |
| Bağlantının süresi, kişi sınırı | 24 saat, 20 kişi | Öneri |
| Düğmeyle aynı anda en çok misafir | 50 | Öneri |
| Aynı internet adresinden saatte yeni misafir | 5 | Öneri |
| Kim davet edebilir, bağlantı oluşturabilir | Yöneticiler ve seçilen roller | Öneri |

### 2.3 Yönetme

- İçerideki misafirler: adı, nereden girdiği, kimin çağırdığı. Çıkarma ve yasaklama.
- Açık davet ve bağlantılar. İptal edilince onunla girenler de çıkar.
- **Girişi kapat ve herkesi çıkar:** saldırı anında tek düğme.
- Bağlantı oluşturma, iptal, çıkarma ve yasaklama denetim kaydına yazılır.

## 3. Panelden de açılamayanlar

Yanlış bir tıklama sunucunun gizliliğini bozmasın diye bunlar ayar olarak bulunmaz:

- Özel mesaj; üyeler de misafire özel mesaj atamaz, onu birebir arayamaz.
- Uçtan uca şifreli kanallar. Kanal sonradan şifrelenirse misafirler çıkar.
- Üye listesinin tamamı, üyelerin profilleri, arama, sabitlenen mesajlar, medya sekmesi.
- Davet etme, toplu etiketleme (`@herkes`), rol alma, yönetim, Destek ve köprüler.
- Turnuva, lig ve sıralama; başka geliştiricilerin sayfasında açılan oyunlar.

## 4. Oyun

- **Masa bağlantısı:** masayı açan "Misafir çağır" der, bağlantıyı gönderir. Gelen adını yazıp oturur.
- **Misafirli masa puansızdır.** Masada oyun başlamadan önce herkese yazılır. Yoksa sahte misafirleri yenerek
  sıralamada yükselmek mümkün olur. Bilgisayara karşı oyunlarda kural zaten böyle.
- Bağlantısı kopan, aynı tarayıcıdan dönünce yerine oturur. Rövanşta bağlantı yeni masada da geçer.

## 5. Misafirin görünüşü ve verileri

- Adının yanında her yerde **Misafir** etiketi durur. Üyelerin adı ya da çok benzeri alınamaz.
- Misafir bulunan kanalın başlığında **"Misafir var"** yazar; üyeler dışarıdan birinin okuduğunu bilir.
- Yalnız girdikten sonraki mesajları görür. Eski bir mesaja verilen yanıtta alıntı gösterilmez.
- Girişten önce sunucunun kuralları ve aydınlatma metni gösterilir. E-posta istenmez.
- Oturum bağlantının süresiyle, düğmeyle girenlerde en son kullanımdan 24 saat sonra biter.
- Mesajları kanalda "Ad (Misafir)" olarak kalır. Panelden misafir, mesajlarıyla birlikte silinebilir.
- İnternet adresi yalnız sınırlama ve yasak için, en çok 24 saat tutulur.
- **Hesaba geçiş:** misafir kayıt olursa aynı kimlik üye olur, mesajları onda kalır. Sunucunun kayıt kuralı
  (davetli, açık, kapalı) aynen geçerlidir; misafirlik kayıt kapısını dolanmaz.

## 6. Teknik tasarım

### Seçenekler

| | A. Kullanıcı tablosunda "misafir" türü (**öneri**) | B. Tamamen ayrı kimlik |
| --- | --- | --- |
| Mesaj, oyun, ses | Var olan kod çalışır | Her biri için ayrı yol yazılır |
| Hesaba geçiş | Kayıt aynı kalır, tür değişir | Mesajları taşımak gerekir |
| Risk | Bir üye yetkisinin sızması | Çift kod, zamanla farklılaşma |

A'nın riski aşağıdaki dört kapıyla kapatılır. Bugünkü kod dikkate alınmazsa misafir herkese açık kanallara
kendiliğinden girer, `@herkes` yetkilerini alır ve bütün sunucuya yayılan olayları görürdü.

### Dört kapı

1. **İstek kapısı:** misafir yalnız izin listesindeki yöntemleri çağırabilir. Liste varsayılan kapalıdır;
   ileride eklenen bir özellik kendiliğinden misafire açılmaz.
2. **Olay kapısı:** sunucudan misafire yalnız izin listesindeki olaylar gider.
3. **Yetki kapısı:** misafirin yetkisi `@herkes`'ten değil, §2.1'den ve bağlantısından hesaplanır; rol
   verilemez.
4. **Yer kapısı:** misafir yalnız kendisine açılan kanal, oda ya da masada vardır. Dosya yükleme ve profil
   resmi uçları da aynı denetimden geçer.

### Kötüye kullanıma karşı

- Bağlantı anahtarı 32 rastgele bayttır, sunucuda yalnız özeti (SHA-256) durur.
- Yanlış anahtar denemeleri ve yeni girişler adres başına sınırlanır.
- Düğmeyle girişte tarayıcı küçük bir hesap yapar. Dışarıdan bir "robot değilim" hizmeti kullanılmaz: o
  hizmet ziyaretçiyi izlerdi. Bu, toplu girişi yavaşlatır, tek başına engellemez; asıl koruma sınırlardır.
- Otomatik moderasyon misafire de uygulanır.
- E-postayla davet kişi başına günde 20 ile sınırlıdır.

## 7. Uygulama sırası

1. Sunucu: misafir türü, dört kapı, veritabanı sürümü 41 ve testleri.
2. Davet ve bağlantı, bekleme odası, panel sayfası.
3. Uygulama: giriş ekranı, "Misafir çağır" penceresi, etiketler (web, masaüstü, telefon; TR/EN).
4. Oyun masası bağlantısı ve puansız masa.
5. Giriş düğmesi ve sınırları.
6. Güvenlik denetimi, tarayıcıyla uçtan uca deneme, belgeler, **5.2.0** paketleri.

Bitti sayılması için:

- Bir test sunucudaki **bütün** yöntemleri misafir olarak çağırır; izin listesi dışındakiler reddedilir.
- Bir test bütün olay türlerini misafirin bağlantısında izler; listede olmayan hiçbiri gitmez.
- Özellik kapalıyken sunucu bugünkü gibi davranır; 5.1.1'den yükseltme denenir.

## 8. İlk sürümde olmayacaklar

- Yalnız okuma (hesapsız herkese açık kanal sayfası).
- Misafire telefon bildirimi; sekme açıkken uyarı vardır.
- Bağlantının Android uygulamasında açılması; telefonda tarayıcıda açılır.

## 9. Ayrıca sorulup onaylananlar

1. §2.1 tablosu ve özellikle düğmeyle girenlerde konuşma, kamera ve bağlantı göndermenin kapalı başlaması.
2. §1'deki "davet" yorumu: tek kişilik, tek kullanımlık, e-postayla da gönderilebilen bağlantı.
3. §3: bunların panelden de açılamaması.
4. §6: seçenek A.

## 10. Uygulanırken netleşenler

- **Hesaba geçiş (§5, §6):** "aynı kayıt üye olur" yerine yeni hesap açılır; misafirin mesajları, dosyaları ve
  tepkileri ona geçer, misafir kaydı kapanır. Böylece üyelik, davetli kayıt ve e-posta doğrulaması tek
  yoldan yürür. Geçiş yalnız misafirin **kendi bağlantısından** yapılabilir: başkasının kaydına misafir
  jetonu yazıp ona söz söyletmek mümkün değildir.
- **Aydınlatma metni (§5):** sunucuda ayrı bir metin alanı yok. Giriş ekranı sunucu kurallarını ve hangi
  bilginin ne kadar saklandığını söyleyen sabit bir cümleyi gösterir; uzun metin gerekiyorsa kurallara yazılır.
- **Kanalın üye sayısı** misafire gösterilmez (üye listesi de verilmediği için).
- Bir üye misafir bağlantısını açarsa kanala alınmaz; hesabı olduğu söylenir.
- Uçtan uca deneme, misafirle ilgisi olmayan eski bir kusuru ortaya çıkardı: kamera ya da ekran izni olmayan üye
  sesli odaya hiç giremiyordu. Aynı sürümde düzeltildi (`voice.offer` artık reddedilmez, izinsiz görüntü iletilmez).
- `game.create` ile masa kapanışı iki kilidi ters sırayla alabiliyordu; sıra düzeltildi.

### Denetim

| Ne | Nerede |
| --- | --- |
| Bütün yöntemler misafir olarak çağrılır, listede olmayan reddedilir | `crates/magnupd/tests/guests.rs` `every_method_is_refused_unless_listed` |
| Listede olmayan hiçbir olay gitmez | aynı dosya |
| Kapalıyken bugünkü gibi davranır | `off_means_off` |
| Panel sayfası, gerçek tarayıcı | `tools/e2e/panel_guests.py` |
| Davet, kapı, sohbet, yenileme, ses, oyun, düğme, hesap açma; gerçek tarayıcı | `tools/e2e/webui_guest.py` |
| Uygulama ekranları, her boy ve yazı büyüklüğü | `app/test/guest_test.dart`, `ui_sweep_guest_test.dart` |
