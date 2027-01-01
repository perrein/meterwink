## What is new

**In short:** a new model reads the digits better, above all on the ESP32-CAM, and choosing your own Wi-Fi network again can no longer lock you out of the settings. Your settings, your history and your networks stay as they are.

### Digits that are read better

- **Wink Digits v1.4** takes the place of v1.2, as the first of the two models that read each digit. It also learned from thousands of photos of real water meters, and from images without any digit.
- **Fewer digits left unread, and fewer wrong ones.** On 12,400 digits of water meters kept aside for the test:

| Board | Wrong, before | Wrong, now | Not read, before | Not read, now |
|---|---|---|---|---|
| ESP32-S3 | 16 | 15 | 190 | 138 |
| ESP32-CAM | 61 | 27 | 375 | 169 |

- **Fewer false digits.** An edge, a stain or a badly placed frame is less often taken for a digit.
- The firmware keeps its size, and a reading takes as long as before.

**Nothing to do:** a device that uses v1.2 takes v1.4 by itself at the update. The models that you chose yourself stay. To use the new one on a device without v1.2, open the Device page, "Meter and values", "Advanced settings", "Other models", then "Back to the default models".

### Corrected

- While the settings were locked, choosing the network in use again could keep you locked out for good. It no longer does.
- A Wi-Fi cut of a moment no longer makes the device believe that it left your network.
- A network given through the USB cable counts as one of yours.
- The page of a locked device now tells why choosing the same network again opens nothing, and leaves that network out of the list.

## Installing

- **A new board:** open the [installation page](https://perrein.github.io/meterwink/) in Chrome, Edge or Opera on a computer, and plug the board in with a USB cable. The page finds which board it is and takes the right files below: nothing has to be downloaded by hand.
- **A board that already runs MeterWink:** nothing to do. It finds this version by itself and offers it in its Device page, under "Update".

## What the files are

A board needs three things in its memory. Only the firmware changes from one version to the next.

| File | What it is | When it is written |
|---|---|---|
| `<chip>-firmware.bin` | MeterWink itself | The first time, and at each update |
| `<chip>-<size>mb-bootloader.bin` | The small program that starts the chip, then starts the firmware | Only the first time |
| `<chip>-<size>mb-partitions.bin` | The map of the memory: where the firmware, its spare copy for updates, the settings and the stored readings are | Only the first time |
| `release.json` | The version, the signature of each firmware, and where each file goes. Read by the devices and by the installation page | |
| `licences.txt` | The licences of what the firmware contains | |

`<chip>` is the processor of the board, and `<size>` the size of its flash memory:

| Board | Chip | Flash | Files |
|---|---|---|---|
| ESP32-CAM | `esp32` | 4 MB | `esp32-firmware.bin`, `esp32-4mb-bootloader.bin`, `esp32-4mb-partitions.bin` |
| ESP32-S3 with 8 MB | `esp32s3` | 8 MB | `esp32s3-firmware.bin`, `esp32s3-8mb-bootloader.bin`, `esp32s3-8mb-partitions.bin` |
| ESP32-S3 with 16 MB | `esp32s3` | 16 MB | `esp32s3-firmware.bin`, `esp32s3-16mb-bootloader.bin`, `esp32s3-16mb-partitions.bin` |

The firmware is the same for both sizes of the ESP32-S3: only the map of the memory, and the size written in the bootloader, differ.

To update a board by hand, in its Device page, "Update", choose `<chip>-firmware.bin` only. The bootloader and the partitions are never written again.

Each firmware is signed: a device only installs by itself one that has the signature of the project.
