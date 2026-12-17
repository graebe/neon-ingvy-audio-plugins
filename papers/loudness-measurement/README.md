# Loudness Measurement in Practice

A paper on loudness and true-peak measurement (ITU-R BS.1770, EBU R 128),
written as the design document of the measurement NI Loudness Meter's engine
is built on,
[`engines/shared/crates/ni-loudness`](../../engines/shared/crates/ni-loudness).

| File | What it is |
|---|---|
| [paper.md](paper.md) | The paper. Markdown with LaTeX math; renders on GitHub and in the VS Code preview |
| [references.md](references.md) | The bibliography, with a note on how each entry was verified |
| [figures/](figures/) | Figures 1–4 (SVG, light and dark), `results.md` (the measured tables R1–R19), and `data.csv`, the raw output they are drawn from |
| [figures/plot.py](figures/plot.py) | Turns `data.csv` into the figures and `results.md` (Python standard library only) |

The measurements come from
[`examples/paper_figures.rs`](../../engines/shared/crates/ni-loudness/examples/paper_figures.rs)
in the measurement crate. It uses only `std` and `ni-loudness`.

## Running the code

From the repository root:

```sh
. scripts/rust-env.sh
cargo test -p ni-loudness --release                               # unit, EBU conformance and no-allocation tests
cargo run  -p ni-loudness --release --example paper_figures \
    > papers/loudness-measurement/figures/data.csv                # about 15 s
python3 papers/loudness-measurement/figures/plot.py              # figures/*.svg and figures/results.md
```

## Editing the paper

The figures, `data.csv` and `results.md` are generated: never edit them by
hand. After changing anything the measurements depend on (the engine, or the
example):

1. Run the two commands above.
2. Copy any changed numbers into the paper's text. Sections 4–8 quote Tables R1–R19 by
   number.

Table R19 (cost) depends on the machine; every other number is deterministic.

## Licence

Text © 2026 Torben Gräber. Code (the example and `plot.py`) GPL-3.0-or-later,
like the rest of the repository.
