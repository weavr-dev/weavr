---
title: Hesap ve giriş
summary: Hesap ne işe yarar, nasıl giriş ve çıkış yapılır, kullanıcı nasıl değiştirilir, bilgisayarların nasıl yönetilir.
order: 12
group: Birlikte
---

# Hesap ve giriş

Kendi terminallerin ve ajanların için hesap gerekmez. Hesap iki şey içindir:

- [ekiple çalışmak](teams.md)
- [terminallerin kendi tarayıcında](browser.md)

Giriş yapmak tek başına hiçbir şey paylaşmaz.

## Giriş yap

GitHub ile giriş yaparsın. Weavr GitHub parolanı asla sormaz.

- **Uygulama:** **Ayarlar** → **Ekip** → **GitHub ile giriş yap**.
- **Terminal arayüzü:** `Ctrl+B`, sonra `t`, sonra **GitHub ile bağlan**.
- **Komut**, Weavr dışındaki bir terminalde:

  ```sh
  weavr login
  ```

Weavr bir adres ve bir kod gösterir. Adresi tarayıcında aç, kodu yaz ve onayla. Bilgisayar artık hesabındadır; adını değiştirebilirsin.

<!-- picture: Uygulamanın Ekip sayfasında GitHub'a yazılacak kod -->

Her şey bağlı mı?

```sh
weavr whoami
weavr status
```

Bağlantı koparsa yalnızca ekibe ulaşamazsın. Terminallerin etkilenmez.

## Çıkış yap

- **Uygulama:** **Ayarlar** → **Ekip** → **Çıkış yap**.
- **Komut**, Weavr dışındaki bir terminalde:

  ```sh
  weavr logout
  ```

Bu bilgisayar hesaptan çıkar. Buradan paylaştığın her şey biter; eşleştirdiğin tarayıcılarla birlikte uzaktan erişim de. Terminallerin sürer.

## Kullanıcı değiştir

İki GitHub hesabı mı kullanıyorsun, ya da bilgisayarı başka biri mi devralıyor? Uygulamanın **Ekip** sayfasında ya da terminal arayüzünün ekip penceresinde **Kullanıcı değiştir…** seçeneğine bas.

Öteki hesap onaylanana kadar şu anki hesap açık kalır. Yarıda bırakırsan hiçbir şey değişmemiş olur.

| Bu bilgisayarda biter | Kalır |
| --- | --- |
| Ekip arkadaşlarınla bütün paylaşımların | Terminaller ve ajanlar |
| Açık kalan sorular: onların soruları ve seninkilerin yanıtları | Çalışma alanları ve ayarlar |
| Eşleştirdiğin tarayıcılarla birlikte uzaktan erişim | Ekip komutları, mesajlar ve eski sorular |

Mesajlar ve eski sorular, geldikleri hesaba aittir. O hesapla burada yeniden giriş yapılınca yeniden gösterilirler.

GitHub, tarayıcında hangi hesap açıksa onunla onaylar. O yanlış hesapsa önce github.com'a git, resmine, sonra "Switch account" ve "Add account" seçeneklerine bas. Ya da sayfayı gizli pencerede aç.

Komutla iki adım sürer: `weavr logout`, sonra `weavr login`.

## Bilgisayarların

Giriş yaptığın her bilgisayar hesabında durur.

```sh
weavr devices
weavr devices rename office office-pc
weavr devices remove old-laptop
```

Kaybettiğin ya da artık kullanmadığın bilgisayarı çıkar. Bağlantısı hemen kesilir, oradan paylaşılanlar biter. Bunu bilgisayarlarının herhangi birinden ya da tarayıcında app.weavr.dev adresinden yapabilirsin.

## Sırada

- [Ekipler](teams.md)
- [Sunucu ne görür](what-the-server-sees.md)
