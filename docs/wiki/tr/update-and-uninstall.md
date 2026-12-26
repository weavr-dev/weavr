---
title: Güncelle ve kaldır
summary: Yeni sürümler nasıl gelir, nasıl kapatılır, yeniden başlatma neyi bitirir ve Weavr nasıl kaldırılır.
order: 4
group: Başlangıç
---

# Güncelle ve kaldır

## Güncellemeler kendiliğinden gelir

Weavr günde bir kez weavr.dev adresinde yeni sürüm arar ve onu kurar. Güncelleme hiçbir terminali bitirmez: çalışanlar eldeki sürümle sürer.

Yeni sürüm, Weavr yeniden başladıktan sonra kullanılır. Weavr yeniden başlatmayı önerir ve senin evetini bekler.

<!-- picture: Uygulamada yeni sürümün kurulduğunu söyleyen şerit ve yeniden açma düğmesi -->

### Şimdi bak ya da kapat

| | Uygulamada | Komutla |
| --- | --- | --- |
| Bak ve yeniyi kur | **Ayarlar** → **Güncellemeler** → **Güncellemeleri denetle** | `weavr update` |
| Yalnızca bak | | `weavr update --check` |
| Yalnızca sen isteyince kur | **Kendiliğinden güncelle** ayarını kapat | `weavr update --off` |
| Yeniden kendiliğinden | **Kendiliğinden güncelle** ayarını aç | `weavr update --on` |

Terminal arayüzünde aynısı **Ayarlar** → **Weavr** altındadır. Komutları Weavr dışındaki bir terminalde ver: Weavr'ın içinde `weavr update --check` dışındakiler reddedilir.

Weavr'ı en baştan günlük bakış olmadan kurmak için önce `WEAVR_NO_AUTO_UPDATE` değişkenini `1` yap: bkz. [kurulumun seçenekleri](install.md).

Hangi sürüm sende:

```sh
weavr --version
```

### Bazı kopyalar kendini güncellemez

- Kaynaktan derlediğin Weavr: yeniden derle.
- Bir paket yöneticisinin kurduğu Weavr: orada güncelle.

## Yeniden başlatma ne yapar

Weavr'ı yeniden başlatmak terminallerinde çalışanları bitirir ve yeni sürümü açar. Sonra:

- ajanlar ve kabuklar her çalışma alanında kendiliğinden yeniden başlar
- Claude Code konuşmasına devam eder; öteki araçlar yeni bir konuşmayla başlar
- kabuk kendi klasöründe geri gelir; içinde çalışan komut yeniden çalıştırılmaz
- öteki programlar geri gelmez

Windows'ta bir Weavr terminalinin **içinden** açtığın, kendi penceresi olan programlar da, örneğin bir düzenleyici, kapanır. Açık kalması gerekenleri Başlat menüsünden aç.

Weavr hiçbir şey bitmeden önce neyin süreceğini, neyin sürmeyeceğini söyler.

## Kaldır

Önce bunların da gidip gitmeyeceğine karar ver:

```sh
weavr skill remove
weavr logout
```

İlki Weavr'ın [becerisini](coding-agents.md) ajanlarından kaldırır. İkincisi, hesabın varsa bu bilgisayarı hesabından çıkarır. İkisini de Weavr hâlâ kuruluyken, Weavr dışındaki bir terminalde yap.

### Windows, uygulamayla

1. Windows'un yüklü uygulamalar listesini aç ve Weavr'ı oradan kaldır.
2. O sırada çalışan terminaller varsa yerel servisin dosyası yerinde kalır. Terminaller bitince ya da Windows'u yeniden başlattıktan sonra `%LOCALAPPDATA%\Programs\weavr` klasörünü sil.

Uygulama, komut ve servis gider. Çalışma alanların ve ayarların kalır.

### Windows, yalnızca komut

1. Servisi durdur. Bu, Weavr'daki bütün terminalleri bitirir:

   ```sh
   weavr daemon stop
   ```

2. `%LOCALAPPDATA%\Programs\weavr` klasörünü sil.
3. Klasörü `Path` değişkeninden çıkar: Başlat menüsünde "Hesabınız için ortam değişkenlerini düzenleyin".

### Linux ve macOS

1. Servisi durdur. Bu, Weavr'daki bütün terminalleri bitirir:

   ```sh
   weavr daemon stop
   ```

2. Kurulumun oraya koyduğu iki programı sil:

   ```sh
   rm ~/.local/bin/weavr ~/.local/bin/weavr-core
   ```

### Çalışma alanlarını ve ayarlarını da kaldır

Bunlar, hiçbir kaldırma işleminin dokunmadığı ayrı bir klasördedir. Yerini [Weavr'ın tuttuğu dosyalar](files.md) sayfası söyler. Onu ancak servis durduktan sonra sil.
