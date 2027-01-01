## What is new

**In short:** the Wi-Fi comes back by itself much faster after a cut, the pages tell what went wrong, and several cases that could show a wrong value or lose the history are corrected. Your settings, your history and your networks stay as they are.

### A steadier Wi-Fi

- **Back in seconds.** After a cut, the device joins its network again at once, then after 2, 5, 10 and every 15 seconds. After 30 seconds it also tries your other networks, without a restart.
- **Routers that do not bear a resting Wi-Fi.** To save power, the Wi-Fi rests between two messages, and some routers then drop the device. It now notices, and keeps its Wi-Fi awake on that network only. It tries the rest again some days later.
- **"Connected, but nothing goes through" is noticed sooner.** The router is asked for a sign of life every 30 seconds instead of every minute, and every 2 seconds as soon as it is silent.
- **Back to your preferred network**, once it is there again with a good signal.

### Easier to understand

- **What went wrong:** the Wi-Fi page lists the last 30 troubles, with when, why, how long and what solved them.
- **Signal bars** in the list of networks, the strongest first.
- **A log that can be searched,** by subject or by words.
- **A diagnostic file** to ask for help: the state, the settings, the Wi-Fi troubles and the log, without any password.

### Corrected

**Values and history**

- After a photo without any readable digit, the value that was kept could be rounded up (11140.56 became 11140.6), also in Home Assistant.
- A correction sent by MQTT with "retain" came back at each connection, and put the old value again.
- A power cut while a demonstration was ending could lose the real history.
- Changing the InfluxDB or webhook settings during a demonstration sent made-up values to your server.

**Reliability**

- The storage was formatted when it could not be opened at the first try. The device now tries again before.
- On the memory card, one file that could not be removed stopped the archive.
- A page left open in a tab that nobody sees kept the Wi-Fi awake and held back automatic updates.
- A very slow download of an update kept the device from reading. It now stops after 15 minutes.
- The settings of a test photo, and the time that a phone gives, are now checked like the others.

### Lighter

- **ESP32-S3:** about 130 KB of fast memory stay free during a reading, where 7 KB did. Readings take as long as before.
- **ESP32-CAM:** the firmware is about 90 KB smaller, which leaves room for what comes next.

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
