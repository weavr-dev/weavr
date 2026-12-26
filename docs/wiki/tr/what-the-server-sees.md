---
title: Sunucu ne görür
summary: Bilgisayarında ne kalır, Weavr'ın sunucusundan ne geçer, orada ne saklanır ve koruma nerede biter.
order: 24
group: Güvenlik ve yardım
---

# Sunucu ne görür

Hesapsız Weavr ağa iki şey için çıkar: günde bir kez weavr.dev adresinde yeni sürüm arar, bunu [kapatabilirsin](update-and-uninstall.md); galeriyi açtığında da listeyi weavr.dev adresinden, kurduğunu GitHub'dan alır. Geri kalan her şey bilgisayarında olur. Bu sayfanın kısası: [Weavr ne gönderir, ne zaman](https://weavr.dev/kurulum.html#sends).

Hesap varsa bilgisayarın Weavr'ın sunucusuyla bir bağlantıyı açık tutar. Bu bağlantı insanlar arasındaki soruları, yanıtları ve mesajları taşır, tarayıcına bilgisayarını buldurur.

## Kim neyi görür

| Ne | Nerede durur | Sunucu görür mü? |
| --- | --- | --- |
| Terminallerinde yazanlar, proje yolları, ortam değişkenleri, dosyalar | Yalnızca bilgisayarında | Hayır |
| Ekip arkadaşına soru ve yanıtı | İki bilgisayarda | Geçerken evet. Orada saklanmaz |
| Ekip mesajları | Yazanların ve okuyanların bilgisayarlarında | Geçerken evet. Orada saklanmaz |
| Kendi tarayıcındaki terminallerin | Yalnızca iki uçta | Hayır, bilgisayarınla tarayıcın arasında şifrelidir |
| Paylaştığın terminallerin adı, açıklaması ve durumu; gösterdiğin ekip komutlarının adları | Bilgisayarında | Bağlıyken evet |
| Hesap, bilgisayarlarının ve ekiplerinin adları, üyeler ve kiminle ne paylaşıldığı | Sunucuda | Evet |
| Kimin kime, hangi terminal için, ne zaman sorduğu ve ulaşıp ulaşmadığı | Sunucuda ve bilgisayarında | Evet, içeriği olmadan |
| Bu bilgisayarın anahtarları ve girişi | Sisteminin güvenli deposunda | Yalnızca kendisinin verdiklerini |

Yoldaki her şey şifrelidir. Sorularda, yanıtlarda ve mesajlarda bu şifrelemenin bir ucu sunucudur; bu yüzden onları iletirken okuyabilir. **Bir soruya, yanıta ya da mesaja parola ve anahtar yazma.**

Weavr, AI araçlarının anahtarlarını asla sormaz ve toplamaz. Ajanının kendi sağlayıcısına gönderdiği, seninle o sağlayıcı arasındadır.

## Seni ne korur

- **Başta kapalı.** Paylaşmadığın terminale kimse ulaşamaz. Ekipte olmak bunu değiştirmez.
- **Dar.** Görmek sormak değildir, sormak yazmak değildir.
- **İki kez denetlenir.** İzni önce sunucu, sonra bir şey yapmadan önce bilgisayarın denetler.
- **Geri almak hemen geçerlidir.** Ama birine ulaşmış olan geri alınamaz.
- **Rol erişim vermez.** Ekibin sahibi terminallerini yalnızca sen paylaşırsan görür.
- **Yalnızca senin kullanıcın.** Yerel servis bağlantıyı yalnızca bu bilgisayardaki kendi kullanıcı hesabının programlarından kabul eder. Ağı dinlemez.

## Nerede biter

Güvenlik üzerine bir sayfa bunu da söylemelidir.

**Biri Weavr'ın sunucusunu ele geçirirse.** Neyi yapabilir, neyi yapamaz:

- Terminallerinde yazanları sunucudaki verilerden okuyamaz, çünkü orada yoktur.
- Uzaktan erişim kapalıysa hiçbir tarayıcı terminallerine ulaşmaz; sen açana kadar da kapalıdır.
- Terminallerini tarayıcıda kullanıyorsan: o sayfa aynı sunucudan gelir. Ele geçirilmiş bir sunucu değiştirilmiş bir sayfa gönderebilir. Böyle bir sayfa, eşleştirdiğin bir tarayıcıda açıkken ekranı okuyabilir ve senin adına yazabilir. Şifreleme buna karşı korumaz. Bu yüzden gerekmediğinde uzaktan erişimi kapat.
- Soruları, yanıtları ve mesajları geçerken okuyabilir.
- Sen izin vermişsin ya da bir ekip arkadaşın soru sormuş gibi gösterebilir, çünkü bunlar sunucu üzerinden gelir. Bilgisayarının bunu kendi başına nasıl denetleyeceği hâlâ açık bir sorudur; [güvenlik belgesi](https://github.com/weavr-dev/weavr/blob/main/docs/kb/60-security.md) de bunu söyler.

**Biri GitHub hesabını ya da girişini ele geçirirse.** Bununla terminallerine ulaşamaz: onun için bir tarayıcının, bilgisayarında gösterilen kodla eşleşmesi gerekir. Ama ekiplerinde senin adına davranabilir. Tanımadığın bilgisayarları `weavr devices remove` ile çıkar.

**Biri eşleştirdiğin bir tarayıcıyı eline geçirirse** ve orada giriş hâlâ açıksa, bilgisayarında senin yapabildiğini yapabilir. Onu kaldır: bkz. [terminallerin tarayıcıda](browser.md).

**Bilgisayarında, senin kullanıcınla çalışan zararlı bir yazılım varsa** Weavr seni ondan koruyamaz. Paylaşan, onaylayan ya da giriş yapan komutlar Weavr'ın kendi terminallerinde reddedilir; böylece bir ajan senin adına izin vermez. Bu bir kapıdır, aşılmaz bir sınır değildir.

**Bir ekip arkadaşın ajanına sorunca** ajan, o terminaldeki izinleriyle çalışır. Bunun ne demek olduğunu [paylaşım](sharing.md) sayfası anlatır.

## Bir sorun bildir

Bir güvenlik açığı bulursan herkese açık bir issue'ya yazma. [GitHub'daki özel bildirimi](https://github.com/weavr-dev/weavr/security) kullan.

Kuralların tamamı ve düşünülen tehditler [güvenlik belgesindedir](https://github.com/weavr-dev/weavr/blob/main/docs/kb/60-security.md).

## Sırada

- [Weavr'ın tuttuğu dosyalar](files.md)
- [Paylaşım](sharing.md)
