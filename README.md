<p align="center"><img src="assets/icon-256.png" width="96" alt="BatteryTray"></p>

<h1 align="center">BatteryTray</h1>

<p align="center">
Battery levels of your wireless mouse, keyboard and headset in the Windows system tray.<br>
No G Hub, iCUE, Synapse or GG needed.
</p>

<p align="center"><a href="#türkçe">Türkçe</a> · <a href="#english">English</a></p>

---

## English

BatteryTray is a small (~0.5 MB) tray app that shows the lowest battery level among your wireless devices as a coloured number. Right-click (or left-click) it to see every device.

- 🟢 above 50% · 🟠 21-50% · 🔴 20% or less, with a notification once per device
- Talks to the receivers directly, so vendor software does not need to be installed or running
- Rename any device (handy when a receiver only reports a product id)
- Keeps showing the last value for 2 hours when a device sleeps
- Optional start with Windows
- Turkish and English interface (follows the Windows display language)

### Supported devices

| Vendor | Devices | Status |
|---|---|---|
| **Bluetooth** | Anything whose percentage shows in Windows' Bluetooth settings (JBL, Anker Soundcore and most other headphones) | Tested |
| **Logitech** | Mice and keyboards on Unifying, Bolt and Lightspeed receivers (HID++ 2.0) | Tested |
| **Corsair** | Slipstream devices (Bragi protocol) and older wireless devices (NXP protocol) | Tested (Bragi) |
| **Razer** | ~90 wireless mice and keyboards (DeathAdder, Viper, Basilisk, Naga, BlackWidow, DeathStalker…) | Experimental |
| **HyperX** | Cloud II Wireless, Cloud III S Wireless, Cloud Alpha (2) Wireless, Cloud Flight | Experimental |
| **SteelSeries** | Arctis 1/7/7+/9/Pro Wireless, Arctis Nova 3P/5/7/7P/Pro, GameBuds | Experimental |
| **AirPods / Beats** | AirPods, AirPods Pro, AirPods Max, Powerbeats, Beats Flex/Solo/Studio, read from their Bluetooth LE broadcasts while paired with Windows | Experimental |
| **PlayStation** | DualShock 4, DualSense, DualSense Edge over USB; over Bluetooth while Steam or a game is using the controller | Experimental |
| **Xbox** | Xbox controllers via XInput (four coarse levels) | Experimental |
| **Glorious** | Model O / O 2 / O3 / D / D- / D 2 PRO / I / I 2 Wireless | Experimental |
| **Other USB devices** | Anything that reports its battery the standard HID way | Experimental |

*Experimental* means the code follows a protocol another project has verified, but nobody has tested it with BatteryTray yet. If you own one of these, please open an issue saying whether it works.

### Install

1. Download `batterytray.exe` from [Releases](../../releases).
2. Run it. The exe is not code-signed, so Windows SmartScreen may warn the first time: **More info → Run anyway**.
3. To start it with Windows, tick **Start with Windows** in its menu.

Settings and custom names live in `%APPDATA%\BatteryTray\config.json` (menu → *Open settings folder*):

```json
{
  "refresh_seconds": 60,
  "low_threshold": 20,
  "keep_hours": 2,
  "names": { "corsair:1b1c:2b11": "Keyboard" }
}
```

### Build from source

```sh
# Windows (MSVC): builds without the embedded icon
cargo build --release

# Windows or Linux with MinGW: embeds icon + manifest
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

### Adding a vendor or device

Each vendor is one file in [`src/devices/`](src/devices). A provider is a function
`fn read(api: &HidApi) -> (Vec<Battery>, ProviderStatus)` registered in `src/devices/mod.rs`.
For a new model of an existing vendor, usually a new entry in that file's device table is enough.
Pull requests are welcome, especially with a note on which hardware you tested.

### Credits

BatteryTray re-implements protocol knowledge documented by these projects. Thank you:

- [ckb-next](https://github.com/ckb-next/ckb-next): Corsair Bragi and NXP protocols
- [OpenRazer](https://github.com/openrazer/openrazer): Razer protocol and device list
- [HeadsetControl](https://github.com/Sapd/HeadsetControl): HyperX and SteelSeries headset protocols
- [Solaar](https://github.com/pwr-Solaar/Solaar): Logitech HID++
- [Linux kernel hid-playstation](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-playstation.c): DualShock 4 and DualSense report layout
- [glorious-ctl](https://github.com/louis4craft/glorious-ctl) and [glorious-indicator](https://github.com/ikajdan/glorious-indicator): Glorious battery protocol
- [furiousMAC continuity](https://github.com/furiousMAC/continuity) and [OpenPods](https://github.com/adolfintel/OpenPods): AirPods / Beats advertisement format

### License

GPL-3.0-or-later. See [LICENSE](LICENSE).

---

## Türkçe

BatteryTray, kablosuz cihazlarının en düşük pil seviyesini sistem tepsisinde renkli bir sayı olarak gösteren küçük (~0,5 MB) bir uygulama. Sağ ya da sol tıklayınca bütün cihazları görürsün.

- 🟢 %50 üstü · 🟠 %21-50 · 🔴 %20 ve altı, her cihaz için bir kez bildirim
- Alıcılarla doğrudan konuşur, üretici yazılımının kurulu ya da açık olması gerekmez
- Her cihaza isim verebilirsin (alıcı sadece model kodu gönderiyorsa işe yarar)
- Cihaz uykuya geçince son değeri 2 saat boyunca göstermeye devam eder
- İsteğe bağlı olarak Windows ile başlar
- Türkçe ve İngilizce arayüz (Windows'un görüntü diline göre)

### Desteklenen cihazlar

| Üretici | Cihazlar | Durum |
|---|---|---|
| **Bluetooth** | Windows'un Bluetooth ayarlarında yüzdesi görünen her cihaz (JBL, Anker Soundcore ve çoğu kulaklık) | Test edildi |
| **Logitech** | Unifying, Bolt ve Lightspeed alıcılı mouse ve klavyeler (HID++ 2.0) | Test edildi |
| **Corsair** | Slipstream cihazları (Bragi) ve eski kablosuz cihazlar (NXP) | Test edildi (Bragi) |
| **Razer** | ~90 kablosuz mouse ve klavye (DeathAdder, Viper, Basilisk, Naga, BlackWidow, DeathStalker…) | Deneysel |
| **HyperX** | Cloud II Wireless, Cloud III S Wireless, Cloud Alpha (2) Wireless, Cloud Flight | Deneysel |
| **SteelSeries** | Arctis 1/7/7+/9/Pro Wireless, Arctis Nova 3P/5/7/7P/Pro, GameBuds | Deneysel |
| **AirPods / Beats** | AirPods, AirPods Pro, AirPods Max, Powerbeats, Beats Flex/Solo/Studio; Windows ile eşleşmişken Bluetooth LE yayınlarından okunur | Deneysel |
| **PlayStation** | DualShock 4, DualSense, DualSense Edge USB ile; Bluetooth'ta Steam ya da bir oyun kolu kullanırken | Deneysel |
| **Xbox** | XInput üzerinden Xbox kolları (dört kaba seviye) | Deneysel |
| **Glorious** | Model O / O 2 / O3 / D / D- / D 2 PRO / I / I 2 Wireless | Deneysel |
| **Diğer USB cihazları** | Pilini standart HID yöntemiyle bildiren her cihaz | Deneysel |

*Deneysel*: Kod, başka bir projenin doğruladığı protokolü kullanıyor ama henüz kimse BatteryTray ile denemedi. Bu cihazlardan birine sahipsen, çalışıp çalışmadığını bir issue açarak bildirirsen çok yardımcı olur.

### Kurulum

1. [Releases](../../releases) sayfasından `batterytray.exe` dosyasını indir.
2. Çalıştır. Exe dijital olarak imzalı olmadığı için Windows SmartScreen ilk seferde uyarı verebilir: **Ek bilgi → Yine de çalıştır**.
3. Windows ile başlaması için menüden **Windows ile başlat**'ı işaretle.

Ayarlar ve verdiğin isimler `%APPDATA%\BatteryTray\config.json` dosyasında durur (menü → *Ayarlar klasörünü aç*). Dosyanın yapısı yukarıdaki İngilizce bölümde.

### Katkı

Her üretici [`src/devices/`](src/devices) içinde tek bir dosya. Var olan bir üreticinin yeni bir modeli için genelde o dosyadaki tabloya bir satır eklemek yetiyor. Pull request'ler memnuniyetle karşılanır, hangi cihazla test ettiğini yazarsan daha da iyi olur.

### Lisans

GPL-3.0-or-later. Teşekkürler bölümü ve ayrıntılar yukarıda.
