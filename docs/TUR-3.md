# Tur 3 (0.5.0): Görünüm, temalar ve ilk kurulum

İlgili kararlar: [0026](kararlar/0026-tema-sistemi-ve-klasik-gorunum.md), [0027](kararlar/0027-onboarding-ve-profil.md)

## Kapsam (proje sahibinin seçtikleri)
1. Hazır temalar ve tema seçimi
2. Tema yapımı (kolay ve gelişmiş mod, canlı önizleme)
3. Tema paylaşımı (kod, sohbette tema kartı)
4. Klasik (mIRC tarzı) görünüm
5. Yazı boyutu
6. İlk kurulum ekranları (onboarding)
7. Profil sayfası ve yerel avatar

## Sonraki tura (0.6.0) kalanlar
Ctrl+K hızlı geçiş, kanal sessize alma ve rahatsız etme modu, kaydedilen/sabitlenen mesajlar, taslaklar, `**kalın**` / `` `kod` `` biçimlendirme, GIF, anket.

## Sunucu işine ertelenenler
[SUNUCUYA-ERTELENENLER.md](SUNUCUYA-ERTELENENLER.md)

## İlerleme (0.5.0)

| # | Özellik | Durum | Not |
|---|---|---|---|
| 1 | Hazır temalar | ✅ | Gece, Gündüz, Gece Yarısı, Messenger, Orman, Gün Batımı, Klasik. Ayarlar → Görünüm, onboarding veya `/tema <ad>` |
| 2 | Tema yapımı | ✅ | Kolay (zemin + ana renk) ve Gelişmiş (17 renk tek tek, renk seçici + onaltılık kod). Canlı önizleme; "Vazgeç" eski temaya döner. Hazır temanın "kopyasını düzenle" de var |
| 3 | Tema paylaşımı | ✅ | Paylaş penceresi: kopyala ya da açık pencereye gönder. Sohbette kod içeren mesaj tema kartı olur (Dene / Kaydet ve uygula). "Kod ile içe aktar" |
| 4 | Klasik görünüm | ✅ | `[12:34] <@nick> mesaj`, `***` olay satırları, önekli sade kullanıcı listesi, görüntülü oda kartı gizli. `/tema klasik` beyaz Klasik temayla birlikte açar, `/tema modern` geri döner. İsteğe bağlı sabit genişlikli yazı |
| 5 | Yazı boyutu | ✅ | %85 – %130 |
| 6 | Onboarding | ✅ | 6 adım; eski sürümden gelenlere otomatik açılmaz; Ayarlar'dan tekrar açılır |
| 7 | Profil ve avatar | ✅ | Ayarlar → Profil. Avatar ortadan kırpılıp 256 px PNG olarak saklanır; kendi adınızın olduğu her yerde görünür (sadece sizde) |

### Teknik
- Renkler artık `Palette` nesnesinden geliyor; sabit yazılmış renkler temaya bağlandı. Tema değişince bütün ağaç yeniden çiziliyor, açık pencereler ve yazılan metin korunuyor.
- Açık temalarda kullanıcı adları koyu tonlardan, koyu temalarda açık tonlardan seçiliyor; avatar harfi arka plana göre siyah/beyaz.
- Yeni paket: `file_selector` (avatar seçimi için dosya penceresi).
- Demo sunucudaki Pixel botu artık bir tema kodu da paylaşıyor.

### Doğrulama
- `flutter analyze` temiz; `cargo test` geçiyor.
- Ekran görüntüleriyle denendi: onboarding'in tüm adımları (avatar dosya penceresinden seçildi), Gündüz ve Klasik temalar, klasik görünüm, Görünüm sayfası, tema editörü (kolay mod, canlı önizleme), paylaş ve içe aktar pencereleri, sohbette tema kartı.

## 0.5.1: Logo ve yeni üst çubuk
- Proje sahibinin logoları uygulandı: [karar 0028](kararlar/0028-marka-logo.md).
- Üst çubuk verilen görsele göre yenilendi: sağda "ne dinliyorum" kutusu (duraklat/oynat düğmesi, hareketli ekolayzır, şarkı adı), zil, mesajlar, ayraç, avatar + ad + ok. Durum (çevrimiçi/uzakta) avatarın üzerindeki noktada ve ipucunda.
- Duraklat/oynat düğmesi çalan uygulamayı MPRIS üzerinden gerçekten kontrol ediyor; duraklatılmış şarkı da gösteriliyor (çubuklar durur ve gri olur). Şarkı adına tıklayınca açık pencerede paylaşılır.
- Doğrulama: sahte bir MPRIS oynatıcıyla (test betiği) çubukların hareketi, duraklat komutunun oynatıcıya ulaşması ve açık temadaki logo ekran görüntüleriyle denendi.

## Düzeltme: "No Overlay widget found"
- Belirti: Terminalde `No Overlay widget found` hatası. Bildirim baloncuğundaki "Kapat" düğmesinin üzerine gelince ipucu (tooltip) gösterilmek isteniyor ama baloncuk katmanı Navigator'ın dışında olduğu için ipucunun çizileceği bir Overlay bulunamıyordu.
- Çözüm: Baloncuk ve animasyon katmanı kendi Overlay'ini alan bir sarmalayıcıya (`_RootOverlay`, `main.dart`) konuldu.
- Diğer satırlar hata değil: `Using the Impeller rendering backend` (çizim motoru bilgisi), `Unable to load from the cursor theme` (sistemin imleç temasında bir imleç eksik, GTK bilgi notu), `media_kit_libs_linux registered` (video kütüphanesi yüklendi).
