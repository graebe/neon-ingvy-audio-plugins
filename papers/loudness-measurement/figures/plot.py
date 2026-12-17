#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Torben Gräber
"""Turn data.csv (written by the ni-loudness `paper_figures` example) into the
paper's SVG figures and results.md. Standard library only.

    . scripts/rust-env.sh
    cargo run -p ni-loudness --release --example paper_figures \\
        > papers/loudness-measurement/figures/data.csv
    python3 papers/loudness-measurement/figures/plot.py
"""

import math
import os

HERE = os.path.dirname(os.path.abspath(__file__))


def load(path):
    sections, name = {}, None
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if line.startswith("## "):
                name = line[3:]
                sections[name] = []
            elif line.startswith("#") or not line or name is None:
                continue
            else:
                sections[name].append(line.split(","))
    out = {}
    for k, rows in sections.items():
        header, body = rows[0], rows[1:]
        out[k] = [dict(zip(header, r)) for r in body]
    return out


def num(v):
    try:
        return float(v)
    except ValueError:
        return float("nan")


def finite(v):
    return not (math.isnan(v) or math.isinf(v))


# ---------------------------------------------------------------- SVG

STYLE = """<style>
svg{--surface:#fcfcfb;--text:#0b0b0b;--text2:#52514e;--muted:#898781;--grid:#e1e0d9;--axis:#c3c2b7;--s1:#2a78d6;--s2:#eb6834;--s3:#1baf7a;--s4:#8a5cd6;--s5:#c2357a}
@media (prefers-color-scheme:dark){svg{--surface:#1a1a19;--text:#ffffff;--text2:#c3c2b7;--muted:#898781;--grid:#2c2c2a;--axis:#383835;--s1:#3987e5;--s2:#d95926;--s3:#199e70;--s4:#9a70e0;--s5:#d24a8c}}
text{font-family:system-ui,-apple-system,"Segoe UI",sans-serif;fill:var(--text2);font-size:12px}
.t{fill:var(--text);font-size:13px;font-weight:600}.m{fill:var(--muted);font-size:11px}
.g{stroke:var(--grid);stroke-width:1}.a{stroke:var(--axis);stroke-width:1}
.l{fill:none;stroke-width:2;stroke-linejoin:round;stroke-linecap:round}
.d{stroke-dasharray:5 4}.thin{stroke-width:1.25}
.s1{stroke:var(--s1)}.s2{stroke:var(--s2)}.s3{stroke:var(--s3)}.s4{stroke:var(--s4)}.s5{stroke:var(--s5)}.sm{stroke:var(--muted)}
.f1{fill:var(--s1)}.f2{fill:var(--s2)}.f3{fill:var(--s3)}.f4{fill:var(--s4)}.f5{fill:var(--s5)}.fm{fill:var(--muted)}
</style>"""


class Svg:
    def __init__(self, w, h, title):
        self.w, self.h, self.title = w, h, title
        self.parts = [f'<rect width="{w}" height="{h}" fill="var(--surface)"/>',
                      f'<text class="t" x="64" y="22">{esc(title)}</text>']

    def add(self, s):
        self.parts.append(s)

    def write(self, path):
        head = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {self.w} {self.h}" '
                f'width="{self.w}" height="{self.h}" role="img" aria-label="{esc(self.title)}">')
        with open(path, "w", encoding="utf-8") as f:
            f.write(head + STYLE + "".join(self.parts) + "</svg>\n")


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


class Panel:
    """A plot area: x0..x1, y0..y1 in pixels; data ranges; log or linear x."""

    def __init__(self, svg, box, xr, yr, logx=False, title=None, xlabel=None, ylabel=None):
        self.svg, self.box, self.xr, self.yr, self.logx = svg, box, xr, yr, logx
        x0, y0, x1, y1 = box
        if title:
            svg.add(f'<text x="{x0}" y="{y0 - 10}">{esc(title)}</text>')
        if xlabel:
            svg.add(f'<text class="m" x="{(x0 + x1) / 2}" y="{y1 + 34}" text-anchor="middle">{esc(xlabel)}</text>')
        if ylabel:
            svg.add(f'<text class="m" x="{x0 - 46}" y="{(y0 + y1) / 2}" text-anchor="middle" '
                    f'transform="rotate(-90 {x0 - 46} {(y0 + y1) / 2})">{esc(ylabel)}</text>')

    def X(self, v):
        x0, _, x1, _ = self.box
        a, b = self.xr
        if self.logx:
            v, a, b = math.log10(v), math.log10(a), math.log10(b)
        return x0 + (v - a) / (b - a) * (x1 - x0)

    def Y(self, v):
        _, y0, _, y1 = self.box
        a, b = self.yr
        return y1 - (v - a) / (b - a) * (y1 - y0)

    def grid(self, xticks, yticks, xfmt=str, yfmt=str):
        x0, y0, x1, y1 = self.box
        for t in yticks:
            y = self.Y(t)
            self.svg.add(f'<line class="g" x1="{x0}" x2="{x1}" y1="{y:.1f}" y2="{y:.1f}"/>')
            self.svg.add(f'<text class="m" x="{x0 - 6}" y="{y + 4:.1f}" text-anchor="end">{yfmt(t)}</text>')
        for t in xticks:
            x = self.X(t)
            self.svg.add(f'<line class="g" x1="{x:.1f}" x2="{x:.1f}" y1="{y0}" y2="{y1}"/>')
            self.svg.add(f'<text class="m" x="{x:.1f}" y="{y1 + 16}" text-anchor="middle">{xfmt(t)}</text>')
        self.svg.add(f'<line class="a" x1="{x0}" x2="{x1}" y1="{y1}" y2="{y1}"/>')
        self.svg.add(f'<line class="a" x1="{x0}" x2="{x0}" y1="{y0}" y2="{y1}"/>')

    def line(self, xs, ys, cls, clip=True):
        lo, hi = min(self.yr), max(self.yr)
        runs, cur = [], []
        for x, y in zip(xs, ys):
            if not finite(y) or (clip and (y < lo or y > hi)):
                if clip and finite(y):
                    y = min(max(y, lo), hi)
                    cur.append((x, y))
                if cur:
                    runs.append(cur)
                cur = []
                continue
            cur.append((x, y))
        if cur:
            runs.append(cur)
        for r in runs:
            if len(r) < 2:
                continue
            pts = " ".join(f"{self.X(x):.1f},{self.Y(y):.1f}" for x, y in r)
            self.svg.add(f'<polyline class="l {cls}" points="{pts}"/>')

    def hline(self, y, cls, label=None, right=True):
        x0, _, x1, _ = self.box
        yy = self.Y(y)
        self.svg.add(f'<line class="l thin {cls}" x1="{x0}" x2="{x1}" y1="{yy:.1f}" y2="{yy:.1f}"/>')
        if label:
            self.svg.add(f'<text class="m" x="{x1 - 4 if right else x0 + 4}" y="{yy - 5:.1f}" '
                         f'text-anchor="{"end" if right else "start"}">{esc(label)}</text>')

    def vline(self, x, cls, label=None):
        _, y0, _, y1 = self.box
        xx = self.X(x)
        self.svg.add(f'<line class="l thin {cls}" x1="{xx:.1f}" x2="{xx:.1f}" y1="{y0}" y2="{y1}"/>')
        if label:
            self.svg.add(f'<text class="m" x="{xx + 4:.1f}" y="{y0 + 12}">{esc(label)}</text>')


def legend(svg, x, y, items):
    """items: (class, label, dashed)"""
    for i, (cls, label, dashed) in enumerate(items):
        yy = y + i * 18
        svg.add(f'<line class="l {cls}{" d" if dashed else ""}" x1="{x}" x2="{x + 22}" y1="{yy}" y2="{yy}"/>')
        svg.add(f'<text x="{x + 28}" y="{yy + 4}">{esc(label)}</text>')


def hz(v):
    return f"{v / 1000:g}k" if v >= 1000 else f"{v:g}"


# ------------------------------------------------------------- figures

def fig1(d):
    rows = d["kw_response"]
    f = [num(r["freq"]) for r in rows]
    svg = Svg(760, 640, "Figure 1. K-weighting: the two stages at 48 kHz, and the cost of re-using them")
    p = Panel(svg, (80, 70, 560, 300), (10, 21500), (-25, 6), logx=True,
              title="Magnitude response at 48 kHz, dB", ylabel="dB")
    xt = [10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000]
    p.grid(xt, [-24, -18, -12, -6, 0, 6], hz)
    p.line(f, [num(r["shelf48"]) for r in rows], "s2")
    p.line(f, [num(r["hp48"]) for r in rows], "s3")
    p.line(f, [num(r["total48"]) for r in rows], "s1")
    legend(svg, 580, 90, [("s2", "stage 1: shelf (head)", False),
                          ("s3", "stage 2: RLB high pass", False),
                          ("s1", "K-weighting (cascade)", False)])
    q = Panel(svg, (80, 370, 560, 590), (10, 21500), (-1.0, 1.5), logx=True,
              title="Error against the 48 kHz response, dB", xlabel="frequency, Hz", ylabel="dB")
    q.grid(xt, [-1.0, -0.5, 0, 0.5, 1.0, 1.5], hz, lambda v: f"{v:g}")
    q.line(f, [num(r["err_reused44"]) for r in rows], "s2")
    q.line(f, [num(r["err_designed44"]) for r in rows], "s1")
    q.line(f, [num(r["err_designed96"]) for r in rows], "s3")
    q.line(f, [num(r["reused96"]) - num(r["total48"]) for r in rows], "s4 d")
    legend(svg, 580, 390, [("s2", "48k coefficients at 44.1k", False),
                           ("s4", "48k coefficients at 96k", True),
                           ("s1", "designed at 44.1k (engine)", False),
                           ("s3", "designed at 96k (engine)", False)])
    svg.add('<text class="m" x="580" y="480">96 kHz re-use leaves the panel</text>')
    svg.add('<text class="m" x="580" y="494">below 1 kHz (-2.8 dB at 100 Hz).</text>')
    svg.write(os.path.join(HERE, "fig1-kweighting.svg"))


def fig2(d):
    rows = d["tp_sweep_48k"]
    f = [num(r["freq"]) for r in rows]
    col = lambda k: [num(r[k]) for r in rows]
    svg = Svg(760, 640, "Figure 2. True-peak reading error of a steady tone's crests, fs = 48 kHz")
    xt = [0, 4000, 8000, 12000, 16000, 20000]
    yt = [-1.0, -0.8, -0.6, -0.4, -0.2, 0, 0.2]
    p = Panel(svg, (80, 70, 560, 300), (0, 22500), (-1.0, 0.3),
              title="Interpolated points only (worst crest; dashed: 20 log cos(pi f / L fs))", ylabel="dB")
    p.grid(xt, yt, hz, lambda v: f"{v:g}")
    p.line(f, col("ITU 4x (48 taps) min"), "s5")
    p.line(f, col("ITU 4x (48 taps) max"), "s5 thin d")
    p.line(f, col("4x min"), "s2")
    p.line(f, col("8x min"), "s1")
    p.line(f, col("16x min"), "s3")
    for l, c in [(4, "s2"), (8, "s1"), (16, "s3")]:
        p.line(f, col(f"bound {l}x"), f"{c} thin d")
    legend(svg, 580, 90, [("s5", "BS.1770 Annex 2 example, 4x", False),
                          ("s5 thin", "  same, worst over-read", True),
                          ("s2", "64 taps/phase, 4x", False),
                          ("s1", "64 taps/phase, 8x", False),
                          ("s3", "64 taps/phase, 16x", False)])
    svg.add('<text class="m" x="580" y="200">Sample peak (no interpolation)</text>')
    svg.add('<text class="m" x="580" y="214">reads -3.0 dB at 12 kHz and</text>')
    svg.add('<text class="m" x="580" y="228">-11.7 dB at 20 kHz: off scale.</text>')
    q = Panel(svg, (80, 370, 560, 590), (0, 22500), (-0.1, 0.02),
              title="With the parabolic crest refinement (note the scale)", xlabel="frequency, Hz", ylabel="dB")
    q.grid(xt, [-0.1, -0.08, -0.06, -0.04, -0.02, 0, 0.02], hz, lambda v: f"{v:g}")
    q.line(f, col("4x + crest min"), "s2")
    q.line(f, col("8x + crest (engine at 44.1/48 kHz) min"), "s1")
    q.line(f, col("16x + crest min"), "s3")
    q.line(f, col("8x min"), "s1 thin d")
    legend(svg, 580, 390, [("s2", "4x + crest", False),
                           ("s1", "8x + crest (this engine)", False),
                           ("s3", "16x + crest", False),
                           ("s1 thin", "8x, points only", True)])
    svg.write(os.path.join(HERE, "fig2-truepeak.svg"))


def fig3(d):
    rows = d["gate_case4"]
    s = d["gate_case4_summary"][0]
    t = [num(r["time"]) for r in rows]
    svg = Svg(760, 400, "Figure 3. Gating, EBU Tech 3341 case 4 (stereo 1 kHz, 10/10/60/10/10 s)")
    p = Panel(svg, (80, 60, 600, 340), (0, 100), (-80, -15),
              xlabel="time, s", ylabel="LUFS")
    p.grid([0, 10, 20, 40, 60, 80, 90, 100], [-80, -70, -60, -50, -40, -30, -20], lambda v: f"{v:g}")
    p.line(t, [num(r["block"]) for r in rows], "s1")
    p.line(t, [num(r["integrated"]) for r in rows], "s2")
    p.hline(-70.0, "sm d", "absolute gate -70 LUFS")
    p.hline(num(s["relative_gate"]), "s3 d", f"relative gate {num(s['relative_gate']):.2f} LUFS")
    legend(svg, 612, 80, [("s1", "400 ms block (= M)", False),
                          ("s2", "integrated so far", False),
                          ("s3", "relative gate", True),
                          ("sm", "absolute gate", True)])
    svg.add(f'<text class="m" x="612" y="170">I = {num(s["integrated"]):.2f} LUFS</text>')
    svg.add(f'<text class="m" x="612" y="186">ungated mean {num(s["ungated_mean"]):.2f}</text>')
    svg.add(f'<text class="m" x="612" y="202">abs-gated mean {num(s["abs_gated_mean"]):.2f}</text>')
    svg.add(f'<text class="m" x="612" y="218">{s["abs_gated_blocks"]} of {s["blocks"]} blocks</text>')
    svg.add('<text class="m" x="612" y="234">pass -70</text>')
    svg.write(os.path.join(HERE, "fig3-gating.svg"))


def fig4(d):
    vals = [num(r["short_term"]) for r in d["lra_case4"]]
    s = d["lra_case4_summary"][0]
    width = 0.5
    lo, hi = -55.0, -15.0
    bins = [0] * int((hi - lo) / width)
    for v in vals:
        i = int((v - lo) // width)
        if 0 <= i < len(bins):
            bins[i] += 1
    top = max(bins)
    svg = Svg(760, 400, "Figure 4. Loudness range, EBU Tech 3342 case 4 (20 s each at -50/-35/-20/-35/-50 dBFS)")
    p = Panel(svg, (80, 60, 600, 340), (lo, hi), (0, top * 1.1), xlabel="short-term loudness, LUFS (0.5 LU bins)",
              ylabel="short-term values")
    p.grid([-55, -50, -45, -40, -35, -30, -25, -20, -15], [0, 50, 100, 150, 200, 250, 300], lambda v: f"{v:g}")
    for i, c in enumerate(bins):
        if c:
            x0, x1 = p.X(lo + i * width), p.X(lo + (i + 1) * width)
            y = p.Y(c)
            svg.add(f'<rect class="f1" x="{x0:.1f}" y="{y:.1f}" width="{x1 - x0 - 0.5:.1f}" height="{p.Y(0) - y:.1f}"/>')
    p.vline(num(s["relative_gate"]), "s3 d", "rel. gate")
    p.vline(num(s["P10"]), "s2", "P10")
    p.vline(num(s["P95"]), "s2", "P95")
    svg.add(f'<text class="m" x="612" y="80">{s["values"]} short-term values (10 Hz)</text>')
    svg.add(f'<text class="m" x="612" y="96">abs-gated mean {num(s["abs_gated_mean"]):.2f} LUFS</text>')
    svg.add(f'<text class="m" x="612" y="112">relative gate {num(s["relative_gate"]):.2f} LUFS</text>')
    svg.add(f'<text class="m" x="612" y="128">P10 {num(s["P10"]):.3f}, P95 {num(s["P95"]):.3f}</text>')
    svg.add(f'<text class="m" x="612" y="144">LRA = {num(s["LRA"]):.2f} LU (want 15 ±1)</text>')
    svg.add('<text class="m" x="612" y="170">The -50 dBFS tone is below</text>')
    svg.add('<text class="m" x="612" y="184">the -20 LU gate: excluded.</text>')
    svg.write(os.path.join(HERE, "fig4-lra.svg"))


# ------------------------------------------------------------ results.md

def table(header, rows):
    out = ["| " + " | ".join(header) + " |", "|" + "|".join("---" for _ in header) + "|"]
    for r in rows:
        out.append("| " + " | ".join(str(c) for c in r) + " |")
    return "\n".join(out)


def results(d):
    md = ["<!-- Written by figures/plot.py from data.csv (`cargo run -p ni-loudness --release "
          "--example paper_figures`). Do not edit. -->", ""]

    def sec(title, note, header, rows):
        md.extend([f"### {title}", ""])
        if note:
            md.extend([note, ""])
        md.extend([table(header, rows), ""])

    sec("Table R1 -- K-weighting coefficients as designed by `kweight.rs`",
        f"Largest difference from BS.1770-5 Tables 1 and 2 at 48 kHz: "
        f"{d['kw_table_match'][0]['max_abs_coefficient_difference']}.",
        ["rate", "stage", "b0", "b1", "b2", "a1", "a2", "pole radius"],
        [[r["rate"], r["stage"], r["b0"], r["b1"], r["b2"], r["a1"], r["a2"], r["pole_radius"]]
         for r in d["kw_coefficients"]])

    rows = d["kw_response"]
    def worst(key, fmax):
        v = [abs(num(r[key])) for r in rows if 20 <= num(r["freq"]) <= fmax]
        return f"{max(v):.4f}"
    sec("Table R2 -- K-weighting response error against the 48 kHz curve, dB (largest |error|, 20 Hz to f)",
        None, ["coefficients", "up to 1 kHz", "up to 10 kHz", "up to 16 kHz", "up to 20 kHz"],
        [["48 kHz coefficients at 44.1 kHz"] + [worst("err_reused44", f) for f in (1000, 10000, 16000, 20000)],
         ["designed at 44.1 kHz"] + [worst("err_designed44", f) for f in (1000, 10000, 16000, 20000)],
         ["designed at 96 kHz"] + [worst("err_designed96", f) for f in (1000, 10000, 16000, 20000)]])

    sec("Table R3 -- loudness error of re-using the 48 kHz coefficients, LU",
        "Weighted power against the 48 kHz design's; noise integrated 20 Hz to 20 kHz.",
        ["signal", "rate", "designed for the rate", "48 kHz coefficients re-used"],
        [[r["signal"], r["rate"], r["designed_LU"], r["reused_LU"]] for r in d["kw_reuse_error"]])

    sec("Table R4 -- rate dependence of the K-weighting's gain at 997 Hz, dB against 48 kHz",
        "The high pass's numerator is 1, -2, 1 at every rate, so its pass-band gain a0 = 1 + k/Q + k^2 "
        "changes with the rate. The last column is what scaling the numerator by a0(48k)/a0(rate) would leave.",
        ["rate", "cascade", "high pass alone", "a0(48k)/a0(rate)", "cascade if scaled"],
        [[r["rate"], r["cascade_997_vs_48k_dB"], r["highpass_997_vs_48k_dB"], r["a0_ratio_dB"],
          r["cascade_997_vs_48k_if_scaled_dB"]] for r in d["kw_rate_gain"]])

    sec("Table R5 -- the K-weighting in 32-bit against 64-bit arithmetic (mono, 10 s, first 2 s skipped)",
        None, ["signal", "rate", "f64, LUFS", "f32, LUFS", "difference, LU"],
        [[r["signal"], r["rate"], r["f64_LUFS"], r["f32_LUFS"], r["difference_LU"]] for r in d["kw_precision"]])

    sw = d["tp_sweep_48k"]
    names = ["sample peak", "ITU 4x (48 taps)", "4x", "4x + crest", "8x", "8x + crest (engine at 44.1/48 kHz)",
             "16x", "16x + crest"]
    def tpw(name, fmax, key="min"):
        v = [num(r[f"{name} {key}"]) for r in sw if num(r["freq"]) <= fmax]
        return f"{(min(v) if key == 'min' else max(v)):.3f}"
    sec("Table R6 -- true peak of steady tones at 48 kHz: worst crest reading, dB, up to a frequency",
        "Every crest of a 0.3 s tone (amplitude 0.5, 10 ms fade-in) read at the interpolated points; "
        "min = worst under-read, max = worst over-read. Sweep 0.5 to 22 kHz.",
        ["interpolator", "min to 10 kHz", "min to 16 kHz", "min to 20 kHz", "min to 22 kHz", "max to 22 kHz"],
        [[n, tpw(n, 10100), tpw(n, 16100), tpw(n, 20100), tpw(n, 22100), tpw(n, 22100, "max")] for n in names])

    sec("Table R7 -- true peak at 44.1 kHz, worst crest under-read / over-read, dB", None,
        ["freq", "interpolator", "under", "over"],
        [[r["freq"], r["config"], r["worst_under_dB"], r["worst_over_dB"]] for r in d["tp_44k"]])

    sec("Table R8 -- pass band of one interpolated phase (phase 1), dB, 48 kHz", None,
        ["freq", "BS.1770 example 4x", "64 taps/phase 4x", "64 taps/phase 8x"],
        [[r["freq"], r["itu4x_dB"], r["engine4x_dB"], r["engine8x_dB"]] for r in d["tp_passband"]])

    sec("Table R9 -- replica check: the example's interpolator against `PeakState::tick`",
        "Largest per-sample difference over a 17 kHz tone and 4000 samples of white noise.",
        ["phases", "max |difference|"], [[r["phases"], r["max_abs_difference"]] for r in d["tp_replica_check"]])

    sec("Table R10 -- EBU Tech 3341 true-peak cases through the engine", None,
        ["case", "signal", "expected, dBTP", "true peak, dBTP", "sample peak, dBFS"],
        [[r["case"], r["signal"], r["expected"], r["measured_dBTP"], r["sample_peak_dBFS"]] for r in d["tp_ebu"]])

    sec("Table R11 -- abrupt onsets: a full-scale sine started at a zero crossing, 48 kHz", None,
        ["freq", "start", "true peak, dBTP", "sample peak, dBFS"],
        [[r["freq"], r["start"], r["true_peak_dBTP"], r["sample_peak_dBFS"]] for r in d["tp_onset"]])

    sec("Table R12 -- EBU Tech 3341 loudness cases through the engine (48 kHz)", None,
        ["case", "expected", "measured"], [[r["case"], r["expected"], r["measured"]] for r in d["ebu_3341"]])

    sec("Table R13 -- Tech 3341 cases 10 and 13: Max S and Max M on a 10 ms and a 100 ms grid, LUFS", None,
        ["i", "case 10 offset, ms", "Max S, 10 ms", "Max S, 100 ms", "case 13 offset, ms", "Max M, 10 ms", "Max M, 100 ms"],
        [[r["i"], r["offset_ms"], r["maxS_10ms"], r["maxS_100ms"], r["offset13_ms"], r["maxM_10ms"], r["maxM_100ms"]]
         for r in d["ebu_offsets"]])
    sec("Table R14 -- worst deviation from -23.0 over the 20 segments, LU", None,
        ["reading", "10 ms grid (engine)", "100 ms grid"],
        [[r["reading"], r["grid_10ms_LU"], r["grid_100ms_LU"]] for r in d["ebu_offsets_worst"]])

    sec("Table R15 -- a 1 kHz stereo tone at -23 dBFS at every rate, integrated LUFS", None,
        ["rate", "I"], [[r["rate"], r["I_1kHz_-23"]] for r in d["ebu_rates"]])

    sec("Table R16 -- EBU Tech 3342 cases through the engine (48 kHz)", None,
        ["case", "expected LRA", "measured LRA", "P10", "P95"],
        [[r["case"], r["expected"], r["measured_LRA"], r["P10"], r["P95"]] for r in d["ebu_3342"]])

    sec("Table R17 -- PLR and PSR of a 1 kHz sine at -10 dBFS peak", None,
        ["signal", "I", "TP", "PLR", "S", "PSR"],
        [[r["signal"], r["I"], r["TP"], r["PLR"], r["S"], r["PSR"]] for r in d["ratios"]])

    h = d["hist_random"][0]
    b = d["hist_boundary"][0] if d.get("hist_boundary") else None
    rows = [["random programmes", h["trials"] + " trials", f"mean {h['mean_abs_difference_LU']}",
             f"max {h['max_abs_difference_LU']}"]]
    if b:
        rows.append([f"{b['blocks_at_A']} blocks at {b['A']}, {b['blocks_at_B']} at {b['B']} (gate {b['gate']})",
                     f"literal {b['exact_LUFS']}", f"histogram {b['histogram_LUFS']}", f"diff {b['difference_LU']}"])
        lit = d["hist_boundary_literal"]
        rows.append(["literal algorithm, quiet blocks 0.01 dB lower", f"{lit[0]['exact_LUFS']} -> {lit[1]['exact_LUFS']}", "", ""])
    sec("Table R18 -- the histogram's gated mean against the literal BS.1770 algorithm, LU", None,
        ["case", "", "", ""], rows)

    sec("Table R19 -- cost on this machine (Apple M4, release build, 512-sample blocks)", None,
        ["rate", "channels", "audio, s", "wall, s", "x real time"],
        [[r["rate"], r["channels"], r["seconds_of_audio"], r["wall_seconds"], r["times_real_time"]] for r in d["cost"]])

    with open(os.path.join(HERE, "results.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(md))


def main():
    d = load(os.path.join(HERE, "data.csv"))
    fig1(d)
    fig2(d)
    fig3(d)
    fig4(d)
    results(d)


if __name__ == "__main__":
    main()
