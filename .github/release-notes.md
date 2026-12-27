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
