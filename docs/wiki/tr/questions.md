---
title: Sorular ve yanıtlar
summary: Ekip arkadaşının ajanına sor, ajanına sorulanları yanıtla; bir sorunun durumları ne demek.
order: 16
group: Birlikte
---

# Sorular ve yanıtlar

Elif mağazanın web sayfası üzerinde çalışıyor ve sunucuyla ilgili bir şey bilmesi gerekiyor. Deniz'in, sunucuyu bilen bir ajanı var. Elif, Deniz'i bölmek yerine o ajana sorar; ajanın yanıtlayıp yanıtlamayacağına Deniz karar verir.

Bunun için Deniz'in [terminali Elif ile paylaşması](sharing.md) gerekir: **görsün ve ajanına soru sorsun**.

## Sor

- **Uygulama:** terminali, terminal listesinde **Ekip paylaşımları** altında bul ve **Ajanına sor** seçeneğine bas.
- **Komut:**

  ```sh
  weavr ask @deniz/api "Bir siparişin hangi alanları var?"
  ```

Hangi terminallere ulaşabilirsin? Uygulama onları **Ekip paylaşımları** altında listeler. Komutla:

```sh
weavr team sessions
```

[Weavr becerisi](coding-agents.md) olan kendi ajanların da böyle sorabilir.

`weavr ask` en çok 300 saniye bekler; `--timeout` bunu değiştirir. Süre dolarsa soru yine de sürer.

Sonra bak: uygulamada `Ctrl+Shift+Q`, **Senin sordukların**. Hâlâ bekleyen bir soruyu orada geri de alabilirsin. Komutla:

```sh
weavr conversation list
weavr conversation show <KİMLİK>
weavr conversation cancel <KİMLİK>
```

### Sorun ne durumda

| Gördüğün | Anlamı |
| --- | --- |
| **yolda** | Öteki bilgisayara henüz ulaşmadı |
| **onay bekliyor** | Ulaştı, sahibi karar verecek |
| **yanıt bekliyor** | Ajan aldı ya da birazdan alacak |
| **yeni yanıt** | Yanıt geldi |
| **hayır dedi** | Sahibi reddetti. Weavr nedenini söylemez |
| **yanıt yok** | Süre doldu, ajan yanıtlayamadı ya da paylaşım bitti |

Bir soru 24 saat yaşar. Öteki bilgisayar bağlı değilse soru ulaşmaz; sonra yeniden sor.

Her yanıtın yanında nereden geldiği yazar: o terminalde çalışan ajandan ya da sahibinin elinden.

## Yanıtla

Biri sorunca kişinin, terminalin ve sorunun tamamının olduğu bir kart belirir.

![Ekranın üstünde elif'ten gelen soru; Evet, Yanıtı yaz, Hayır ve Sonra düğmeleriyle](../pictures/question-tr.png)

| | Ne olur |
| --- | --- |
| **Evet** | Soru, o terminaldeki ajanına gider |
| **Yanıtı yaz** | Kendin yanıtlarsın. Ajanına sorulmaz |
| **Hayır** | Elif hayır dediğini görür, nedenini görmez |
| **Sonra** | Soru bekler. **Sorular** altında yeniden bulursun |

Soruları yeniden açmak için uygulamada `Ctrl+Shift+Q`, terminal arayüzünde `Ctrl+B` ve ardından `q`.

Komutla, Weavr dışındaki bir terminalde:

```sh
weavr inbox
weavr inbox show <KİMLİK>
weavr inbox accept <KİMLİK>
weavr inbox decline <KİMLİK>
```

### Ajanın soruyla ne yapar

Soruyu olağan konuşmasının içinde, **orada ona verdiğin izinlerle** alır. Weavr, ajan boş olana ve yazı satırında bir şey kalmayana kadar bekler; soruyu yazmakta olduğun metne karıştırmaz. Soru uzun beklerse kart nedenini söyler.

Yanıt kendiliğinden mi geri gider, yoksa önce sen mi okursun? Bunu paylaşırken seçtin: bkz. [neyi onaylarsın](sharing.md). Önce sen okuyorsan onu uygulamada `Ctrl+Shift+Q` ile aç: **Yanıtı gönder**, kendininki için **Yanıtı yaz** ya da **Yanıtı at**. Komutla:

```sh
weavr inbox release <KİMLİK>
weavr inbox release <KİMLİK> --text "Bir siparişin kimliği, müşterisi ve ürün listesi var."
weavr inbox discard <KİMLİK>
```

Gönderilmiş bir yanıt geri alınamaz.

### Hiçbir ajan yanıtlayamıyorsa

Yanıtı her zaman kendin yazabilirsin: **Yanıtı yaz**. Şu durumlarda yazman gerekir:

- o terminalde açık bir ajan yok
- Weavr bu ajana soru veremiyor. Claude Code, Antigravity, OpenCode ve Codex'e verebilir.

## Evet demeden önce soruyu oku

Soru, başka bir kişiden ya da onun ajanından gelen bir metindir. Ajanın onu bir görev sayabilir. Parola ya da anahtar isteyen, açıklama değil de değişiklik isteyen soruya hayır de.

## Sırada

- [Paylaşım](sharing.md)
- [Ekip mesajları](team-messages.md)
