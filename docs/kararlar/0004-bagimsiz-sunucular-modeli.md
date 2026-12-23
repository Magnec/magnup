# 0004: Bağımsız sunucular modeli, federasyon sonraya

**Durum:** Kabul edildi
**Tarih:** 2026-12-15

## Bağlam
"Merkeziyetsiz" hedefi iki şekilde anlaşılabilir: sunucuların birbirine bağlandığı federasyon (Matrix gibi) veya herkesin kendi bağımsız sunucusunu kurduğu dağıtık model (IRC ağları, TeamSpeak gibi).

## Karar
Proje sahibinin tarifi: Önce kendi sunucumuzda kendi protokolümüzle başlanır, sonra sunucu açık kaynak yapılır; isteyen kendi sunucusunu kurar ve bizim masaüstü/mobil istemcilerimizi kullanır.

- Sunucular birbirinden bağımsızdır, aralarında senkronizasyon yoktur.
- İstemci aynı anda birden fazla sunucuya bağlanabilir (Thunderbird'ün çoklu e-posta hesabı modeli).
- İstemci klasik IRC sunucularına da bağlanabilir.

## Sonuçları
- A sunucusundaki biri B sunucusundaki birine doğrudan DM atamaz (kullanıcı iki sunucuya da bağlanabilir).
- Federasyon ileride eklenebilsin diye kimlik baştan `kullanici@sunucu` biçiminde tutulur.
