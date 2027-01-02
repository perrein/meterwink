# How MeterWink reads a meter

From a photo to a number, with which models, and what happens when it is not sure. Everything runs on the board: no
photo leaves it, and it needs no Internet.

![A water meter, with a frame around each digit, each dial and two markers](frames.jpg)

This meter shows 1603.1476 m³. In blue, the frames of the digits; in orange, those of the needles; in pink, the two
markers. They are placed once, during the setup.

## In short

1. **Photo.** The lamp goes on, the camera takes a photo of 640 x 480, the lamp goes off.
2. **Alignment.** The two markers are searched in the photo. If the camera has moved a little, the frames follow.
3. **Cutting out.** Each frame gives one small picture. Nothing else of the photo is looked at.
4. **Reading.** A model tells which digit is in each picture, or where the needle points. If it is not clear, it looks
   again in slightly moved frames, and most votes win.
5. **Assembly.** Digits and needles become one number. Each one that is between two values is settled by the next one.
6. **Check.** The number is compared with the last one. One that makes no sense is refused, and another photo is taken.

## The models

A model is a small neural network: it takes a tiny picture, and gives a score to each possible answer. It does not know
what a meter is, and never sees the whole photo.

Those of the firmware:

| Model | Reads | Role | Size | Made by | Licence |
| --- | --- | --- | --- | --- | --- |
| `dig-wink_v1_4` | digits | The first opinion, and the one that gives the tenths. The fastest | 139 KB | Our own, Wink Digits | That of MeterWink |
| `dig-wink-large_v1_3` | digits | The second opinion. Twice as large. Not on the ESP32-CAM | 285 KB | Our own, Wink Digits | That of MeterWink |
| `dig-mobile_16_s1_q` | digits | The second opinion. Reads well even in frames that are not right. Not on the ESP32-CAM | 131 KB | [Nicolas Liaudat](https://github.com/nliaudat/esphome_ai_component) | MIT |
| `dig-residual_15_s1_q` | digits | The third opinion. Careful: it often says that it does not know. Not on the ESP32-CAM | 102 KB | [Nicolas Liaudat](https://github.com/nliaudat/digit_recognizer) | Apache 2.0 |
| `dig-mini_23_s1_q` | digits | Only on the ESP32-CAM. Small | 63 KB | [Nicolas Liaudat](https://github.com/nliaudat/esphome_ai_component) | MIT |
| `ana-wink_v1_0` | needles | Alone | 114 KB | Our own, Wink Needles | That of MeterWink |

The ESP32-CAM has less room: `dig-wink` and `dig-mini` read its digits, and the first of them gives the tenths.

### What they are given

![The six digits and the three needles of the meter above, as the models see them](looks.png)

- A digit is a picture of 20 x 32 pixels. It always gets the same contrast, however dark the photo is, and keeps its natural
  proportions, whatever the height of the frame: a round 0 made narrow looks like a 6.
- A needle is a picture of 32 x 32 pixels. If the photo is darker or lighter than the reference, its light is corrected
  from that of the markers.

The photo is never turned or enlarged as a whole: the place of each pixel is computed, and only those of the frames are
read. That saves a lot of memory and time.

### What they answer

Both give a **position in tenths**, not just a digit. A drum that turns shows parts of two digits: 3.0 is a clear 3, and 3.5 is
halfway to the 4. A needle is at 7.4 when it is a little before the middle between 7 and 8. The assembly needs these tenths.

## The vote

No model is right all the time, even on digits that look clear to us. But two things help: different models rarely make the
same mistake, and a model that is wrong mostly gives another answer when the frame moves by a pixel or two, while the
right answer comes back.

**Digits**

1. Both models look once. If they agree, within 0.6 of a digit, that is the answer. This is enough for most digits.
2. If not, they look again in other frames, slightly moved to the sides, up and down: nine looks in all for
   each model. With a third model, which can be added, the second and the third one look five times.
3. The position that gathers the most looks wins. If less than half of them agree, the digit is **unreadable**: the device
   would rather say so than guess.

A look only counts if the model is sure enough: a score of 0.7 for ours, which are often wrong below,
and of 0.5 for the others.

**Needles**

One model looks three times. If the three do not agree, it looks six more times, and the same vote follows.

### What it brings

The best test is a photo that the models never saw. These are the 2,400 photos of water meters that the authors of the
Dryad set keep aside to test with (12,400 digits), read by the code of the firmware. Our own models helped to place the
frames. No digit is left out, not even those that cannot be seen or whose label is wrong:

| | Wrong | Unreadable |
| --- | --- | --- |
| `dig-wink` and `dig-wink-large`, on the ESP32-S3 | 0.12 % | 1.11 % |
| `dig-wink` and `dig-mini`, on the ESP32-CAM | 0.22 % | 1.36 % |
| `dig-mobile`, `dig-residual` and `dig-mini`, for comparison | 2.26 % | 4.88 % |

Ours learned from other photos of the same set. So here are other meters, on photos taken by people who had something else
in mind, each with 18 ways to place the frames. First 20 electricity meters (117 digits), which were only read once
`dig-wink_v1_4` was chosen. Then 40 dials for electricity, gas and water (236 digits), which served to choose the models:

| | 20 meters: wrong | Unreadable | 40 dials: wrong | Unreadable |
| --- | --- | --- | --- | --- |
| On the ESP32-S3 | 0 % | 0 % | 0.6 % | 1.1 % |
| On the ESP32-CAM | 0.1 % | 0.5 % | 0.5 % | 2.1 % |
| The three others, for comparison | 0.05 % | 1.4 % | 2.0 % | 4.6 % |

On the ESP32-S3, all the errors are on 3 of these 353 digits, wrong in several ways to place their frame. No model learned
from any of these photos.

The hard ones are a digit half hidden by the edge of its window, or hardly visible behind a dirty or bright glass. A camera that is well placed, with its own lamp, does better than these photos.

It also has a price: a digit in doubt takes nine times as long as a clear one.
A meter that is well lit is read much faster.

The project [Wink Digits](https://github.com/perrein/wink-digits) tells how ours were made, and from which photos.

`ana-wink` is wrong by more than 0.3 of a digit on 0.6 % of 1851 photos of real dials. The
project [Wink Needles](https://github.com/perrein/wink-needles) tells how it was made.

### Against the other models

Is there a better one somewhere? In December 2026 we collected the models of this kind that we found online: mostly those
of [jomjol](https://github.com/jomjol) and
[haverland](https://github.com/haverland), and the versions that
[nliaudat](https://github.com/nliaudat/digit_recognizer) published within a year. That is 280 files, with ours and a few
that are there twice; 274 of them ran.

**First round: all of them.** Each one sees each digit once and must answer, without the right to say “unreadable”. We tried
several ways to give it the colours, and kept the one that suits it best. The digits are 3,000 of the Dryad test, and 533
of other meters. No model of ours learned from any of them, but 365 of the 533 are on meters that served to choose ours.
`dig-wink_v1_4` came after this comparison, in January 2027, and took the place of `dig-wink_v1_2`. Here are some of the
models, with their rank:

| Rank | Model | Author | Size | Right, Dryad | Right, other meters |
| --- | --- | --- | --- | --- | --- |
| **1** | **`dig-wink-large_v1_3`** | **MeterWink** | **285 KB** | **99.5 %** | **98.1 %** |
| **2** | **`dig-wink_v1_2`** | **MeterWink** | **139 KB** | **98.9 %** | **98.0 %** |
| 3 | v8, in grey | nliaudat | 406 KB | 95.5 % | 94.8 % |
| 4 | v19 | nliaudat | 131 KB | 94.9 % | 95.0 % |
| 7 | v3, in grey | nliaudat | 71 KB | 95.4 % | 93.4 % |
| 8 | v18 | nliaudat | 95 KB | 93.9 % | 94.5 % |
| 9 | v16 | nliaudat | 131 KB | 93.4 % | 95.0 % |
| 38 | `dig-cont_0900` | jomjol | 316 KB | 92.4 % | 93.8 % |
| 56 | v37 | nliaudat | 24.6 MB | 93.6 % | 90.5 % |
| 60 | v23 (`dig-mini`) | nliaudat | 63 KB | 91.7 % | 92.2 % |
| 100 | `dig-class100_0182` | jomjol | 227 KB | 89.5 % | 91.4 % |

**Second round: the best ones, as a device would use them.** Each one is alone, looks nine times and votes, and may say
“unreadable”, from the score that suits it best. On all the 12,389 digits of the Dryad test, and on 168 digits of 30
other meters:

| Model | Dryad: wrong | Dryad: unreadable | 30 meters: wrong | 30 meters: unreadable |
| --- | --- | --- | --- | --- |
| **`dig-wink-large_v1_3`** | **0.10 %** | **1.2 %** | **1** | **3** |
| **`dig-wink_v1_2`** | **0.15 %** | **2.5 %** | **2** | **2** |
| v37 | 1.0 % | 7.8 % | 6 | 11 |
| v24 | 1.3 % | 10.9 % | 3 | 16 |
| v19 | 2.5 % | 3.5 % | 4 | 6 |
| v8, in grey | 2.5 % | 3.9 % | 7 | 7 |
| v16 | 2.6 % | 4.8 % | 4 | 5 |
| v15 | 2.6 % | 5.0 % | 5 | 7 |
| v3, in grey | 2.8 % | 3.6 % | 5 | 9 |
| v23 | 2.9 % | 6.5 % | 3 | 10 |
| `dig-cont_0900` | 3.2 % | 6.7 % | 5 | 4 |
| `dig-class100_0182` | 4.3 % | 7.9 % | 4 | 10 |

**How long they take.** On an ESP32-S3 at 160 MHz, for a meter with 5 digits: one core of the chip reads three of them while
the other reads two. A model that is alone looks three times, and nine times when it is in doubt. Two models that vote look
once each, and nine times each when they do not agree:

| Model | One look | 5 clear digits | 5 doubtful digits |
| --- | --- | --- | --- |
| **both of ours, as on the ESP32-S3** | **0.08 s** | **0.2 s** | **2.1 s**, measured |
| `dig-wink_v1_4`, alone | 0.03 s | 0.2 s | 0.7 s |
| `dig-wink-large_v1_3`, alone | 0.05 s | 0.5 s | 1.5 s |
| `dig-recognizer_v3` | 0.02 s | 0.2 s | 0.5 s |
| `dig-mini_23_s1_q` | 0.03 s | 0.3 s | 0.8 s |
| `dig-class100_0182_s2_q` | 0.06 s | 0.6 s | 1.7 s |
| `dig-recognizer_v16` | 0.09 s | 0.8 s | 2.5 s |
| `dig-cont_0900_s3_q`, at most five looks | 0.18 s | 1.6 s | 2.6 s |

One look at a needle takes 0.02 s with `ana-wink_v1_0`, 0.05 s with `ana-cont_1901_s0_q` and 0.14 s with
`ana-class100_0201_s1_q`.

Only the figure that is marked was measured on a device. The others are estimates, right to about 25 %: the engine of the
firmware ran each model on a computer, then the times of three models and of whole readings on an ESP32-S3 gave the ratio
between the two. The models that the firmware cannot run have no time here.

All these times are those of version 0.1. Since version 0.2.0, the ESP32-S3 computes faster, with exactly the same results:
at 240 MHz, the digits of a whole reading that is in doubt take 1.2 s instead of 1.56 s. One look, on one core at 240 MHz:

| Model | Version 0.1 | Since 0.2.0 |
| --- | --- | --- |
| `dig-wink_v1_4` | 12.9 ms | 7.9 ms |
| `dig-wink-large_v1_3` | 22.3 ms | 15.0 ms |
| `ana-wink_v1_0` | 14.3 ms | 8.0 ms |

The ESP32 of the ESP32-CAM computes in another way, which the ESP32-S3 can do too. Measured on an ESP32-S3, that way takes 9
to 17 % less time than before, with exactly the same results as well.

A whole reading takes longer, because of the photo. Measured on an ESP32-S3, with 5 digits that are all in doubt, no needle
and no marker:

| Step | At 160 MHz | At 240 MHz |
| --- | --- | --- |
| Lamp and photo, of which 1.5 s is the wait for the lamp, a setting | 1.7 s | 1.7 s |
| Decoding the photo | 0.4 s | 0.2 s |
| Digits | about 1.6 s, estimated | 1.2 s |
| **Together** | **about 3.7 s** | **3.1 s** |

With clear digits, a little more than 2 s can be expected. A reading that is refused starts again with another photo, up
to three in all: this took 12 s on the same device, at 160 MHz, with version 0.1.

This is why ours are the default ones. But a comparison made by the author of two of the models deserves some doubt:

- **`dig-wink-large` learned from other photos of the Dryad set**, and our models helped to place the frames of its test. The
  others probably never saw such photos. The other meters are fairer, and there the lead is smaller.
- **168 digits are few.** Between 2 and 4 errors, luck decides.
- **`dig-class11` is not in the tables**: it was made for images of another size than ours, so its bad result means little.
- **A model that learned from photos of your meter** can do better there than all of these.

For the needles we have no fair comparison. On the 1851 photos of dials, in one look, `ana-class100_0201` of jomjol is
wrong by more than 0.3 of a digit on 0.05 %, `ana-cont_1901` on 0.4 % and our `ana-wink` on 1.2 % (0.6 % with the looks
of the device). But these photos come from the project that made the two others, which most likely learned from them,
while ours never did.

## From positions to a number

For the meter above, in one look, a model for the digits and `ana-wink` see:

| | Digits | | | | | | Needles | | |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Seen | 0.0 | 0.9 | 6.0 | 0.0 | 3.0 | 1.0 | 4.6 | 7.5 | 6.3 |
| Kept | 0 | 1 | 6 | 0 | 3 | 1 | 4 | 7 | 6 |

The last drum is a tenth of a cubic metre, which is a setting. So the value is 01603.1 and 476: **1603.1476 m³**.

The second digit shows why this is not simply rounding down. Drums are never perfectly in line: this 1 stands a little low, and
is seen at 0.9. The next one, a 6, is not near a change. So nothing is turning, and 0.9 is a 1 that is a bit off, not a 0.

- **A drum before another drum** can only be changing when the next one goes through zero. If it does not, the drum is only a
  little off. If it does, the next one tells whether the change is over (it shows 0 or 1) or still to come (it shows 9).
- **A needle** follows the same idea with the next needle, when it is within 0.3 of a number.
- **The last drum before a needle** starts to turn when this needle is past a point that can be set.
- **The last digit or needle** can also give one more decimal, its tenths, if this is wanted.

The rules are in `firmware/core/src/transition.rs`, with an example for each case.

## Is it plausible?

The number is then compared with the last valid one. It is refused if it went down, or changed faster than the limit
of the settings. If this number makes no sense, the digits of its first half that got less than three quarters of the
votes are first replaced by those of the last value: they hardly ever change, and a reflection often stays on the same place.

When a reading is refused, the device takes another photo at once, up to three in all and for 8 seconds at most. A
reflection, or a digit about to turn, is then often gone. If nothing helps, the last valid value stays, the page tells
why, and the next try is at the next planned reading: a bad photo never makes the device read in a loop.

An unreadable digit at the start of the number is replaced by the last one known, or by 0 if it was never read. Anywhere
else, it refuses the reading. This is a setting: see [Doubtful readings](../README.md#doubtful-readings).

## What helps the most

The models are the last step, and cannot repair a bad photo. In this order:

1. **Sharp.** Digits of at least 20 pixels in width. Turn the lens until the setup page shows the best sharpness.
2. **No reflection.** Move the lamp to the side, or make it weaker. A white spot can hide a digit or turn it into another.
3. **Good frames.** The digit fills most of the height, and the frames do not overlap.
4. **Two good markers**, far from each other, on something printed that never moves and that exists only once.

## Using other models

Our models are the default ones, and nobody has to keep them. In the settings, under “Reading”,
“Models”, “Other models”:

- **Download** takes a model of another author. The browser gets it from the author's own project on GitHub, always in the
  version that was tried here, and gives it to the device. Nothing of it is in this project: the licence is that of its
  author, and the page shows it.
- **Add a file** takes any other `.tflite` model for whole numbers (int8) and colour images. The device refuses those that
  it cannot run.

A model that was added can then be chosen for the digits, for a second or third opinion, or for the needles. **Back to the
default models** returns to ours. An ESP32-CAM only has room for the smallest ones.

These can be downloaded. The figures are those of the code of the firmware on the Dryad test, each model alone, with its
usual settings. The last three were measured in December 2026, in frames placed a little less well, which costs a model about a
tenth more errors:

| Name on the device | Author and licence | Size | Wrong | Unreadable |
| --- | --- | --- | --- | --- |
| *default on the ESP32-S3, for comparison* | *MeterWink* | | *0.12 %* | *1.11 %* |
| `dig-recognizer_v16` | nliaudat, MIT | 128 KB | 3.6 % | 3.0 % |
| `dig-mini_23_s1_q` | nliaudat, MIT | 62 KB | 4.5 % | 3.8 % |
| `dig-recognizer_v3` | nliaudat, MIT | 37 KB | 5.3 % | 4.4 % |
| `dig-class100_0182_s2_q` | jomjol, private use only | 221 KB | 7.5 % | 4.0 % |
| `dig-cont_0900_s3_q` | jomjol, private use only | 308 KB | 5.4 % | 6.9 % |
| `ana-class100_0201_s1_q` | jomjol, no licence given | 130 KB | | |
| `ana-cont_1901_s0_q` | jomjol, no licence given | 183 KB | | |

The list is in `web/src/device/catalogue.tsx`. The best rivals of the first round are not in it: v8, v18, v19, v24 and v37
use operations or number formats that the engine of the firmware does not have, and the grey ones take no colours.

The name of a model tells what it reads: `dig-...` for digits, `ana-...` for needles. The device knows by
the number of answers how to use it:

| Answers | Meaning |
| --- | --- |
| 100 | One for each tenth, from 0.0 to 9.9 |
| 10 | One for each digit. Two neighbours with a score give the tenths |
| 11 | One for each digit, and “unreadable”. No tenths |
| 2 | For needles: the sine and cosine of the angle |

To compare models on your own photos, cut them out with `crops` (see [Memory card](../README.md#memory-card)), then:

    cargo run --release -p meter-reader --example labels -- <folder of labelled images> models/dig-*.tflite

## Where it is in the code

| Step | File |
| --- | --- |
| The whole chain | `firmware/app/src/recognition/pipeline.rs` |
| Which models, and which votes | `firmware/app/src/recognition/models.rs` |
| Markers and alignment | `firmware/vision/src/align.rs` |
| Cutting out, contrast, moved frames | `firmware/vision/src/sample.rs`, `firmware/reader/src/lib.rs` |
| Running a model | `firmware/ocr`, with faster code for the ESP32-S3 and the ESP32 |
| From answers to tenths | `firmware/core/src/decode.rs` |
| The vote | `firmware/core/src/vote.rs` |
| Digits between two values | `firmware/core/src/transition.rs` |
| The number and its checks | `firmware/core/src/meter.rs` |
