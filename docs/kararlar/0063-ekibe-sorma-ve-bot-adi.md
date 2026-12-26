# 0063 — Sürüm 5.1: Destek'ten ekibe sorma, sipariş bağlama belgesi, bot adını değiştirme

Tarih: 2026-12-26 · Karar veren: proje sahibi · Durum: **Uygulandı (5.1.0)**

## Proje sahibinin sözü

- "Destek'i ekip sohbetine bağlamak … bunuda yapalım guzel özellik olurdu"
- Sipariş bilgisi için: "dokumanda yazalım ben entegrasyonunu yaparım daha sonra"
- "birde /dashboard#bots sayfasında botların isimlerinide değiştirebilelim"

## A. Ekibe sor

Temsilci konuşmadan ayrılmadan bir sohbet kanalına soru yazar; kanaldaki yanıtlar konuşmaya iç not olarak
düşer. Uygularken verilen kararlar (proje sahibi isterse değişir):

| Konu | Seçilen | Neden |
| --- | --- | --- |
| Soruyu kim yazmış görünür | Temsilcinin kendisi | Kanalın izinleri, yavaş modu ve denetimi olduğu gibi işler; bot hesabı gerekmez |
| Kanala ne gider | Yalnız temsilcinin yazdığı metin ve seçtiği dosyalar (en çok 4) | Müşterinin adı ve numarası kendiliğinden gitmez |
| Hangi mesaj yanıt sayılır | Sorunun alt başlığına yazılanlar; soruya ya da bir yanıta "yanıtla" ile yazılanlar | Kanaldaki başka konuşmalar karışmaz |
| Yanıtlayan Destek üyesi değilse | Yanıtı yine alınır | Depodaki kişinin Destek'e üye olması gerekmesin; sorunun altında yanıtların kaydedildiği yazar |
| Uçtan uca şifreli kanal | Sorulamaz | Sunucu yanıtı okuyamaz |
| Kişiye özel mesajla sorma | Yok | Özel mesaj özel kalır; ekip arkadaşı için iç notta `@ad` var |
| Kanalda düzeltilen ya da silinen yanıt | Notta da düzelir ya da boşalır | "Var" → "yok" düzeltmesi kaçmasın |
| Kanalın kendisi silinirse | Notlar kalır | Konuşmanın geçmişi bozulmasın |

Sınırlar: konuşma başına 50 soru, soru başına 200 yanıt, yanıt başına 25 MB dosya. Notlar müşteriye, bota,
webhook'lara ve API'ye çıkmaz. Müşteri silinince notlar silinir; **kanaldaki mesajlar silinmez**, bu yüzden
pencere müşterinin bilgisini yazmamayı hatırlatır.

## B. Sipariş bağlama

Kod yazılmadı. [SIPARIS-ENTEGRASYONU.md](../SIPARIS-ENTEGRASYONU.md): bugünkü API ve webhook'larla çalışan yol,
denenmiş örnek kod, eşleştirme kuralları; hazır "Siparişler" kartı taslak.

## C. Bot ve webhook adı

Kullanıcı adı da görünen ad da değişir. Sohbette kullanıcı adı yazdığı için yalnız görünen adı değiştirmek
yetmezdi. Anahtar ve webhook adresi aynı kalır, eski mesajlarda yeni ad görünür, eski ad boşa çıkar.
Kullanıcı adı değişince bot bir kez kopup aynı anahtarla yeniden bağlanır. Rütbe kuralı geçerlidir.
