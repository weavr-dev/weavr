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

Komutta `--ask` ikinci satırdır. `--capability` tam olarak tek bir şey verir: `discover`, `status` ya da `ask`.

Ne seçersen seç, kimse terminaline yazamaz, ekranını izleyemez, dosyalarını doğrudan açamaz.

### Soru sormak yine de neye yol açabilir

Soru, o terminalde açık olan ajana verilir. **Ajan, orada ona verdiğin izinlerle çalışır.** Bu yüzden yanıtta ajanın okuyabildiği şeyler olabilir: kod, dosya adları, ayarlar. Bir soru, ajanı bir araç kullanmaya da yöneltebilir.

Öyleyse:

- Her terminali değil, kişinin bilmesinde sakınca olmayan projenin terminalini paylaş.
- Sana izin sormadan çalışan bir ajana başkalarının soru sormasına izin verme.
- Onayı açık bırak; hemen aşağıda anlatılıyor.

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
