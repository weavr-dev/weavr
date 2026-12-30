---
title: Sunucu ne görür
summary: Weavr nereye bağlanır, bilgisayarında ne kalır, Weavr'ın sunucusundan ne geçer, orada ne saklanır ve koruma nerede biter.
order: 24
group: Güvenlik ve yardım
---

# Sunucu ne görür

Hesapsızken terminallerinle arana giren bir sunucu yoktur: bilgisayarında çalışırlar, içlerinde yazanlar da orada kalır. Hesap varsa bilgisayarın, sen çıkış yapana kadar Weavr'ın sunucusuyla bir bağlantıyı açık tutar. Bu bağlantı insanlar arasındaki soruları, yanıtları ve mesajları taşır, tarayıcına bilgisayarını buldurur.

## Weavr nereye bağlanır

| Ne zaman | Nereye | Orada ne öğrenilir |
| --- | --- | --- |
| Günde bir kez, kendiliğinden | weavr.dev, en yeni sürüm için | Bir Weavr'ın sorduğu ve uygulamanın kurulu olup olmadığı. Yeni sürümü alırken hangi sistem için olduğu da |
| Yalnızca yeni bir sürüm varsa | GitHub, aynı dosyayı mı gösteriyor diye | Bir Weavr'ın bu sürüme geçmek üzere olduğu. Uygulamada hangi sistem için olduğu da |
| Uygulamada galeriyi açınca | Liste ve açtığın kaydın README'si için weavr.dev, kurduğun şey için GitHub | weavr.dev'de birinin galeriyi ve hangi kayıtları açtığı. GitHub'da ne kurduğun |
| Bir [ekip mesajında](team-messages.md) `#` yazınca | GitHub, bilgisayarındaki `gh` programı üzerinden | Çalışma alanlarının hangi depolara ait olduğu, en çok beşi, ve oradaki hesabın |
| Günde bir kez, yalnızca günlük sayıma evet dediysen | Weavr'ın sunucusu, app.weavr.dev; hesabın olmasa da | Hangi sürümün hangi sistem için sende olduğu; galeriden açık olan her mod, tek tek |
| Giriş yapmış olduğun sürece | Weavr'ın sunucusu, app.weavr.dev | Sonraki tabloda yazanlar |

Her bağlantıda olduğu gibi karşı taraf ağ adresini ve saati de görür. Yeni sürüm için yapılan iki bakış hesabın, bilgisayarının adı, terminallerin ya da projelerin hakkında hiçbir şey söylemez; hangi sürümün sende olduğunu da söylemez. Uygulamadaki **Ayarlar** → **Güncellemeler** → **Kendiliğinden güncelle** anahtarı ya da `weavr update --off` [ikisini de kapatır](update-and-uninstall.md).

**Günlük sayım.** Weavr bu bilgisayarı sayabilir mi diye bir kez sorar: uygulamada ya da terminal arayüzünde, önce hangisinde görürsen. Tek yanıt ikisi için de geçerlidir. Evet demeden hiçbir şey gönderilmez, bir daha da sormaz. Evet dersen sayım app.weavr.dev'e gider, çünkü weavr.dev yalnızca dosya sunar. İçinde ad ya da kimlik numarası, hesabın, terminallerin ya da projelerin hakkında bir şey yoktur. Hesabın varsa bilgisayarın aynı adrese zaten bağlıdır; ama sayım kendi bağlantısıyla gelir ve hesabınla bir araya getirilmez. Ağ adresin onunla birlikte yazılmaz. Yalnızca günlük toplamlar saklanır; onlar da kullanıcısı evet diyen bilgisayarları gösterir. Yanıtını ikisinden birinin ayarlarından (uygulamada **Güncellemeler** altında) ya da `weavr count --on` ve `weavr count --off` ile değiştir. Mesajların tam metnini ayarlardaki **Ne gönderilir** ve `weavr count` gösterir. `WEAVR_NO_COUNT` değeri `1` ise Weavr ne sorar ne sayar.

Weavr'ın içinde iki şey kendi bağlantısını kurar. Bir mod yalnızca [izin verdiğin](mods-and-themes.md) adreslere ulaşır. AI araçların da kendi sağlayıcılarına bağlanır.

## Kim neyi görür

| Ne | Nerede durur | Sunucu görür mü? |
| --- | --- | --- |
| Terminallerinde yazanlar, proje yolları, ortam değişkenleri, dosyalar | Yalnızca bilgisayarında | Hayır |
| Ekip arkadaşına soru ve yanıtı | İki bilgisayarda | Ondan geçerler ve orada saklanmazlar. Fazlası tablonun altında |
| Ekip mesajları | Yazanların ve okuyanların bilgisayarlarında | Ondan geçerler ve orada en çok üç gün bekleyebilirler. Fazlası tablonun altında |
| Bilgisayarınla kendi telefonun arasında giden ekip mesajları | Yalnızca iki uçta | Hayır, ikisinin arasında şifrelidir. Ekip arkadaşlarına giderken yukarıdaki gibi geçerler |
| Kendi tarayıcındaki terminallerin | Yalnızca iki uçta | Hayır, bilgisayarınla tarayıcın arasında şifrelidir |
| Bir ekip arkadaşının [canlı izlediği](sharing.md) terminal | Yalnızca iki uçta | Hayır, bilgisayarınla onun tarayıcısı arasında şifrelidir. Kimin hangi terminale bağlı olduğunu, ne zaman ve ne kadar veri geçtiğini görür |
| Paylaştığın terminallerin adı, açıklaması ve durumu; gösterdiğin ekip komutlarının adları | Bilgisayarında | Bağlıyken evet |
| Bilgisayarında uzaktan erişimin açık olup olmadığı | Bilgisayarında | Bağlıyken evet. Orada saklanmaz |
| Bir bilgisayardaki bir ajanın bittiği ya da seni beklediği; yalnızca bir telefonda bildirimleri açtıysan | Telefona geçer | Evet: hangi bilgisayar ve ne zaman; hangi ajan ya da terminal olduğunu görmez. Orada saklanmaz |
| Hesap, bilgisayarlarının ve ekiplerinin adları, üyeler ve kiminle ne paylaşıldığı | Sunucuda | Evet. Bilgisayarlarının adlarını ekip arkadaşlarının bilgisayarlarına söyler |
| Her bilgisayarının açık anahtarı; başkaları onun için [mesaj şifreler](team-messages.md) | Sunucuda | Evet. Ekip arkadaşlarının bilgisayarları onu oradan alır |
| Kimin kime, hangi terminal için, ne zaman sorduğu ve ulaşıp ulaşmadığı | Sunucuda ve bilgisayarında | Evet, içeriği olmadan |
| Bu bilgisayarın anahtarları ve girişi | Sisteminin güvenli deposunda | Yalnızca kendisinin verdiklerini |

**Sorular, yanıtlar ve mesajlar.** Yolda hepsi, tarayıcıdaki kilitli bir sayfa gibi korunur. Mesajlar ayrıca yazanın bilgisayarında, okuyacak olanların bilgisayarları için şifrelenir. Bu başladıktan sonraki ilk iki hafta boyunca, Weavr'ı daha eski olan ya da anahtar saklayamayan birine giden mesaj yine bu şifreleme olmadan gider; bunu nasıl göreceğin [ekip mesajları](team-messages.md) sayfasında. Bu şifrelemeyi proje dışından kimse incelemedi. Bu yüzden sunucunun bunların hepsini geçerken okuyabileceğini varsay: **bir soruya, yanıta ya da mesaja parola ve anahtar yazma.** Sunucu ayrıca kimin kime, ne zaman, hangi bilgisayardan yazdığını bilir ve bir mesajın aşağı yukarı ne kadar uzun olduğunu görür.

Soruları ve yanıtları saklamaz. Kapalı bir bilgisayara giden şifreli bir mesaj orada en çok üç gün bekleyebilir. Sunucu o zamana kadar mesajı kimin ne zaman yazdığını, hangi kişilere ve bilgisayarlara gittiğini, hangi ekipte yazıldığını da tutar ve bunları okuyabilir. Bilgisayar mesajı alınca ya da üç gün dolunca hepsini siler.

**Telefonundaki bildirimler.** Telefondaki Weavr uygulamasında açana kadar kapalıdırlar. Ondan önce bilgisayarın böyle bir şey göndermez. Açınca bilgisayarın sunucuya ajanlarından birinin bittiğini ya da beklediğini söyler; ajanın, terminalin ya da çalışma alanının adı ve hiçbir metin gitmez. Sunucu bilgisayarın adını ve tek bir cümleyi Google'ın bildirim servisiyle, iPhone'da Apple'ınkiyle de iletir; bu şirketler bunu görebilir. Bunun için sunucu telefonunun bir adresini ve dilini tutar: orada bildirimleri kapatana, telefonu kaldırana ya da telefonda çıkış yapana kadar. Bir telefon istese de tek bir bilgisayar için bitirmek istersen orada uygulamadaki **Ayarlar** → **Uzaktan erişim** altından kapat ya da `weavr remote notices off` çalıştır.

Weavr, AI araçlarının anahtarlarını asla sormaz ve toplamaz. Ajanının kendi sağlayıcısına gönderdiği, seninle o sağlayıcı arasındadır.

## Seni ne korur

- **Başta kapalı.** Paylaşmadığın terminale kimse ulaşamaz. Ekipte olmak bunu değiştirmez.
- **Dar.** Görmek sormak değildir, sormak izlemek değildir, izlemek yazmak değildir.
- **İki kez denetlenir.** İzni önce sunucu, sonra bir şey yapmadan önce bilgisayarın denetler.
- **Geri almak hemen geçerlidir.** Ama birine ulaşmış olan geri alınamaz.
- **Rol erişim vermez.** Ekibin sahibi terminallerini yalnızca sen paylaşırsan görür.
- **Yalnızca senin kullanıcın.** Yerel servis bağlantıyı yalnızca bu bilgisayardaki kendi kullanıcı hesabının programlarından kabul eder. Ağı dinlemez.

## Nerede biter

Güvenlik üzerine bir sayfa bunu da söylemelidir.

**Biri Weavr'ın sunucusunu ele geçirirse.** Neyi yapabilir, neyi yapamaz:

- Terminallerinde yazanları sunucudaki verilerden okuyamaz, çünkü orada yoktur.
- Uzaktan erişim kapalıysa hiçbir tarayıcın terminallerine ulaşmaz; sen açana kadar da kapalıdır. Bir ekip arkadaşının tarayıcısı yalnızca canlı paylaştığın o tek terminale, paylaştığın sürece ulaşır.
- Terminallerini tarayıcıda kullanıyorsan: o sayfa aynı sunucudan gelir. Ele geçirilmiş bir sunucu değiştirilmiş bir sayfa gönderebilir. Böyle bir sayfa, eşleştirdiğin bir tarayıcıda açıkken ekranı okuyabilir ve senin adına yazabilir. Şifreleme buna karşı korumaz. Bu yüzden gerekmediğinde uzaktan erişimi kapat.
- Bir ekip arkadaşın bir terminalini canlı izliyorsa: o sayfa da aynı sunucudan gelir. Değiştirilmiş bir sayfa, arkadaşının gördüğünü saldırgana gösterebilir; bu, paylaşıldığı sürece o tek terminaldir. Şifreleme buna karşı korumaz; onu proje dışından kimse de henüz incelemedi. Bu riski izleme için göze alıyoruz, çünkü bu yolla kimse yazamaz: bilgisayarın reddeder. Bu yüzden yalnızca görülmesinde sakınca olmayanı canlı paylaş, işin bitince de bitir.
- Soruları, yanıtları ve mesajları geçerken okuyabileceğini varsay.
- Mesajları tutabilir ya da uydurma birini ekibinin üyesi gibi gösterebilir. Oda o zaman ekipte yeni biri olduğunu söyler.
- Yanlış anahtar söyleyebilir; böylece sana bir ekip arkadaşının adıyla yazabilir ya da birbirinize yazdıklarınızı değiştirebilir. Bunu, bilgisayarın o kişiyi ilk kez duymadan önce yaptıysa ancak [kodla karşılaştırınca](team-messages.md) fark edersin.
- Sen izin vermişsin ya da bir ekip arkadaşın soru sormuş gibi gösterebilir, çünkü bunlar sunucu üzerinden gelir. Bilgisayarının bunu kendi başına nasıl denetleyeceği hâlâ açık bir sorudur; [güvenlik belgesi](https://github.com/weavr-dev/weavr/blob/main/docs/kb/60-security.md) de bunu söyler.

**Biri GitHub hesabını ya da girişini ele geçirirse.** Bununla terminallerine ulaşamaz: onun için bir tarayıcının, bilgisayarında gösterilen kodla eşleşmesi gerekir. Terminalini canlı paylaştığın ekip arkadaşının girişi için de böyledir: senden kodu almadan hiçbir şey açmaz. Ama ekiplerinde senin adına davranabilir. Tanımadığın bilgisayarları `weavr devices remove` ile çıkar.

**Biri eşleştirdiğin bir tarayıcıyı eline geçirirse** ve orada giriş hâlâ açıksa, bilgisayarında senin yapabildiğini yapabilir. Onu kaldır: bkz. [terminallerin tarayıcıda](browser.md).

**Bilgisayarında, senin kullanıcınla çalışan zararlı bir yazılım varsa** Weavr seni ondan koruyamaz. Paylaşan, onaylayan ya da giriş yapan komutlar Weavr'ın kendi terminallerinde reddedilir; böylece bir ajan senin adına izin vermez. Bu bir kapıdır, aşılmaz bir sınır değildir.

**Biri weavr.dev'in ya da GitHub'ın sunduğunu değiştirirse.** Güncelleme ikisinde de aynı dosyayı ister; bu yüzden biri tek başına sana bu yolla başka bir program getiremez. Bunun sınırları vardır:

- İlk kurulum ve elle kurulum yalnızca weavr.dev ile karşılaştırır. Daha fazlasını nasıl denetleyeceğini [indirdiğin dosya gerçekten bizden mi?](install.md) bölümü söyler.
- Biri GitHub'da bizim adımıza yayımlayabiliyorsa işe yaramaz.
- weavr.dev'i ele geçiren biri yeni sürümleri tutabilir, sana da kimse söylemez.

**Bir ekip arkadaşın ajanına sorunca** ajan, o terminaldeki izinleriyle çalışır. Bunun ne demek olduğunu [paylaşım](sharing.md) sayfası anlatır.

## Bir sorun bildir

Bir güvenlik açığı bulursan herkese açık bir issue'ya yazma. [GitHub'daki özel bildirimi](https://github.com/weavr-dev/weavr/security) kullan.

Kuralların tamamı ve düşünülen tehditler [güvenlik belgesindedir](https://github.com/weavr-dev/weavr/blob/main/docs/kb/60-security.md).

## Sırada

- [Weavr'ın tuttuğu dosyalar](files.md)
- [Paylaşım](sharing.md)
