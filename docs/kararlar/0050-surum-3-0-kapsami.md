# 0050: Sürüm 3.0 kapsamı

**Durum:** Kabul edildi · **Tarih:** 2026-12-21 · **Sürüm:** 3.0.0

## Bağlam

Proje sahibi, 2.0.0 sonrası eksikler listesi için: "hepsi yapılsın"; inceleme kalanları için
"uygun bir çözüm bulalım, kasma donma asla olmasın bu sunucuda".

## Kapsam

| # | İş | Not |
|---|---|---|
| A | IRC istemci sertifikası (CertFP): uygulama ağ başına sertifika üretir, parmak izini gösterir; SASL EXTERNAL ile giriş; sertifikayla parolasız `/oper` | 491 (No O-lines) için Türkçe açıklamalı uyarı |
| B | Dört kişilik oyunlarla (okey, 101 okey) turnuva: **masa elemesi** (her masadan ilk 2 üst tura), **puan ligi** (masalar her tur karışır, toplam puan), **İsviçre usulü masalar** (puanı yakın dörtler aynı masada) | karar 0048 §E'nin devamı |
| C | Dama: **satranç saati** (satrançtaki süre seçenekleri, varsayılan 5+3) ve **ön hamle** | |
| D | 101 okey masa seçenekleri: **okeyi gerçek taşla değiştirme**, **katlamalı açma**, **eşli 101**, **göstergeyi gösterme puanı** | varsayılan: hepsi kapalı (pagat.com kuralları) |
| E | Dış oyun sayfaları **uygulama içinde**: Linux (WebKitGTK, `.deb` bağımlılığı) ve Android | web uygulamasında yeni sekme kalır |
| F | Passkey ile **kullanıcı adı yazmadan** giriş (keşfedilebilir kimlik bilgisi) | eski yol da kalır |
| G | Lua: betikler **bot mesajlarını** (döngü koruması ile) ve **yalnız kendi botlarına yazılan özel mesajları** görür | kişiler arası özel mesajlar asla |
| H | Android'de **ekran paylaşırken ses**: Android 10+, izin veren uygulamaların sesi (AudioPlaybackCapture); kendi Android kodumuz | sınırlar belgelenir |
| I | Sunucu akıcılığı: "yazıyor" olayları okuma izni olmayan botlara gitmez; saklama süresi silmeleri zaman dizinli, parça parça ve veritabanı kilidini uzun tutmadan; sıcak yollarda kilit altında ağır iş ve async içinde bloklayan çağrı denetimi | "kasma donma asla olmasın" |
| J | IRC: **irc.ayna.org** (TLS 6697) önerilen ağların ilk sırasında; elle testler bu ağda | |
| K | Yol haritası yeniden düzenlenir (belgeler ve site) | |

## Proje sahibinin cevapları

| Soru | Cevap |
|---|---|
| King ve batakta seçilen kurallar | Uygun |
| Lisanslar | Karar 0049 (önerildiği gibi) |
| 5651 ve KVKK | Hukukçuyla değerlendirildi |
| Telemetri (karar 0006) | Beklesin |
| Önerilen IRC ağı ve test ağı | irc.ayna.org, ilk sırada, TLS 6697 |
| Lua özel mesajları | Yalnız betiğin botuna yazılanlar |
| Dört kişilik turnuva | Üç biçim de: masa elemesi, puan ligi, İsviçre usulü masalar |
| 101 yöresel kurallar | Dördü de masa seçeneği |
| Uygulama içi oyun sayfası | Linux ve Android |
| Dama saati | Satrançtaki seçenekler |
| Android ekran sesi | Sınırlarıyla yapılsın |
| Sürüm numarası | **3.0.0** |

## Ek: kanaldaki mesajları toplu silme (L)

Proje sahibi: "kanaldaki tüm mesajları silme özelliği ekleyelim. Bu çok önemli. Hangi rollerin
kullanacağını da rol ayarlarından belirleyelim."

| Soru | Cevap |
|---|---|
| Kapsam | Hepsi: kanaldaki bütün mesajlar; son N mesaj ya da son X saat; belirli bir kişinin mesajları (bu kanalda ya da bütün kanallarda); tarih aralığı |
| Sabitlenenler ve dosyalar | Sabitlenenler kalır (silmek için ayrı kutu); silinen mesajların dosyaları diskten de silinir |
| Kim kullanır | Yeni **"Toplu mesaj sil"** izni; varsayılan yalnız sahip ve yöneticiler (ADMIN); rol ayarlarından başka rollere verilebilir |
| Kanalda iz | Ayarlanabilir (sunucu ayarı): kısa sistem satırı ("Deniz bu kanaldaki 1.240 mesajı sildi") ya da iz yok. Her durumda denetim kaydına yazılır |
