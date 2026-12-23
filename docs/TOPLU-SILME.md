# Mesajları toplu silme

Karar: [0050 §L](kararlar/0050-surum-3-0-kapsami.md). Protokol: `channel.purge`, `channel.purge.preview`
([PROTOCOL.md §5](../protokol/PROTOCOL.md)).

## Kullanıcı için

Kanalın **⋮** menüsünde (ya da kenar çubuğunda kanala sağ tıklayınca) **Mesajları toplu sil…**.
Yalnızca izni olanlar görür. Seçenekler:

| Seçenek | Ne siler |
|---|---|
| **Son mesajlar** | Son N mesaj (1–1.000.000) ya da son birkaç saatte yazılanlar |
| **Bir kişinin mesajları** | O kişinin bu kanaldaki mesajları; "Bütün kanallarda" işaretliyse izinli olduğun bütün kanallardakiler |
| **Tarih aralığı** | İki gün arasında yazılanlar (iki gün de dahil) |
| **Kanaldaki bütün mesajlar** | Kanal ve ayarları kalır, mesajlar gider. Onay için kanalın adını yazmak gerekir |

- **Rütbe:** yönetici değilsen, sunucu sahibinin ve rolü seninkiyle aynı ya da daha yüksek olanların mesajlarına hiçbir seçenekte dokunulmaz ("Son N mesaj" da senin silebileceğin son N mesajdır). Sahip ve yöneticiler herkesin mesajını siler.
- **Sabitlenmiş mesajlar** kalır; silinsin istenirse "Sabitlenmiş mesajları da sil" işaretlenir.
- Silinen mesajların **dosyaları sunucudan da silinir**, arama dizininden ve tepkilerden çıkar.
  **Geri alınamaz**; önemli bir kanal için önce panelden yedek alın.
- Pencere silmeden önce sunucuya kaç mesajın silineceğini sorar ve onu gösterir.
- Silme bitince kanaldaki herkesin ekranı kendiliğinden yenilenir.

## Kim kullanabilir

Rol ayarlarında yeni izin: **Toplu mesaj silme** (Moderasyon grubu). Varsayılan olarak yalnızca
sunucu sahibi ve **Yönetici** izni olanlar kullanır; Moderatör rolünde bile kapalı gelir. Sahip
istediği role verir (uygulamada Sunucu ayarları → Roller, panelde Roller). İzin kanal bazında da
açılıp kapatılabilir (kanal izinleri).

Botlar `moderation` kapsamıyla kullanabilir.

## Kanalda iz

Panel → **Saklama** → **Toplu silme** → "Kanalda kısa bir satır bırak" (varsayılan açık):

- Açık: kanalda "Deniz bu kanaldaki 1.240 mesajı sildi." gibi bir sistem satırı kalır.
- Kapalı: kanalda iz kalmaz.

Her durumda **denetim kaydına** kim, ne zaman, hangi seçenekle, kaç mesaj sildi yazılır.

## Teknik

- Silme sunucuda ayrı bir iş parçacığında, **200'er mesajlık parçalar halinde** yapılır;
  parçalar arasında veritabanı kilidi bırakılır. Milyonlarca mesajlı bir kanal bile sunucuyu
  takmaz; diğer istekler araya girer.
- Bir kanalda aynı anda tek toplu silme çalışır (`rate_limited`).
- Silme yarıda kalırsa (veritabanı hatası) o ana kadar silinenler yine duyurulur ve denetim kaydına yazılır.
- Önizleme her kanalı ayrı ve kısa bir kilitle sayar.
- "Son N mesaj" için kesim noktası silme başlarken belirlenir; silme sürerken gelen yeni
  mesajlar silinmez.
- Uygulama büyük kanallar için cevabı 10 dakikaya kadar bekler; bağlantı koparsa silme sunucuda
  sürer, kanal yeniden açılınca güncel hali görünür.
