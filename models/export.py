# /// script
# requires-python = "==3.12.*"
# dependencies = ["torch==2.8.*", "torchvision", "transformers==4.55.*", "einops", "kornia", "timm", "onnx==1.19.*", "onnxruntime==1.23.*", "numpy<2.4", "huggingface_hub"]
# [[tool.uv.index]]
# name = "cpu"
# url = "https://download.pytorch.org/whl/cpu"
# explicit = true
# [tool.uv.sources]
# torch = { index = "cpu" }
# torchvision = { index = "cpu" }
# ///
"""Writes Lumen Cutout as ONNX: python export.py <its repository> <out.onnx>

That is BiRefNet-lite without deformable convolutions, which no runtime for phones does fast, and with its
backbone at 640 pixels while the mask keeps 1024. Its makers publish the weights and the changes to the
original's code, but no ONNX.
"""
import sys

import numpy as np
import onnxruntime
import torch
import torch.nn.functional as F
from huggingface_hub import hf_hub_download, snapshot_download
from transformers import AutoModelForImageSegmentation

lumen, out = sys.argv[1:3]
sys.path.insert(0, f"{lumen}/convert")
import birefnet_npu_rewrites
import swin_v69
import v4

SIDE, SMALL = 1024, 640
original = snapshot_download("ZhengPeng7/BiRefNet_lite", revision="2ae66b9b0d60c56f52edeb37328a1fa5e425bfcc")
weights = hf_hub_download("subhashhhhhh/lumen-cutout", "pytorch/lumen_cutout.pt", revision="857cd3bd0918c17abf4690d265dc36f51cf01931")


class Plain(torch.nn.Module):
    """What the retrained weights have in place of each deformable convolution. Sizes and spread as in
    `PlainConv` of its repository, where the reason is, too."""

    def __init__(self, deformable):
        super().__init__()
        old = deformable.regular_conv
        size = old.kernel_size[0]
        spread = 2 if size == 7 else 1
        self.conv = torch.nn.Conv2d(old.in_channels, old.out_channels, size, padding=spread * (size // 2), dilation=spread, bias=old.bias is not None)

    def forward(self, x):
        return self.conv(x)


class Cutout(torch.nn.Module):
    def __init__(self, net):
        super().__init__()
        self.net = net

    def forward(self, image, small):
        return self.net(image, small)[-1].sigmoid()


model = AutoModelForImageSegmentation.from_pretrained(original, trust_remote_code=True).float().eval()
for module in list(model.modules()):
    for name, child in list(module.named_children()):
        if type(child).__name__ == "DeformableConv2d":
            setattr(module, name, Plain(child))
# "4d" and the names below are its own, for the changes that the published weights were trained with.
birefnet_npu_rewrites.apply(model, "4d")
v4.apply(model, SIDE, SMALL, "two,slim,global4,nohalf")
state = torch.load(weights, map_location="cpu", weights_only=True)
missing, extra = model.load_state_dict({name: value.float() for name, value in state.items()}, strict=False)
assert not extra and all(name.startswith("bb.") for name in missing), (missing, extra)
swin_v69.apply(model)
cutout = Cutout(model).eval()

torch.manual_seed(0)
image = F.interpolate(torch.randn(1, 3, 64, 64), size=(SIDE, SIDE), mode="bicubic")
small = F.interpolate(image, size=(SMALL, SMALL), mode="bilinear", antialias=True)
with torch.no_grad():
    expected = cutout(image, small).numpy()
    # The version is part of the file: with another one, it wouldn't be the file that's here.
    torch.onnx.export(cutout, (image, small), out, input_names=["image", "small"], output_names=["mask"], opset_version=17, dynamo=False)
found = onnxruntime.InferenceSession(out).run(None, {"image": image.numpy(), "small": small.numpy()})[0]
off = np.abs(found - expected).max()
assert off < 1e-4, off  # a mask has 256 steps, so that can't be seen
