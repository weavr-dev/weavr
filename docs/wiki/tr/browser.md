---
title: Terminallerin tarayıcıda
summary: Kendi bilgisayarına kendi tarayıcından ya da telefonundan ulaş. Nasıl açılır, eşleştirilir, kullanılır ve kapatılır.
order: 10
group: Başka yerden
---

# Terminallerin tarayıcıda

Bilgisayarının terminallerini kendi tarayıcında, örneğin telefonunda açabilirsin. Bu, **sen açana kadar kapalıdır**. Yalnızca senin içindir: ekip arkadaşların kullanamaz. Bir arkadaşın tek bir terminali izlesin istiyorsan onu [paylaş](sharing.md).

> **Ne olduğunu bil.** Eşleşmiş ve giriş yapılmış bir tarayıcıyı kullanan kişi, bu bilgisayarda senin yapabildiğini yapabilir: her terminali görür, yazar, istediği programı başlatır. Yalnızca kendi tarayıcılarını eşleştir.

Gerekenler:

- bu bilgisayarda bir [hesap](account.md)
- açık ve bağlı bir bilgisayar
- güncel bir tarayıcı: Chrome ya da Edge 133, Firefox 130, Safari 17 ya da daha yenisi

## Aç ve bir tarayıcı eşleştir

1. Bilgisayarında **Ayarlar** → **Uzaktan erişim** sayfasını aç ve uzaktan erişimi aç. Terminal arayüzünde: `Ctrl+B`, `s`, **Uzaktan erişim…**.
2. **Tarayıcı için yeni kod** seçeneğine bas. Bir kod görürsün.
3. Öteki cihazda **app.weavr.dev** adresini aç ve **aynı hesapla** giriş yap.
4. Bilgisayarını seç ve kodu yaz.

Kod bir kez ve beş dakika çalışır. Onu yalnızca kendi tarayıcına yaz, kimseye verme.

Weavr koddan önce, eşleşmiş bir tarayıcının neler yapabildiğini ve sayfasının Weavr'ın sunucusundan geldiğini söyler. Bundan ne çıktığı [sunucu ne görür](what-the-server-sees.md) sayfasındadır. Kısacası: ihtiyacın olmadığında uzaktan erişimi kapat.

![Uzaktan erişim sayfasında tarayıcı için kod](../pictures/browser-code-tr.png)

Komutla, Weavr dışındaki bir terminalde:

```sh
weavr remote on
weavr remote pair
```

### Telefonla

Uygulama, komut ve terminal arayüzü kodu bir resim (QR kod) olarak da gösterir.

1. Telefonunun kamerasını resme tut ve bulduğu adresi aç.
2. İstenirse **aynı hesapla** giriş yap. Kod seni bekler, ama beş dakikası işlemeye devam eder.
3. Kod dolu gelir. Tarayıcının neler yapabileceğini oku, sonra **Eşleştir**'e bas.

Adresi açmak tek başına hiçbir şeyi eşleştirmez. Resmi görmüyorsan pencereyi ya da terminali büyüt: terminal arayüzü en az 90 sütun ve 28 satır ister. Kodu elle de yazabilirsin.

Bilgisayarın yeniden başladıktan sonra, sen orada Weavr'ı açmadan da ulaşılabilir olsun mu? Uygulamanın [ayarlarında](settings.md) **Oturum açınca Weavr'ın servisi başlasın** anahtarını aç.

Bir tarayıcıyı bir kez eşleştirirsin. Sonrasında app.weavr.dev adresinde giriş yapmak yeter. 90 gün kullanmadığın tarayıcı unutulur.

## Orada ne yapabilirsin

| Yapabilirsin | Yapamazsın |
| --- | --- |
| Bütün çalışma alanlarını ve terminallerini, ajanlarının arka planda yaptıklarını görmek | Terminal paylaşmak |
| Terminallere yazmak ve kendi ajanlarını yanıtlamak | Ekip arkadaşlarının sorularını yanıtlamak |
| Bir çalışma alanında yeni kabuk açmak | Ayarları ya da hesabı değiştirmek |
| Terminalleri yeniden adlandırmak ve bitirmek | |
| Telefondaki uygulamada [ekip mesajlarını](team-messages.md) okumak ve yazmak; yalnızca o telefon için açtıysan | |

Ekranda görünen, bilgisayarınla tarayıcın arasında şifreli gider; aradan geçiren sunucu onu okuyamaz. Bunun bir sınırı var, çünkü sayfanın kendisi o sunucudan gelir: bkz. [sunucu ne görür](what-the-server-sees.md).

**En yeni satıra dön:** yukarıda bir yeri okurken terminalin altındaki bir düğme ne kadar yukarıda olduğunu söyler, örneğin "99 satır yukarıda". Ona basınca yeniden sondasın. Telefonda klavye nasılsa öyle kalır, açık ya da kapalı.

**Bir satırı yeniden bul:** ona sağ tıkla ya da parmağını üzerinde basılı tut ve **Bu satırı sabitle**'yi seç. Terminalin menüsündeki **Sabitlenen satırlar ve istekler…** seni sabitlediklerine ve ajana son yazdıklarına götürür. Sayfayı kapatınca sabitlediklerin gider.

### Telefonda

Ekranı tek bir terminal, sığan bir boyutta doldurur. Üstteki düğme listeyi açar. Klavyenin üstünde `Esc`, `Ctrl`, **Kopyala**, **Yapıştır**, **Yeni satır** ve `Enter` olan bir sıra vardır. Yanındaki üç nokta okları, `Tab` tuşunu ve öbür tuşları açar; noktalara yeniden basana kadar açık kalırlar. **Kopyala**, terminalin metnini gösterir: seçmek için bir sözcüğe basılı tut ya da **Ekranı kopyala**ya bas.

<!-- picture: Telefonda bir terminal, klavyenin üstünde tuş sırası -->

### Bilgisayardaki bir tarayıcıda

- Terminalin boyutu bilgisayarına uyar. **Bu ekrana sığdır** onu tarayıcıya verir.
- `Ctrl+W` ve `Ctrl+T` gibi bazı tuşlar tarayıcınındır. Onları **Tuş gönder** menüsünden yolla.
- `F6` klavyeyi terminalden çıkarır ve geri verir.

### Telefonunda bildirim

Telefon uygulamasını şimdilik yalnızca küçük bir grup deniyor, başkası henüz indiremez. Uygulama, bir ajan bitince ya da seni bekleyince haber verebilir. Uygulamada açana kadar kapalıdır. Bildirimde bilgisayarın adı yazar; ajanın ya da terminalin adı yazmaz.

- Biten bir ajan, en az 30 saniye çalıştıysa haber verilir.
- Önünde duran bir terminal için bir şey gönderilmez: tarayıcıda ya da telefonda açık olan, ya da bilgisayarda son iki dakika içinde kullandığın bir penceredeki. Pencereyi açık bırakıp gidersen, bu süreden sonra oradaki ajanlardan yeniden haber alırsın.
- Uygulamada **Ayarlar** → **Uzaktan erişim** altındaki anahtar, bir telefon istese de bunu bu bilgisayar için bitirir. `weavr remote notices off` aynısını yapar, nasıl durduğunu `weavr remote` gösterir.

Sunucunun bundan ne öğrendiği [sunucu ne görür](what-the-server-sees.md) sayfasındadır.

## Birinin bağlı olduğunu gör

Bir tarayıcı bağlıyken bilgisayar bunu söyler: uygulama penceresinde, terminal arayüzü sağ altta kırmızı bir `● REC` ile.

Hiçbir Weavr penceresi açık değilse ekranda işaret de yoktur. Bunu istediğin an şu komut gösterir:

```sh
weavr remote
```

## Kes, kapat

| Bunu yapmak için | Nasıl |
| --- | --- |
| Bütün tarayıcıları hemen kes | Uygulamada `Ctrl+Shift+K`; terminal arayüzünde `Ctrl+B`, sonra `k` |
| Kapat | **Uzaktan erişim** sayfasındaki anahtar ya da `weavr remote off` |
| Tek bir tarayıcıyı kaldır | **Uzaktan erişim** sayfasında **Kaldır**, ya da `weavr remote forget phone` |

Kesmek, **uzaktan erişimi de kapatır**. Yoksa tarayıcı birkaç saniye içinde geri gelirdi.

Tarayıcıda yazılanlar hâlâ çalışıyor olabilir. Weavr o terminallerin adını söyler; onlara bak, bilmediğini bitir.

**Telefonunu mu kaybettin?** Tarayıcısını burada kaldır ya da uzaktan erişimi kapat. Bu onu terminallerinin dışında bırakır: yalnızca giriş yapmış olmak onlara ulaşmaya yetmez. O arada biri bağlantıyı kullandıysa bilgisayarının başına oturmuş say.

Bu bilgisayarda hesaptan çıkmak da bütün eşleşmeleri bitirir. [Başka bir hesaba](account.md) geçince uzaktan erişim kapanır, eşleşmeler unutulmaz.

## Bağlanmazsa

[Sorun giderme](troubleshooting.md) sayfasına bak.

## Sırada

- [Sunucu ne görür](what-the-server-sees.md)
