---
title: Tema yap
summary: Bütün pencerenin renklerini, yazı tipini ve düzenini değiştiren tek bir dosya.
order: 21
group: Kendine göre
---

# Tema yap

Tema, içinde tek dosya olan bir klasördür: `design.json`. Yalnızca veridir, içinde hiçbir şey çalışmaz. Dosyalarda temanın adı "design"dır.

## 1. Dosya

Uygulamada **Ayarlar** → **Modlar ve temalar** → **Kurulu** → **Klasörü aç**. Açılan `mods` klasörüdür. Yanında `designs` klasörü vardır; yoksa oluştur. Onun içinde `evening-shop` adında bir klasör, klasörde de `design.json` dosyasını oluştur:

```json
{
  "format": 1,
  "id": "evening-shop",
  "name": {"en": "Evening shop", "tr": "Akşam dükkânı"},
  "about": {"en": "Warm and dark, with some room between the panes.", "tr": "Sıcak ve koyu, paneller arasında biraz boşluk."},
  "version": "1.0.0",
  "author": "deniz",
  "look": "dark",
  "colours": {
    "dark": {
      "screen": "#14100c",
      "base": "#1a1510",
      "raised": "#211a13",
      "select": "#2e2519",
      "chosen": "#382d1f",
      "tab": "#17120d",
      "line": "#33291c",
      "border": "#8a7452",
      "text": "#f3e9da",
      "muted": "#bda988",
      "accent": "#f0b060",
      "on-fill": "#1a1006"
    }
  },
  "panes": {"gap": 6, "radius": 8}
}
```

`id`, klasörün adıyla aynı olmalıdır.

Şimdi ayarlar sayfasında temanın yanındaki **Kullan** düğmesine bas. Dosyada bir rengi değiştir ve kaydet, pencere hemen uyar.

![Bu sayfadaki temayla pencere: sıcak kahverengi, paneller arasında boşluk](../pictures/evening-shop-tr.png)

## 2. Alanlar

Yalnızca `format`, `id` ve `name` zorunludur. Yazmadığın, Weavr'daki gibi kalır.

| Alan | Nedir |
| --- | --- |
| `format` | `1` |
| `id`, `name`, `about`, `version`, `author` | [mod.json](mod-reference.md) dosyasındaki gibi |
| `look` | `dark` ya da `light`. Yazmazsan Windows'a uyar |
| `colours` | Bir grup `dark`, bir grup `light` için |
| `font` | Terminallerin yazı tipi, bilgisayarda kuruluysa |
| `column` | Sol sütun: `width` ve `true` ya da `false` olarak `shown` |
| `panes` | Panellerin arasındaki `gap`, en çok 32; köşelerinin `radius` değeri, en çok 24 |
| `panels` | Hangi modun nerede duracağı: `{"mod", "side", "size"}` listesi |

## 3. Renkler

`#rrggbb` biçiminde yazılır.

| Ad | Nerede |
| --- | --- |
| `screen` | Terminallerdeki yazının arkası |
| `base`, `raised` | Pencerenin arkası; üstünde duranların arkası |
| `select`, `chosen` | Farenin üzerinde olduğu; seçili olan |
| `tab`, `line`, `border` | Sekmeler, ince çizgiler, kenarlar |
| `text`, `muted` | Yazı; daha az önemli yazı |
| `accent`, `on-fill` | Düğmeler ve öne çıkanlar; böyle bir düğmenin üstündeki yazı |
| `working`, `warning`, `danger` | Ajan çalışıyor, sana ihtiyacı var, hata verdi |
| `ansi` | Terminaldeki programların kullandığı on altı rengin listesi |

**Weavr, yazıyı zor okunur yapan bir rengi kullanmaz.** Ayarlar sayfası onu temanın altında söyler, yerine alışılmış renk geçer. Paylaşılan terminalin işareti gibi birini koruyan işaretler gizlenemez.

Temanda yalnızca `dark` için renk varsa `look` alanını da `dark` yap.

## 4. Modlarla birlikte

Tema, modların nerede duracağını söyleyebilir:

```json
"panels": [{"mod": "agent-board", "side": "right", "size": 300}]
```

Bu, modu açmaz; onu kullanan kişi açar. Mod orada yoksa Weavr bunu söyler ve galeride bu `id` ile ne olduğunu gösterir. Modları temanın içindeki bir `mods` klasörüne de koyabilirsin. Temayla birlikte gelir, biri açana kadar kapalı kalırlar.

## Başkalarına bak

Weavr'ın kendi temaları örnektir: [Liman, Kâğıt ve Kontrol odası](https://github.com/weavr-dev/weavr-app/tree/main/gallery/designs).

## Sırada

- [Yayımla](publish.md)
