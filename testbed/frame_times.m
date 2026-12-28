/* Injected in a test game (CIV_INSERT, see tools/match_list_times.py): writes every pause between two pictures.
 *
 * The game asks CAMetalLayer for the next picture to draw on once a frame. A gap of more than CIV_FRAME_MS milliseconds (50)
 * between two requests is one line on stderr, with the time of its end (the clock of time.monotonic()). */
#include <objc/runtime.h>
#include <stdatomic.h>
#include <time.h>
#import <Cocoa/Cocoa.h>

static id (*original)(id, SEL);
static _Atomic uint64_t last;
static uint64_t limit = 50;

static id next_drawable(id self, SEL name) {
    uint64_t now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW), before = atomic_exchange(&last, now);
    if (before && now - before > limit * 1000000)
        fprintf(stderr, "frame_times: %.3f gap %.1f ms\n", now / 1e9, (now - before) / 1e6);
    return original(self, name);
}

__attribute__((constructor)) static void start(void) {
    if (strcmp(getprogname(), "Civ6_Exe_Child")) return;
    if (getenv("CIV_FRAME_MS")) limit = strtoull(getenv("CIV_FRAME_MS"), 0, 10);
    Method m = class_getInstanceMethod(NSClassFromString(@"CAMetalLayer"), @selector(nextDrawable));
    if (!m) { fprintf(stderr, "frame_times: no CAMetalLayer\n"); return; }
    original = (id (*)(id, SEL))method_getImplementation(m);
    method_setImplementation(m, (IMP)next_drawable);
    fprintf(stderr, "frame_times: on\n");
}
