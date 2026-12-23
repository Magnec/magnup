# 0030: Hızlı geçiş, sessize alma, rahatsız etme, kaydedilenler, taslaklar, markdown

**Durum:** Kabul edildi
**Tarih:** 2026-12-18

## Karar
- **Ctrl+K hızlı geçiş:** Tüm sunuculardaki kanal, özel mesaj ve sunucu pencereleri tek listede; yazdıkça süzülür, ok tuşları + Enter ile açılır. Son açılanlar üstte.
- **Pencere bazında bildirim:** "Tümü", "Sadece seslenme", "Sessiz". Varsayılan: kanallarda sadece seslenme, özel mesajda tümü (bugünkü davranış). Sessizdeki pencereler listede soluk ve zil-üstü-çizili simgeyle görünür; okunmamış sayısı gri.
- **Rahatsız etme:** Durum menüsünden. Açıkken masaüstü bildirimi, baloncuk, ses, titretme ve animasyon gelmez (zildeki liste yine dolar). IRC'ye bir şey gönderilmez; "Uzakta"dan bağımsızdır. Avatarın noktası kırmızı eksi olur.
- **Kaydedilenler:** Mesajın üzerine gelince yer imi düğmesi. Kaydedilen mesajlar bu bilgisayarda saklanır; üst çubuktaki yer imi simgesinden listelenir, tıklayınca o pencere açılır.
- **Sabitlenenler** IRC'de karşılığı olmadığı için (herkesin göreceği bir sabitleme yok) Magnup sunucusuna ertelendi; başlıktaki sabitleme düğmesi kaldırıldı.
- **Taslaklar:** Bir pencerede yazılıp gönderilmeyen metin, pencere değişince ve uygulama kapanınca korunur. Listede kalem simgesi.
- **Markdown → IRC biçimi** (gönderirken, ayardan kapatılabilir):
  - `**kalın**` → kalın, `*italik*` ve `_italik_` → italik, `~~üstü çizili~~` → üstü çizili, `` `kod` `` → sabit genişlik.
  - `||spoiler||` → aynı renkte yazı ve zemin (IRC'deki klasik gizli yazı hilesi). Magnup bunu bulanık gösterir, tıklayınca açılır; diğer istemcilerde seçince okunur.
  - Bağlantıların içindeki `_` ve `*` dokunulmaz; `\*` gibi ters eğik çizgiyle kaçış yapılabilir.
