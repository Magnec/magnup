# Tur 7b — 0.9.1 düzeltme sürümü

**Durum:** Tamamlandı (0.9.1)
**Tarih:** 18.12.2026

0.9.0 kurulduktan sonra gelen iki geri bildirimin karşılığı.

## 1. Ekran paylaşınca uygulama çöküyordu

**Belirti:** Ubuntu'da ekran paylaş düğmesine basınca uygulama "Parçalama arızası (çekirdek döküldü)" ile kapanıyordu. gdb geri izi WebRTC kütüphanesinde `RTCDesktopMediaListImpl` içinde SIGSEGV gösterdi.

**Neden:** Ubuntu'nun varsayılan masaüstü Wayland. WebRTC kütüphanesi Wayland'de yalnızca masaüstünün kendi paylaşım hizmetiyle (xdg-desktop-portal + PipeWire) ekran yakalayabiliyor, ama bunu yalnızca "ekran" türü için açıyor. Biz ekranlarla birlikte pencere listesi de istiyorduk; pencere yakalayıcı boş geliyor ve kütüphane onu kullanmaya çalışınca çöküyordu.

**Düzeltme (`app/lib/core/voice.dart`, `app/lib/ui/voice_ui.dart`):**
- Uygulama Wayland oturumunda olduğunu anlıyor (`XDG_SESSION_TYPE=wayland` ve `WAYLAND_DISPLAY`).
- Wayland'de pencere listesi hiç istenmiyor; kendi seçicimiz atlanıyor, paylaşılacak ekranı veya pencereyi masaüstünün kendi penceresi soruyor.
- X11 oturumunda eski davranış sürüyor (küçük resimli ekran ve pencere seçici).
- Paylaşım hizmeti yoksa uygulama çökmüyor, açıklayıcı bir mesaj gösteriyor.

**Sınama:** X11'de paylaşım denendi. Wayland ortam değişkenleriyle (Xvfb altında) paylaşım düğmesine basıldı; uygulama ayakta kaldı, pencere listesi istenmedi. Gerçek Wayland + portal penceresi bu ortamda denenemedi; proje sahibinin masaüstünde denenecek.

## 2. Magnup sunucularında IRC rolleri

Karar: [0038](kararlar/0038-magnup-rolleri.md).

**Sunucu (`magnupd`):**
- Sunucu rolleri: Sahip, Yönetici, Moderatör (yeni), Üye. Panelden verilir.
- Kanal rolü tek: Kanal yöneticisi. Kanalı açan kişi kanalın yöneticisi olur.
- Veritabanı v5: eski founder/sop/aop/op → kanal yöneticisi, voice → üye.
- Yeni ayar: "Kimler kanal ve sesli oda açabilir?" (herkes / moderatör ve üstü), panelde Ayarlar sayfasında.

**Uygulama (yalnızca Magnup sunucularında; IRC ağları eskisi gibi):**
- Üye listesi: önce çevrimiçiler rollere göre (Sahip, Yönetici, Moderatör, Kanal yöneticisi, Çevrimiçi), en altta Çevrimdışı.
- Kişi menüsü: Profil, Mesaj gönder, Sesli/Görüntülü ara; yetkin varsa Kanal yöneticisi yap/al, Sustur (10 dk – 1 hafta), Kanaldan çıkar, Kanaldan yasakla. Yalnızca senden daha az yetkili kişilerde görünür.
- Profil kartı (whois yerine): ad, durum, sunucu rolü, hakkında, ortak kanallar, mesaj ve arama düğmeleri.
- Kanal ayarları: Genel (konu), Yöneticiler (sunucu ekibi ve kanal yöneticileri), Yasaklılar (yasak kaldırma). IRC kipleri, ChanServ erişim listeleri ve "Kanal bilgisi (kurucu)" Magnup'ta yok.
- Başlık menüsünde "Ban listesi" yerine "Yasaklılar", "Profil (whois)" yerine "Profil".
- `/op`, `/hop` gibi komutlar Magnup'ta kanal yöneticisi yapar, `/deop` vb. geri alır.

**Sınama:** magnupd testleri (rol testi yeniden yazıldı), sahneleme sunucusunda sahip ve kanal yöneticisi olarak ekran görüntüleriyle menüler, profil ve kanal ayarları.

## Dosyalar
- Yeni: `app/lib/ui/magnup_people.dart`, `docs/kararlar/0038-magnup-rolleri.md`.
- Değişen: `magnup_ops.dart`, `models.dart`, `member_list.dart`, `member_menu.dart`, `whois_dialog.dart`, `channel_settings_dialog.dart`, `chat_view.dart`, `theme.dart`, `widgets.dart`, `messages.dart`; sunucuda `api.rs`, `db.rs`, `admin.rs`, `settings.rs`, `panel.html`, `magnup-proto`; `protokol/PROTOCOL.md`.
