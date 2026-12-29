---
title: Paylaşım
summary: Her seçenek neye izin verir, neyi göze alırsın, ne kadar sürer ve nasıl geri alınır.
order: 15
group: Birlikte
---

# Paylaşım

Sen paylaşana kadar ekibindeki kimse bilgisayarında hiçbir şey görmez. Paylaşırken dört şey seçersin: **ne**, **kiminle**, **ne yapabilecekleri** ve **ne kadar süreyle**.

Bir [hesap](account.md) ve bir [ekip](teams.md) gerekir.

## Terminal paylaş

- **Uygulama:** terminale sağ tıkla ve **Paylaş…** seç, ya da içindeyken `Ctrl+Shift+S` tuşlarına bas.
- **Terminal arayüzü:** `Ctrl+B`, sonra `S`.
- **Komut**, Weavr dışındaki bir terminalde:

  ```sh
  weavr grant @elif api --ask --duration 2h
  ```

Hiçbir şey paylaşılmadan önce Weavr, karşındakinin neyi yapabileceğini, neyi yapamayacağını yazıyla gösterir. Sonuna kadar oku.

![Paylaşma penceresi: kiminle, ne, ne kadar süreyle, neyi yapabilir ve yapamaz](../pictures/share-a-terminal-tr.png)

## Ne yapabilirler

| Seçenek | Yapabilir | Yapamaz |
| --- | --- | --- |
| **yalnızca kendisini ve durumunu görsün** | Adını ve ajanının meşgul olup olmadığını görür | Soru soramaz |
| **görsün ve ajanına soru sorsun** | Soru da sorar; o terminaldeki ajan yanıtlar | Yazamaz, ekranı izleyemez |
| **tüm terminali canlı izlesin, yazamasın** | Adını, durumunu ve ekranında olan her şeyi o anda görür | Yazamaz, ajanına soramaz, öbür terminallerini göremez |

Komutta `--ask` ikinci satır, `--view` üçüncü satırdır. `--capability` tam olarak tek bir şey verir: `discover`, `status` ya da `ask`.

Ne seçersen seç, kimse terminaline yazamaz, dosyalarını doğrudan açamaz.

### Soru sormak yine de neye yol açabilir

Soru, o terminalde açık olan ajana verilir. **Ajan, orada ona verdiğin izinlerle çalışır.** Bu yüzden yanıtta ajanın okuyabildiği şeyler olabilir: kod, dosya adları, ayarlar. Bir soru, ajanı bir araç kullanmaya da yöneltebilir.

Öyleyse:

- Her terminali değil, kişinin bilmesinde sakınca olmayan projenin terminalini paylaş.
- Sana izin sormadan çalışan bir ajana başkalarının soru sormasına izin verme.
- Onayı açık bırak; daha aşağıda anlatılıyor.

## Biri terminalini canlı izlesin

Bu, **tek terminal ve tek kişi için, 15 dakika ya da bir saat** geçerlidir. Bütün bir çalışma alanına ya da bütün ekibe verilmez. Ajana soru sormayı da içermez: ikisi birden gerekiyorsa iki kez paylaş.

1. Terminali yukarıdaki gibi paylaş ve **tüm terminali canlı izlesin, yazamasın** seçeneğini seç. Komutla:

   ```sh
   weavr grant @elif api --view --duration 15m
   ```

2. Ne demek olduğunu sonuna kadar oku ve evet de. Weavr sana bir kod gösterir.
3. Kodu Elif'e kendin ilet; arayarak ya da yazarak. Bir kez ve beş dakika çalışır. Kimse kullanmazsa paylaşım kendiliğinden biter.
4. Elif **app.weavr.dev** adresini açar, giriş yapar, **Paylaşım** → **Benimle paylaşılan** altından terminali açar ve kodu yazar. Aynı tarayıcı, paylaşım bitene kadar bir daha kod istemez.
5. Weavr gördüğün bir yerde açık kalsın. Elif bağlıyken kırmızı bir işaret "@elif izliyor: api" der. Açık bir Weavr penceresi yoksa kimse bağlanamaz, kurulmuş bağlantı da biter. Uygulamanın simge durumuna küçültülmüş penceresi açık sayılmaz.

**Bitirmek için:** terminale sağ tıkla ve **Paylaşımı bitir** seçeneğine bas ya da kırmızı işarete basıp oradan bitir. Komutla `weavr revoke @elif api`. Uygulamada `Ctrl+Shift+K`, terminal arayüzünde `Ctrl+B`, sonra `k` bütün canlı paylaşımları hemen bitirir, uzaktan erişimi de kapatır. Süre dolunca ya da terminaldeki program bitince de biter. Kimin izlediğini ve kimin uğradığını `weavr remote` listeler.

### Ne görür

Bağlandığı andan sonra o ekranda olan her şeyi: ekranda görünüyorsa yazdıklarını, ajanının yazdırdıklarını, senin ya da ajanının orada açtığı anahtarları, adresleri ve özel dosyaları da. Daha önce ekrandan çıkmış olanı, klasörü ya da başka bir terminali görmez.

### Neyi göze alırsın

- **Görülen geri alınamaz.** Ekranın fotoğrafını çekebilir. Görmemesi gerekeni kapat, ajanına da anahtar yazdırmamasını söyle.
- **İzlediği sayfa Weavr'ın sunucusundan gelir.** Ekran, bilgisayarınla onun tarayıcısı arasında şifreli gider; sunucu yolda okuyamaz. Ama sunucuyu ele geçiren biri değiştirilmiş bir sayfa gönderip paylaşıldığı sürece bu terminali onun üzerinden görebilir. Şifrelemeyi proje dışından kimse henüz incelemedi.
- **O zaman bile kimse yazamaz.** Sayfa ne gönderirse göndersin bilgisayarın reddeder.

Daha fazlası: [sunucu ne görür](what-the-server-sees.md).

## Neyi onaylarsın

| **Senin onayın** | Ne olur | Şunu düşün |
| --- | --- | --- |
| **her soru** (alışılmış seçenek) | Her soruya sen evet dersin. Yanıt sonra kendiliğinden geri gider | Yanıtı gitmeden önce görmezsin |
| **her soru ve her yanıt** | Sana iki kez sorulur | En dikkatli seçenek |
| **her yanıt** | Sorular sana sorulmadan ajanına gider. Her yanıtı önce sen okursun | Soru, sen okumadan ajanını bir araç kullanmaya yöneltebilir |
| **hiçbiri** | Sorular ve yanıtlar sensiz gider | Yanıtlar sen görmeden yola çıkar. Yalnızca bunun sorun olmadığı kişiler ve projeler için |

Komutta: `--approve` ile `questions`, `both`, `answers` ya da `nothing`.

İki sınır her zaman geçerlidir. Senin evetin olmadan ajanına saatte en çok 30 soru ulaşır. Weavr'ın yalnızca ekrandan okuyabildiği bir yanıt da her zaman seni bekler, çünkü satırları eksik ya da fazla olabilir.

## Kiminle

Bir ekip arkadaşınla ya da ekipteki herkesle. **Herkes sözü, ekibe sonradan katılanı da kapsar.**

```sh
weavr grant everyone api --capability status --duration 7d
```

## Tek terminal, çalışma alanı ya da bilgisayar

| Ne | Neyi kapsar |
| --- | --- |
| Tek terminal | Yalnızca onu |
| **Bütün** bir çalışma alanı | O klasördeki her terminali, **sonradan açtıklarını da** |
| **Bu bilgisayar** | Buradaki her terminali, sonradan açtıklarını da, adlarıyla birlikte |

```sh
weavr grant @elif --workspace --ask --duration 4h
```

Çalışma alanı paylaşımı, terminalin çalıştığı klasöre bakar; listende nerede durduğuna değil.

## Ne kadar süreyle

15 dakika, 1 saat, 4 saat, 1 gün, 1 hafta ya da sen geri alana kadar. Komutta en çok 365 gün olmak üzere `30m` ya da `7d` gibi bir süre, ya da `unlimited`. Alışılmış olan bir saattir.

Canlı izletmek için yalnızca 15 dakika ve 1 saat vardır. Komutta süre yazmazsan 15 dakikadır.

Sonu olmayan bir paylaşım kolay unutulur. Arada bir listene bak.

## Gör ve geri al

Bir ekip arkadaşının ulaşabildiği terminalin işareti vardır: terminal arayüzünde `●`, uygulamada "paylaşılıyor" sözcüğü.

Uygulamada terminale, listede ya da panelinde, sağ tıkla ve **Paylaşımı bitir** seçeneğine bas; **Paylaş…** satırının altındadır. O tek terminalin bütün paylaşımları hemen, soru sorulmadan biter. Sekmenin menüsünde de vardır. Sekmede birkaç terminal varsa paylaşılan her biri için adıyla bir satır olur.

- O satırda **Daha geniş bir paylaşım sürüyor** yazıyorsa: çalışma alanını ya da bütün bilgisayarı da paylaşıyorsun. O paylaşım sürer.
- Böyle bir satır yoksa: terminal tek başına paylaşılmıyor.

Paylaştığın her şey **Ayarlar** → **Ekip** altında durur. Birini geri almak için yanındaki **Bitir** düğmesine bas. Komutla:

```sh
weavr grants
weavr revoke @elif api
weavr revoke --all --everything
```

İlki paylaştıklarını ve seninle paylaşılanları listeler. İkincisi tek bir paylaşımı geri alır. Üçüncüsü, "bu bilgisayardaki her şey" olarak paylaştığını herkes için bitirir.

Hemen geçerli olur. Gönderilmiş yanıtlar geri alınamaz.

Şunlar da paylaşımları bitirir: çıkış yapmak, ekipten ayrılmak. Bu bilgisayarda [başka bir hesap](account.md) etkinken paylaşımlar durur.

## Sırada

- [Sorular ve yanıtlar](questions.md)
- [Sunucu ne görür](what-the-server-sees.md)
