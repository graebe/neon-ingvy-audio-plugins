// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * The sa_* C ABI from C: compiled against the header cbindgen writes
 * (sa-capi/build.rs) and linked to the real archive, so a declaration that
 * means something else to a C caller -- a field's order, an argument's type
 * -- fails here. The engine's life with its worker, a watched slot nobody
 * sends on, the tables, and every entry point with NULL. What the engine
 * measures over real buses is cargo's (sa_core_rs); ctest gives this
 * program a bus namespace of its own, so a scan never sees a Live session.
 */
#include "sa_capi.h"

#include <math.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

static int failures = 0;

#define CHECK(cond)                                                       \
    do {                                                                  \
        if (!(cond)) {                                                    \
            fprintf(stderr, "%s:%d: CHECK(%s) failed\n", __FILE__, __LINE__, #cond); \
            ++failures;                                                   \
        }                                                                 \
    } while (0)

static void wait_ms(long ms)
{
    struct timespec t = { ms / 1000, (ms % 1000) * 1000000L };
    nanosleep(&t, NULL);
}

int main(void)
{
    /* The layout the app relies on: the ABI block of docs/adr/0009. */
    CHECK(SA_MAX_SLOTS == 16);
    CHECK(sizeof(((SaSlotInfo*) 0)->label) == 33);
    CHECK(offsetof(SaReading, slot) == 0);
    CHECK(offsetof(SaReading, dropped) == 8);
    CHECK(offsetof(SaReading, target_verdict) > offsetof(SaReading, mono_drop_lu));
    CHECK(sizeof(SaHistoryPoint) == 16);
    CHECK(offsetof(SaProblem, start_s) == 24);
    CHECK(SaProblemKind_TruePeakOver == 0 && SaProblemKind_Dropout == 11);
    CHECK(SaSeverity_Info == 0 && SaSeverity_Critical == 2);

    /* The tables. */
    CHECK(sa_target_count() == 18);
    char name[64];
    CHECK(sa_target_name(0, name, sizeof name) == 8);
    CHECK(strcmp(name, "EBU R128") == 0);
    CHECK(sa_target_name(99, name, sizeof name) == 0);
    SaTarget t;
    CHECK(sa_target_info(1, &t));
    CHECK(t.loudness == -23.0 && t.max_short_term == -18.0);
    CHECK(sa_target_info(0, &t) && isinf(t.max_short_term) && t.max_short_term < 0);
    CHECK(!sa_target_info(99, &t));
    CHECK(strcmp(sa_problem_kind_name(SaProblemKind_Clipping), "Clipping") == 0);
    CHECK(strcmp(sa_problem_kind_name(1000), "") == 0);

    /* NULL everywhere does nothing. */
    CHECK(!sa_start(NULL));
    CHECK(sa_channels(NULL) == 0);
    CHECK(sa_scan(NULL, NULL, 4) == 0);
    CHECK(!sa_reading(NULL, 0, NULL));
    CHECK(sa_take_problems(NULL, NULL, 4) == 0);
    CHECK(isinf(sa_now_s(NULL)));
    sa_set_watched(NULL, NULL, 0);
    sa_reset(NULL);
    sa_free(NULL);

    /* An engine watching a slot nobody sends on. */
    sa_engine_t* e = sa_new();
    CHECK(e != NULL);
    SaSlotInfo slots[SA_MAX_SLOTS];
    CHECK(sa_scan(e, slots, SA_MAX_SLOTS) == SA_MAX_SLOTS);
    CHECK(slots[0].slot == 1 && slots[15].slot == 16);
    const uint32_t watch[3] = { 9, 9, 3 };
    sa_set_watched(e, watch, 3);
    CHECK(sa_channels(e) == 2);
    sa_set_compare(e, 0, 1);
    sa_set_target(e, 11);
    sa_set_true_peak_ceiling(e, -2.0);
    CHECK(sa_start(e));
    wait_ms(100);
    CHECK(sa_now_s(e) > 0.05);

    SaReading r;
    memset(&r, 0, sizeof r);
    CHECK(sa_reading(e, 1, &r));
    CHECK(r.slot == 3);
    CHECK(!r.live && r.starved);
    CHECK(isinf(r.momentary) && r.momentary < 0);
    CHECK(r.target_verdict == 2);
    CHECK(!sa_reading(e, 2, &r));

    CHECK(sa_bands(e) == 256);
    float hz[256];
    CHECK(sa_band_hz(e, hz, 256) == 256);
    CHECK(hz[0] > 9.0f && hz[255] < 20001.0f && hz[128] > hz[127]);

    static uint8_t cols[16 * 256];
    CHECK(sa_take_columns(e, 0, cols, 16) == 0);
    CHECK(sa_take_clash(e, cols, 16) == 0);
    SaHistoryPoint h[8];
    CHECK(sa_take_history(e, 0, h, 8) == 0);
    SaProblem p[8];
    CHECK(sa_take_problems(e, p, 8) == 0);

    sa_reset(e);
    CHECK(sa_now_s(e) < 0.05);
    sa_free(e);

    if (failures)
        fprintf(stderr, "%d check(s) failed\n", failures);
    return failures ? 1 : 0;
}
