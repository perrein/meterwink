<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="logo/logo-dark.svg">
    <img src="logo/logo.svg" alt="MeterWink" width="337">
  </picture>
</h1>

A firmware, written in Rust, that reads water, gas and electricity meters with an ESP32
camera.

**State:** the firmware runs on an ESP32-S3 board, with its camera, Wi-Fi and web interface. The
reading is also tested in an emulator of the ESP32-CAM, and the full firmware now fits in
the 4 MB of that board, but it has not run on one. It has read photos of real meters, but was
never installed in front of one.

## What it looks like

The pages are in the device and work without Internet, on a phone as on a computer, in English, French, German,
Spanish and Italian. Here with the demonstration, which makes up a week of values:

![The page of the meter on a computer: its value, the flow, and the last days](docs/screens/desk-meter.png)

<p>
  <img src="docs/screens/phone-meter.png" alt="The page of the meter on a phone" width="24%">
  <img src="docs/screens/phone-history.png" alt="The history on a phone" width="24%">
  <img src="docs/screens/phone-device.png" alt="The settings of the device on a phone" width="24%">
  <img src="docs/screens/phone-setup.png" alt="The setup on a phone: a frame is drawn on the digits" width="24%">
</p>

| | |
| --- | --- |
| ![The history, day by day](docs/screens/desk-history.png) | ![The photo, with the frames of the digits and of the needles](docs/screens/desk-device-meter.png) |
| ![How the meter is read: the pace, the lamp and what is accepted](docs/screens/desk-device-reading.png) | ![What the device is doing, live](docs/screens/desk-device-activity.png) |

## Contents

| Folder | Role | State |
| --- | --- | --- |
| `firmware/vision` | Alignment of the photo, extraction of the digits and needles | done |
| `firmware/ocr` | Runs the `.tflite` models | done, accelerated for the ESP32 and ESP32-S3 |
| `firmware/core` | From model outputs to a checked meter value | done |
| `firmware/jpeg` | Decodes the photos of the cameras, and only those: general decoders are much larger | done |
| `firmware/reader` | Chains the three: from a photo to the positions | done |
| `firmware/app` | Settings, readings, history and web API, without the hardware | done |
| `firmware/device` | Firmware for the boards: camera, lamp, storage, Wi-Fi, web server | works on the ESP32-S3 |
| `web` | Web interface in Preact and TypeScript, works without Internet; in `web/install`, the page that installs the firmware over USB | done |
| `docs` | How a meter is read, and with which models | done |
| `logo` | The logo, on light and dark backgrounds, and the icon for phones | done |
| `models` | The models of the firmware, where they come from and their licences | done |
| `tools` | Records the answers of TensorFlow Lite to test the engine, installs a Home Assistant for tests, sets the Wi-Fi over USB, makes the files of a release | done |

In `web/src`: `base` has the data of the device, the texts and the numbers; `parts` what several pages use; `pages` those
that everyone sees; `device` the settings; `setup` the photo and its frames; `style` one file for each of these, put together
by `index.css`.

In `firmware/app/src`: `app` is the state of the device and what it does; `recognition` goes from a photo to its digits;
`records` is what is remembered; `sending` tells the values to other systems; `network` is how the device is reached, and by
whom; `web` answers the pages; `board` is what the hardware has to offer. `fields.rs` reads the
settings: a new one is added to its type and to the line `fields!` below it.

Not there:

- Ethernet;
- turning the Wi-Fi off after a while;
- the detailed codes of the status light;
- encrypted connections to a server whose certificate has another name;
- the name of the measurement in InfluxDB for each value;
- readings more often than every minute.

All but `device` use neither the operating system nor the hardware, so they run the same on a
computer and on the chip.

## Build and test

Install [Rust](https://rustup.rs), build the web interface (see below), then:

    cargo test --workspace
    cargo run --release -p meter-ocr --example bench models/*.tflite

On Windows, Rust also needs the "Desktop development with C++" tools of Visual Studio. If the
linker reports that `msvcrt.lib` is missing, run the commands from the "x64 Native Tools
Command Prompt" of an installation that has them.

## Web interface

It is built into the firmware, so build it first, with [Node.js](https://nodejs.org):

    cd web
    npm install
    npm run build

To work on it without a board, start a simulator that shows a photo of a meter instead of the
camera, then the page that follows each change of the code:

    cargo run -p meter-app --example simulator          # `simulator new` for a device never set up
    cd web && npm run dev                               # then open http://localhost:5173

With `METER=http://192.168.1.20 npm run dev`, it uses a board instead. Texts are in English in the
code; the other languages are in `web/src/languages`, and those of the installation page in
`web/install/languages`. `npm run check` tells which texts are missing. For a new language, copy `fr.ts` in both
folders, translate it, and add it to `LANGUAGES` in `web/src/base/i18n.ts`. The Saira typeface is under the licence in
`web/src/fonts/OFL.txt`; its files only have the characters of these languages.

| API | |
|---|---|
| `GET /api/state` | Device, last reading, time of the next one, `locked` |
| `GET`, `PUT /api/config` | Settings |
| `PUT /api/language` | Language of the pages: `"de"`, or `""` for the one of the browser |
| `POST /api/photo` | A photo with the camera settings sent |
| `GET /api/reference.jpg`, `POST /api/reference` | The photo on which the places are set; takes a new one. With `?` and `reference` of the state, browsers keep it until it changes |
| `PUT`, `DELETE /api/test.jpg` | Uses a photo instead of the camera (JPEG, 640 x 480); goes back to the camera |
| `POST /api/read`, `GET /api/last.jpg` | Reads the meter now, and answers at the end, or at once with `?wait=0`; photo of the last reading |
| `PUT /api/value` | Corrects the previous value: `{"id": "main", "value": 530.008}` |
| `PUT /api/reference.jpg`, `PUT /api/history` | Restore a backup |
| `POST /api/update` | Installs the firmware file sent, then restarts |
| `POST /api/release`, `/api/release/install` | Looks for a new version on GitHub; installs it. `update` in the state tells how it goes |
| `POST /api/card/format` | Erases the memory card, and makes it ready to use |
| `PUT /api/pin/<name>` | Sets an output: `{"level": 0}` to `100` |
| `PUT`, `DELETE /api/model/<name>` | Adds or removes a model (`.tflite`), named `dig-...` or `ana-...` |
| `GET /api/archive`, `/<day>`, `/<day>/<file>` | Days on the memory card, files of a day, one file |
| `GET /api/log` | Last 200 lines of the log: time, level, subject (`wifi`, `reading`, `sending` or `device`), text |
| `GET /metrics` | State for Prometheus |
| `GET /api/history` | Value at the end of each hour for 35 days, and the last readings |
| `GET /api/network` | Last 30 troubles of the Wi-Fi, the last one at the end |
| `GET /api/networks`, `PUT /api/network` | Wi-Fi networks in reach; joins one, and remembers the others. With `"later": true`, only keeps it for later |
| `GET`, `PUT /api/wifi` | Names of the known networks (`known`, the preferred one first), `alone`, `open`, `password` of the network of the device |
| `PUT /api/time` | Sets the clock when no network does: `{"time": <seconds since 1970>}` |
| `PUT /api/board` | Uses the pins of a board, one of `boards` in the state, or finds it by its camera with `null`; restarts |
| `PUT /api/address` | Uses a fixed address (`address`, `mask`, `gateway`, `dns`), or that of the router with `null`; restarts |
| `GET`, `DELETE /api/crash` | Report of the last crash; forgets it |
| `POST /api/restart` | Restarts |
| `POST /api/reset` | Erases everything but the memory card, then restarts: `{"keep_wifi": true}` also keeps the networks |

`PUT` and `POST` need a header `X-Meter`, so that other web sites cannot send them.

Passwords, tokens and keys are never given back: a setting sent without them keeps the ones stored,
unless the server or the user changes. With a password (Settings, “Network”, “Password”), all addresses ask for it with
the "Basic" method. It is not encrypted, so it does not replace a safe network. If it is lost, see
[Getting back in](#getting-back-in).

The device protects itself on a network that is not safe:

- It only answers when it is called by an address, or by a name of the house: one word, or a name that
  ends in `.local`, `.lan`, `.home`, `.internal`, `.localdomain` or `.home.arpa`. Any other name gets
  `403`, so a web site cannot reach the device through the browser of a visitor. With a password for the
  pages, every name is accepted.
- After 5 wrong passwords, all are refused for 30 seconds, with `429`.
- Every answer forbids showing the pages inside another site, and loading scripts from elsewhere.
- Without a password for the pages, a device that was once on a network of its owner only lets one give it a network
  (`locked` in the state, `403` elsewhere) while it is on none of them: on `Meter`, which comes back after a loss, or
  on an open network that nobody chose. A network given then stays in doubt: on it too, the rest stays locked. It
  comes after those of the owner and never replaces them, not even one with the same name and another password: the
  device tries both, and keeps the one that works. Only one that the owner had already given, with the same password,
  is not doubted. Meanwhile the state leaves out what the meter shows, and the clock cannot be changed. The BOOT
  button held for 5 seconds opens everything and believes these networks. A network chosen through the USB cable
  counts as one of the owner. A new device, and one that lives without Wi-Fi, are not locked: give `Meter` or the
  pages a password there.

Open pages follow the device through server-sent events on port 81, with the key `live` of the state:
`state` as in the API, `step` (`photo`, `read` or `null`) during a reading, and `config` when the
settings change.

## MQTT and Home Assistant

Set in the settings, under “Integrations”. Home Assistant 2024.11 or later adds the meter by itself, from one message
on `homeassistant/device/<id>/config`, where `homeassistant` is a setting (`mqtt.discovery`) for those who
changed the discovery prefix. The topics start with `meter`, which can be changed too:

| Topic | |
|---|---|
| `meter/status` | `online` or `offline` |
| `meter/state` | The last reading in JSON: `value`, `unit`, `status`, `raw`, `unread` (how many digits and needles), `change`, `rate`, `time`... |
| `meter/read` | Any message reads the meter now |
| `meter/set_value` | A number corrects the value |
| `meter/<id>/state`, `meter/<id>/set_value` | The same for the other values of the meter |
| `meter/pin/<name>` | State of an input or output: `ON`, `OFF`, or percents for a dimmer |
| `meter/pin/<name>/set` | Sets an output: `ON`, `OFF` or percents |

The connection can be encrypted, with the
certificates of the usual authorities or of your own, and the device can show a certificate itself. The
same goes for the services below.

## Other services

| Service | What it gets after each reading |
|---|---|
| InfluxDB 1, 2 or 3 | The values that are valid, with the tag `id` for all but the first |
| Webhook | `POST` with a list of the same JSON as MQTT, one for each value, then `PUT` with the photo if asked. The key is in the header `APIKEY` |

Saving a service sends it the last reading at once, and its line in “Integrations” shows the answer.

`tools/home-assistant` installs a Home Assistant for tests in Docker, with its MQTT server:
`python start.py` starts it, and `python check.py <meter> <this computer>` connects the meter to it
and lists what Home Assistant shows.

## Trying it without a meter

In the first step of the setup, "Try with a photo" replaces the camera by a photo of a meter, until "Back to the
camera". All the rest works as usual, and the values are also sent. `firmware/app/tests/meters` has
photos to try.

## How digits are read

**[docs/reading.md](docs/reading.md) explains it all, with pictures: from the photo to the number, which models are used,
for what, and how they vote.**

In short, two models look at each digit. If they do not agree, they look again in slightly moved frames, 18 looks in all,
and vote. Without half of the votes the digit is unreadable. What happens then is a setting, `meter.unreadable`:

| Value | An unreadable digit |
|---|---|
| `replace_start` (default) | is replaced at the start of the number, and refuses the reading elsewhere |
| `replace_all` | is always replaced |
| `refuse` | refuses the reading |

It is replaced by the last one known, or by 0 if it was never read. The pages show it in white. The first
time it is read, the value may jump. Whatever the setting, the reading is refused when more than half of
the digits are unreadable, and the last value stays.

When the value makes no sense, those of the first half of the digits that got less than three quarters
of the votes are taken from the previous value: a reflection often stays on the same digit. This can be
turned off with `meter.repair_doubtful`.

On 1638 digits of 13 meters, in slightly different frames, all this together was never wrong and refused
1.6 %. It was adjusted on these meters, so expect less on others. The reading code of AI-on-the-edge-device,
another firmware for these boards, on 11 of these meters, is wrong for 24 % with its default model. A digit under a strong
reflection can still be read wrong.

Our models are the default ones. Those of other authors can be downloaded, or added as files, in the settings, under
“Reading”, “Models”. [How a meter is read](docs/reading.md#against-the-other-models) compares 280 of them. To compare them on
your own images:

    cargo run --release -p meter-reader --example labels -- <folder of labelled images> models/dig-*.tflite

## Doubtful readings

When a value is unreadable, lower than the previous one or changes too fast, or when the meter is not
found, the device takes another photo at once, up to three in all (`attempts`) and for 8 seconds at most, before it
reports the problem. A
reflection or a digit about to turn is then often gone. Each photo is compared to the value of before
the first one.

The highest flow is counted from the last valid reading. Without the time, as after a power cut while
the router starts, it is counted from the start of the device.

## If the device moves

Two details of the reference photo, the markers, are found again in each photo, and the frames follow them.
They are searched up to 20 pixels around their place (`reach`, from 10 to 80, under "Markers" in the setup).
A larger area takes longer (0.16 s at 20 and 1.6 s at 80 with large markers on an ESP32-S3), and leaves more
places that look alike.

## Several values

A meter can show up to four numbers, such as day and night. They are read in the same photo, and each
has its digits, needles, unit and limits. The setup adds them.

Each value has an `id` that never changes, made from its first name, so another name keeps its history
and its place in Home Assistant. The first one is `main`: its topics have no `id`, so adding a second
value changes nothing for it.

## Zoom and fixed address

The zoom of the setup reads only a part of the sensor, at its full definition: up to 2.5 times
with an OV2640, 3.2 with an OV3660 and 4 with an OV5640. Photos then take twice as long. Only the
OV3660 was tested.

The sensor also does the mirror, the reversal and the quarter turns, which then cost no time and no detail. For a camera
on its side it takes photos that stand, 480 x 640: once turned they fill the picture, with pixels a third finer, but
without a part of its top and bottom. Such a photo takes 0.1 to 0.4 s longer. The other angles are never applied to the whole
photo: each digit is taken from the original at the right angle, once.

A fixed address that does not work would make the device unreachable. If nobody opens the web
interface within 5 minutes after the change, the device goes back to the address of the router. It
also does when another Wi-Fi network is chosen.

## Inputs and outputs

Chosen in the settings, under “Device”, “Connections”. All outputs are off when the device starts.

| Role | |
|---|---|
| Lamp, strip of WS2812 lights | Lights the meter during the photos |
| Lamp on a relay | The same, only on or off. A mechanical relay wears out after about 100,000 readings: a year with one every five minutes. An electronic one does not |
| Button | Reads the meter |
| Status light | On during a reading, slow when something is wrong, fast without a network |
| Contact | Its state is shown, and sent by MQTT |
| Relay, dimmer | Set from the page, MQTT and Home Assistant |

| Board | Free pins |
|---|---|
| ESP32-S3 | 1, 2 (small blue light), 14, 21, 41, 42, 47, and the BOOT button (0) as an input |
| ESP32-CAM | 12, 13, and 33 (small red light, on when low). Nothing may pull 12 up while the board starts: it then does not start |

The pins give 3.3 V and few milliamperes: a relay or a lamp needs its own supply and a transistor, or
a ready-made module.

## Memory card

With a card inserted before the start, the device keeps each photo and its log for 30 days, and a table of the
readings for good; both can be changed in the settings, under “Integrations”, “Memory card”. The folder `meter` has one folder per day, with
times in UTC: `2026-12-22/053728-valid.jpg` and `2026-12-22/readings.csv`.

The device reads FAT32. New cards of 64 GB and more come in exFAT: the settings then offer to format them,
which erases everything. It can also format a card that works. **Only tested in an emulator, with cards of
64 MB, 8 GB and 64 GB; not with a real one yet.**

To train a model with these photos, or to try another one on them, cut the digits and needles out on a
computer. `backup.json` is made in the settings, under “Device”, “Backup”:

    cargo run --release -p meter-app --example crops -- backup.json <card>/meter images

The name of each image starts with what the model read. Correct it where it was wrong.

## First start

A new device creates the network `Meter`. A phone that joins it opens the pages by itself, as in a hotel: the
device answers every question for a name with its own address, and sends any other page to its own. The
pages first ask for the Wi-Fi. They then follow the device to the new network, or tell why it did not join it.

After that, they lead through what the meter counts, the photo, the frames, the check, Home Assistant and a
password. The last two can be skipped, and the setup can be left and taken up again: `#setup/first`.

## Getting back in

For someone who stands at the device, and lost the password or cannot find its address:

| | Lamp | What it does |
|---|---|---|
| BOOT button held for 5 seconds, while the device runs | flashes slowly | removes the password of the pages, the one of `Meter` and the fixed address. `Meter` is then there for 10 minutes, next to the Wi-Fi |
| Held for 15 seconds | flashes fast | erases everything, the Wi-Fi too. Only the memory card stays |
| Power switched off and on 5 times in a row, each time after about 3 seconds | four flashes | the same as 5 seconds |

It happens when the button is let go. Holding it for more than a minute does nothing: it is then taken for a stuck one.
Do not hold it while switching the device on, which makes the chip wait for a firmware over USB. The ESP32-CAM has
no such button, so only the power counts there. If something else than a button is connected to pin 0, the button
is ignored. Starts after a crash are not counted.

The settings also erase everything, under “Device”, “Erase everything”, and can keep the Wi-Fi.

## Wi-Fi

The device joins the strongest access point of its network. When the signal is below -72 dBm, it looks
every ten minutes for one that is at least 8 dB stronger, and changes to it in some seconds.

It remembers ten networks, and one can be given in advance, for the day the router is replaced: it waits behind the
others. When the preferred one is missing or refuses the password, it tries the
others, so a wrong password does not cut it off. When none works, at start or two minutes after losing
the one in use (see below), it creates its own, `Meter`, and keeps trying the others: every 20 seconds, or every two
minutes while a phone is on `Meter`. It does not try while someone uses its pages.

A new device also joins an open network by itself, if a time server answers through it: many open
networks belong to other devices, or first ask to accept some terms. `Meter` then stays too. Once a
network was chosen, it only does this if asked to in the settings. It remembers the open network that
led to the Internet, tries it first the next time, and stays on it during a failure of the Internet. Those
that led nowhere are tried last.

The device can also work for good without any other network. `Meter` can have a password. The clock is
then set by the phones that open the pages: after a power cut, the readings have no time until then.

### When the network is lost

| After | What the device does |
|---|---|
| at once, then after 2 seconds and every 5 seconds | joins the same network again |
| 30 seconds | also tries the other known networks that are there, in turn, without a restart |
| 2 minutes | restarts, which also cures a Wi-Fi that hangs. If no network is there then, creates `Meter` and keeps trying |
| every 30 minutes without anything | restarts |

Nothing restarts while someone uses the pages on `Meter`. The log tells why each network was not joined.

A network can also look joined and carry nothing. So the device asks the router for a sign of life every 30 seconds, and
every 2 seconds once it was silent. After two silences the Wi-Fi stops resting, after four the network is joined again,
and after three attempts the device restarts. A router that never answers at all is not judged this way, and is only asked every 10 minutes.

On a network that is not the preferred one, such as after a power cut when that router starts slowly, the device looks
for the preferred one after 10 minutes, then less and less often, down to once an hour, and goes back to it when its
signal is good.

Whatever fails in the firmware, it starts again: nobody has to switch it off and on.

### Routers that do not bear a Wi-Fi that rests

At rest, the Wi-Fi only listens to some calls of the router, which keeps the messages meanwhile. Some routers lose them,
or send the device away. Nothing tells in advance which ones, so the device finds out:

- soon after joining, it asks the router ten times at rest, and the same awake if three answers are missing;
- later, it notes each time that the router sent it away, was not heard, or only answered once the Wi-Fi was awake.
  A weak signal, a wrong password or a router that was off for more than 40 seconds do not count.

When the exam fails, or after two such events within 6 hours, the Wi-Fi does not rest any more on this network. That costs
about 0.3 W. After a week the device tries again, as the router may have a new firmware, then after two, three and four
weeks. If the losses go on as before, the rest was not the reason, and the Wi-Fi rests again.

“Lost connections”, in the settings of the network, tells all this, with the last 30 troubles: when, why, how long, and what solved them.

Several access points on the same channel slow each other down: give them the channels 1, 6 and 11.

## Demonstration

“Demonstration”, in the settings of the device, shows the pages as they are after a month of readings. The first
value is the one on the photo of another meter, `web/src/base/demo.webp`: 15.668, at each reading. The author of this project took it, and all its other
numbers are blurred. Five weeks
of made-up use lead to it, and move on with the time. The setup can be tried on it too: the
frames and needles placed there are kept until the end of the demonstration, and the device then reads this photo
for real, with the needle of its last dial for example. Those on the own meter stay as they are. The device still reads its camera, for the other values, and `GET /api/last.jpg` still gives what it
saw. Its own value and history are put aside, and come back at the end. Nothing made up is sent to InfluxDB, the
webhook or the memory card, nor to MQTT unless a switch next to it asks for it: Home Assistant would
keep these values in its history. It is off again at each start of a demonstration. By hand: `PUT /api/demo` with two bytes for each hour of a week, in thousandths of the unit,
`PUT /api/demo/sent` with `true` or `false`, `PUT /api/demo/places` with `digits`, `needles`, `decimal_shift` and
`rotation`, and `DELETE /api/demo`. The end of a
demonstration also ends the use of a test photo: the device goes back to its camera.

## The settings

Five parts: “The meter”, “Reading”, “Integrations”, “Network” and “Device”, then “Activity” and “Log”, which are only to look at.
Each setting is a line with its name and its value; what explains and changes it opens under it. A change is saved at once,
and can be undone for some seconds. Passwords, addresses of services and the name of the device wait for their button,
as a typing mistake there could cut something off. Every line has its address, such as `#device/reading/pace`, and the
addresses of before version 0.2 still lead to the right one.

## Activity

“Activity” in the settings shows the load of both cores and the fast memory on the same time, over the last 1, 5 or 15
minutes, with each reading marked. Pointing at the curves tells the measures of that moment, and what kept the board
busy. Below are the tasks with their core, priority, state, load, peak and free stack, in the order of the column that is
chosen; the memories with the least that was ever free, the largest block and how much they are in pieces; and how long
each step of the last reading took. “Save as CSV” gives all the measures since the page was opened. They
come from port 81, `/monitor?<key>` with the key `live` of the state, so they also come during a
reading. They are only taken while the page is open.

## Energy and speed

The chip works at 240 MHz on the ESP32-S3 and at 160 MHz on the ESP32-CAM, as many of these lack power at full speed.
“Energy and speed”, in the settings of the device, changes it to 80, 160 or 240 MHz. On the ESP32-S3 it also goes down to 80 MHz as
soon as there is nothing to do; on the ESP32-CAM this is a choice. The Wi-Fi rests too, except
while a page is open in front of someone or a new firmware arrives: what the device sends to Home Assistant, and the
programs that ask for its value, do not wake it. Only the first answer to a page then comes later, by half a second on the
test board. This is also a choice. The chip never sleeps: its pages always answer.

The temperature of the chip is shown there, and sent to Home Assistant, `/metrics` and MQTT. The ESP32 has no sensor.
When the device restarted because its power supply was too weak, it stays at 160 MHz at most until its next start.

The camera stops filming between the readings. This took the chip of the test board from 45 to 40 °C.

No board of this kind can measure its power. The page shows an estimate, made in `web/src/base/energy.ts` from the
datasheets of the chip and of the camera that was found, from what others measured, and from the time of the last reading:
about 0.25 W for the test board, and 0.5 W when the Wi-Fi never rests. A slower chip saves nearly nothing when it rests
between the readings, as they last longer. What it was compared with, in mA:

| Measured by others | Measured | The same with this estimate |
|---|---|---|
| [Espressif](https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/api-guides/low-power-mode/low-power-mode-wifi.html): ESP32-S3 alone at 160 MHz, Wi-Fi at rest | 40.1 | 40.1, taken from there |
| [Espressif](https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-guides/low-power-mode/low-power-mode-wifi.html): ESP32 alone at 160 MHz, Wi-Fi at rest | 31.1 | 31.1, taken from there |
| [Seeed](https://wiki.seeedstudio.com/xiao_esp32s3_getting_started/): XIAO ESP32S3 Sense with its camera, Wi-Fi at rest | 44 | 43 |
| The same, Wi-Fi in use | 100 to 110 | 107 |

The test board itself was never measured, so the page gives a range of 25 % both ways. "Correct it with a USB meter" on the
same page replaces the guess about the rest of the board by a measure, and the range by 10 %.

The light sleep of the chip would save another 0.1 W, about 1 kWh a year. It is not used: it cuts the USB connection, and
the lamps, buttons and contacts would have to keep the chip awake.

On the ESP32-S3, the firmware is copied to the PSRAM at start, which is faster than the flash: a reading of five digits
that all need several looks went from 7.65 to 7.0 seconds.

## Memory

The chip has little memory of its own, 360 KB on the ESP32-S3, and 8 MB of PSRAM, which is slower. The Activity page
calls them fast and large memory. The Wi-Fi, the camera and all that writes to the flash need the fast one, so the rest
is kept out of it: the photos, the models and the history, but also, on the ESP32-S3, the threads that read the digits
and that feed the Activity page, what answers to the name of the device, and the parts of the Wi-Fi and of the system
that a firmware usually keeps there to be faster. On the test board, 165 KB of the fast memory stay free at rest and
130 KB during a reading, where 7 KB stayed, and a reading takes as long. The settings are in
`firmware/device/sdkconfig.defaults` and `sdkconfig.defaults.esp32s3`, with the reason for each.

The models stay in the large memory between two readings: loading them again each time would take longer than the
reading.

## Crashes

After a crash, the settings and the log show the reason, and the first reading only comes after 5
minutes: if it is the cause, this leaves the time to change the settings. If its main thread does not answer for 5
minutes, the device restarts by itself, as after a crash. A camera that does not answer
is started again before the next photo.

The end of the log, about fifty lines, outlives a restart, but not a power cut. The page shows one subject only, or the
lines with some words. "Diagnostic file" puts the state, the settings, the troubles of the Wi-Fi and the log in one file,
without any password, to ask for help.

The log has three levels, `problems`, `normal` and `everything` (`log`). The last one also tells what each
digit was seen as, how far the markers moved, the time of each step, the MQTT messages and what the libraries
tell. Only the last 200 lines are kept, and those of 30 days on a memory card.

Settings stored by another version of the firmware are kept, except those that this one does not know.

The ESP32-S3 also keeps a report, which a
debugger shows with the firmware file of the same version (`idf_tools.py install xtensa-esp-elf-gdb`
installs the debugger):

    esp-coredump --chip esp32s3 info_corefile -t raw -c crash.elf <target folder>/xtensa-esp32s3-espidf/release/meter-device

In the report that the pages give, the passwords, tokens and keys of the settings are replaced by `*`.
What the libraries make from them, such as the key that the Wi-Fi computes from its password, cannot be
found this way: only send the report to someone you trust.

## Installing and updating

**The first time**, the installation page writes the firmware over USB, from Chrome, Edge or Opera on a
computer, then asks for the Wi-Fi through the same cable. The language chosen there becomes that of the device. On a board that already has this firmware, it tells
its version (from 0.1.1 on) and keeps the settings. GitHub Pages serves it, with the last release.

**Afterwards**, the device asks GitHub for a new version once a day, 3 minutes after it starts at the
earliest. It then tells in its pages, and installs it when asked to. It can also install it by itself, when
nobody has its pages open, or never look: this is chosen in the settings, under “Device”, “Update”, where a file can be chosen too.
The connection is encrypted, and GitHub only sees the address of the network.

**Each version is signed.** The device only installs by itself a firmware that has the signature of the project
(ECDSA on the P-256 curve, over the SHA-256 of the file). It checks it once the file is received and before it can
ever start, with the public key that is in its own firmware. A file put in a release by someone else, or changed
on the way, is refused, and the device stays as it is. A file that its owner chooses in the settings is not
checked this way: they chose it.

A new version is only kept once it has run for a minute and joined the network, or answered a page. Otherwise
the device goes back to the one before, says so, and does not try that version again by itself.

### The files of a release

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

The same text goes with each release: `.github/release-notes.md`.

**To make a version**, push a tag. GitHub then builds it, with the version of the tag, creates the release
and updates the installation page:

    git tag v0.2.0
    git push origin v0.2.0

To put a change of the installation page alone online, start the workflow "Page" in "Actions": it takes `main`, with the
firmware of the last release. The Amazon links of this page are in `web/install/shop.tsx`.

The project has to be public: the devices have no account. Before the first version, choose "GitHub Actions" as the source in
"Settings", "Pages", and give the private key that signs the firmwares as the secret `METER_SIGNING_KEY`, in
"Settings", "Secrets and variables", "Actions". The firmware looks for its next versions in the project that built it, so a
copy of the project has its own, and its own pair of keys: `tools/release.py` tells how to make it. The private key is never in the
project; whoever loses it can only reach the devices again with a firmware given by hand. A firmware built by hand does not look for any, unless `METER_RELEASES` has the address of the page of the
releases during the build. `METER_VERSION` then gives its version.

To try the installation page on a computer, once the firmware is built (see below):

    METER_SIGNING_KEY_FILE=<private key> python tools/release.py 0.1.0 <target folder> web/install/public/firmware
    cd web && npm run dev:install

The page talks to the firmware with lines such as `GET /api/state` on the serial port, at 115200 baud. The
answers are the lines that start with `@`. Only the state, the search for networks and the choice of one
are possible.

## Firmware for the boards

There is one firmware by chip. At its first start it looks for the camera on the pins of each board that it knows, which
tells the board, and remembers it: `firmware/device/src/boards.rs` has the pins of the camera, the lamp, the memory card
and those that are free. “Board and camera” in the settings shows it, and can choose another one.

| Chip | Board | Flash | Lamp |
|---|---|---|---|
| ESP32-S3 | ESP32-S3 CAM: Freenove ESP32-S3-WROOM CAM and its copies, N8R8 and N16R8. **The only one tried for real** | 8 or 16 MB | coloured LED |
| | XIAO ESP32S3 Sense | 8 MB | none |
| | M5Stack Unit CamS3 | 16 MB | none |
| | DFRobot ESP32-S3 AI CAM | 16 MB | infrared |
| | Waveshare ESP32-S3-ETH, without its Ethernet | 16 MB | none |
| | NULLLAB ESP32-S3 CAM: must be chosen, its camera has the pins of the first one | 8 or 16 MB | white LED |
| ESP32 | ESP32-CAM, by AI-Thinker and others | 4 MB | white LED |
| | Freenove ESP32-WROVER CAM, ESP-WROVER-KIT | 4 MB | none |
| | ESP-EYE | 4 MB | none |
| | M5Stack Camera, and its V2 or Timer Camera | 4 MB | none |

The pins come from the examples of
[Arduino for the ESP32](https://github.com/espressif/arduino-esp32/blob/master/libraries/ESP32/examples/Camera/CameraWebServer/camera_pins.h)
and the makers of the boards. A board needs PSRAM, on eight lines (R8) for an ESP32-S3: there is no firmware for those
with 2 MB (R2) or without any. The FireBeetle 2 and the Romeo by DFRobot are missing: another chip must first give power
to their camera.

| Camera | |
|---|---|
| OV2640, OV3660, OV5640 | Zoom, photos that stand, rest between the readings. Only the OV3660 was tried for real. The motor of an OV5640 with autofocus is not used |
| NT99141, Mega CCM (ESP32-S3) | Photos |
| GC2145 ("RHYX M21-45") | Photos, that the chip compresses itself |
| GC0308, OV7670, OV7725, GC032A, BF3005, BF20A6, SC030IOT, HM1055 (ESP32-S3) | The same |

The ESP32-S3 is built for `xtensa-esp32s3-espidf`, which is the default, and the ESP32 for `xtensa-esp32-espidf`.

Install the compiler and the tools (`espup` and `espflash` are also on their GitHub pages):

    cargo install espup espflash ldproxy
    espup install --targets esp32,esp32s3 --std

Then, from `firmware/device`, with the environment set by the file `espup` created:

    cargo build --release
    cargo run --release       # writes the firmware to the board and shows its log

Add `--target xtensa-esp32-espidf` for the ESP32. For an ESP32-S3 with 8 MB of flash, `tools/release.py` makes the files:
the firmware is the same, and only what starts it differs.

The first build downloads ESP-IDF. On Windows, first set `CARGO_TARGET_DIR` to a short folder
such as `C:\mt`, because ESP-IDF refuses long paths.

The first installation needs USB. After that, make a file and choose it in the settings, under “Device”, “Update”:

    espflash save-image --chip esp32s3 --flash-size 16mb <target folder>/xtensa-esp32s3-espidf/release/meter-device meter.bin

Without Wi-Fi settings, the board creates the network `Meter`: join it and open
http://192.168.71.1. If it found an open network, it is there too: http://meter.local. `tools/wifi.py` sets the Wi-Fi over USB instead.

Writing the firmware erases the one on the board. To be able to put it back, save it first:

    espflash read-flash 0 0x400000 backup.bin     # 0x1000000 for 16 MB
    espflash write-bin 0 backup.bin

## Rules

- The engine must give exactly the same outputs as TensorFlow Lite's reference kernels.
  `firmware/ocr/tests/reference.rs` checks it on recorded images; after adding a model,
  record it with `tools/reference/generate.py`. `tools/reference/operations.py` makes a model that has the
  operations that those of the firmware do not have.
- Every meter misread by a user becomes a case in `firmware/core/tests/meter.rs`.
- What the log and the pages show is written with `{}`: on the ESP32-CAM, which has little room, `{:?}` writes nothing.

## Choices in the reading

- The photo is never turned as a whole. The position of each digit is computed, and only its
  pixels are read.
- Several looks at each digit, with two models that vote.
- A drum before an unreadable one is rounded to the nearest digit instead of down, and one that stands
  at six tenths while the next one is not about to change is rounded up.
- The light of dials is corrected from the alignment markers, and the contrast of each digit is always
  the same: the models misread darker photos.
- Two markers found at inconsistent places give an error.
- An image without half of its digits readable gives an error, even when its needles are: the previous
  value is never published again as a new reading.
- An unreadable digit is only replaced at the start of the number, unless the settings say otherwise. One
  that was never read counts as 0 there, instead of refusing the reading.
- With extended resolution, an unreadable digit in front of a needle counts as one digit
  instead of two.
- Numbers of more than 15 digits are refused instead of losing precision.
- A previous value is kept however old it is, even after days without power: a meter does not go back.

## Licence

The firmware and the web interface were written from zero. The models in the firmware:

| Model | Reads | Origin | Licence |
| --- | --- | --- | --- |
| `dig-wink_v1_4` | digits | Our own, Wink Digits, partly from photos under the CC BY 4.0 licence and in the public domain | That of MeterWink |
| `dig-wink-large_v1_3`, on the ESP32-S3 | digits | Our own too, also from photos in the public domain | That of MeterWink |
| `dig-mini_23_s1_q`, on the ESP32-CAM | digits | [Nicolas Liaudat](https://github.com/nliaudat/esphome_ai_component) | MIT |
| `ana-wink_v1_0` | needles | Our own, Wink Needles, partly from photos under the MIT licence | That of MeterWink |

Our own models have the dual licence of MeterWink: a commercial use needs the commercial licence. The MIT licence
allows to sell, with its text and the name of the author: see [models/README.md](models/README.md).

MeterWink itself has a [dual licence](LICENSE.md): PolyForm Noncommercial 1.0.0, free, or a paid commercial licence.

| You want to | |
| --- | --- |
| install it at home, study it, change it, share it for free | free |
| use it in a school, a charity, public research or an administration | free |
| sell it, sell a device that contains it, or use it in a business | commercial licence: ask first, in an issue of the project |

By proposing a change, you accept that it is shared under this licence, and also in the versions under a commercial
licence.

`web/public/licences.txt` has the licences of all that the firmware and its pages contain: the models, the typeface,
ESP-IDF and the Rust and web libraries. The device shows it (Device, Board, Licences), and `tools/release.py` puts it
next to the firmware, since who receives one must receive the other. `tools/licences.py` makes it again after a change
of the dependencies, and stops at a library that it does not know.

The photos of the tests are of real meters, in the public domain or under CC0. Their origin is in
`firmware/app/tests/meters/README.md` and `firmware/reader/tests/sample/mod.rs`.
