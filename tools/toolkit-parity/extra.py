"""Encode extra WinUI / Toolkit fixtures and the actual Gallery input replay."""
import csv
import json
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from webp import HEADER, ACCENT, MUTED, FACE, annotated, caption, durations, encode

HERE = Path(__file__).resolve().parent
BASE = HERE.parents[1] / "target/extra-controls"
OUT = HERE.parents[1] / "target/Fluent-Review"


def replay(folder):
    actions = {}
    with (BASE / folder / "events.tsv").open(encoding="utf8") as f:
        for key, i, ms, event, x, y in csv.reader(f, delimiter="\t"):
            steps = actions.setdefault(key, [])
            assert len(steps) == int(i) and int(ms) > 0
            steps.append((int(ms), event, int(x), int(y)))
    expected = {"RangeSelector", "ToolkitColorPicker", "ColorPickerButton", "FocusTracker",
                "TileLayouts", "ParallaxView", "Thumb", "ItemsControl", "AppBarButtons",
                "AppBar", "Hub", "ContentHosts", "OverlayPresenter", "Presenters", "ToolkitParts", "SwapChainPanel"}
    assert set(actions) == expected, set(actions) ^ expected
    for key, steps in actions.items():
        images = [annotated(key, i, step, BASE, folder) for i, step in enumerate(steps)]
        row = encode(OUT, f"{folder}/{key}.webp", images, [s[0] for s in steps])
        row["events"] = steps
        del images
        print(f"Verified Gallery {key} ({row['frames']} frames)", flush=True)
        yield row


def metrics(a, b):
    def mask(im):
        assert im.getpixel((0, 0)) == a.getpixel((0, 0))
        data = np.asarray(im, dtype=np.int16)
        foreground = np.max(np.abs(data - data[0, 0]), axis=2) > 4
        y, x = np.where(foreground)
        if not x.size:
            raise ValueError("Empty scene")
        return data, foreground, np.array([x.min(), y.min(), x.max(), y.max()])
    x, u, first = mask(a)
    y, v, second = mask(b)
    diff = np.abs(x - y)[u | v]
    return dict(mean=round(float(diff.mean()), 3),
                over32=round(float((diff.max(axis=1) > 32).mean() * 100), 2),
                edge=int(np.abs(first - second).max()), exact=bool(not diff.any() and a.tobytes() == b.tobytes()))


def motion_pair(a, b, i, theme):
    # Both magnified regions come directly from the two independent frames.
    # Nearest-neighbor enlargement keeps the actual edge coverage visible.
    scale = a.width / 640
    phase = ["Pointer over", "Pressed", "Released", "Normal"][max(0, i - 1) // 17] if i else "Rest"
    ms = ((i - 1) % 17) * 16 if i else 0
    frame = Image.new("RGB", (1360, 552), "#172334")
    for j, (src, title) in enumerate(((a, "Toolkit"), (b, "Fluent GPUI"))):
        x = 680 * j
        caption(frame, x, "RangeSelector", title, f"{phase}    {ms} ms", 680, ACCENT if j else MUTED)
        cx, cy = round(228.5 * scale), round(180 * scale)
        crop = src.crop((cx-26, cy-26, cx+26, cy+26))
        frame.paste(crop.resize((416, 416), Image.Resampling.NEAREST), (x+132, HEADER))
        ImageDraw.Draw(frame).text((x+340, 507), f"{theme.title()}    /    8x zoom    /    0.25x speed",
                                   fill=MUTED, font=FACE, anchor="mm")
    return frame


def pairs(theme):
    with (HERE / "extra.tsv").open(encoding="utf8") as f:
        for key, group, count in csv.reader(f, delimiter="\t"):
            n = int(count)
            frames, scores = [], []
            for i in range(n):
                name = f"{theme}/{key}/{i:03}.png"
                a, b = [Image.open(BASE / side / name).convert("RGB") for side in ("native", "gpui")]
                assert a.size == b.size, (name, a.size, b.size)
                scores.append(metrics(a, b))
                if key == "RangeMotion":
                    frames.append(motion_pair(a, b, i, theme))
                    continue
                w, h = a.size
                image = Image.new("RGB", (w * 2, h + HEADER), "#172334")
                image.paste(a, (0, HEADER))
                image.paste(b, (w, HEADER))
                caption(image, 0, key, "WinUI 3" if group == "WinUI" else "Windows Community Toolkit",
                        theme.title(), w, MUTED)
                caption(image, w, key, "Fluent GPUI", f"{i+1:02} / {n:02}", w, ACCENT)
                frames.append(image)
            times = durations(n, 105 if n >= 15 else 270 if n > 6 else 820)
            if key == "RangeMotion":
                times = durations(n, 64)
                clock = (BASE / "native" / theme / key / "clock.tsv").read_text().splitlines()
                assert len(clock) == n - 1
                for index, line in enumerate(clock):
                    step, state, ms, length, value, p1, p2 = line.split("\t")
                    assert int(step) == index + 1 and int(ms) == (index % 17) * 16
                    assert int(length) == (167 if state == "Normal" else 250)
                    assert (p1, p2) == ("0,0", "0,1")
                    assert abs(float(value) - {"PointerOver": 1.167, "Pressed": 0.71, "Normal": 0.86}[state]) < 1e-4
            stats = encode(OUT, f"{theme}/{key}.webp", frames, times)
            print(f"Verified {theme}/{key}", flush=True)
            yield dict(**stats, scores=scores)


def build():
    with ThreadPoolExecutor(max_workers=2) as pool:
        day = pool.submit(lambda: list(pairs("light")))
        night = pool.submit(lambda: list(pairs("dark")))
        clips = [*replay("replay"), *replay("replay-dark"), *day.result(), *night.result()]
    (OUT / "validation.json").write_text(json.dumps(clips, indent=2), encoding="utf8")
    archive = OUT.with_suffix(".zip")
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_STORED) as z:
        for path in ["validation.json", *(c["path"] for c in clips)]:
            z.write(OUT / path, path)
    with zipfile.ZipFile(archive) as z:
        assert z.testzip() is None
    print(f"{len(clips)} WebPs verified in {archive}")
    return clips


if __name__ == "__main__":
    build()
