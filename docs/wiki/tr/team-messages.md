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

Weavr'ın sunucusundan geçerler ama **orada saklanmazlar**. Yazanların ve okuyanların bilgisayarlarında dururlar, her hesap için en çok 2.000 tanesi. Daha fazlası olunca en çok yazan kişinin en eski mesajı gider. Senin yazdığın ve hâlâ birini bekleyen mesaj kalır.

- Ekip arkadaşının bilgisayarı kapalıysa mesaj seninkinde bekler, ikisi de açık olunca gider. Kimi beklediğini görürsün. 14 gün sonra vazgeçilir ve sana söylenir.
- Öteki bilgisayarların da mesajlarını alır.
- Sonradan katılan biri, önceden yazılanları görmez.

Windows bildirimi kişinin adını söyler, metni asla.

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

Komutta **Kendiliğinden çalışır** ayarını aç. Bunun için öndeki terminal değil, belli bir terminal gerekir. Bundan sonra komutu çağıran mesaj, oradaki ajan boşa çıkar çıkmaz kart göstermeden ona gider. Kimin çağırdığını ve nereye gittiğini bir bildirim söyler, mesajın altında da yazar.

> Neye izin verdiğini bil: ekiplerinden biri sana bu komutu yazınca bilgisayarında iş başlar. Mesajı o an okumamış olursun ve ajan, o terminaldeki izinleriyle çalışır.

Şu durumlarda yine kartla sorulur:

- terminal biriyle canlı paylaşılıyorsa ya da Weavr bunu bilemiyorsa
- terminal açık değilse ya da içinde ajan yoksa
- yönerge dosyası yerinde yoksa
- bir saatte, hepsi birlikte sayılarak, 10 komuttan sonra
- ajan on dakika boşa çıkmadıysa
- mesaj uygulama kapalıyken geldiyse

Ekip arkadaşların komutun yalnızca adını görür; dosyasını ve terminalini görmez.

## Sırada

- [Sorular ve yanıtlar](questions.md)
- [Sunucu ne görür](what-the-server-sees.md)
