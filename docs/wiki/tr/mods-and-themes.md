---
title: Modlar ve temalar
summary: Modlar ve temalar uygulamaya ne katar, nasıl bulunur ve kurulur, bir izin ne demektir.
order: 18
group: Kendine göre
---

# Modlar ve temalar

**Mod**, masaüstü uygulamasına bir şey ekler: panel, komut ya da bildirim. **Tema**, bütün pencerenin görünümünü değiştirir. İnsanlar onları yazar ve GitHub'da yayımlar, sen uygulamanın içinden kurarsın.

Yalnızca masaüstü uygulamasındadırlar, terminal arayüzünde yokturlar.

## Bul ve kur

1. **Ayarlar** → **Modlar ve temalar** → **Keşfet** sayfasını aç.
2. Bir adla, sahibiyle ya da ne yaptığıyla ara.
3. Birini seç. Listenin yerine onun sayfası açılır: neler yapabildiğini ve README'sini oku. **GitHub'da aç** dosyalarını gösterir, **Geri** listeye döner.
4. **Kur** düğmesine bas.
5. Mod için: **Aç** düğmesine bas, listeyi bir kez daha oku ve kabul et. Tema için: **Kullan** düğmesine bas.

Sen açana kadar hiçbir şey çalışmaz.

![Ayarlarda galeri: bir mod, bir tema ve bir mod daha, her biri sahibiyle](../pictures/gallery-tr.png)

![Bir modun sayfası: kimin yazdığı, neler yapabildiği ve README'si](../pictures/gallery-entry-tr.png)

Aynı liste [weavr.dev/modlar.html](https://weavr.dev/modlar.html) sayfasındadır.

### Başlangıç için birkaçı

| Ad | Ne gelir |
| --- | --- |
| Ajan panosu | Her ajan için bir kart olan panel. Sana ihtiyacı olan en üsttedir; tıklayınca oraya gider |
| Durum çizgisi | Terminallerin altında tek satır: kaç ajan bekliyor, çalışıyor ve bitirdi, bir de saat |
| Yapılacaklar | Her çalışma alanı için bir liste. Tek tıkla bir madde öndeki ajana verilir |
| Hazır cümleler | Ajanlara tekrar tekrar söylediklerin, bir tık uzağında |
| Ortada kalanlar | Her çalışma alanında henüz commit edilmeyen ya da gönderilmeyenler |
| Günün özeti | Her ajan bugün ne kadar çalıştı, seni ne kadar bekledi |
| Pull request'ler | GitHub'daki açık pull request'lerin, kontrolleriyle ve depolara göre. Panelden birleştirir ya da birini bir ajana incelettirirsin. **Geçmiş** sana haber verdiklerini saklar; metinlerini kendi sözlerinle değiştirebilirsin |
| GitHub'da bekleyenler | Seni bekleyen incelemeler, kayıtlar ve kontrolleri kalan dallar |
| Tetikler | Kendi yazdığın kurallar: bir pull request'te ya da ajanda bir şey olunca bir ajana görev ver, etiket koy, kalan kontrolleri yeniden çalıştır ya da sana haber ver. Hiçbir zaman birleştirmez |
| Liman, Kâğıt, Kontrol odası | Temalar: paneller arasında boşlukla koyu mavi; kâğıt gibi açık; aynı anda çok ajan için bir görünüm |

### Galeride olmayanlar

**Kurulu** sayfasının sonuna bir modun ya da temanın yerini yazabilirsin:

- GitHub'da herkese açık bir depo: `owner/repository`
- içindeki bir klasör: `owner/repository/folder`
- belli bir etiket ya da dal: `owner/repository@v1.2`
- bu bilgisayardaki bir klasör, tam yoluyla

Özel depo çalışmaz. Klasörünü bilgisayarına kopyala ve yolunu yaz.

## Bir izin ne demektir

Mod kapalı bir alanda çalışır. Kendi başına dosya açamaz, ağa çıkamaz. Panelini çizmekten fazlasını istiyorsa bunu söylemek zorundadır; sen de açmadan önce yazıyla görürsün.

| Yapabildiği | Şunu düşün |
| --- | --- |
| Panelini çizmek ve kendi notlarını saklamak dışında hiçbir şey | En güvenli tür |
| Çalışma alanlarının ve terminallerinin adlarını, oradaki ajanların ne yaptığını görmek | Adlar işin hakkında bir şey söyleyebilir |
| Çalışma alanlarının bu bilgisayarda nerede olduğunu görmek | Yolda adın geçebilir |
| Bildirim göstermek | Her zaman modun adıyla |
| Bir ajana satır yazmak | Her satırı önce sen görürsün; **Ajanlara sormadan yazsın** ayarını açarsan görmezsin |
| Ajan başlatmak ve ona iş vermek | Her birini önce sen görürsün; **Sormadan ajan başlatsın** ayarını açarsan görmezsin. Senin kendi planınla çalışırlar |
| Belli adreslerle konuşmak | Modun bildikleri oraya gidebilir |
| Weavr'da ve GitHub'ın `gh` programında hangi hesaplarla giriş yaptığını görmek, GitHub'da bunların herhangi biri olarak iş yapmak | Orada yaptığını senin adına yapar |
| Belli programları başlatmak | **Bu programlar senin yapabildiğin her şeyi yapabilir.** Yalnızca yazana güveniyorsan kabul et |

Bir mod terminallerinde yazanları **asla** okuyamaz; hiçbir şeyi paylaşamaz, bir programı bitiremez, bir soruyu yanıtlayamaz.

Bir mod, kendi sürümünün istediği ve senin kabul ettiğin şeyleri alır, başka bir şey almaz. Yeni sürüm daha fazlasını isterse sen yeniden kabul edene kadar kapalı kalır.

### Önce sana gösterilmeyen satırlar

**Ajanlara sormadan yazsın** ve **Sormadan ajan başlatsın**, tek bir modun ayarlarındaki anahtarlardır ve başta kapalıdır. Aynı anahtar, sana bir satırı ya da yeni bir ajanı gösteren kartta da durur, örneğin **Bundan sonra Tetikler ajanlara sormadan yazsın**. O kartta **Gönder** ya da **Başlat** dediğinde geçerli olur; **Şimdi değil** dersen hiçbir şey değişmez. Kart nasıl olsa gösterilecekse anahtar orada yoktur. Yeniden kapatmak için modun ayarlarına git.

Açmadan önce düşün: ajan o zaman sensiz çalışır, okuduğu şeyi de herkes yazmış olabilir. Şu sınırlar o zaman da geçerlidir ve hiçbir mod bunları değiştiremez:

- Terminali bir ekip arkadaşın görebilecekse ya da Weavr bunu bilemiyorsa satır da yeni ajan da önce sana gösterilir.
- Beklerken mod güncellendiyse ya da yeniden başladıysa yine önce sana gösterilir.
- Bütün modlarından birlikte, saatte en çok 20 satır ve 6 yeni ajan gösterilmeden gider. Modların başlattığı ajanlardan aynı anda en çok üçü açık olabilir.
- Modun sayfasındaki **Bu mod ne yaptı**, son satırlarını, başlattığı ajanları ve onları önce görüp görmediğini listeler. Liste bu bilgisayarda kalır.
- **Modlar sormadan iş yapabilsin** kapatılınca bu, bütün modlar için birden biter.

### Ona kim baktı?

Herkes yayımlayabilir. Uygulama her kaydın yanında, Weavr'dan birinin bu sürüme bakıp bakmadığını yazar. Weavr'ın kendi modlarına ve temalarına bakılmıştır; başkalarınınkine genellikle kimse bakmamıştır. Bakılmış olması da güvenli olduğuna söz vermez. Dosyalarına, sahibine ve neler yapabildiğine bak.

## Kurduklarınla ilgilen

Açık olan ve paneli bulunan her mod terminal listesinde **Modlar** altında durur. Basınca paneli görünür ya da gizlenir. Bir paneli adından tutup pencerenin başka bir kenarına sürükle, ya da üstündeki üç noktayı kullan: nasıl olduğu [masaüstü uygulaması](desktop-app.md) sayfasında. Oradaki ya da panelin başlığındaki **Küçült**, o kenarda yalnızca adının iki harfini bırakır: üzerine gelince panel harflerin yanında açılır, böylece sıradaki harflere geçebilirsin.

Durum çizgisi gibi yalnızca bir satır yüksekliğindeki panelde düğme görünmez. Aynı menü için panele sağ tıkla: **Bu modun ayarları** ve **Düğmelerini göster** de oradadır. Küçük bir panelin iki harfine sağ tıklayınca da bu menü açılır; harflerin yanında açılan panelde ise üç noktadadır.

Ayarlarda, **Kurulu** altında her mod tek satırdır; oradan açıp kapatabilir ya da kaldırabilirsin. **Ayarlar** düğmesi modun kendi sayfasını açar:

- Modun kendi ayarları ve **Nerede dursun**: solda, sağda, üstte, altta ya da pencere olarak. Panelinin kenarını da sürükleyebilirsin.
- **Panelini göster** ve **Düğmelerini göster**.
- Bunların altında, varsa hataları ve yazdıkları.
- **Güncelle**, yeni sürüm olunca belirir. Sen basmadan hiçbir şey değişmez.
- **Kaldır**, klasörünü ve sakladığı her şeyi siler.

Çok yavaş kalan, çok fazla bellek kullanan ya da art arda üç kez hata veren mod durdurulur. Terminallerin bundan etkilenmez. **Yeniden başlat** bir kez daha dener.

Yeni bir sürüm daha çalışmaya başlamadan çok yavaş kalır ya da çok fazla bellek kullanırsa durdurulur, önceki sürüm çalışmayı sürdürür. Panelde ve ayarlarda bu yazar; **Yeniden başlat** yeni sürümü bir kez daha dener.

Alışılmış görünüme dönmek için ilk temada, "Weavr"da **Kullan** düğmesine bas.

## Sırada

- [İlk modunu yaz](write-a-mod.md)
- [Tema yap](make-a-theme.md)
- [Yayımla](publish.md)
