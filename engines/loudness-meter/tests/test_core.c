// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The lm_* C ABI from C: compiled against the header cbindgen writes
 * (lm-capi/build.rs) and linked to the real archive, so a declaration that
 * means something else to a C caller -- a field's order, an argument's type
 * -- fails here. A block in the order the plugin makes it; the frame and the
 * history ring; the tables.
 */
#include "lm_capi.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

static int failures = 0;

#define CHECK(cond)                                                       \
    do {                                                                  \
        if (!(cond)) {                                                    \
            fprintf(stderr, "%s:%d: CHECK(%s) failed\n", __FILE__, __LINE__, #cond); \
            ++failures;                                                   \
        }                                                                 \
    } while (0)

static void feed(LmShell* shell, double rate, double dbfs, double seconds)
{
    static float block[512];
    const double a = pow(10.0, dbfs / 20.0);
    const int speakers[2] = { LmSpeaker_Left, LmSpeaker_Right };
    const size_t total = (size_t) (rate * seconds);
    size_t done = 0;
    while (done < total) {
        size_t n = total - done < 512 ? total - done : 512;
        for (size_t i = 0; i < n; ++i)
            block[i] = (float) (a * sin(2.0 * M_PI * 997.0 * (double) (done + i) / rate));
        const float* ch[2] = { block, block };
        LmCore* core = lm_shell_begin(shell);
        lm_core_set_rules(core, false, false);
        lm_core_set_layout(core, speakers, 2, false);
        lm_core_begin_block(core, 0);
        lm_core_process(core, ch, 2, n);
        lm_shell_end(shell, (uint32_t) n);
        done += n;
    }
}

int main(void)
{
    LmShell* shell = lm_shell_create(48000.0);
    CHECK(shell != NULL);
    feed(shell, 48000.0, -18.0, 6.0);

    LmReading r;
    memset(&r, 0, sizeof r);
    CHECK(lm_shell_read(shell, &r));
    CHECK(fabs(r.integrated + 18.0) < 0.1);
    CHECK(fabs(r.short_term + 18.0) < 0.1);
    CHECK(fabs(r.true_peak_max + 18.0) < 0.05);
    CHECK(r.channels == 2);
    CHECK(isinf(r.channel_true_peak[3]) && r.channel_true_peak[3] < 0);
    CHECK(isfinite(r.plr) && isfinite(r.psr));

    LmTick ticks[128];
    size_t n = lm_shell_drain(shell, ticks, 128);
    CHECK(n == 60);
    CHECK(fabs(ticks[n - 1].time - 6.0) < 1e-9);
    CHECK(ticks[0].epoch == r.epoch);

    lm_shell_post_reset(shell);
    feed(shell, 48000.0, -18.0, 0.2);
    LmReading after;
    CHECK(lm_shell_read(shell, &after));
    CHECK(after.epoch != r.epoch);

    lm_shell_destroy(shell);

    /* The tables. */
    CHECK(lm_param_count() == 9);
    char key[32];
    CHECK(lm_param_key(0, key, sizeof key) > 0 && strcmp(key, "target") == 0);
    NiParamInfo info;
    CHECK(lm_param_info(0, &info));
    CHECK(info.kind == NiParamKind_Choice);
    CHECK(lm_target_count() > 10);
    LmTarget t;
    CHECK(lm_target_info(0, &t) && strcmp(t.name, "EBU R128") == 0 && t.loudness == -23.0);
    LmNormalisation norm = lm_normalise(11, -9.0, -0.5);
    CHECK(norm.valid == 1 && fabs(norm.gain + 5.0) < 1e-9);

    if (failures)
        fprintf(stderr, "%d failure(s)\n", failures);
    else
        printf("lm_core: all checks passed\n");
    return failures ? 1 : 0;
}
