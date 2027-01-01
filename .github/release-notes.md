## What is new

**In short:** the device comes back sooner after a Wi-Fi cut, and a typing mistake on a locked device no longer erases your Wi-Fi password. Your settings, your history and your networks stay as they are.

### After a Wi-Fi cut

- **Tried more often:** the device tries your network again every 5 seconds, where it waited up to 15.
- **Never stuck:** after 2 minutes without a network, the device restarts, which also cures a Wi-Fi that hangs. If none of your networks is there then, it creates `Meter`. Before, `Meter` could fail to appear.
- **Easier to understand:** the log tells why each network was not joined, such as a password refused or a network not found.

### While the settings are locked

- **Your networks stay.** A network given on a locked device comes after yours, and never replaces one. If it has the same name and another password, the device tries both and keeps the one that works. Before, a password typed wrong took the place of the right one.
- **Nothing about your use is shown.** Someone near the device no longer sees the value of the meter, and cannot change a clock that is right.

### Also corrected

- "Refuses the password" goes away once the network accepts the device.
- A file or a request that arrives too slowly no longer keeps the pages waiting without end.

**Nothing to do** after the update.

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
