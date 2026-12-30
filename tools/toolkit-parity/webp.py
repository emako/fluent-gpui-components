"""Shared lossless WebP encoder, event markers and decode verification."""
import hashlib
import os
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

FONT = Path(os.environ["WINDIR"]) / "Fonts"
HEADER = 48
FACE = ImageFont.truetype(str(FONT / "segoeui.ttf"), 19)
BOLD = ImageFont.truetype(str(FONT / "seguisb.ttf"), 20)
TITLE = (241, 247, 255)
MUTED = (179, 197, 216)
ACCENT = (108, 220, 213)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def caption(canvas, offset, key, label, end, width, accent):
    d = ImageDraw.Draw(canvas)
    d.text((offset + 24, 23), key, font=BOLD, fill=TITLE, anchor="lm")
    d.text((offset + 40 + d.textlength(key, font=BOLD), 24), label,
           font=FACE, fill=accent, anchor="lm")
    d.text((offset + width - 24, 24), end, font=FACE, fill=MUTED, anchor="rm")


def annotated(key, i, step, frames, folder="replay"):
    _, label, x, y = step
    with Image.open(frames / f"{folder}/{key}/{i:03}.png") as im:
        w, h = im.size
        result = Image.new("RGB", (w, h + HEADER), "#172334")
        result.paste(im.convert("RGB"), (0, HEADER))
    caption(result, 0, key, "Gallery  /  GPUI input", f"{i+1:02}    {label}", w, ACCENT)
    if x >= 0 and y >= 0:
        d = ImageDraw.Draw(result)
        y += HEADER
        for r, color in [(15, "#132132"), (13, "#ffbd55"), (10, "#132132")]:
            d.ellipse((x-r, y-r, x+r, y+r), outline=color, width=2 if r != 13 else 3)
    return result


def runs(frames):
    # Encoders are free to combine consecutive identical frames.
    result = []
    for im, ms in frames:
        digest = checksum(im.tobytes())
        if result and result[-1][0] == digest:
            result[-1][1] += ms
        else:
            result.append([digest, ms])
    return result


def decoded(im):
    for idx in range(im.n_frames):
        im.seek(idx)
        im.load()
        yield im.convert("RGB"), im.info["duration"]


def encode(out, path, images, times):
    if len(images) != len(times) or len(images) < 2:
        raise ValueError(f"Incomplete clip {path}")
    file = out / path
    file.parent.mkdir(parents=True, exist_ok=True)
    images[0].save(file, format="WEBP", save_all=True, append_images=images[1:],
                   duration=times, loop=0, lossless=True, quality=80, method=3)
    with Image.open(file) as im:
        if im.format != "WEBP" or not im.is_animated or im.info.get("loop") != 0:
            raise ValueError(f"Not a looping animated WebP: {path}")
        if im.size != images[0].size or runs(decoded(im)) != runs(zip(images, times)):
            raise ValueError(f"WebP RGB or duration verification failed: {path}")
        return dict(path=path, width=im.width, height=im.height, samples=len(images),
                    frames=im.n_frames, ms=sum(times), sha256=checksum(file.read_bytes()))


def durations(count, ms):
    result = [ms] * count
    result[0] += 400
    result[-1] += 650
    return result
