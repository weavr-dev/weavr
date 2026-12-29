---
title: Ekipler
summary: Ekip kur, davet et; roller neye izin verir ve biri ayrılınca ne olur.
order: 14
group: Birlikte
---

# Ekipler

Ekipte birbirinizle terminal paylaşabilir, birbirinizin ajanlarına sorabilir, bir kişiye bir terminali canlı izletebilir ve mesaj yazabilirsiniz. **Ekipte olmak tek başına hiçbir şey paylaşmaz.** Herkes kendi terminallerine kendi karar verir: bkz. [paylaşım](sharing.md).

Önce bir [hesap](account.md) gerekir.

## Ekip kur

- **Uygulama:** **Ayarlar** → **Ekip** → **Ekip kur…**
- **Terminal arayüzü:** `Ctrl+B`, sonra `t`.
- **Komut**, Weavr dışındaki bir terminalde:

  ```sh
  weavr team create "Shop"
  ```

Sahibi sen olursun.

## Birini davet et

Uygulamada **Ayarlar** → **Ekip** → **Ekip arkadaşı davet et…** seç ve kişinin GitHub adını yaz. Terminal arayüzünde de aynı sözcükler vardır. Bir bağlantı alırsın; onu kendin gönder. Bir kez, yalnızca o kişi için ve sınırlı bir süre çalışır.

Komutla:

```sh
weavr team invite @elif
```

Adını bilmiyorsan alanı boş bırak. Komutla:

```sh
weavr team invite --open
```

Bu bağlantı, **onu ilk kullanan kişi** için bir kez çalışır. Yalnızca başkasının okuyamayacağı bir yoldan gönder.

Uygulama henüz kullanılmamış davetleri listelemez. Onlara komutla bakar, birini komutla iptal edersin:

```sh
weavr team invites
weavr team uninvite <KİMLİK>
```

## Katıl

Uygulamada **Ayarlar** → **Ekip** → **Davetle katıl…** seç, sana gönderilen bağlantıyı ya da içindeki kodu yaz. Komutla:

```sh
weavr team join <KOD>
```

## Roller neye izin verir

| | Sahip | Yönetici | Üye |
| --- | --- | --- | --- |
| Üyeleri görmek | Evet | Evet | Evet |
| Davet etmek, daveti iptal etmek | Evet | Evet | Hayır |
| Üye çıkarmak | Evet | Evet, ama sahibi değil | Hayır |
| Rol değiştirmek | Evet | Hayır | Hayır |
| Ekibi yeniden adlandırmak ya da silmek | Evet | Hayır | Hayır |
| Başkasını sahip yapmak | Evet | Hayır | Hayır |

Rol yalnızca ekibi yönetmek içindir. Sen paylaşmadıkça **sahip ya da yönetici terminallerini göremez**.

Uygulama üyeleri ve rollerini **Ayarlar** → **Ekip** altında gösterir. Rolleri değiştirmez, bunun için komut vardır:

```sh
weavr team members
weavr team role @elif admin
```

## Birden çok ekip

Birden çok ekipte olabilirsin. Biri etkin olandır: komutlar ve pencereler o ekip içindir. Uygulamada ötekiler **Ayarlar** → **Ekip** altında durur; istediğinin yanındaki **Kullan** düğmesine bas. Komutla:

```sh
weavr teams
weavr team use Shop
```

Tek bir komut için başka bir ekibi `--team` ile söyleyebilirsin.

## Ayrıl, çıkar, sil

Uygulamada bunların düğmesi yok. Komutları Weavr dışındaki bir terminalde ver.

| Komut | Ne olur |
| --- | --- |
| `weavr team leave` | Ayrılırsın. Orada paylaştıkların ve seninle paylaşılanlar biter |
| `weavr team remove @elif` | Aynısı, başka biri için |
| `weavr team transfer @elif` | Elif sahip olur, sen yönetici olarak kalırsın |
| `weavr team delete` | Ekip herkes için silinir. Adını yazman gerekir |

Tek sahip ayrılamaz. Önce ekibi devret ya da sil.

Birine ulaşmış yanıtlar geri alınamaz.

## Sırada

- [Paylaşım](sharing.md)
- [Sorular ve yanıtlar](questions.md)
- [Ekip mesajları](team-messages.md)
