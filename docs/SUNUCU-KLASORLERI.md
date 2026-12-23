# Sunucu listesi: sıralama ve klasörler

Sürüm 3.1.0 · Karar: [0051 §C](kararlar/0051-surum-3-1-kapsami.md)

Uygulamanın solundaki sunucu listesi (masaüstünde ve webde sol şerit, telefonda çekmecenin sol
sütunu) artık Discord'daki gibi düzenlenebilir: sunucular sürüklenerek sıralanır, klasörlerde
toplanır. **Magnup sunucuları ve IRC ağları aynı listededir**, istenen sırada karışık durur ve
aynı klasöre girebilir.

## Kullanım

| İş | Fareyle (masaüstü, web) | Dokunarak (telefon, tablet) | Klavyeyle |
|---|---|---|---|
| Sırayı değiştir | Sunucuyu tutup sürükle, iki öğenin arasındaki yeşil çizgide bırak | Basılı tut, titreşince sürükle | Öğeye Tab ile gel, **Alt+↑ / Alt+↓** |
| Klasör yap | Bir sunucuyu ötekinin **ortasına** bırak (yeşil halka) | Aynı | Menü → **Klasöre ekle…** → **Yeni klasör** |
| Klasöre ekle | Klasörün üstüne ya da açık klasördeki iki sunucunun arasına bırak | Aynı | Menü → **Klasöre ekle…** |
| Klasörden çıkar | Klasörün dışına (iki öğenin arasına ya da listenin sonundaki çizgiye) bırak | Aynı | Menü → **Klasörden çıkar** |
| Klasörü aç/daralt | Klasöre tıkla | Klasöre dokun | Enter ya da boşluk |
| Ad ve renk | Sağ tık → **Klasörü adlandır…** | Basılı tut, kımıldatmadan bırak → menü | Menü tuşu ya da Shift+F10 |
| Klasörü dağıt | Sağ tık → **Klasörü dağıt** | Basılı tut → menü | Menü tuşu |

- **Menü:** sunucuda "Yukarı taşı", "Aşağı taşı", "Klasöre ekle…", (klasördeyse) "Klasörden
  çıkar"; klasörde "Klasörü aç/daralt", "Klasörü adlandır…", "Yukarı taşı", "Aşağı taşı",
  "Klasörü dağıt". Taşınamayacak yöndeki seçenek sönük görünür.
- **Bırakma yeri:** öğenin üst dörtte biri "önüne", alt dörtte biri "arkasına", ortası "üstüne"
  (klasör yap ya da klasöre ekle) demektir. Önüne/arkasına bırakırken yeşil çizgi, üstüne
  bırakırken yeşil halka görünür. Klasör başka bir klasörün içine girmez; klasör sürüklerken
  yalnız çizgi çıkar. Sürükleme listenin üst ya da alt kenarında tutulursa liste kayar.
- **Açık klasör:** başında klasörün renginde klasör simgesi, sunucuları klasör renginde hafif
  bir zeminde ve solda renkli bir çizgiyle durur. Açık klasörün başına bırakılan sunucu
  klasörün ilk sırasına girer.
- **Kapalı klasör:** ilk dört sunucusunun küçük simgeleri renkli bir karede görünür; altında
  bütün sunucularının **toplam okunmamış sayısı**, içlerinden birinde senden bahsedildiyse
  kırmızı rozet. Seçili sunucu kapalı bir klasördeyse soldaki beyaz çubuk klasörün yanında
  durur.
- **Ad ve renk:** ad en çok 40 harf; boş bırakılırsa ipucunda ve menüde sunucuların adları
  görünür ("Ayna, Libera Chat ve 2 sunucu daha"). On renk (mavi, yeşil, sarı, turuncu,
  kırmızı, pembe, mor, turkuaz, gri, kahverengi) ya da tema rengi.
- **Yeni klasör** açık gelir. Tek sunuculu klasör kalabilir (Discord'daki gibi); son sunucusu
  çıkınca klasör kendiliğinden kalkar.
- Sunucu kartındaki sunucu seçme menüsü de aynı sırayı izler.

## Saklama

- Düzen **yalnız bu cihazda** saklanır (`ui_prefs.json` içinde `rail` alanı; webde tarayıcının
  yerel deposu). Sunucular birbirinden bağımsız olduğundan eşitleyecek bir merkez yok (karar
  0051); her cihazın kendi düzeni olur.
- Biçim: üst düzey öğelerin sırası; sunucu kimliği ya da
  `{"id": "folder:…", "name": "…", "color": 0xAARRGGBB, "collapsed": true, "servers": [...]}`.
- **Geçiş:** önceki sürümden gelen cihazda kayıt yoktur; liste eski sırayla (hesapların
  eklenme sırası) klasörsüz başlar.
- **Eklenen ve kaldırılan sunucular:** yeni sunucu listenin sonuna eklenir; kaldırılan
  sunucu bulunduğu klasörden de çıkar; boşalan klasör kalkar. Bozuk ya da yinelenen kayıtlar
  okunurken atlanır. "Her şeyi sil" düzeni de siler.

## Erişilebilirlik

- Her öğe klavyeyle odaklanır (odak halkası), Enter seçer/açar, Alt+↑/↓ taşır, menü tuşu ve
  Shift+F10 menüyü açar; menüden taşıyınca odak taşınan öğede kalır.
- Ekran okuyucu her öğeyi okur ("Ayna, IRC ağı, 3 okunmamış, Sohbet klasöründe"; "Klasör:
  Sohbet, 3 sunucu, açık") ve özel eylemler sunar: Yukarı taşı, Aşağı taşı, Klasöre ekle,
  Klasörden çıkar; klasörde Klasörü adlandır ve Klasörü dağıt.
- "Azaltılmış hareket" açıkken açılma, çizgi ve rozet geçişleri animasyonsuzdur.
- Bilgi yalnız renkle verilmez: klasörün simgesi ve sayılar var.
- Webde fare listenin üzerindeyken tarayıcının kendi sağ tık menüsü kapanır, uygulamanınki açılır.

## Teknik

- Model: `app/lib/core/server_layout.dart` (`ServerLayout`: `move`, `moveToEnd`, `combine`,
  `addToFolder`, `newFolder`, `removeFromFolder`, `dissolve`, `rename`, `setColor`,
  `setCollapsed`, `step`, `sync`, JSON). Arayüzden bağımsız, birim testli
  (`app/test/server_layout_test.dart`).
- `AppState.railLayout`, `AppState.orderedSessions`, `AppState.editRail(...)`: değişiklik
  olduysa kaydeder ve ekranı yeniler. Hesaplar her yüklendiğinde `sync` çalışır.
- Arayüz: `app/lib/ui/server_rail.dart` (sürükle-bırak, `RailItem`), `app/lib/ui/rail_folders.dart`
  (menüler, "Klasörü adlandır" penceresi, renkler). Fareyle sürükleme hemen, dokunmada uzun
  basmayla başlar (iki `Draggable` iç içe, her biri yalnız kendi aygıt türünü dinler).
- Widget testleri: `app/test/server_rail_test.dart` (fareyle klasör yapma/sıralama, bırakma
  çizgisi, kapalı klasörün toplam sayısı, sağ tık menüsü, dokunmada uzun basma menüsü,
  yeni klasör adı ve rengi, klavye, ekran okuyucu eylemleri).

## Sınırlar

- Cihazlar arası eşitleme yok (bilerek, karar 0051).
- Kapalı klasörün üzerinde beklemek klasörü açmaz; kapalı klasöre bırakılan sunucu sonuna girer.
- Sıralama değişince öğeler yerine kayarak değil, doğrudan geçer (klasör açılıp kapanırken
  animasyon var).
