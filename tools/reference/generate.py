"""Records what TensorFlow Lite answers on test images, to compare the Rust engine with.

    pip install ai-edge-litert numpy pillow
    python generate.py ../../models ../../firmware/ocr/tests/golden

File format (little endian): u32 image count, u32 image size, u32 output count,
then all images (u8), then all outputs (f32).
"""

import argparse
import math
from pathlib import Path

import numpy as np
from ai_edge_litert.interpreter import Interpreter, OpResolverType
from PIL import Image, ImageDraw, ImageFilter, ImageFont


def draw_digit(rng, width, height):
    """A light digit on a dark drum, possibly between two positions."""
    dark, light = int(rng.integers(0, 80)), int(rng.integers(150, 256))
    image = Image.new("RGB", (width, height), (dark, dark, dark))
    draw = ImageDraw.Draw(image)
    font = ImageFont.load_default(size=int(height * 0.8))
    value = rng.uniform(0, 10)
    for step in (0, 1):
        y = height / 2 + (step - value % 1) * height
        text = str((int(value) + step) % 10)
        draw.text((width / 2, y), text, fill=(light, light, light), font=font, anchor="mm")
    return image


def draw_needle(rng, width, height):
    """A red needle on a light dial."""
    light = int(rng.integers(150, 256))
    image = Image.new("RGB", (width, height), (light, light, light))
    draw = ImageDraw.Draw(image)
    angle = rng.uniform(0, 2 * math.pi)
    cx, cy, r = width / 2, height / 2, min(width, height) * 0.42
    draw.ellipse((cx - 4, cy - 4, cx + 4, cy + 4), fill=(200, 20, 20))
    draw.line((cx, cy, cx + r * math.sin(angle), cy - r * math.cos(angle)), fill=(200, 20, 20), width=3)
    return image


def make_image(rng, index, shape):
    height, width, channels = shape
    kind = index % 4
    if kind == 0:  # noise
        return rng.integers(0, 256, shape, dtype=np.uint8)
    if kind == 1:  # smooth colours
        small = Image.fromarray(rng.integers(0, 256, (4, 4, channels), dtype=np.uint8))
        return np.asarray(small.resize((width, height), Image.Resampling.BICUBIC))
    image = (draw_needle if width == height else draw_digit)(rng, width, height)
    image = np.asarray(image.filter(ImageFilter.GaussianBlur(rng.uniform(0, 1))), dtype=np.float32)
    return np.clip(image + rng.normal(0, 8, image.shape), 0, 255).astype(np.uint8)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("models", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--count", type=int, default=12, help="images per model")
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)

    for path in sorted(args.models.glob("*.tflite")):
        # Reference kernels: the optimised ones may differ by one rounding unit.
        interpreter = Interpreter(str(path), experimental_op_resolver_type=OpResolverType.BUILTIN_REF)
        interpreter.allocate_tensors()
        source, result = interpreter.get_input_details()[0], interpreter.get_output_details()[0]
        # Some models take fractions. The scale of what they make of the image, right after the input, shows it.
        first = interpreter._get_ops_details()[0]["outputs"][0]
        [scale] = [t["quantization"][0] for t in interpreter.get_tensor_details() if t["index"] == first]
        unit = 1 / 255 if source["dtype"] == np.float32 and scale * 255 < 2 else 1
        rng = np.random.default_rng(args.seed)
        images, outputs = [], []
        for index in range(args.count):
            image = make_image(rng, index, tuple(source["shape"][1:]))
            interpreter.set_tensor(source["index"], (image[None] * unit).astype(source["dtype"]))
            interpreter.invoke()
            images.append(image)
            output = interpreter.get_tensor(result["index"])[0]
            if result["dtype"] != np.float32:
                scale, zero_point = result["quantization"]
                output = (output.astype(np.float32) - zero_point) * np.float32(scale)
            outputs.append(output)
        images, outputs = np.stack(images), np.stack(outputs)
        header = np.array([args.count, images[0].size, outputs[0].size], dtype="<u4")
        target = args.output / f"{path.stem}.golden"
        target.write_bytes(header.tobytes() + images.tobytes() + outputs.astype("<f4").tobytes())
        print(f"{target.name}: {args.count} images")


if __name__ == "__main__":
    main()
