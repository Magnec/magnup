# 0056 — Tam güvenlik taraması (Cloudflare security-audit)

Tarih: 2026-12-23 · Karar veren: proje sahibi

- Proje, https://github.com/cloudflare/security-audit-skill ile **tam tarama** (unit review +
  ikinci kontrol + aracın önerdiği bütün ek geçişler) ile taranır; bulunan sorunlar ayrı bir
  turda testleriyle düzeltilir.
- Bağımlılık kontrolü için herkese açık kütüphane adları ve sürümleri OSV'ye ve paket kayıtlarına
  gönderilebilir.
- Önce tehdit modeli: `THREAT-MODEL.md` (geliştirici taslağı). Proje sahibi onayladı: öncelikler
  W1–W8 (yetki yükseltme ve giriş atlatma, özel veri sızıntısı, sunucuya sızma, uygulamaya
  saldırı); hizmet dışı bırakma yalnız üye ya da giriş yapmamış biri yapabiliyorsa hata sayılır;
  makinenin root yöneticisi tam güvenilir.

## Sonuç (2026-12-23)

Tarama tamamlandı (69 birim, ikinci kontrol, birimler arası 1. ve 2. tur, bağımlılık kontrolü,
yaşam döngüsü, uç noktalar, bağımlılık ayrıştırıcıları, geçmiş, varyant araması, zincir adımı).
159 bulgu: kritik 0, yüksek 9, orta 55, düşük 95; 4 "ilkel" zayıflık; sahiplere 29 soru; 14 bulgu
ikinci kontrolde çürütüldü. Ayrıntılı rapor depoda değil (düzeltilmeden yayımlanmasın diye);
düzeltmeler bitince özeti `docs/GUVENLIK.md`'ye yazılır.

## Düzeltmeler (2026-12-23)

Beş grup (şifreleme, kimlik ve oturum, yetki ve panel, uygulama, kaynaklar ve ses) paralel
düzeltti, birleştirildi. Bulguların neredeyse hepsi düzeltildi; her düzeltmenin bir testi var.
Açık kalanlar:
- 2FA'yı açarken ve şifreleme anahtarını değiştirirken parola istenmesi: eski uygulamaları
  bozacağı için 4.1 uygulaması parolayı gönderir, sunucu 4.2'den itibaren şart koşar (öneri).
- Bir sunucunun başka sunucu adına telefonu çaldırabilmesi: push ağ geçidinin arama mesajına
  doğrulanmış bir alan eklemesi gerekiyor (sonraki tur).
- Kısmi: TURN kimlik bilgileri yasaktan sonra 12 saate kadar geçerli (kişi başı tavan var); eski
  avatar dosyaları silinmiyor; IRC resimleri yaşla silinmiyor; TCP bağlantıları hâlâ bağlantı
  başına iş parçacığı kullanıyor (adres başı tavan ve süre sınırı eklendi).
Testler: Rust (sunucu 109, ses 18, birim 163) ve Flutter 226 test geçti; clippy ve çeviri denetimi temiz.
