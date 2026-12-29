"""Produce and verify the lossless WebP evidence and the offline reviewer."""
from __future__ import annotations

import argparse
import base64
import csv
import hashlib
import json
import os
import shutil
import zipfile
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont, features

from measure import CASES, DPI, FRAMES, ROOT, SIZE, THEMES, TOOLS, frame, measure

OUT = ROOT / "target/Toolkit-Review"
FONT = Path(os.environ["WINDIR"]) / "Fonts"
SOURCES = ("native", "gpui", "before")
MODES = (*SOURCES, "compare", "changes")
HEADER = 48
FACE = ImageFont.truetype(str(FONT / "segoeui.ttf"), 19)
BOLD = ImageFont.truetype(str(FONT / "seguisb.ttf"), 20)
TITLE = (241, 247, 255)
MUTED = (179, 197, 216)
ACCENT = (108, 220, 213)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def timeline():
    events = {}
    with (FRAMES / "replay/events.tsv").open(encoding="utf8") as f:
        for key, i, duration, label, x, y in csv.reader(f, delimiter="\t"):
            seq = events.setdefault(key, [])
            if int(i) != len(seq) or int(duration) <= 0:
                raise ValueError(f"Invalid event {key} {i}")
            seq.append([int(duration), label, int(x), int(y)])
    valid = {name for name, *_ in CASES}
    if set(events) != valid:
        raise ValueError("Missing or unknown Gallery replay events")
    return events


def caption(canvas, offset, key, label, end, width, accent):
    d = ImageDraw.Draw(canvas)
    d.text((offset + 24, 23), key, font=BOLD, fill=TITLE, anchor="lm")
    d.text((offset + 40 + d.textlength(key, font=BOLD), 24), label,
           font=FACE, fill=accent, anchor="lm")
    d.text((offset + width - 24, 24), end, font=FACE, fill=MUTED, anchor="rm")


def paired(key, left, right, old, step, total, theme):
    w, h = SIZE
    result = Image.new("RGB", (2 * w, h + HEADER), "#172334")
    result.paste(left, (0, HEADER))
    result.paste(right, (w, HEADER))
    caption(result, 0, key,
            "Before  /  GPUI 82579ff" if old else "Windows Community Toolkit  /  141e405e",
            theme.title(), w, MUTED)
    caption(result, w, key, "Fluent GPUI  /  Current", f"{step+1:02} / {total:02}", w, ACCENT)
    ImageDraw.Draw(result).line((w, 9, w, HEADER - 10), fill="#516277", width=1)
    return result


def annotated(key, i, step):
    _, label, x, y = step
    with Image.open(FRAMES / f"replay/{key}/{i:03}.png") as im:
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


def encode(path, images, times):
    if len(images) != len(times) or len(images) < 2:
        raise ValueError(f"Incomplete clip {path}")
    file = OUT / path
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


def render_pair(args):
    (key, _, n, ms, _), theme = args
    times = durations(n, ms)
    results = []
    current = [frame("gpui", theme, key, i) for i in range(n)]
    results.append(encode(f"gpui/{theme}/{key}.webp", current, times))
    for side, folder, mode in (("native", "native", "compare"), ("baseline", "before", "changes")):
        left = [frame(side, theme, key, i) for i in range(n)]
        results.append(encode(f"{folder}/{theme}/{key}.webp", left, times))
        pair = [paired(key, a, b, side == "baseline", i, n, theme)
                for i, (a, b) in enumerate(zip(left, current))]
        results.append(encode(f"{mode}/{theme}/{key}.webp", pair, times))
        del pair, left
    print(f"Verified {theme}/{key}", flush=True)
    return results


def render_replay(args):
    key, steps = args
    images = [annotated(key, i, step) for i, step in enumerate(steps)]
    result = encode(f"replay/{key}.webp", images, [step[0] for step in steps])
    print(f"Verified replay/{key}", flush=True)
    return result


def overview(theme):
    """Keep the raw paired dimensions, order and cadence for a continuous review."""
    name = f"Toolkit-{theme.title()}.webp"
    target = OUT / name
    with ExitStack() as stack:
        inputs = [stack.enter_context(Image.open(OUT / f"compare/{theme}/{key}.webp"))
                  for key, *_ in CASES]
        expected = runs(pair for im in inputs for pair in decoded(im))
        times = [ms for _, ms in expected]
        if len(times) != sum(im.n_frames for im in inputs):
            raise ValueError("Unexpected duplicate caption in the comparisons")
        for im in inputs:
            im.seek(0)
        inputs[0].save(target, format="WEBP", save_all=True, append_images=inputs[1:],
                       duration=times, loop=0, lossless=True, quality=80, method=3)
    with Image.open(target) as im:
        if not im.is_animated or im.info["loop"] != 0 or runs(decoded(im)) != expected:
            raise ValueError(f"Overview pixels or timings changed: {theme}")
        stats = dict(path=name, width=im.width, height=im.height, samples=len(times),
                     frames=im.n_frames, ms=sum(times), sha256=checksum(target.read_bytes()))
    print(f"Verified {name}", flush=True)
    return stats


def verify_existing(paths):
    # Reusing the HTML template must never silently accept changed WebPs.
    old = json.loads((OUT / "validation.json").read_text(encoding="utf8"))
    for item in old["clips"]:
        if item["path"] in paths:
            if checksum((OUT / item["path"]).read_bytes()) != item["sha256"]:
                raise ValueError(f"File changed: {item['path']}")
            paths.remove(item["path"])
            yield item
    if paths:
        raise ValueError(f"Missing clips: {paths}")


def asset(path):
    return base64.b64encode((OUT / path).read_bytes()).decode("ascii")


def read(name):
    return (TOOLS / name).read_text(encoding="utf8")


def report(rows, clips, events, info):
    lines = [
        "# 控件对照与公开接口",
        "",
        f"共 {len(CASES)} 个控件、{len(rows)} 组明暗主题对照、{sum(map(len,events.values()))} 个 "
        f"Gallery 操作采样和 {len(clips)} 个经解码核验的无损 WebP。",
        "",
        "点击表中的链接可直接查看动图。前后两列为每个控件在所有对照帧上的平均通道差，"
        "每帧都选取原版、旧版和新版的前景并集。外框列显示整体前景四条边的最大偏差。"
        "具体算法见 [说明](README.md)。所有结论留给验收人填写。",
        "",
        "| 分组 | 控件 | 原版与新版 | 改造前后 | 操作 | 改造前 | 新版 | 最大外框偏差 |",
        "| --- | --- | --- | --- | --- | ---: | ---: | ---: |",
    ]
    for key, group, *_ in CASES:
        subset = [r for r in rows if r["control"] == key]
        old, new = (sum(float(r[col]) for r in subset) / len(subset)
                    for col in ("before_rgb_same_area", "current_rgb_same_area"))
        edge = max(int(r["max_edge_delta_px"]) for r in subset)
        def links(folder):
            return f"[浅]({folder}/light/{key}.webp) · [深]({folder}/dark/{key}.webp)"
        lines.append(f"| {group} | {key} | {links('compare')} | {links('changes')} | "
                     f"[回放](replay/{key}.webp) | {old:.2f} | {new:.2f} | {edge} px |")
    lines.extend(["", "下列示例假设当前作用域已导入 Fluent 控件和 GPUI 的 ParentElement，"
                  "并已创建所需的输入状态、示例数据和回调。"])
    for key, *_ in CASES:
        data = info[key]
        lines.extend(["", f"## {key}", "", data["look"], "", data["detail"],
                      "", "```rust", data["api"], "```"])
    (OUT / "controls.md").write_text("\n".join(lines)+"\n", encoding="utf8")


def build_page(rows, clips, events):
    info = json.loads(read("review.json"))
    report(rows, clips, events, info)
    dataset = []
    for key, group, n, ms, title in CASES:
        item = dict(key=key, group=group, title=title, times=durations(n, ms), **info[key])
        for theme in THEMES:
            selected = [r for r in rows if r["control"] == key and r["theme"] == theme]
            item[theme] = dict(
                metrics=[[float(r["mean_abs_rgb"]), float(r["over_32_pct"]),
                          int(r["max_edge_delta_px"]), float(r["before_rgb_same_area"]),
                          float(r["current_rgb_same_area"])] for r in selected],
                files={side: asset(f"{side}/{theme}/{key}.webp") for side in MODES},
            )
        if key in events:
            item["events"] = events[key]
            item["replay"] = asset(f"replay/{key}.webp")
        dataset.append(item)
    payload = dict(size=SIZE, dpi=DPI, clips=len(clips), dataset=dataset,
                   reels={theme: asset(f"Toolkit-{theme.title()}.webp") for theme in THEMES},
                   csv=asset("measurements.csv"),
                   revision=checksum("".join(c["sha256"] for c in clips).encode())[:16])
    html = (read("viewer.html").replace("/* STYLE */", read("viewer.css"))
            .replace("/* SCRIPT */", read("viewer.js"))
            .replace("/* DATA */", json.dumps(payload, ensure_ascii=False, separators=(",", ":"))
                     .replace("</", "<\\/")))
    (OUT / "index.html").write_text(html, encoding="utf8")
    shutil.copyfile(TOOLS / "README.md", OUT / "README.md")


def bundle(clips):
    files = ["index.html", "README.md", "controls.md", "measurements.csv", "validation.json", "events.tsv",
             "inputs.json", "cases.tsv"] + [item["path"] for item in clips]
    sums = [f"{checksum((OUT / name).read_bytes())}  {name}\n" for name in files]
    (OUT / "SHA256SUMS.txt").write_text("".join(sums), encoding="ascii")
    archive = OUT.with_suffix(".zip")
    with zipfile.ZipFile(archive, mode="w", compression=zipfile.ZIP_DEFLATED, compresslevel=5) as z:
        for name in [*files, "SHA256SUMS.txt"]:
            z.write(OUT / name, f"{OUT.name}/{name}")
    with zipfile.ZipFile(archive) as z:
        corrupt = z.testzip()
        if corrupt is not None:
            raise ValueError(f"Broken zip entry {corrupt}")
    print(f"{archive}  {archive.stat().st_size / 2**20:.1f} MiB")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reuse", choices=["pairs", "all"],
                        help="Reuse previously verified clips during viewer development only")
    parser.add_argument("--clips-only", action="store_true")
    parser.add_argument("--publish-previews", action="store_true",
                        help="Also update the two review reels beside this script.")
    parser.add_argument("--jobs", type=int, default=2)
    args = parser.parse_args()
    if not features.check("webp_anim"):
        raise RuntimeError("Animated WebP encoder required")
    OUT.mkdir(parents=True, exist_ok=True)
    events = timeline()
    if args.reuse:
        with (OUT / "measurements.csv").open(encoding="utf8") as f:
            rows = list(csv.DictReader(f))
    else:
        rows = measure()
        shutil.copyfile(FRAMES / "measurements.csv", OUT / "measurements.csv")
    for name in ("cases.tsv", "inputs.json"):
        shutil.copyfile(TOOLS / name, OUT / name)
    shutil.copyfile(FRAMES / "replay/events.tsv", OUT / "events.tsv")
    pairs = [(case, theme) for case in CASES for theme in THEMES]
    if args.reuse:
        paths = {f"{mode}/{theme}/{c[0]}.webp" for c, theme in pairs for mode in MODES}
        if args.reuse == "all":
            paths.update(f"replay/{key}.webp" for key in events)
        clips = list(verify_existing(paths))
    else:
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            clips = [item for group in pool.map(render_pair, pairs) for item in group]
    if args.reuse != "all":
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            clips.extend(pool.map(render_replay, events.items()))
    if len(clips) != len(pairs) * len(MODES) + len(events):
        raise ValueError("Incomplete evidence set")
    if args.reuse == "all":
        reels = list(verify_existing({f"Toolkit-{t.title()}.webp" for t in THEMES}))
    else:
        with ThreadPoolExecutor(max_workers=min(args.jobs, 2)) as pool:
            reels = list(pool.map(overview, THEMES))
    clips.extend(reels)
    if args.publish_previews:
        for reel in reels:
            shutil.copyfile(OUT / reel["path"], TOOLS / reel["path"])
    verification = dict(toolkit="141e405ebd79545e9a8436c87a1069a01db355b1",
                        before="82579ffcb97509bd9f21f4aa121cd1b83f7820c4",
                        size=SIZE, scale=DPI, pairs=len(rows),
                        identical=sum(int(r["identical"]) for r in rows),
                        event_samples=sum(map(len, events.values())), clips=clips)
    (OUT / "validation.json").write_text(json.dumps(verification, indent=2), encoding="utf8")
    print(f"{len(clips)} WebPs verified by decoding and comparing RGB pixels and timings.")
    if not args.clips_only:
        build_page(rows, clips, events)
        bundle(clips)


if __name__ == "__main__":
    main()
