---
title: Mod ya da tema yayımla
summary: Doğru konu etiketiyle herkese açık bir depoya koy, galeride kendiliğinden belirsin.
order: 22
group: Kendine göre
---

# Mod ya da tema yayımla

Kimseden izin alman gerekmez. İki şey yaptığını galeriye çıkarır; hem uygulamada hem [weavr.dev/modlar.html](https://weavr.dev/modlar.html) sayfasında.

## 1. Herkese açık bir depo

Dosyaları GitHub'da **herkese açık** bir depoya koy. `mod.json` ya da `design.json` bir klasörün içinde değil, **deponun kökünde** olmalıdır:

```text
long-wait/
├── mod.json
├── main.js
├── README.md
└── LICENSE
```

## 2. Konu etiketi

Deponun sayfasında **About** yanındaki çarka bas ve konu etiketini (topic) ekle:

| Ne | Konu etiketi |
| --- | --- |
| Mod | `weavr-mod` |
| Tema | `weavr-theme` |

Liste arada bir yeniden yapılır, bu yüzden biraz sürer; genellikle birkaç saat. Çatallanmış (fork) ya da arşivlenmiş depo listeye girmez. Weavr listeden bir şeyi çıkarabilir.

## İnsanlar ne görür

- dosyandan: `name`, `about`, `version` ve bir modun neler yapabildiği
- GitHub'dan: hesabının adı, depo, yıldızları, lisansı ve son değişikliğin günü
- Weavr'dan birinin bu sürüme bakıp bakmadığı. **Genellikle kimse bakmamıştır** ve uygulama bunu söyler

Dosyandaki `author` orada gösterilmez, çünkü herkes istediği adı yazabilir.

İyi bir kayıtta şunlar olur:

- nasıl yapıldığını değil, ne geldiğini söyleyen bir `about`
- resim gösteren bir README
- bir lisans
- olabildiğince az izin

Yayımlamadan önce herkese açık olmaması gerekenlere bak: bilgisayarındaki yollar, müşteri adları, anahtarlar.

## Başkalarının yapacağı gibi dene

1. Uygulamada: **Ayarlar** → **Modlar ve temalar** → **Kurulu**. Sonuna adresi, `owner/repository`, yaz ve **Kur** düğmesine bas.
2. Kendi kopyanın `id` değeri aynıdır. Weavr onu değiştirmeden önce sorar.

Bu, depoda konu etiketi yokken de çalışır; bir etiketle ya da dalla da: `owner/repository@next`.

## Yeni sürüm

Depoya gönder (push). İnsanlar belli bir commit alır, listedekini. Yeni bir commit gönderince, `version` ne derse desin, onlara o önerilir ve **Güncelle** düğmesine basana kadar hiçbir şey değişmez. Yine de `version` değerini yükselt: insanlar onu okur.

Modun sakladıkları ve ayarları kalır. Yeni sürüm daha fazla izin isterse insanlar kabul edene kadar kapalı kalır.

## Aynı id iki kez

`id` yalnızca kendi deponda senindir. Başka biri aynısını kullanabilir. O zaman insanlar ikisini de, her birini sahibiyle görür.

## Geri çek

Konu etiketini kaldır ya da depoyu özel yap. Liste bir daha yapıldığında ondan çıkar. İnsanların kurduğu kopyalar bilgisayarlarında kalır.

## Sırada

- [Mod başvurusu](mod-reference.md)
