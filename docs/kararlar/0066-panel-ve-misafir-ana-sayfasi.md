# 0066 — Sürüm 5.4: yeni yönetim paneli, misafirin ana sayfası, mikrofon

Tarih: 2026-12-30 · Karar veren: proje sahibi · Durum: **Uygulandı (5.4.0).**

## Proje sahibinin sözü

- "misafir giriş yapan kullanıcın neler görebileceğini biraz daha geliştirelim.. Misafir kişi pek birsey göremiyor
  cogu seyi açsak bile nasıl bir uygulama oldugu anlasılmıyor. Daha bazla esneklik olsun ve dashboard kısmını
  modernize edelim daha profesyonel olsun."
- "bu arada panelleri yapalım önce" · "panel profesyonel olsun lutfen bu global bir proje olacak"
- "mic acıp kapatınca yeniden izin istemesi gerekmiyor mu"

"Seçilen" sütunundakiler önce tasarım olarak gösterildi. **Öneri** yazanlar proje sahibine sorulmadan seçildi ve
değiştirilebilir.

## A. Yönetim paneli

| Konu | Seçilen | Neden |
| --- | --- | --- |
| Menü | 32 sayfa yerine dokuz bölüm; sayfalar bölümün içinde sekme | Uzun menüde aranan bulunmuyordu |
| Arama | `Ctrl+K`: sayfalar (başka adlarıyla da) ve kişiler | En kısa yol |
| Genel bakış | Önceki dönemle karşılaştırma, tek grafik, şu an sunucuda, ilgilenilmesi gerekenler, son işlemler | Tek bakışta "her şey yolunda mı" |
| Adresler | Değişmedi (`#users`, `#mail`…) | Yer imleri çalışsın |
| Yazı tipi | Manrope, sunucunun içinde | Dışarıdan bir şey yüklenmesin |

Düzeltilen hata: uyarılardaki "Git" düğmeleri eski Türkçe sayfa adlarını kullanıyordu ve bir yere götürmüyordu.

## B. Misafirin gördüğü

Karar 0064'ün dört kapısı ve §3'teki "panelden de açılamayanlar" aynen geçerlidir. Tek değişiklik: çevrimiçi
üyelerin adı ve hakkında yazısı artık panelden açılabilir; başlangıçta kapalıdır.

| İzin | Ne açar | Kısıtlı | Dengeli | Geniş |
| --- | --- | --- | --- | --- |
| Ana sayfa | Karşılama, çevrimiçi sayısı, ona açık yerler | | ✓ | ✓ |
| Diğer kanalların adı | Yalnız herkese açık kanallar, kilitli | | ✓ | ✓ |
| Etkinlikler | Sıradaki beş etkinlik; özel kanaldakiler hiç yok | | ✓ | ✓ |
| Seçilen kanalları okuma | Eski mesajlarıyla; yazma, tepki ve ses yok | | ✓ | ✓ |
| Kimler çevrimiçi | Ad ve resim | | | ✓ |
| Hakkında yazısı | Üyenin kendi yazdığı; e-posta ve roller hiç yok | | | ✓ |

| Konu | Seçilen | Neden |
| --- | --- | --- |
| Başlangıç düzeyi | Dengeli (**öneri**) | Uygulama anlaşılsın, üyeler gizli kalsın |
| Düğmeyle girenler | Aynı düzeyin daha azı: konuşma, kamera, bağlantı, dosya yok | Tanınmayan kişi |
| Girmeden önceki mesajlar | Hiçbir düzeyde açılmaz, elle açılır | Üyeler onu düşünmeden yazdı |
| Eski sunucular | Misafir girişi kullanılıyorsa hiçbir şey kendiliğinden açılmaz; hiç açılmamış ve ayarı değişmemişse Dengeli başlar | Güncelleme gizliliği değiştirmesin |
| Eski bağlantılar | Oluşturulduğu izinlerle kalır | Bağlantı sonradan genişlemez |
| Çağrılan nereden başlar | Çağrıldığı kanaldan; düğmeyle giren ana sayfadan | Toplantıya çağrılan toplantıyı görsün |
| Masaya çağrılan | Yalnız masasını görür | Karar 0064 |

## C. Mikrofon

- Android'de mikrofon düğmesi, izin yoksa **yeniden ister**. İzin verilince odaya yeniden bağlanılır, çünkü izinsiz
  başlayan ses aygıtı susar. Verilmezse mikrofon kapalı görünür ve nasıl açılacağı yazar.
- Aynı kişi odaya ikinci bir cihazdan (ya da sekmeden) girince ilk cihaz bunu söyler ve odadan çıkar
  (`voice.moved`). Eskiden odada görünmeye devam ediyor, ama ne duyuyor ne duyuluyordu.
