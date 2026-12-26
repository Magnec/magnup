# 0062 — Sürüm 5.0: Omnichannel (müşteri iletişim merkezi ve köprüler)

Tarih: 2026-12-25 · Karar veren: proje sahibi · Durum: **Uygulandı (5.0)**

Ayrıntılı plan: [OMNICHANNEL.md](../OMNICHANNEL.md)

Proje sahibinin isteği: "omnichannel hizmetide olsun özellik olarak kapsamlı olarak önce
planlamasını yapalım … hemen kodlamaya başlamadan her seyi dusunelim".

## Proje sahibinin cevapları (2026-12-25)

| Soru | Cevap |
| --- | --- |
| Amaç | **İkisi de:** işletmeler için müşteri hizmetleri gelen kutusu **ve** kullanıcıların kendi hesaplarını bağladığı kişisel köprüler |
| İlk sürümdeki kanallar | Site sohbet balonu, e-posta, WhatsApp Business, Telegram / Instagram / Messenger |
| Kimler kullanacak | **İkisi de:** kendi sunucusunu kuran herkes (ücretsiz, açık kod) ve resmi sunucuda hizmet |
| Temsilci özelliklerinin derinliği | **Tam:** SLA, otomasyon kuralları, raporlar, memnuniyet anketi, bot ve yapay zekâ dahil |
| Yayım | **Hepsi tek sürümde** (aşamalı yayım önerildi, kabul edilmedi) |
| Kişisel köprüler | Telegram kişisel hesap, Discord (bot ile), WhatsApp kişisel hesap, Matrix ve Slack |
| Yapay zekâ | **Sunucu sahibi seçer:** OpenAI uyumlu herhangi bir adres, yerel model dahil |
| Mimari | **Ayrı servis** `magnup-omni`; konuşmalar magnupd'de durur |
| Temsilci arayüzü | **İkisi de:** uygulamanın içinde gelen kutusu, ayrıca web paneli (ayarlar, raporlar) |
| Resmi sunucuda işletmeler | **Çalışma alanı:** her işletmenin alanı birbirinden tamamen ayrı |
| WhatsApp kişisel köprüsü | **Yalnız kendi sunucusunda;** varsayılan kapalı, resmi sunucuda kapalı |
| Sürüm numarası | **5.0** |

### İkinci tur (2026-12-25, K3 öncesi)

| Soru | Cevap |
| --- | --- |
| Sekmenin adı | "Destek" (İngilizce "Support"); itiraz gelmedi, çeviri dizesi olarak değişebilir |
| Balondan görüşme | **Evet, 5.0'da:** temsilci başlatır ya da ziyaretçinin isteğini kabul eder |
| "Magnup ile" ibaresi | **Olsun, kapatılabilsin:** varsayılan açık; kendi sunucusunda sahibi kapatır |
| E-posta gelişi | **Yalnız IMAP** (sunucuya ek port ya da MX gerekmez) |
| Gmail / Microsoft 365 OAuth | **Sonra (5.1);** 5.0'da uygulama parolası ile IMAP/SMTP |
| Balondan görüşme ne zaman (K3e) | **Sona:** K4–K7'den sonra, 5.0 yayınından önce (ses kodu oturmuş olsun) |
| Eski paketlerin silinmesi | Evet (4.0.0 – 4.2.2 paketleri silindi, 4.2.3 duruyor) |

### Üçüncü tur (2026-12-25, K5e öncesi)

| Soru | Cevap |
| --- | --- |
| Ayrı `/support` web paneli | **Şimdi değil:** yönetimin tamamı uygulamada (tarayıcıda da çalışıyor); "daha sonra omnichannel için paneli ayırabiliriz" |
| Sıradaki adım | **Önce yapılanlar görülecek;** API ve webhook'lara (K5e) sonra karar verilir. Taslak kod yerelde `taslak-k5e-webhook` dalında |

## Bağlayıcı kurallar

1. Kişisel hesap köprüsü yalnız kuralları buna izin veren ağlarda yapılır. Discord kişisel hesapla
   köprülenmez, yalnız bot ile. WhatsApp kişisel köprüsünde kurallara aykırılık riski açıkça
   yazılır ve onay alınmadan açılmaz.
2. Köprülenen ve müşteri kanallarından gelen konuşmalar uçtan uca şifreli değildir. Arayüz bunu her
   zaman gösterir, kilit simgesi gösterilmez.
3. Kanal anahtarları (Meta, Telegram, Slack, Discord jetonları, IMAP parolaları) şifreli saklanır,
   günlüklere ve panele hiçbir zaman açık yazılmaz.
4. Bir çalışma alanının verisi başka bir alanın sorgusuna hiçbir yoldan karışamaz. Bunun için ayrı
   testler yazılır.

## Henüz karar verilmeyenler

[OMNICHANNEL.md §14](../OMNICHANNEL.md#14-açık-sorular) içinde listelendi. Kodlamaya bunlar
cevaplandıktan sonra başlanır.

## Dördüncü tur (2026-12-26)

- 5.0 parça parça değil, tamamı bitince tek pakette kurulacak; arada paket gönderilmez. API ve
  webhook'lar (K5e) 5.0'a dahil.
- Yapay zekânın masrafını işletme karşılar: her çalışma alanı kendi anahtarını girer.
- Yapay zekâ varsayılan olarak yalnız temsilciye öneri verir; müşteriye otomatik yanıt ayrıca açılır,
  yalnız bilgi makalelerinden, emin değilse temsilciye devrederek.

## Beşinci tur (2026-12-26)

- Köprülerin 5.1'e bırakılması önerildi, kabul edilmedi: "full bitmiş sekilde istiyorum tek seferde yap
  kalanları". Köprüler (K7) ve balondan görüşme (K3e) dahil 5.0'ın tamamı bitirilip tek paket verilir.
- Köprülenen kişisel sohbetler ayrı sayfada durur; Magnup'ın kendi özel mesajlarıyla karışmaz, böylece
  şifreli ile şifresiz sohbet birbirine benzemez.

## Altıncı tur (2026-12-26)

5.0 paketi kurulmadan önce plan ile kod madde madde karşılaştırıldı; planda olup kodda olmayan on iki
başlık bulundu. Proje sahibinin kararı: **hepsi 5.0'a girer, tek seferde ve tek paketle teslim edilir.**
Önceki 5.0 paketi kurulmaz.

1. Fotoğraf ve dosyalar (her kanalda, iki yönde) · 2. Konuşma ve müşteri arama · 3. Ekip, kanal ve
etiket süzgeçleri · 4. Müşteri kartı: eski konuşmalar, düzenleme, silme · 5. "Yazıyor" ve okundu
bilgisi, aynı anda yanıt uyarısı · 6. Toplu işlem ve klavye kısayolları · 7. İç notta anma, bildirim
tercihleri · 8. Saklama süresi, müşterinin verisini dışa aktarma · 9. Kanala göre erişim · 10. Makrolar,
özel alanlar, müşteri birleştirme · 11. Balonda imzalı kimlik · 12. Sunucu sahibi panelinde çalışma
alanları ve kotalar.

Sonraya kalanlar değişmedi: ayrı `/support` paneli, Gmail ve Microsoft 365 için OAuth (5.1).

Uygularken ikinci bir karşılaştırma yapıldı; bulunan daha küçük eksikler de 5.0'a girdi: kayıtlı görünümler,
kendi durumunu seçme, metin değişkenleri, bekleme kuralı, özel alan koşulları, uzakta olanın konuşmalarının
dönmesi, balonda form, yardım konuları, yanıt süresi ve logo. Bilerek yapılmayanlar:
[OMNICHANNEL.md §18](../OMNICHANNEL.md#18-plandan-sapmalar-ve-sonraya-kalanlar).
