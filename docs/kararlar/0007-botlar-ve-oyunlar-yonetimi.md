# 0007: Botlar ve oyunlar önce bizim yönetimimizde

**Durum:** Kabul edildi
**Tarih:** 2026-12-16

## Bağlam
Eggdrop kültürü ve kanal oyunları (OXO, trivia, kelime oyunu, çark oyunu vb.) projenin önemli bir parçası olacak. Proje sahibi bunların yönetiminin bizde olmasını, yaymanın sonraya kalmasını istedi.

## Karar
Üç aşamalı model:
1. **Önce:** Oyun çatısı ve ilk oyunlar sadece bizim sunucumuzda, yönetim tamamen bizde.
2. **Sonra (açık kaynak sunucuyla birlikte):** Barındırılan bot modeli. Bağımsız sunucular botları bizim sitemizden davet eder; botlar bizim altyapımızda çalışır. Ücretsiz temel katman + ücretli katman.
3. **En son:** Bot SDK'sı ve script sistemi açılır; isteyen kendi botunu yazıp kurar.

## Sonuçları
- Ödeme mobil uygulama içinden değil web sitesinden alınır (uygulama mağazası komisyonu ve kuralları).
- Protokolde "dış hesap yetkilendirme" akışı gerekir (OAuth benzeri, kapsamlı bot token'ı).
- Barındırılan bot sadece eklendiği kanalları okur; davet ekranında açıkça yazar.
- Televizyon programı adları (Çarkıfelek vb.) kullanılmaz; oyunlara kendi adlarımız verilir.
- Puanlar sanal kalır, parayla alınıp satılmaz; kumar simülasyonu oyunları varsayılan olarak yok.
