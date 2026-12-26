---
title: Weavr'ı kur
summary: Windows, Linux ve macOS için ne var, hangi satır kurar, Windows uyarırsa ne yapılır.
order: 2
group: Başlangıç
---

# Weavr'ı kur

Weavr tek satırla kurulur. Hesap da yönetici yetkisi de istemez. İndirilen dosya, hiçbir şey değişmeden önce SHA-256 özetiyle doğrulanır.

## Sistemin için ne var

| Sistem | `weavr` komutu | Masaüstü uygulaması |
| --- | --- | --- |
| Windows 10 ve 11, x86_64 | Var, uçtan uca denendi | Var, erken sürüm |
| Linux, x86_64 ve ARM64 | Var, önizleme | Henüz yok |
| macOS, Intel ve Apple silicon | Var, yeni bir önizleme | Henüz yok |

ARM işlemcili Windows'ta aynı kurulum x86_64 programlarını getirir. Apple silicon sürümü ötekilerden biraz sonra gelebilir.

## Windows

İki satır da PowerShell'de ve Komut İstemi'nde çalışır.

Masaüstü uygulamasıyla:

```powershell
powershell -c "irm https://weavr.dev/app.ps1 | iex"
```

Yalnızca komut:

```powershell
powershell -c "irm https://weavr.dev/install.ps1 | iex"
```

Bitince **yeni** bir terminal aç ve `weavr` yaz; uygulamayı da kurduysan Başlat menüsünden Weavr'ı aç. Komut sende zaten varsa ilk satır uygulamayı ekler, gerisini günceller.

Programlar `%LOCALAPPDATA%\Programs\weavr` klasörüne konur, bu klasör PATH'ine eklenir.

### Windows uyarır ya da engellerse

Weavr'ın programları henüz imzalı değil. Bu yüzden iki şey olabilir:

- Windows, uygulamayı ilk kez açmadan önce sorar.
- Microsoft Defender ya da başka bir virüs tarayıcısı yukarıdaki satırı engeller, çünkü satır bir şey indirip çalıştırır.

Korumanı kapatma. Bunun yerine aşağıdaki gibi elle kur. Bir tarayıcı dosyaya zararlı yazılım derse izin verme: önce [GitHub'daki issue'lara](https://github.com/weavr-dev/weavr/issues) yaz, sürümü ve tarayıcının adını belirt.

### Elle kur

1. Windows zip dosyasını [kurulum sayfasından](https://weavr.dev/kurulum.html#windows) indir. SHA-256 özeti de o sayfadadır.
2. Dosyayı doğrula. Bu komut aynı özeti yazmalı:

   ```powershell
   certutil -hashfile file.zip SHA256
   ```

   Bunun neyi kanıtladığı, neyi kanıtlamadığı: [indirdiğin dosya gerçekten bizden mi?](https://weavr.dev/kurulum.html#genuine)

3. Dosyaya sağ tıkla ve hepsini ayıkla.
4. İki programı da, `weavr.exe` ve `weavr-core.exe`, `%LOCALAPPDATA%\Programs\weavr` klasörüne koy. İkisi birbirine aittir: biri olmadan öteki çalışmaz.
5. Başlat menüsünde "Hesabınız için ortam değişkenlerini düzenleyin"i aç, bu klasörü `Path` değişkenine ekle.
6. Yeni bir terminal aç ve dene:

   ```sh
   weavr --version
   ```

## Linux

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

İki program `~/.local/bin` klasörüne konur, kök yetkisi istemez. Bu klasör PATH'inde değilse kurulum onu ekleyen satırı yazar. `curl` ya da `wget`, bir de `sha256sum` ya da `shasum` gerekir.

## macOS

Linux'takiyle aynı satır:

```sh
curl -fsSL https://weavr.dev/install.sh | sh
```

Bu sürümler yenidir. Apple'ın onayından (notarization) geçmemişlerdir; tarayıcıyla indirdiğin bir kopyada macOS uyarabilir. [Weavr'ı kaynaktan derleyebilirsin](https://github.com/weavr-dev/weavr#build-from-source) de.

## Kurulumun seçenekleri

Kurulumu çalıştırmadan önce şu değişkenlerden birini ayarla:

| Değişken | Ne yapar |
| --- | --- |
| `WEAVR_VERSION` | En yenisini değil, bu sürümü kurar |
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

## Sırada

- [İlk on dakika](first-steps.md)
- [Güncelle ve kaldır](update-and-uninstall.md)
- [Bir şey çalışmazsa](troubleshooting.md)
