<!-- Written by figures/plot.py from data.csv (`cargo run -p ni-loudness --release --example paper_figures`). Do not edit. -->

### Table R1 -- K-weighting coefficients as designed by `kweight.rs`

Largest difference from BS.1770-5 Tables 1 and 2 at 48 kHz: 8.882e-16.

| rate | stage | b0 | b1 | b2 | a1 | a2 | pole radius |
|---|---|---|---|---|---|---|---|
| 44100 | shelf | 1.53084123005035 | -2.65097999515473 | 1.16907907992159 | -1.66365511325602 | 0.71259542807323 | 0.84415368 |
| 44100 | highpass | 0.99956006454251 | -1.99912012908503 | 0.99956006454251 | -1.98916967362980 | 0.98919903578704 | 0.99458486 |
| 48000 | shelf | 1.53512485958697 | -2.69169618940638 | 1.19839281085285 | -1.69065929318241 | 0.73248077421585 | 0.85585091 |
| 48000 | highpass | 1.00000000000000 | -2.00000000000000 | 1.00000000000000 | -1.99004745483398 | 0.99007225036621 | 0.99502374 |
| 96000 | shelf | 1.55971422897580 | -2.92674157825108 | 1.37826120231582 | -1.84460946989011 | 0.85584332293064 | 0.92511800 |
| 96000 | highpass | 1.00249278898634 | -2.00498557797269 | 1.00249278898634 | -1.99501754472472 | 0.99502375904092 | 0.99750878 |
| 192000 | shelf | 1.57222721509128 | -3.04728305156155 | 1.47797134097961 | -1.92220223060749 | 0.92511773511683 | 0.96183041 |
| 192000 | highpass | 1.00374267537144 | -2.00748535074287 | 1.00374267537144 | -1.99750722284070 | 0.99750877835551 | 0.99875361 |

### Table R2 -- K-weighting response error against the 48 kHz curve, dB (largest |error|, 20 Hz to f)

| coefficients | up to 1 kHz | up to 10 kHz | up to 16 kHz | up to 20 kHz |
|---|---|---|---|---|
| 48 kHz coefficients at 44.1 kHz | 1.1244 | 1.1244 | 1.1244 | 1.1244 |
| designed at 44.1 kHz | 0.0011 | 0.0015 | 0.0015 | 0.0015 |
| designed at 96 kHz | 0.0043 | 0.0062 | 0.0062 | 0.0062 |

### Table R3 -- loudness error of re-using the 48 kHz coefficients, LU

Weighted power against the 48 kHz design's; noise integrated 20 Hz to 20 kHz.

| signal | rate | designed for the rate | 48 kHz coefficients re-used |
|---|---|---|---|
| white noise 20 Hz-20 kHz | 44100 | 0.0003 | 0.0216 |
| white noise 20 Hz-20 kHz | 96000 | -0.0012 | -0.2742 |
| pink noise 20 Hz-20 kHz | 44100 | 0.0003 | 0.0943 |
| pink noise 20 Hz-20 kHz | 96000 | -0.0011 | -0.8727 |
| sine 100 Hz | 44100 | 0.0000 | 0.1734 |
| sine 100 Hz | 96000 | -0.0000 | -2.8006 |
| sine 1000 Hz | 44100 | -0.0011 | 0.2105 |
| sine 1000 Hz | 96000 | 0.0043 | -0.6552 |
| sine 5000 Hz | 44100 | 0.0007 | 0.0090 |
| sine 5000 Hz | 96000 | -0.0030 | -0.4336 |
| sine 10000 Hz | 44100 | 0.0001 | 0.0004 |
| sine 10000 Hz | 96000 | -0.0007 | -0.0285 |
| sine 15000 Hz | 44100 | 0.0000 | 0.0001 |
| sine 15000 Hz | 96000 | -0.0002 | -0.0049 |

### Table R4 -- rate dependence of the K-weighting's gain at 997 Hz, dB against 48 kHz

The high pass's numerator is 1, -2, 1 at every rate, so its pass-band gain a0 = 1 + k/Q + k^2 changes with the rate. The last column is what scaling the numerator by a0(48k)/a0(rate) would leave.

| rate | cascade | high pass alone | a0(48k)/a0(rate) | cascade if scaled |
|---|---|---|---|---|
| 44100 | -0.00106 | 0.00001 | -0.00382 | -0.00488 |
| 48000 | 0.00000 | 0.00000 | 0.00000 | 0.00000 |
| 88200 | 0.00404 | -0.00003 | 0.01971 | 0.02375 |
| 96000 | 0.00430 | -0.00003 | 0.02163 | 0.02593 |
| 176400 | 0.00531 | -0.00003 | 0.03149 | 0.03680 |
| 192000 | 0.00538 | -0.00003 | 0.03245 | 0.03782 |
| 384000 | 0.00565 | -0.00004 | 0.03786 | 0.04351 |

### Table R5 -- the K-weighting in 32-bit against 64-bit arithmetic (mono, 10 s, first 2 s skipped)

| signal | rate | f64, LUFS | f32, LUFS | difference, LU |
|---|---|---|---|---|
| 1 kHz sine -23 dBFS | 48000 | -26.0036 | -26.0036 | 0.0000 |
| 40 Hz sine -60 dBFS | 48000 | -69.2682 | -69.2686 | -0.0004 |
| 25 Hz sine -60 dBFS | 48000 | -74.0941 | -74.0947 | -0.0007 |
| 20 Hz sine -80 dBFS | 48000 | -96.9767 | -96.9784 | -0.0017 |
| 1 kHz sine -23 dBFS | 192000 | -25.9982 | -25.9981 | 0.0001 |
| 40 Hz sine -60 dBFS | 192000 | -69.2682 | -69.2663 | 0.0019 |
| 25 Hz sine -60 dBFS | 192000 | -74.0941 | -74.0801 | 0.0139 |
| 20 Hz sine -80 dBFS | 192000 | -96.9766 | -96.9615 | 0.0151 |
| 1 kHz sine -23 dBFS | 384000 | -25.9979 | -25.9970 | 0.0009 |
| 40 Hz sine -60 dBFS | 384000 | -69.2682 | -69.2643 | 0.0040 |
| 25 Hz sine -60 dBFS | 384000 | -74.0941 | -74.2417 | -0.1477 |
| 20 Hz sine -80 dBFS | 384000 | -96.9766 | -97.2157 | -0.2390 |

### Table R6 -- true peak of steady tones at 48 kHz: worst crest reading, dB, up to a frequency

Every crest of a 0.3 s tone (amplitude 0.5, 10 ms fade-in) read at the interpolated points; min = worst under-read, max = worst over-read. Sweep 0.5 to 22 kHz.

| interpolator | min to 10 kHz | min to 16 kHz | min to 20 kHz | min to 22 kHz | max to 22 kHz |
|---|---|---|---|---|---|
| sample peak | -2.012 | -6.023 | -11.720 | -17.695 | 0.000 |
| ITU 4x (48 taps) | -0.304 | -0.508 | -0.644 | -4.284 | 0.221 |
| 4x | -0.117 | -0.301 | -0.473 | -0.575 | 0.001 |
| 4x + crest | -0.002 | -0.015 | -0.036 | -0.052 | 0.001 |
| 8x | -0.029 | -0.075 | -0.117 | -0.141 | 0.001 |
| 8x + crest (engine at 44.1/48 kHz) | -0.000 | -0.001 | -0.002 | -0.004 | 0.001 |
| 16x | -0.007 | -0.019 | -0.029 | -0.035 | 0.001 |
| 16x + crest | 0.000 | -0.000 | -0.001 | -0.001 | 0.001 |

### Table R7 -- true peak at 44.1 kHz, worst crest under-read / over-read, dB

| freq | interpolator | under | over |
|---|---|---|---|
| 10000 | sample peak | -2.422 | 0.000 |
| 10000 | ITU 4x (48 taps) | -0.153 | 0.120 |
| 10000 | 4x | -0.138 | 0.000 |
| 10000 | 4x + crest | -0.003 | 0.000 |
| 10000 | 8x | -0.034 | 0.000 |
| 10000 | 8x + crest (engine at 44.1/48 kHz) | -0.000 | 0.000 |
| 10000 | 16x | -0.009 | 0.000 |
| 10000 | 16x + crest | -0.000 | 0.000 |
| 15000 | sample peak | -6.354 | 0.000 |
| 15000 | ITU 4x (48 taps) | -0.507 | 0.032 |
| 15000 | 4x | -0.314 | 0.000 |
| 15000 | 4x + crest | -0.016 | 0.000 |
| 15000 | 8x | -0.078 | 0.000 |
| 15000 | 8x + crest (engine at 44.1/48 kHz) | -0.001 | 0.000 |
| 15000 | 16x | -0.020 | 0.000 |
| 15000 | 16x + crest | -0.000 | 0.000 |
| 18000 | sample peak | -10.923 | 0.000 |
| 18000 | ITU 4x (48 taps) | -0.508 | 0.067 |
| 18000 | 4x | -0.454 | 0.001 |
| 18000 | 4x + crest | -0.033 | 0.001 |
| 18000 | 8x | -0.112 | 0.001 |
| 18000 | 8x + crest (engine at 44.1/48 kHz) | -0.002 | 0.001 |
| 18000 | 16x | -0.028 | 0.001 |
| 18000 | 16x + crest | -0.000 | 0.001 |
| 19000 | sample peak | -13.338 | -0.000 |
| 19000 | ITU 4x (48 taps) | -1.314 | -0.214 |
| 19000 | 4x | -0.507 | -0.000 |
| 19000 | 4x + crest | -0.041 | 0.000 |
| 19000 | 8x | -0.125 | 0.000 |
| 19000 | 8x + crest (engine at 44.1/48 kHz) | -0.003 | 0.000 |
| 19000 | 16x | -0.031 | 0.000 |
| 19000 | 16x + crest | -0.000 | 0.000 |
| 20000 | sample peak | -16.751 | 0.000 |
| 20000 | ITU 4x (48 taps) | -3.539 | -0.458 |
| 20000 | 4x | -0.563 | 0.000 |
| 20000 | 4x + crest | -0.050 | 0.000 |
| 20000 | 8x | -0.138 | 0.000 |
| 20000 | 8x + crest (engine at 44.1/48 kHz) | -0.003 | 0.000 |
| 20000 | 16x | -0.034 | 0.000 |
| 20000 | 16x + crest | -0.000 | 0.000 |
| 21000 | sample peak | -22.525 | 0.000 |
| 21000 | ITU 4x (48 taps) | -8.581 | -0.689 |
| 21000 | 4x | -1.252 | -0.000 |
| 21000 | 4x + crest | -0.733 | 0.000 |
| 21000 | 8x | -0.859 | -0.000 |
| 21000 | 8x + crest (engine at 44.1/48 kHz) | -0.733 | 0.000 |
| 21000 | 16x | -0.764 | -0.000 |
| 21000 | 16x + crest | -0.733 | 0.000 |

### Table R8 -- pass band of one interpolated phase (phase 1), dB, 48 kHz

| freq | BS.1770 example 4x | 64 taps/phase 4x | 64 taps/phase 8x |
|---|---|---|---|
| 1000 | -0.1724 | 0.0002 | 0.0001 |
| 10000 | -0.0297 | 0.0002 | 0.0001 |
| 15000 | -0.1553 | -0.0000 | -0.0000 |
| 18000 | 0.0764 | 0.0000 | 0.0000 |
| 20000 | -0.1075 | 0.0004 | 0.0002 |
| 21000 | -1.0490 | 0.0006 | 0.0002 |
| 22000 | -2.9971 | 0.0008 | 0.0003 |

### Table R9 -- replica check: the example's interpolator against `PeakState::tick`

Largest per-sample difference over a 17 kHz tone and 4000 samples of white noise.

| phases | max |difference| |
|---|---|
| 4 | 1.332e-15 |
| 8 | 1.554e-15 |
| 16 | 1.998e-15 |

### Table R10 -- EBU Tech 3341 true-peak cases through the engine

| case | signal | expected, dBTP | true peak, dBTP | sample peak, dBFS |
|---|---|---|---|---|
| 15 | fs/4 0.5 FFS 0 deg | -6.02 +0.2/-0.4 | -6.021 | -6.021 |
| 16 | fs/4 0.5 FFS 45 deg | -6.02 +0.2/-0.4 | -6.021 | -9.031 |
| 17 | fs/6 0.5 FFS 60 deg | -6.02 +0.2/-0.4 | -6.020 | -7.270 |
| 18 | fs/8 0.5 FFS 67.5 deg | -6.02 +0.2/-0.4 | -6.021 | -6.708 |
| 19 | fs/4 1.41 FFS 45 deg | 2.99 +0.2/-0.4 | 2.984 | -0.026 |
| 20 | fs/6 + one fs/4 period offset 0 | 0.0 +0.2/-0.4 | 0.068 | 0.020 |
| 21 | fs/6 + one fs/4 period offset 1 | 0.0 +0.2/-0.4 | 0.091 | -0.330 |
| 22 | fs/6 + one fs/4 period offset 2 | 0.0 +0.2/-0.4 | 0.079 | -2.485 |
| 23 | fs/6 + one fs/4 period offset 3 | 0.0 +0.2/-0.4 | 0.056 | -0.760 |
| 44.1k | fs/4 0.5 FFS 45 deg | -6.02 +0.2/-0.4 | -6.021 | -9.031 |
| 44.1k | fs/6 0.5 FFS 60 deg | -6.02 +0.2/-0.4 | -6.020 | -7.270 |
| 44.1k | fs/8 0.5 FFS 67.5 deg | -6.02 +0.2/-0.4 | -6.021 | -6.708 |

### Table R11 -- abrupt onsets: a full-scale sine started at a zero crossing, 48 kHz

| freq | start | true peak, dBTP | sample peak, dBFS |
|---|---|---|---|
| 1000 | abrupt | 0.001 | 0.000 |
| 1000 | 10 ms fade | 0.000 | 0.000 |
| 5000 | abrupt | 0.006 | 0.000 |
| 5000 | 10 ms fade | 0.000 | 0.000 |
| 10000 | abrupt | 0.439 | 0.000 |
| 10000 | 10 ms fade | 0.000 | 0.000 |
| 15000 | abrupt | 0.657 | 0.000 |
| 15000 | 10 ms fade | 0.000 | 0.000 |
| 20000 | abrupt | 0.664 | 0.000 |
| 20000 | 10 ms fade | 0.000 | 0.000 |

### Table R12 -- EBU Tech 3341 loudness cases through the engine (48 kHz)

| case | expected | measured |
|---|---|---|
| 1 | M S I = -23.0 ±0.1 | M -22.993 / S -22.993 / I -22.993 |
| 2 | M S I = -33.0 ±0.1 | M -32.993 / S -32.993 / I -32.993 |
| 3 | I = -23.0 ±0.1 | I -23.014 |
| 4 | I = -23.0 ±0.1 | I -23.014 |
| 5 | I = -23.0 ±0.1 | I -22.979 |
| 6 | I = -23.0 ±0.1 | I -23.016 |
| 9 | S = -23.0 ±0.1 throughout | worst S deviation 0.014 LU (polled every 10 ms) |
| 12 | M = -23.0 ±0.1 throughout | worst M deviation 0.040 LU (polled every 10 ms) |

### Table R13 -- Tech 3341 cases 10 and 13: Max S and Max M on a 10 ms and a 100 ms grid, LUFS

| i | case 10 offset, ms | Max S, 10 ms | Max S, 100 ms | case 13 offset, ms | Max M, 10 ms | Max M, 100 ms |
|---|---|---|---|---|---|---|
| 0 | 0 | -22.993 | -22.993 | 0 | -22.994 | -22.994 |
| 1 | 150 | -22.993 | -23.066 | 20 | -22.994 | -23.216 |
| 2 | 300 | -22.993 | -22.993 | 40 | -22.994 | -23.451 |
| 3 | 450 | -22.993 | -23.066 | 60 | -22.994 | -23.451 |
| 4 | 600 | -22.993 | -22.993 | 80 | -22.994 | -23.216 |
| 5 | 750 | -22.993 | -23.066 | 100 | -22.994 | -22.994 |
| 6 | 900 | -22.993 | -22.993 | 120 | -22.994 | -23.216 |
| 7 | 1050 | -22.993 | -23.066 | 140 | -22.994 | -23.451 |
| 8 | 1200 | -22.993 | -22.993 | 160 | -22.994 | -23.451 |
| 9 | 1350 | -22.993 | -23.066 | 180 | -22.994 | -23.216 |
| 10 | 1500 | -22.993 | -22.993 | 200 | -22.994 | -22.994 |
| 11 | 1650 | -22.993 | -23.066 | 220 | -22.994 | -23.216 |
| 12 | 1800 | -22.993 | -22.993 | 240 | -22.994 | -23.451 |
| 13 | 1950 | -22.993 | -23.066 | 260 | -22.994 | -23.451 |
| 14 | 2100 | -22.993 | -22.993 | 280 | -22.994 | -23.216 |
| 15 | 2250 | -22.993 | -23.066 | 300 | -22.994 | -22.994 |
| 16 | 2400 | -22.993 | -22.993 | 320 | -22.994 | -23.216 |
| 17 | 2550 | -22.993 | -23.066 | 340 | -22.994 | -23.451 |
| 18 | 2700 | -22.993 | -22.993 | 360 | -22.994 | -23.451 |
| 19 | 2850 | -22.993 | -23.066 | 380 | -22.994 | -23.216 |

### Table R14 -- worst deviation from -23.0 over the 20 segments, LU

| reading | 10 ms grid (engine) | 100 ms grid |
|---|---|---|
| Max S (case 10) | 0.007 | 0.066 |
| Max M (case 13) | 0.006 | 0.451 |

### Table R15 -- a 1 kHz stereo tone at -23 dBFS at every rate, integrated LUFS

| rate | I |
|---|---|
| 44100 | -22.994 |
| 48000 | -22.993 |
| 88200 | -22.989 |
| 96000 | -22.989 |
| 192000 | -22.988 |

### Table R16 -- EBU Tech 3342 cases through the engine (48 kHz)

| case | expected LRA | measured LRA | P10 | P95 |
|---|---|---|---|---|
| 1 | 10 ±1 | 10.000 | -29.995 | -19.995 |
| 2 | 5 ±1 | 5.000 | -19.995 | -14.995 |
| 3 | 20 ±1 | 20.000 | -39.995 | -19.995 |
| 4 | 15 ±1 | 15.000 | -34.995 | -19.995 |

### Table R17 -- PLR and PSR of a 1 kHz sine at -10 dBFS peak

| signal | I | TP | PLR | S | PSR |
|---|---|---|---|---|---|
| stereo 1 kHz sine -10 dBFS | -9.993 | -9.999 | -0.006 | -9.993 | -0.007 |
| mono 1 kHz sine -10 dBFS | -13.004 | -10.000 | 3.004 | -13.004 | 3.004 |
| dual mono 1 kHz sine -10 dBFS | -9.993 | -9.999 | -0.006 | -9.993 | -0.007 |

### Table R18 -- the histogram's gated mean against the literal BS.1770 algorithm, LU

| case |  |  |  |
|---|---|---|---|
| random programmes | 2000 trials | mean 4.318e-15 | max 2.842e-14 |
| 88 blocks at -20, 12 at -30.50273 (gate -30.50274) | literal -20.5027 | histogram -20.5027 | diff -0.0000 |
| literal algorithm, quiet blocks 0.01 dB lower | -20.5027 -> -20.0000 |  |  |

### Table R19 -- cost on this machine (Apple M4, release build, 512-sample blocks)

| rate | channels | audio, s | wall, s | x real time |
|---|---|---|---|---|
| 44100 | 2 | 20 | 0.1573 | 127 |
| 48000 | 2 | 20 | 0.1733 | 115 |
| 96000 | 2 | 20 | 0.1911 | 105 |
| 48000 | 6 | 20 | 0.5135 | 39 |
