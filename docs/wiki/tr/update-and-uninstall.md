---
title: Güncelle ve kaldır
summary: Yeni sürümler nasıl gelir, nasıl kapatılır, yeniden başlatma neyi bitirir ve Weavr nasıl kaldırılır.
order: 4
group: Başlangıç
---

# Güncelle ve kaldır

## Güncellemeler kendiliğinden gelir

Weavr günde bir kez weavr.dev adresinde yeni sürüm arar. Varsa GitHub'a da sorar ve yeni sürümü ancak ikisi de aynı dosyayı gösteriyorsa kurar. İki yerden yalnızca birini değiştiren biri sana bu yolla başka bir program getiremez. Uygulama da aynı şekilde güncellenir.

Güncelleme hiçbir terminali bitirmez: çalışanlar eldeki sürümle sürer. Bir şey kurulamadıysa eldeki sürüm kalır. Hangi iletinin ne anlama geldiğini [sorun giderme](troubleshooting.md) sayfası söyler.

Yeni sürüm, Weavr yeniden başladıktan sonra kullanılır. Weavr yeniden başlatmayı önerir ve senin evetini bekler.

![Uygulamada yeni sürümün kurulduğunu söyleyen şerit; Sonra ve Weavr'ı yeniden aç düğmeleriyle](../pictures/new-version-tr.png)

### Şimdi bak ya da kapat

| | Uygulamada | Komutla |
| --- | --- | --- |
| Bak ve yeniyi kur | **Ayarlar** → **Güncellemeler** → **Güncellemeleri denetle** | `weavr update` |
| Yalnızca bak | | `weavr update --check` |
| Yalnızca sen isteyince kur | **Kendiliğinden güncelle** ayarını kapat | `weavr update --off` |
| Yeniden kendiliğinden | **Kendiliğinden güncelle** ayarını aç | `weavr update --on` |

Kapalıyken Weavr kendiliğinden ne weavr.dev'e ne GitHub'a sorar. Terminal arayüzünde aynısı **Ayarlar** → **Weavr** altındadır. Komutları Weavr dışındaki bir terminalde ver: Weavr'ın içinde `weavr update --check` dışındakiler reddedilir.

Weavr'ı en baştan günlük bakış olmadan kurmak için önce `WEAVR_NO_AUTO_UPDATE` değişkenini `1` yap: bkz. [kurulumun seçenekleri](install.md).

Hangi sürümün sende olduğu uygulamada **Ayarlar** → **Hakkında** sayfasında yazar. Komutla:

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

Weavr hâlâ kuruluyken, Weavr dışındaki bir terminalde bu ikisiyle başla:

```sh
weavr skill remove
weavr logout --all
```

İlki Weavr'ın [becerisini](coding-agents.md) ajanlarından kaldırır. İkincisi, hesabın varsa bu bilgisayarı üzerinde duran bütün hesaplardan çıkarır ve paylaşımlarını bitirir. Birini sunucuya bildiremezse o hesabın adını söyler: bilgisayarı orada çıkar. Bu bilgisayarın anahtarlarını da sisteminin güvenli deposundan siler. Weavr gittikten sonra bunu senin yerine kimse yapmaz.

Bir ajana [Weavr'ın araçlarını](coding-agents.md) kendin verdiysen o girdiyi ajanın ayarlarından çıkar.

### Windows, uygulamayla

1. Windows'un yüklü uygulamalar listesini aç ve Weavr'ı oradan kaldır.
2. O sırada çalışan terminaller varsa yerel servisin dosyası yerinde kalır. Terminaller bitince ya da Windows'u yeniden başlattıktan sonra `%LOCALAPPDATA%\Programs\weavr` klasörünü sil.

Uygulama, komut ve servis gider; açtıysan, oturum açınca Weavr'ı başlatan kayıt da gider. Çalışma alanların ve ayarların kalır.

Uygulama bu bilgisayara 1.0.54 sürümünden önce geldiyse kaldırma programı bu kaydı henüz bilmez. O zaman önce [ayarlardan](settings.md) **Oturum açınca Weavr'ın servisi başlasın** anahtarını kapat.

### Windows, yalnızca komut

Programları oraya elle koyduysan da böyledir:

1. Servisi durdur. Bu, Weavr'daki bütün terminalleri bitirir:

   ```sh
   weavr daemon stop
   ```

2. `%LOCALAPPDATA%\Programs\weavr` klasörünü sil.
3. Klasörü `Path` değişkeninden çıkar: Başlat menüsünde "Hesabınız için ortam değişkenlerini düzenleyin".

### Uygulamayla birlikte macOS

Yukarıdaki gibi beceriyi kaldır ve çıkış yap. Sonra bu satır uygulamayı, komutu, yerel servisi ve oturum açınca Weavr'ı başlatan kaydı kaldırır. Çalışma alanların ve ayarların kalır:

```sh
curl -fsSL https://weavr.dev/app-uninstall.sh | sh
```

Hâlâ çalışan bir şeyi bitirmez.

### Linux ve uygulamasız macOS

Bir kaldırma programı yoktur. Elle birkaç adım sürer:

1. Yukarıdaki gibi beceriyi kaldır ve çıkış yap.
2. Servisi durdur. Bu, Weavr'daki bütün terminalleri bitirir. Çalışan varsa Weavr önce sorar:

   ```sh
   weavr daemon stop
   ```

   Bundan sonra başka bir `weavr` komutu verme: çoğu servisi yeniden başlatır.

3. Kurulumun oraya koyduğu iki programı sil. `WEAVR_INSTALL_DIR` ile başka bir klasör seçtiysen oradadırlar:

   ```sh
   rm ~/.local/bin/weavr ~/.local/bin/weavr-core
   ```

4. PATH'ine `~/.local/bin` için yalnızca Weavr yüzünden bir satır eklediysen onu çıkar: `~/.profile` dosyasından, Mac'te `~/.zprofile` dosyasından. Başka programların da ona ihtiyacı olabilir.

Uygulama olmadan Weavr sistemle birlikte başlamaz, yani orada kapatacağın bir şey yoktur. Çalışma alanların ve ayarların kalır.

### Çalışma alanlarını ve ayarlarını da kaldır

Bunlar, hiçbir kaldırma işleminin dokunmadığı ayrı bir klasördedir. Yerini [Weavr'ın tuttuğu dosyalar](files.md) sayfası söyler. Onu ancak servis durduktan sonra sil.
