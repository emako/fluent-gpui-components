"""Compare independent, identically sized renders. Empty background is never counted as a match."""
from __future__ import annotations

import csv
import hashlib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parents[1]
FRAMES = ROOT / "target" / "toolkit-parity"
CASES = [
    (key, group, int(count), int(ms), title)
    for key, group, count, ms, title in csv.reader(
        (TOOLS / "cases.tsv").read_text(encoding="utf8").splitlines(), delimiter="\t"
    )
]
THEMES = ("light", "dark")
with Image.open(FRAMES / "native/light/UniformGrid/000.png") as sample:
    SIZE = sample.size
if SIZE[0] * 9 != SIZE[1] * 16:
    raise ValueError(f"Unexpected 640 × 360 aspect ratio: {SIZE}")
DPI = SIZE[0] / 640


def load(path: Path) -> Image.Image:
    with Image.open(path) as source:
        assert source.size == SIZE, (path, source.size, SIZE)
        if "A" in source.getbands():
            assert source.getextrema()[3] == (255, 255), (path, "unexpected transparency")
        return source.convert("RGB")


def frame(side, theme, key, i):
    return load(FRAMES / side / theme / key / f"{i:03}.png")


def metrics(native, actual, before):
    # Active region is the union of both foregrounds. This also counts content
    # missing from either side.
    background = native[0, 0, :]
    if not np.array_equal(background, actual[0, 0, :]):
        raise ValueError(f"Background mismatch: {background} vs {actual[0,0,:]}")
    a = np.max(np.abs(native - background), 2) > 4
    b = np.max(np.abs(actual - background), 2) > 4
    union = a | b
    count = int(union.sum())
    if not a.any() or not b.any():
        raise ValueError("Blank frame on one or both sides")
    diff = np.abs(native[union] - actual[union])
    # The improvement comparison uses ONE common support across all three
    # versions. An oversized original control must not dilute just one side.
    old = np.max(np.abs(before - background), 2) > 4
    if not old.any() or not np.array_equal(before[0, 0, :], background):
        raise ValueError("Empty or incorrectly themed baseline")
    support = old | union
    ref = native[support]
    old_mae = np.abs(ref - before[support]).mean()
    new_mae = np.abs(ref - actual[support]).mean()

    def box(mask):
        y = np.flatnonzero(mask.any(1))
        x = np.flatnonzero(mask.any(0))
        if not len(x):
            return np.array([-1]*4)
        return np.array([x[0], y[0], x[-1], y[-1]])

    return {
        "active_pixels": count,
        "mean_abs_rgb": round(float(diff.mean()), 3),
        "over_32_pct": round(float((diff.max(1) > 32).mean() * 100), 3),
        "max_edge_delta_px": int(np.abs(box(a) - box(b)).max()),
        "identical": int(np.array_equal(native, actual)),
        "three_way_pixels": int(support.sum()),
        "before_rgb_same_area": round(float(old_mae), 3),
        "current_rgb_same_area": round(float(new_mae), 3),
        "max_edge_delta_dip": round(float(np.abs(box(a) - box(b)).max()) / DPI, 3),
    }


def check(pair):
    (key, group, n, _, _), theme = pair
    seen = set()
    references = set()
    rows = []
    for i in range(n):
        ref = np.asarray(frame("native", theme, key, i), dtype=np.int16)
        gpui = np.asarray(frame("gpui", theme, key, i), dtype=np.int16)
        seen.add(hashlib.sha256(gpui).digest())
        references.add(hashlib.sha256(ref).digest())
        row = dict(group=group, control=key, theme=theme, step=i)
        baseline = np.asarray(frame("baseline", theme, key, i), dtype=np.int16)
        row.update(metrics(ref, gpui, baseline))
        rows.append(row)
    if min(len(seen),len(references))<2:
        raise ValueError(f"Missing motion in {theme}/{key}")
    return rows


def measure(edge_limit=4.0, strict=False):
    pairs = [(case, theme) for case in CASES for theme in THEMES]
    with ThreadPoolExecutor(max_workers=3) as pool:
        groups = list(pool.map(check, pairs))
    rows = [r for group in groups for r in group]
    with (FRAMES / "measurements.csv").open("w", newline="", encoding="utf8") as f:
        writer = csv.DictWriter(f, fieldnames=rows[0].keys())
        writer.writeheader()
        writer.writerows(rows)
    for name, *_ in CASES:
        subset = [r for r in rows if r["control"] == name]
        worst = max(subset, key=lambda r: r["mean_abs_rgb"])
        print(f"{name:26} MAE {np.mean([r['mean_abs_rgb'] for r in subset]):6.2f}"
              f"  >32 {np.mean([r['over_32_pct'] for r in subset]):6.2f}%"
              f"  max edge {max(r['max_edge_delta_px'] for r in subset):3d}px"
              f"  worst {worst['theme']}/{worst['step']:02} {worst['mean_abs_rgb']:6.2f}")
    # Catch broken measurement or clipping. This coarse regression check
    # does not accept a visual match on behalf of the reviewer.
    failed = [r for r in rows if r["max_edge_delta_dip"] > edge_limit or (strict and not r["identical"])]
    if failed:
        raise ValueError(f"{len(failed)} samples outside comparison limits: {failed[:3]}")
    return rows


if __name__ == "__main__":
    import argparse
    parser=argparse.ArgumentParser()
    parser.add_argument("--max-edge-dip",type=float,default=4.0)
    parser.add_argument("--strict",action="store_true",help="Require identical RGB in every pixel.")
    args=parser.parse_args()
    measure(args.max_edge_dip,args.strict)
