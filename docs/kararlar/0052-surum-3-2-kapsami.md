# 0052 — Sürüm 3.2.0 kapsamı

Tarih: 2026-12-22 · Karar veren: proje sahibi

## Bağlam

3.1.0 teslim edildi. Proje sahibi bu sürümün yeni büyük özellik yerine cila, güvenlik ve kod
sağlığına ayrılmasını istedi: "gelen kutusunu profesyonel yapalım her mesaj bildirim gibi
görünüyor sosyal medyadaki gibi olsun", "güvenlik ve kod optimizasyonu yapalım bu sürümde
gereksiz hiçbir şey olmasın".

## Kararlar

### A. Gelen kutusu yeniden tasarımı

- **İki sekme.**
  - **Mesajlar:** her özel sohbet tek satır: avatar, ad, son mesajın ilk satırı, saat,
    okunmamış sayısı (WhatsApp / Instagram gibi).
  - **Etkinlik:** anmalar, yanıtlar ve konu yanıtları; aynı kanal ve aynı mesaj için
    gruplanır ("Ece ve 3 kişi seni #genel'de andı"); gün başlıkları (Bugün, Dün, Bu hafta,
    daha eski).
- **Tek tek okundu:** açmak her şeyi okundu yapmaz; öğe dokununca okunur. Ayrıca "Tümünü
  okundu yap" düğmesi.
- **Kaydırma işlemleri:** telefonda kaydırınca okundu yap / gizle; masaüstünde fareyle
  üzerine gelince düğmeler.
- **Sessize alma:** sohbet ya da kanal gelen kutusuna ve bildirimlere düşmez.
- **Arama:** kişi adına ya da metne göre.
- Sunucu tarafı gerekenler (öğe bazında okundu, gizleme, sessize alma, gruplanmış liste,
  arama) protokole eklenir; `inbox.list` yavaşlığı (3.0 inceleme kalanı) bu işle çözülür.

### B. 3.0 incelemesinden kalan küçük işlerin hepsi

1. `ready` öncesi olay yarışı (bağlantı kurulurken gelen olaylar kaçabiliyor).
2. Telefonda "Masan bekliyor" hapı pencerelerin üstünde kalıyor.
3. 101 yatay görünümde yer az.
4. `inbox.list` yavaş olabilir (A ile birlikte).

### C. Güvenlik

Sunucu, istemci, çekirdek ve web panelinin bağımsız güvenlik denetimi; bulunan sorunlar bu
sürümde düzeltilir. `docs/GUVENLIK.md` güncellenir.

### D. Kod optimizasyonu ve temizlik

- Kullanılmayan kod, ölü dallar, eski uyumluluk katmanları ve kullanılmayan kütüphaneler
  **silinebilir** (proje sahibi onayı, 2026-12-22). Hiçbir özellik kaldırılmaz.
- Sınır: teslim edilmiş herhangi bir sürümün istemcisinin yeni sunucuyla çalışması için
  gereken uyumluluk ve 1.6 veritabanından yükseltme yolu (şema blokları) korunur.
- Testler geçmeye devam eder. Silinen her şey `docs/TEMIZLIK-3-2.md` içinde listelenir.
- Sıcak yollar (`docs/PERFORMANS.md`) gözden geçirilir; ölçülebilir iyileştirmeler yapılır.

### E. Sürüm ve paketler

- Sürüm **3.2.0**.
- 3.0.0 paketleri silindi (proje sahibi onayı, 2026-12-22).

## Ek: gelen kutusu ayrıntıları (geliştiricinin seçtikleri, proje sahibine bildirildi)

1. Eski (3.0/3.1) uygulama gelen kutusunu açınca yalnız Etkinlik okundu olur; özel mesajlar
   okunmamış kalır (eski masaüstü telefondaki okunmamışları silmesin diye).
2. Rozet = okunmamış etkinlik + okunmamış mesajı olan sohbet sayısı (sessizdekiler hariç), en çok 99.
3. Gruplar 24 saat açık kalır; bir mesaj birden çok türdeyse öncelik yanıt > konu > anma.
4. Gizlenen grup okunmuş sayılır; gizlenen özel sohbet yeni mesajla geri gelir.
5. Sessizdeki sohbetler Mesajlar'da gri sayıyla görünür; rozet ve bildirim saymaz.
6. Sonradan düzenlemeyle eklenen anma gelen kutusuna düşmez; yükseltmede eski `@herkes` doldurulmaz.
7. `@herkes` / `@everyone` / `@here` yalnız "herkesi anma" izni olanlardan gelen kutusuna düşer.
