---
title: Ekip mesajları
summary: Uygulamada ekip arkadaşlarına yaz; /review gibi bir sözcük, sen evet deyince ajanına iş getirsin.
order: 17
group: Birlikte
---

# Ekip mesajları

Masaüstü uygulamasında ekip arkadaşlarına yazabilirsin. Mesaj insanlar içindir: okuyan istemedikçe hiçbir ajan onu almaz.

`Ctrl+Shift+M` ile açılır. Bir [ekip](teams.md) gerekir.

![Sağda mesajlar: üstte odalar, altta elif ile konuşma](../pictures/messages-tr.png)

Başta terminallerinin önünde açılırlar. Hep göz önünde dursunlar istersen başlığından tutup pencerenin sol ya da sağ kenarına sürükle, ya da üstündeki üç noktadan **Sola koy** veya **Sağa koy** seçeneğini kullan. Orada küçültebilirsin de: geriye yeni mesaj sayısını gösteren bir işaret kalır. Pencerenin bölümlerini taşımak [masaüstü uygulaması](desktop-app.md) sayfasında anlatılıyor.

## Yaz

**Herkesin** odasını ya da tek bir kişiyi seç. Sonra yaz.

| Bunu yaz | Ne olur |
| --- | --- |
| `Enter` | Gönderir |
| `Shift+Enter` | Yeni satır |
| `@` | Adını anabileceğin kişilerin listesi; ekipteki herkes için `@all` |
| `/` | Ekip arkadaşlarının gösterdiği komutların ve kendi komutlarının listesi |
| `#` | Çalışma alanlarının GitHub'daki açık pull request ve issue'larının listesi. Bunun için bu bilgisayarda GitHub'ın `gh` programı, girişi yapılmış olarak gerekir |
| `:` ve iki harf | Emoji listesi |

Dosya ve resim yoktur; gönderilmiş bir mesaj değiştirilemez ya da silinemez.

## Mesajlar nerede durur

Mesajlar yazanların ve okuyanların bilgisayarlarında durur, her hesap için en çok 2.000 tanesi. Daha fazlası olunca en çok yazan kişinin en eski mesajı gider. Senin yazdığın ve hâlâ birini bekleyen mesaj kalır.

- Weavr'ın sunucusundan geçerler. Ekip arkadaşının bilgisayarı kapalıysa şifreli bir mesaj **orada en çok üç gün bekleyebilir**. O bilgisayar açılınca, seninki o sırada kapalı olsa da, ona gider ve sunucudan silinir.
- Mesaj senin bilgisayarında da bekler, ikisi de açık olunca oradan gider. Nereye kadar ulaştığını aşağıda anlatılan işaretten görürsün. 14 gün sonra vazgeçilir ve sana söylenir.
- Öteki bilgisayarların da mesajlarını alır.
- Sonradan katılan biri, önceden yazılanları görmez.

Windows bildirimi kişinin adını söyler, metni asla.

## Mesajın nereye kadar ulaştı

Kendi mesajlarının altında bir işaret durur. İmleci üzerinde beklet; Weavr onu bir cümleyle söyler.

| İşaret | Anlamı |
| --- | --- |
| Saat | Hâlâ bilgisayarında, ilk fırsatta gider |
| Tek tik | Karşı bilgisayar açılana kadar sunucuda bekliyor |
| Çift tik | Herkesin bilgisayarında |
| Altı çizgili, renkli çift tik | Herkes okudu |
| Üçgen | Üç gün geçti ve birine henüz ulaşmadı. Weavr toplam 14 gün dener. Ondan sonra aynı işaret artık denenmediğini söyler |

Ekipte en geride kalan kişi belirler: beş kişiden dördünde varsa henüz çift tik olmaz. Ekipten ayrılan sayılmaz. Weavr mesajın kimde olup kimde olmadığını göstermez.

Senin ya da bir ekip arkadaşının bir şey yapması gerekiyorsa bu, işaretin yanında yazıyla durur; örneğin oradaki Weavr'ın eski olduğu. Geri çevrilen bir mesajda yalnızca yazı vardır. Yerel servis işaretlerden önceki bir sürümse bütün mesajlarda da öyledir.

### Okuduğumu bildir

Bir odayı açtığında ve pencere öndeyken bilgisayarın, orada yazanların bilgisayarlarına okuduğunu bildirir. Bildirim, listedeki sayı ya da kendiliğinden çalışan bir komut okumak sayılmaz. Bu haber de mesaj gibi şifreli gider.

İstemiyorsan **Ayarlar** → **Ekip** altında **Okuduğumu bildir** anahtarını kapat. İki yönlü çalışır:

- Artık kimse bir şeyi okuduğunu öğrenmez. Onların mesajı çift tikte kalır, nedeni hiçbir yerde yazmaz.
- Başkalarının okuduğunu sen de görmezsin.

Hemen geçerli olur; bu bilgisayar ve onun üzerinden okuyan telefonlar içindir, bu yüzden her bilgisayarında ayrı ayarla. Kapalıyken okudukların sonradan bildirilmez. Daha önce bildirilen geri alınmaz.

## Mesaj nasıl gider

Weavr bir mesajı, yazıldığı bilgisayarda, onu okuyacak kişilerin bilgisayarları ve senin öteki bilgisayarların için şifreler. Her bilgisayar bunun için kendiliğinden bir anahtar oluşturur: ayarlayacağın bir şey yoktur. Telefon ya da tarayıcı mesajları senin bilgisayarın üzerinden gösterir ve yazar, bu yüzden anahtara gerek duymaz.

> Bu şifrelemeyi proje dışından kimse incelemedi. Bu yüzden sunucunun kendisinden geçeni okuyabileceğini varsay ve **bir mesaja parola ya da anahtar yazma.** Sunucunun ne öğrendiği [sunucu ne görür](what-the-server-sees.md) sayfasında.

### "Şifreli değil" ne demek

Weavr'ın bundan önceki sürümleri şifrelemeyi bilmez. Herkesin güncellemeye vakti olsun diye, şifrelenmemiş olan da şifreleyen ilk sürümden sonra iki hafta daha gider.

| Bunu görürsün | Anlamı |
| --- | --- |
| Yazdığın alanda **mert için şifreli değil** | Mert'in bilgisayarındaki Weavr eski ya da orada anahtar saklayamıyor. Yazdığın Mert'e eskisi gibi gider |
| Bir mesajda **şifreli değil** | Sana böyle geldi. İçindeki komut asla kendiliğinden çalışmaz |
| mert şifrelenmemiş bir şey yazdı ve gösterilmiyor | Mert'in anahtarı zaten biliniyor, bu ise onsuz geldi. Çoğu zaman Mert onu, eski Weavr olan ikinci bir bilgisayarda yazmıştır. Orada güncellenmeli |

**Son günden sonra** şifrelenmemiş mesaj ne gönderilir ne gösterilir. Seninki, orada Weavr güncellenene kadar bekler, en çok 14 gün. Gün programın içinde yazar ve hiçbir ayar onu değiştirmez.

**Linux'lu bir bilgisayar** anahtarını, GNOME'daki gibi bir tane varsa, masaüstünün anahtarlığında saklar. Anahtarlık kilitliyken mesajlar bekler. GNOME Keyring, Secret Service'i açık KWallet ve KeePassXC böyle anahtarlıklardır; Weavr ile yalnızca GNOME'unki denendi. Birini kurduktan sonra bir kez daha giriş yap. Anahtarlık yoksa, örneğin bir sunucuda, anahtar saklanmaz: son güne kadar orada her şey eskisi gibi sürer, sonrasında oraya mesaj gelmez, oradan mesaj çıkmaz. Bu, telefonunda mesajları böyle bir bilgisayar üzerinden okuyorsan seni ilgilendirir.

### Bir ekip arkadaşının yeni bilgisayarı

Bilgisayarın bir ekip arkadaşını ilk duyduğunda, sunucunun söylediği bilgisayarları ve anahtarları alır ve hatırlar. Sonradan gelen bir bilgisayar kendiliğinden kabul edilmez. Ona mesaj gitmez, orada yazılan da sana gösterilmez. Mesajların üstündeki bir satır bunu söyler:

- **Elif'in, tanıdığın başka bir bilgisayarı var.** O zaman yenisini Elif orada onaylar, senin yapacağın bir şey yoktur. O bilgisayar artık Elif'te değilse, Elif önce onu hesabından çıkarır. Sonra satırda, aşağıdaki gibi, senin için düğme çıkar.
- **Elif'in başka bilgisayarı yok.** Satır, elif adıyla yeni bir bilgisayardan yazıldığını söyler. Elif'i ara ve sor. Doğruysa **Bu elif** düğmesine bas. Ya da **Kodla karşılaştır** seçeneğini kullan, daha emindir: düğmeyle bilgisayarın sunucunun söylediği anahtarı alır, kodla ikinizin karşılaştırdığını.

Bir bilgisayarda Weavr son günden sonra güncellenirse de aynı satırı görürsün.

Bir satır, bir anahtarın bildiğin anahtar olmadığını ya da Elif adına, Elif'in bilgisayarının göndermediği bir şey geldiğini mi söylüyor? O zaman bunu Elif'e söyle, ama Weavr'da değil.

### Kendi yeni bilgisayarın

1. Orada giriş yap. Mesajları aç ve **Kodu göster** düğmesine bas.
2. Önceki bilgisayarlarından birinde Weavr, yenisi senin mi diye sorar. **Evet, kodunu yaz** düğmesine bas ve 16 harf ve rakamı yaz.

Bundan sonra mesajlar yenisine de gider ve ekip arkadaşlarının bilgisayarları onun senin olduğunu öğrenir. Senin değilse **Hesaptan çıkar** düğmesine bas.

Bilgisayarın ilk gün senin öteki bilgisayarlarını da sunucunun söylediği gibi alır. İki hafta boyunca bir satır her birinin adını söyler: mesajların onlara da gider. Biri senin değilse onu hesaptan çıkar.

Uygulaması olmayan bir bilgisayar, Weavr dışındaki bir terminalde bir komutla katılır: `weavr devices code` onun kodunu gösterir. Önceki bir bilgisayarda kodu `weavr devices confirm "Laptop"` ile de yazabilirsin.

### Bilgisayarını yeniden kurdun ya da eskisi artık yok

O zaman yeniden giriş yaparsın ve bu, Weavr için yeni bir bilgisayardır. Eskisi hâlâ hesabındadır, ama orada artık kimse kod yazamaz. O hesapta durdukça ekip arkadaşların yenisini onaylayamaz ve yazdıkların bekler.

1. Eskisini hesabından çıkar: uygulamada **Ayarlar** → **Ekip** altında ya da Weavr dışındaki bir terminalde `weavr devices remove "Desktop"` ile. Ada iki kez bak: önünde oturduğunu değil, eskisini çıkar.
2. Ekip arkadaşlarına telefonda söyle. Her birinde bir satır, senin adınla yeni bir bilgisayardan yazıldığını söyler. Orada senin adının yazdığı **Bu …** düğmesine basarlar.

Bu arada yazdıkların, 14 günden eski değilse, sonra kendiliğinden gider.

### Bir ekip arkadaşınla karşılaştır

Emin olmak isteyen bir kez karşılaştırır. **Ayarlar** → **Ekip** altında ekip arkadaşlarının bilgisayarları ve her birinin nasıl tanındığı yazar.

1. Ekip arkadaşını ara. Kodu Weavr'da ya da başka bir sohbette gönderme.
2. Biriniz **Kodu burada göster** düğmesine basıp kodu okur. Öbürünüz **Kodu buraya yaz** düğmesine basıp yazar.

Kod bir kez, beş dakika ve en çok beş deneme için çalışır. Sonrasında iki bilgisayarın her biri ötekini, ikinizin karşılaştırdığıyla tanır.

Komutla, Weavr dışındaki bir terminalde:

```sh
weavr team computers
weavr team compare @elif
weavr team compare @elif --enter
weavr team confirm @elif
```

İlki ekibin bilgisayarlarını ve her birinin burada nasıl tanındığını listeler. İkincisi bir kod gösterir, üçüncüsü sana okunan kodu alır. Sonuncusu, **Bu elif** düğmesi gibi, yeni bir bilgisayarın gerçekten onun olduğunu söyler: önce ona sor.

## Telefonunda

Telefon uygulamasını şimdilik yalnızca küçük bir grup deniyor, başkası henüz indiremez. Uygulama, **kendi bilgisayarında** duran mesajları gösterir; oradan da yazabilirsin. O bilgisayar açıkken ve [uzaktan erişim](browser.md) açıkken çalışır. Birden çok bilgisayarın varsa telefon her seferinde birinin mesajlarını gösterir.

Sen biri için açana kadar bütün telefon ve tarayıcılarda kapalıdır. Bilgisayarda açılır: uygulamada **Ayarlar** → **Uzaktan erişim** altında, telefonu eşleştirdiğinde de hemen sorulur. Ya da bu komutla:

```sh
weavr remote messages on "Weavr app on Pixel 8"
```

Weavr önce bunun ne demek olduğunu söyler. Telefonu eline alan biri artık mesajlarını okuyabilir ve senin adına yazabilir; bir mesaj, komutları kendiliğinden çalışan ekip arkadaşlarında iş de başlatabilir. Aynı anahtar terminal arayüzünün ayarlarında, **Uzaktan erişim** altındadır. `weavr remote messages off` onu hemen geri alır.

- Ekip arkadaşların senin yazdığını görür, telefondan yazdığını görmez. Kendi bilgisayarında mesajın hangi telefondan geldiği yazar.
- `@ad`, `@all` ve komutlar bilgisayardakiyle aynı anlama gelir; kendi komutun da.
- Telefon hiçbir mesajı saklamaz.
- Bir mesajın önündeki 🔓 işareti onun şifreli olmadığını söyler. Bir odanın adının arkasındaysa oraya yazdığın da öyle gider.
- Kendi mesajlarının altında bilgisayardaki işaretler durur. Birine basınca ne anlama geldiğini söyler.
- Orada gördüklerin okunmuş sayılır. Yazanın bunu öğrenip öğrenmeyeceğini bilgisayardaki **Okuduğumu bildir** anahtarı belirler.
- Yeni mesaj için telefona henüz bildirim gelmez.

## Mesajı ajanına ver

Mesaja sağ tıkla ya da yanındaki düğmeyi kullan:

- Öndeki terminale **Sor** ya da **Başka bir terminale sor…**
- İçindeki **Bağlantıyı aç**
- **Kopyala**

Ajan tek bir satır alır. Satır, bunu bir ekip arkadaşının yazdığını söyler ve metni tırnak içine koyar.

## Ekip komutları

Bir sözcüğü, ajanının başkaları için yaptığı bir işe bağlayabilirsin, örneğin `/review`:

1. Mesaj panelinde **Ekip komutları**, sonra **Yeni komut** seçeneğini aç.
2. Bir ad ver: a'dan z'ye harfler, rakamlar ve `-`.
3. Yönerge dosyasını seç, `.md` ya da `.txt`. Boş bırakırsan Weavr bir tane oluşturur ve açar.
4. Hangi terminale gideceğini seç: **O an öndeki terminal** ya da belli bir terminal.
5. Başkaları `/` yazınca bulsun istersen **Ekip arkadaşların adını görür** ayarını aç.

Şimdi Elif sana yazıyor: "/review sipariş sayfasına bakar mısın?". Ajanının alacağı satırın tamamını gösteren bir kart görürsün ve karar verirsin: **Ajana ver** ya da **Şimdi değil**. O komutun kendiliğinden çalışmasına izin vermediysen **sen basmadan ajana hiçbir şey gitmez.**

Herkesin odasında Elif'in senin adını da anması gerekir: "@deniz /review sipariş sayfası". `@all` yazılınca mesaj, bu adda komutu olan herkesin komutunu çağırır; yazanınkini çağırmaz.

Kendi komutunu da çağırabilirsin, ekip arkadaşlarının görmediğini de. Listeden seç, Weavr önüne senin adını yazar. Sonra kendi mesajında, bir ekip arkadaşından gelmiş gibi karar verirsin; komut kendiliğinden çalışıyorsa buna gerek kalmaz.

### Komut kendiliğinden çalışsın

Komutta **Kendiliğinden çalışır** ayarını aç. Bunun için öndeki terminal değil, belli bir terminal gerekir. Her bilgisayardan gelen ilk çağrı yine bir kart gösterir. Orada **Ajana ver** dedikten sonra, o bilgisayardan gelen ve komutu çağıran sonraki mesajlar, oradaki ajan boşa çıkar çıkmaz kart göstermeden ona gider. Yazıldıktan bir saatten uzun süre sonra sana ulaşan bir mesaj her zaman kart gösterir: istediği şey artık uygun olmayabilir. Kimin çağırdığını ve nereye gittiğini bir bildirim söyler, mesajın altında da yazar.

> Neye izin verdiğini bil: ekiplerinden biri sana bu komutu yazınca bilgisayarında iş başlar. Mesajı o an okumamış olursun ve ajan, o terminaldeki izinleriyle çalışır.

Şu durumlarda yine kartla sorulur:

- o bilgisayardan gelen bir komutu ajana daha önce hiç vermediysen
- mesaj **şifreli değil** ise
- terminal biriyle canlı paylaşılıyorsa ya da Weavr bunu bilemiyorsa
- terminal açık değilse ya da içinde ajan yoksa
- yönerge dosyası yerinde yoksa
- bir saatte, hepsi birlikte sayılarak, 10 komuttan sonra
- ajan on dakika boşa çıkmadıysa
- mesaj uygulama kapalıyken geldiyse

Ekip arkadaşların komutun yalnızca adını görür; dosyasını ve terminalini görmez. Komutu ekibe verirsen yönergesini de görürler.

### Komutu ekibe ver

Herkeste aynı `/review` olsun istiyorsan kimsenin dosya kopyalaması gerekmez. **Ekip komutları** altında kendi komutunda **Ekibe ver** düğmesine bas. Gidecek metnin tamamını görürsün; onaylayınca ekibin odasında durur.

- **İçine parola, anahtar ya da özel dosya yolu yazma.** Metnin tamamını ekipteki herkes alır.
- Metinde adı geçen dosyalar birlikte gitmez. Weavr böyle bir dosya bulursa söyler.
- En çok dört mesaj olarak gider; her mesaj gibi şifrelenir ve bekler. Hepsine birlikte 30 KB metin sığar.
- Yönergeyi değiştirirsen ya da ekibe sonradan biri katılırsa komutu yeniden ver.

Ekip arkadaşların bir kart görür: "deniz, ekibe /review komutunu verdi."

### Ekip arkadaşının komutunu aç

1. Kartta **Oku ve aç** düğmesine bas.
2. Metni sonuna kadar oku. Ajanın, terminalindeki izinleriyle buna uyacak.
3. Hangi terminale gideceğini ve **Ekip arkadaşların adını görür** ayarını seç.
4. **Komutu aç** düğmesine bas.

Bundan sonra kendi komutun gibi çalışır, üç farkla:

- **Asla kendiliğinden çalışmaz.** Her seferinde kartta sen karar verirsin.
- Metnini değiştiremezsin. Yazan kişi değiştirirse yeni bir kart bunu söyler ve **sen yenisine evet diyene kadar açtığın metin çalışır**.
- Yalnızca geldiği ekibin mesajlarına yanıt verir.

Bir addan tek komutun olur. Zaten bir `/review` komutun varsa önce onun adını değiştir ya da onu kaldır; ya da **Kendi komutum yap** seçeneğini kullan: başka adla bir kopya oluşur, onu istediğin gibi değiştirirsin.

Weavr'ın daha eski bir sürümünde, telefonda ve tarayıcıda komut, metniyle birlikte sıradan bir mesaj olarak görünür.

## Sırada

- [Sorular ve yanıtlar](questions.md)
- [Sunucu ne görür](what-the-server-sees.md)
