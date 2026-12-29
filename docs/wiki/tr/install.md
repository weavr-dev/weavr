---
title: Weavr'ı kur
summary: Uygulamayı Windows'ta ve Mac'te kuran satır, Linux için olanı, Windows uyarırsa ne yapılır, indirdiğin dosyanın bizden olduğu nasıl anlaşılır.
order: 2
group: Başlangıç
---

# Weavr'ı kur

Weavr tek satırla kurulur. Hesap da yönetici yetkisi de istemez. İndirilen dosya, hiçbir şey değişmeden önce SHA-256 özetiyle doğrulanır.

- **Windows'ta ve Mac'te** masaüstü uygulamasını kur. `weavr` komutu da onunla gelir.
- **Linux için** henüz uygulama yok. Orada Weavr terminalde çalışır: aşağıdaki "Linux" başlığından devam et.

## Sistemin için ne var

| Sistem | Masaüstü uygulaması | `weavr` komutu |
| --- | --- | --- |
| Windows 10 ve 11, x86_64 | Var, erken sürüm | Var, uçtan uca denendi |
| Linux, x86_64 ve ARM64 | Henüz yok | Var, önizleme |
| macOS 11 ve sonrası, Intel ve Apple silicon | Var, yeni bir önizleme | Var, yeni bir önizleme |

ARM işlemcili Windows'ta aynı kurulum x86_64 programlarını getirir. Mac sürümleri ötekilerden biraz sonra gelebilir; hemen ardından yenisi çıkan bir sürümde hiç olmayabilir. O zaman kurulum, Mac'in için var olan en yenisini getirir.

## Windows

Bu satırı PowerShell'de ya da Komut İstemi'nde çalıştır:

```powershell
powershell -c "irm https://weavr.dev/app.ps1 | iex"
```

Bitince Başlat menüsünden Weavr'ı aç. Nasıl devam edeceğini [ilk on dakika](first-steps.md) gösterir.

Satır hepsini birlikte kurar: uygulamayı, `weavr` komutunu ve terminallerini çalışır tutan yerel servisi. Komut sende zaten varsa uygulamayı ekler, gerisini günceller.

Uygulamayı değil yalnızca komutu istiyorsan onun yerine bu satırı kullan. Sonra **yeni** bir terminal aç ve `weavr` yaz:

```powershell
powershell -c "irm https://weavr.dev/install.ps1 | iex"
```

Programlar `%LOCALAPPDATA%\Programs\weavr` klasörüne konur, bu klasör PATH'ine eklenir.

### Windows uyarır ya da engellerse

Weavr'ın programları henüz imzalı değil. Bu yüzden iki şey olabilir:

- Windows, uygulamayı ilk kez açmadan önce sorar.
- Microsoft Defender ya da başka bir virüs tarayıcısı kurulum satırını engeller, çünkü bu satır bir şey indirip çalıştırır.

Korumanı kapatma. Bunun yerine aşağıdaki gibi elle kur. Bir tarayıcı dosyaya zararlı yazılım derse izin verme: önce [GitHub'daki issue'lara](https://github.com/weavr-dev/weavr/issues) yaz, sürümü ve tarayıcının adını belirt.

### Elle kur

1. Windows zip dosyasını [kurulum sayfasından](https://weavr.dev/kurulum.html#windows) indir. SHA-256 özeti de o sayfadadır.
2. Dosyayı doğrula. Bu komut aynı özeti yazmalı:

   ```powershell
   certutil -hashfile file.zip SHA256
   ```

   Bunun ne gösterdiği ve dosyayı kimin derlediğinin nasıl denetleneceği aşağıda, "İndirdiğin dosya gerçekten bizden mi?" başlığındadır.

3. Dosyaya sağ tıkla ve hepsini ayıkla.
4. İki programı da, `weavr.exe` ve `weavr-core.exe`, `%LOCALAPPDATA%\Programs\weavr` klasörüne koy. İkisi birbirine aittir: biri olmadan öteki çalışmaz.
5. Uygulama için onun zip dosyasını da [uygulamanın sürümlerinden](https://github.com/weavr-dev/weavr-app/releases) indir. Özeti yanındaki `.sha256` dosyasındadır; aynı şekilde doğrula. `weavr-app.exe` programını aynı klasöre koy ve oradan aç. Başlat menüsündeki girdi yalnızca yukarıdaki satırla gelir.
6. Komut için Başlat menüsünde "Hesabınız için ortam değişkenlerini düzenleyin"i aç, bu klasörü `Path` değişkenine ekle.
7. Yeni bir terminal aç ve dene:

   ```sh
   weavr --version
   ```

## Linux

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

Bitince projenin klasöründe `weavr` yaz.

İki program `~/.local/bin` klasörüne konur, kök yetkisi istemez. Bu klasör PATH'inde değilse kurulum onu ekleyen satırı yazar. `curl` ya da `wget`, bir de `sha256sum` ya da `shasum` gerekir.

## macOS

Bu satırı Terminal programında çalıştır:

```sh
curl -fsSL https://weavr.dev/app.sh | sh
```

Hem Intel hem Apple silicon Mac'ler için uygulamayı, `weavr` komutunu ve yerel servisi getirir. Sonra Weavr'ı Spotlight ile aç (`Cmd+Boşluk`). Uygulama, ana klasöründeki Applications klasöründedir.

Mac uygulaması bir önizlemedir: her sürüm çıkmadan önce bir Mac'te açılıp bakılır, ama onunla çalışan kişi henüz az. Çalışmayan bir şey görürsen [bize yaz](https://github.com/weavr-dev/weavr-app/issues).

macOS, Weavr'ın Belgeler, Masaüstü ya da İndirilenler klasörünü okuyup okuyamayacağını sorabilir. Bunu terminallerinden birindeki bir program orayı okuyunca yapar; bir güncellemeden sonra yeniden sorabilir.

Uygulama olmadan yalnızca komut:

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

Bu sürümler yenidir; Apple geliştirici sertifikasıyla imzalı değildir ve Apple'ın onayından (notarization) geçmemiştir. Bu yüzden macOS tarayıcıyla indirdiğin bir kopyayı açmaz. Onun yerine yukarıdaki satırları kullan. Weavr'ı kendin derlemek istersen: [kaynaktan](https://github.com/weavr-dev/weavr#build-from-source).

Programlar Linux'taki gibi `~/.local/bin` klasörüne konur. Yeni bir terminal `weavr` komutunu bulamıyorsa bu klasörü PATH'ine ekle. Mac'in alışılmış kabuğu zsh `~/.zprofile` dosyasını okur, `~/.profile` dosyasını okumaz. zsh için satır şudur:

```sh
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zprofile
```

## Kurulumun seçenekleri

Kurulumu çalıştırmadan önce şu değişkenlerden birini ayarla:

| Değişken | Ne yapar |
| --- | --- |
| `WEAVR_VERSION` | En yenisini değil, bu sürümü kurar. Uygulama için geçerli değildir, o hep en yeni sürümüyle gelir |
| `WEAVR_INSTALL_DIR` | Programları bu klasöre koyar |
| `WEAVR_NO_MODIFY_PATH` | Değeri `1` olunca PATH'ine dokunmaz (Windows) |
| `WEAVR_NO_AUTO_UPDATE` | Değeri `1` olunca [günde bir kez yeni sürüme bakmayı](update-and-uninstall.md) kapatır, uygulama için de |

PowerShell'de, kuran satırdan önce:

```powershell
$env:WEAVR_NO_AUTO_UPDATE = "1"
```

Linux ve macOS'ta aynı satırda:

```sh
curl -fsSL https://weavr.dev/install.sh | WEAVR_NO_AUTO_UPDATE=1 sh
```

Weavr dışındaki bir terminalden kur. İçeride günlük bakış açık kalır, kurulum da bunu söyler.

### Belli bir sürüm

1.0.38'den başlayarak her sürüm, içinde ne değiştiğiyle birlikte [sürümler sayfasında](https://github.com/weavr-dev/weavr/releases) kalır. Oradaki `edge` girdisi en yeni sürümün aynısıdır.

Birini kurmak için PowerShell'de:

```powershell
$env:WEAVR_VERSION = "1.0.38"
irm https://weavr.dev/install.ps1 | iex
```

Linux ve macOS'ta:

```sh
curl -fsSL https://weavr.dev/install.sh | WEAVR_VERSION=1.0.38 sh
```

Yeni çıkan bir sürümü kurulumun bulması birkaç saat sürebilir.

Weavr sonraki sürümlere kendiliğinden geçer. Bu sürümde kalsın istiyorsan bunu kapat:

```sh
weavr update --off
```

## İndirdiğin dosya gerçekten bizden mi?

Kurulum SHA-256 özetini kendisi karşılaştırır. Sonraki bir güncelleme onu [iki yerde](update-and-uninstall.md) karşılaştırır. Elle indirdiğin bir dosyayı kendin denetle.

**Yayımlandığı gibi mi geldi?** Dosyanın özetini yazdır. Windows'ta:

```powershell
certutil -hashfile file.zip SHA256
```

Linux'ta:

```sh
sha256sum file.tar.gz
```

macOS'ta:

```sh
shasum -a 256 file.tar.gz
```

GitHub'ın [sürümler sayfasında](https://github.com/weavr-dev/weavr/releases) dosyanın yanında gösterdiğiyle aynı olmalı; uygulamanınki [ayrı bir sayfadadır](https://github.com/weavr-dev/weavr-app/releases). Komutun Windows dosyasının özeti [kurulum sayfasında](https://weavr.dev/kurulum.html) da yazar; ikisi de aynı olmalı. Bir şey farklıysa dosyayı kullanma. Bu, bozulmuş ya da değiştirilmiş bir dosyayı ortaya çıkarır. Onu kimin derlediğini söylemez.

**Weavr'ın kaynağından mı derlendi?** GitHub bunu komut ve servisi için 1.0.38'den, masaüstü uygulaması için 1.0.13'ten beri kaydeder. Kaydı GitHub'ın komut satırı programı `gh` denetler. Ayrı bir programdır ve GitHub'a bir kez giriş yapmanı ister:

```sh
gh auth login
gh attestation verify weavr-1.0.38-linux-x86_64.tar.gz --repo weavr-dev/weavr
```

Uygulama ayrı bir depodan gelir, bu yüzden son sözcük değişir:

```powershell
gh attestation verify weavr-app-1.0.13-windows-x86_64.zip --repo weavr-dev/weavr-app
```

Dosyayı indirdiğin adıyla yaz. "Verification succeeded" çıkarsa tam bu dosya herkese açık o deponun bir iş akışından çıkmıştır. Başka her sonuç, yalnızca `HTTP 404` yazsa bile, kanıtlanmadığı anlamına gelir.

Bu, Windows için bir imza değildir; Windows sormaya devam eder.

## Sırada

- [İlk on dakika](first-steps.md)
- [Güncelle ve kaldır](update-and-uninstall.md)
- [Bir şey çalışmazsa](troubleshooting.md)
