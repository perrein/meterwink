"""Makes a model that expects blue, green and red take red, green and blue, as the others do.

    pip install ai-edge-litert numpy
    python swap_colours.py <model.tflite> <result.tflite>

Only the order of the numbers of the first layers changes, up to the first one that mixes the colours, so the
answers stay exactly the same.
"""

import sys
from pathlib import Path

import numpy as np
from ai_edge_litert.interpreter import Interpreter


def main():
    source, target = map(Path, sys.argv[1:])
    content = source.read_bytes()
    interpreter = Interpreter(str(source))
    interpreter.allocate_tensors()
    details = {tensor["index"]: tensor for tensor in interpreter.get_tensor_details()}

    def swap(values):
        nonlocal content
        before = values.tobytes()
        if not values.any():
            return
        if content.count(before) != 1:
            sys.exit("numbers of a first layer were not found once in the file")
        content = content.replace(before, np.ascontiguousarray(values[..., ::-1]).tobytes())

    for operation in interpreter._get_ops_details():
        if operation["op_name"] not in ("CONV_2D", "DEPTHWISE_CONV_2D"):
            continue
        _, weights, bias = operation["inputs"]
        if details[weights]["shape"][3] != 3:
            sys.exit("the first layers do not take 3 colours")
        swap(interpreter.get_tensor(weights))
        if operation["op_name"] == "CONV_2D":
            break
        # Each colour is still on its own, with its own scale.
        swap(interpreter.get_tensor(bias))
        for tensor in (weights, bias):
            scales = details[tensor]["quantization_parameters"]["scales"]
            if len(scales) == 3:
                swap(scales)
    target.write_bytes(content)


if __name__ == "__main__":
    main()
