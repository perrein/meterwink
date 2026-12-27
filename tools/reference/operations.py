"""Makes a small model without any use, that has the operations that the models of the firmware do not have.

    pip install tensorflow
    python operations.py ../../firmware/ocr/tests/operations.tflite

Its weights are random. Models that the user adds may have these operations: `generate.py` records what
TensorFlow Lite answers, and the tests of the engine compare.
"""

import sys
from pathlib import Path

import numpy as np
import tensorflow as tf
from tensorflow.keras import Input, Model, layers

SIZE = (32, 20, 3)


def main():
    tf.keras.utils.set_random_seed(1)
    scale = np.random.default_rng(1)

    # Steps on their own, which stay as they are: multiplications, additions, leaky activations.
    def steps(x, channels):
        x = x * tf.constant(scale.uniform(0.2, 1.8, channels), tf.float32)
        x = x + tf.constant(scale.uniform(-0.5, 0.5, channels), tf.float32)
        return tf.nn.leaky_relu(x, 0.1)

    image = Input(SIZE, batch_size=1)
    x = layers.Lambda(lambda x: steps(x * (1 / 128) + tf.constant(-1.0), 3))(image)
    x = layers.Conv2D(12, 3, padding="same")(x)
    x = layers.Lambda(lambda x: steps(x, 12))(x)
    x = layers.MaxPool2D()(x)
    # Two branches.
    a = layers.Conv2D(12, 1, activation="relu6")(x)
    b = layers.DepthwiseConv2D(3, padding="same")(x)
    x = layers.Add()([a, layers.Conv2D(12, 1)(b)])
    x = layers.Conv2D(16, 3, strides=2, activation="relu")(x)
    x = layers.GlobalAveragePooling2D(keepdims=True)(x)
    x = layers.Lambda(lambda x: tf.reshape(tf.transpose(x, (0, 3, 1, 2)), (1, 16)))(x)
    x = layers.Dense(20, activation="relu")(x)
    model = Model(image, layers.Dense(11, activation="softmax")(x))

    def examples():
        for _ in range(100):
            small = scale.uniform(0, 255, (1, 8, 5, 3)).astype(np.float32)
            yield [np.kron(small, np.ones((1, 4, 4, 1), np.float32))]

    converter = tf.lite.TFLiteConverter.from_keras_model(model)
    converter.optimizations = [tf.lite.Optimize.DEFAULT]
    converter.representative_dataset = examples
    converter.target_spec.supported_ops = [tf.lite.OpsSet.TFLITE_BUILTINS_INT8]
    Path(sys.argv[1]).write_bytes(converter.convert())


if __name__ == "__main__":
    main()
