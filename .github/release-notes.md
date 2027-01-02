## What is new

**In short:** the settings were made anew, with less text, fewer menus and the same possibilities. Your settings, your history and your networks stay as they are.

### The settings

- **Five parts instead of 17 pages:** the meter, reading, integrations, network, device. "Activity" and "Log" have their own pages, just below.
- **The state first:** each part starts with what matters, such as the time since the device was switched on, its temperature, the signal of the Wi-Fi or the last value, with buttons for what you do most often.
- **One line for each setting:** its name and its value. What explains it only appears when you open it. What few people need is behind "More", which tells what is there.
- **Saved at once:** no more "Save" button for most settings. "Undo" appears for a few seconds after each change. Passwords, addresses of services and the name of the device still wait for a button, as a typing mistake there could cut something off.
- **What is accepted** is now one choice: normal, strict, or your own rules.
- **The hours of the search for leaks** are shown on the 24 hours of the day.

### The "Activity" page

- **Both cores and the memory on the same time**, over the last 1, 5 or 15 minutes, with each reading marked. Point at the curves to see the measures of that moment, and what kept the board busy. A scale from 0 to 10 % shows what a board at rest does.
- **More for those who want to know:** priority, state, peak and free stack of each task, in the order you choose; least free, largest block and fragmentation of the memory; each step of a reading in milliseconds.
- **"Save as CSV"** gives all these measures to a spreadsheet.

### Faster

- **The digits are read about a quarter faster on the ESP32-S3**, with exactly the same results: 1.2 s instead of 1.56 s for a reading in doubt, on the board of the project. The ESP32-CAM computes about a tenth faster.

### Also corrected

- During the demonstration, the frames and needles placed on the photo of the example are kept, and really read. They were thrown away before, and the value was always the same.
- A request, a photo or a model that is too large is refused before it fills the memory, where it could restart the device.
- Keeping the "Activity" page open costs the device four times less.

**Nothing to do** after the update. Bookmarks of the old pages lead to the new ones.

## Installing

- **A new board:** open the [installation page](https://perrein.github.io/meterwink/) in Chrome, Edge or Opera on a computer, and plug the board in with a USB cable. The page finds which board it is and takes the right files below: nothing has to be downloaded by hand.
- **A board that already runs MeterWink:** nothing to do. It finds this version by itself and offers it in its settings, under "Device", "Update".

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

To update a board by hand, in its settings, under "Device", "Update", choose `<chip>-firmware.bin` only. The bootloader and the partitions are never written again.

Each firmware is signed: a device only installs by itself one that has the signature of the project.
