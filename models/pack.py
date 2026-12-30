# /// script
# requires-python = "==3.12.*"
# dependencies = ["onnx==1.19.*", "onnxruntime==1.23.*", "onnxslim==0.1.*", "numpy<2.4"]
# ///
"""Makes a model small to download: python pack.py <in.onnx> <out.model> --bits 8|16

Only the way its numbers are stored changes. The engine turns them back when it loads the model and calculates
in full precision, which on phones was as fast as 8-bit arithmetic and is exact. The result is gzip.
"""
import argparse
import gzip
import hashlib

import numpy as np
import onnx
import onnxruntime
import onnxslim
from onnx import helper, numpy_helper

# Steps to each side of zero in 8 bits. 127 are possible, but 31 leave more for gzip to find: 30 MB in place of
# 38. Over 27 photos the masks then differ from the original's by 0.4 of 255 in the mean, and by 0.1 with 127.
STEPS = 31

args = argparse.ArgumentParser()
args.add_argument("source")
args.add_argument("out")
args.add_argument("--bits", type=int, choices=[8, 16], required=True)
args = args.parse_args()


def replace(graph, change):
    """`change` gives back what to store in place of an array, and the nodes that make it again."""
    kept, nodes = [], []
    for stored in graph.initializer:
        new = change(stored.name, numpy_helper.to_array(stored))
        if new is None:
            kept.append(stored)
        else:
            kept += [numpy_helper.from_array(value, name) for name, value in new[0].items()]
            nodes += new[1]
    rest = list(graph.node)
    del graph.initializer[:], graph.node[:]
    graph.initializer.extend(kept)
    graph.node.extend(nodes + rest)


def once(graph):
    """The backbone runs twice, and its weights were stored twice."""
    seen, same, kept = {}, {}, []
    for stored in graph.initializer:
        value = numpy_helper.to_array(stored)
        key = (value.dtype.str, value.shape, hashlib.sha256(value.tobytes()).digest())
        if key in seen:
            same[stored.name] = seen[key]
        else:
            seen[key] = stored.name
            kept.append(stored)
    del graph.initializer[:]
    graph.initializer.extend(kept)
    for node in graph.node:
        node.input[:] = [same.get(name, name) for name in node.input]


def in_8_bits(name, value, axis):
    """With a scale for each channel, along `axis`."""
    others = tuple(i for i in range(value.ndim) if i != axis)
    # A channel of zeros would be divided by zero.
    scale = np.maximum(np.abs(value).max(others, keepdims=True), 1e-12) / STEPS
    small = np.clip(np.round(value / scale), -STEPS, STEPS).astype(np.int8)
    stored = {f"{name}_8": small, f"{name}_scale": scale.ravel().astype(np.float32), f"{name}_zero": np.zeros(scale.size, np.int8)}
    return stored, [helper.make_node("DequantizeLinear", list(stored), [name], axis=axis, name=f"{name}_back")]


def positions(tables, name, value):
    """Swin's attention adds a number for each pair of places in its window. It depends only on how far they are
    apart, so (2w - 1)² different ones stand for w⁴."""
    side = round(value.shape[-1] ** 0.5) if value.ndim == 4 else 0
    if side < 2 or value.dtype != np.float32 or value.shape[0] != 1 or value.shape[2:] != (side * side, side * side):
        return None
    places = np.stack(np.meshgrid(np.arange(side), np.arange(side), indexing="ij")).reshape(2, -1)
    apart = places[:, :, None] - places[:, None] + side - 1
    index = (apart[0] * (2 * side - 1) + apart[1]).astype(np.int32)
    table = np.zeros((1, value.shape[1], (2 * side - 1) ** 2), np.float32)
    table[:, :, index] = value
    if not np.array_equal(table[:, :, index], value):
        return None
    stored = {f"{name}_table": table}
    if side not in tables:
        tables[side] = f"positions_{side}"
        stored[tables[side]] = index
    return stored, [helper.make_node("Gather", [f"{name}_table", tables[side]], [name], axis=2, name=f"{name}_back")]


def windows(name, value):
    """Swin's masks for windows that reach over the edge hold only 0 and -100."""
    if value.dtype != np.float32 or value.size < WORTH or not np.isin(value, (0, -100)).all():
        return None
    stored = {f"{name}_8": (value / 100).astype(np.int8), f"{name}_scale": np.float32(100), f"{name}_zero": np.int8(0)}
    return stored, [helper.make_node("DequantizeLinear", list(stored), [name], name=f"{name}_back")]


# Numbers in an array from which on it's packed. The many small ones are 1 % of the file and would each cost a node.
WORTH = 4096


def weights(graph):
    uses = {}
    for node in graph.node:
        for place, name in enumerate(node.input):
            uses.setdefault(name, []).append((node, place))

    def change(name, value):
        used = uses.get(name, [])
        if value.dtype != np.float32 or value.size < WORTH or value.ndim < 2:
            return None
        if not used or not all(node.op_type in ("Conv", "MatMul", "Gemm") and place == 1 for node, place in used):
            return None
        node = used[0][0]
        turned = any(attribute.name == "transB" and attribute.i for attribute in node.attribute)
        return in_8_bits(name, value, 0 if node.op_type == "Conv" or turned else value.ndim - 1)

    return change


def in_16_bits(name, value):
    if value.dtype != np.float32 or value.size < 64:  # its name and its node would be larger
        return None
    return {f"{name}_16": value.astype(np.float16)}, [helper.make_node("Cast", [f"{name}_16"], [name], to=onnx.TensorProto.FLOAT, name=f"{name}_back")]


model = onnx.load(args.source)
graph = model.graph
if args.bits == 8:
    model = onnxslim.slim(model)
    graph = model.graph
    once(graph)
    tables = {}
    replace(graph, lambda name, value: positions(tables, name, value))
    replace(graph, windows)
    replace(graph, weights(graph))
    del graph.value_info[:]
else:
    # The small model lost whole pictures in 8 bits.
    stored = {i.name for i in graph.initializer}
    given = [i for i in graph.input if i.name not in stored]
    del graph.input[:]
    graph.input.extend(given)
    model.ir_version = max(model.ir_version, 4)  # from 4 on, weights needn't be listed as inputs
    replace(graph, in_16_bits)
onnx.checker.check_model(model)
packed = model.SerializeToString()

before, after = (onnxruntime.InferenceSession(m, providers=["CPUExecutionProvider"]) for m in (args.source, packed))
noise = np.random.default_rng(0)
feed = {i.name: noise.normal(size=i.shape).astype(np.float32) for i in before.get_inputs()}
off = np.abs(before.run(None, feed)[0] - after.run(None, feed)[0]).mean()
assert off < 0.01, off  # a mask is from 0 to 1. Both models are far below; this catches a wrong axis
with open(args.out, "wb") as out:
    out.write(gzip.compress(packed, 9, mtime=0))
print(args.out, len(packed), "bytes unpacked, mean difference on noise", off, "SHA-256", hashlib.sha256(packed).hexdigest())
