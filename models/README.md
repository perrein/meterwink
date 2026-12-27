# Models

Where they come from. What each one is for, and how they work together, is in [docs/reading.md](../docs/reading.md).

| File | Origin |
|---|---|
| `dig-mobile_16_s1_q` | `digit_recognizer_v16_quantized_integer_quant_uint8.tflite` of [esphome_ai_component](https://github.com/nliaudat/esphome_ai_component), under the licence below. It expected blue, green and red: `tools/reference/swap_colours.py` made it take red, green and blue, without any other change |
| `dig-mini_23_s1_q` | `digit_recognizer_v23_quantized_integer_quant_uint8.tflite` of the same project, unchanged |
| `dig-residual_15_s1_q` | `exported_models/10cls_RGB/digit_recognizer_v15_10cls_RGB_TQT_SOFTMAX_0607_1316/digit_recognizer_v15_integer_quant.tflite` of [digit_recognizer](https://github.com/nliaudat/digit_recognizer), by Nicolas Liaudat, under the [Apache licence 2.0](licences/Apache-2.0.txt). Changed: `tools/reference/swap_colours.py` made it take red, green and blue |
| `dig-wink_v1_2` | Our own, Wink Digits v1.2, under the dual licence of MeterWink, in [LICENSE.md](../LICENSE.md). See its project, [Wink Digits](https://github.com/perrein/wink-digits). Part of what it learned from are photos under CC BY 4.0, whose authors are named in [dig-wink-photos.md](licences/dig-wink-photos.md) |
| `dig-wink-large_v1_3` | Our own, Wink Digits v1.3, the large one. Also from photos in the public domain, named in the same file |
| `ana-wink_v1_0` | Our own, Wink Needles v1.0, under the dual licence of MeterWink, in [LICENSE.md](../LICENSE.md). See its project, [Wink Needles](https://github.com/perrein/wink-needles). Part of what it learned from are photos under the licence of [ana-wink-photos.md](licences/ana-wink-photos.md) |

`dig-mobile_16_s1_q` and `dig-residual_15_s1_q` are not in the firmware any more, where `dig-wink-large_v1_3` took their
place. They stay here for the tests, and to compare with.

## Licence of `dig-mobile_16_s1_q` and `dig-mini_23_s1_q`

MIT License

Copyright (c) [2026] [Nicolas Liaudat]

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
