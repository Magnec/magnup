# 0060 — magnup.com'u tamamlama

Tarih: 2026-12-23 · Karar veren: proje sahibi ("hepsini yapalım ... eksiksiz bunların hepsini yap")

Site tam teşekküllü görünmüyordu. Eksikler incelendi ve hepsi bu turda yapılıyor.

## Yasal

- **Gizlilik ve KVKK** (`/privacy`, `/en/privacy`): metin ana sayfanın içinde, JavaScript ile
  açılan gizli bir bölümdü ve "taslak" yazıyordu. Ayrı, JavaScript'siz çalışan bir sayfa oldu.
  Koddan yeniden doğrulandı ve eksikleri eklendi:
  - Oturumların son kullanıldığı IP adresi.
  - Windows bildirimleri (Microsoft WNS) ve push.magnup.com ağ geçidi.
  - Sunucu dizinine ve topluluk kataloğuna gönderimlerde saklanan IP.
  - Yakındakiler sertifikası, passkey, e-posta gönderimi ve yeniden deneme.
  - Veri sorumlusu ve KVKK başvuru yolu.
- **Kullanım koşulları** (`/terms`): yalnız resmi sunucu (chat.magnup.com) ve magnup.com için.
  Başka sunucuların kuralları o sunucunun sahibine aittir.
- **Künye ve iletişim** (`/imprint`).
- Şirketin resmi bilgileri (unvan, adres, MERSİS, vergi dairesi, KEP, telefon) bende yok.
  Hepsi tek bir dosyada, `site/company.json` içinde tutulur. Boş kalan alanlar sayfada
  "[doldurulacak]" diye görünür ve `package-site.sh` uyarı verir. Metinler hukuki niteliktedir;
  yayından önce bir hukukçunun bakması önerilir.

## Ana sayfa

- **GitHub:** üst çubukta, geliştiriciler bölümünde ve altbilgide depoya bağlantı
  (https://github.com/Magnec/magnup).
- **Windows:** indirme bölümüne Microsoft Store kartı eklenir. Mağaza adresi
  `site/company.json` → `microsoft_store_url` alanından gelir. Boşken kartta "yakında" yazar
  ve tarayıcı uygulamasına yönlendirir.
- **Tanıtım:** gerçek ekran görüntülerinden yapılmış kısa bir video (yazısız, sessiz) ve büyütülebilen
  bir galeri.
- **Karşılaştırma:** Discord, Slack ve Matrix (Element) ile kısa ve dürüst bir tablo. Magnup'ın
  eksikleri de yazılır; örneğin sesli ve görüntülü görüşmeler uçtan uca şifreli değil.
  Kaynaklar Aralık 2026'da kontrol edildi.
- **Yol haritası güncellendi:** İngilizce arayüz "Bugün" bölümüne, Windows "Sırada" bölümüne
  taşındı; yeni diller "Planlanan" bölümüne eklendi.
- **SSS:** Windows ve macOS ile kaynak kodu soruları eklendi.
- **Haberdar ol:** e-posta bülteni yok. Bülten e-posta adresi toplamak demek; bu da KVKK
  açık rızası ve abonelikten çıkış altyapısı ister, ayrı bir karar konusudur. Yerine şunlar var:
  blog RSS akışı, GitHub'da sürümleri izleme ve uygulama.

## Yeni sayfalar

- **Yardım merkezi** (`/help`, `/en/help`): kullanıcılar için; hesap, sunucu ekleme, mesajlaşma,
  görüşmeler, bildirimler, şifreleme, hesap ve veriler, oyunlar, sorun giderme.
- **Sunucu rehberi** (`/self-hosting`, `/en/self-hosting`): kurulum, e-posta, yedek, güncelleme,
  güvenlik duvarı, sorun giderme.
- **Durum** (`/status`, `/en/status`): resmi sunucu, web uygulaması, sunucu dizini ve bildirim
  ağ geçidi canlı yoklanır (tarayıcıdan). Bildirim ağ geçidinin `/health` adresine CORS
  başlığı eklenir. Bilinen olaylar `site/status.json` dosyasına elle yazılır.
- **Basın ve marka** (`/brand`, `/en/brand`): logo dosyaları (SVG, PNG), renkler, yazı tipi,
  hazır tanıtım metinleri, marka kullanım kuralları (lisans belgesindeki kurallar), basın iletişimi.
- **Blog** (`/blog`, `/en/blog`, yazılar `/blog/<ad>`): yazılar `site/blog/*.tr.md` ve
  `*.en.md` dosyalarında. RSS akışları `/blog/feed.xml` ve `/en/blog/feed.xml`. İlk yazılar: açık
  kaynak, 4.0, 4.1, Windows.

## Uygulama

Site içeriği belgelerden ayrı, `site/content/` altında Markdown dosyaları olarak tutulur ve
`site/build_doc.py` tarafından aynı çerçeveyle sayfaya dönüştürülür. Yeni dosya adları
İngilizcedir (dosya adlarının İngilizceleştirilmesi ayrıca konuşulacak).
