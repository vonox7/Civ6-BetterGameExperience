/* Injected in a test game (CIV_INSERT, see tools/load_times.py): the sleep of the loading screen, changed or only counted.
 *
 * While a game loads, the Mac version puts its main thread to sleep for 500 ms at every step of
 * LoadGameViewState (arm64 0x1013989c4, x86_64 0x1014410e5; 20 ms once the loading thread is done), and that thread waits
 * for the main one in several places. CIV_LOAD_SLEEP_MS=20 replaces the 500 ms; without it nothing changes.
 * Every such sleep is one line on stderr, with its time (the clock of time.monotonic()). No code of the game is changed. */
#include <dlfcn.h>
#include <mach-o/dyld.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#if defined(__arm64__)
#define AFTER_CALL 0x13989c8ul
#else
#define AFTER_CALL 0x14410eaul
#endif

static uintptr_t site;
static useconds_t instead;

static int waits(useconds_t us) {
    if (us == 500000 && (uintptr_t)__builtin_return_address(0) == site) {
        if (instead) us = instead;
        fprintf(stderr, "load_waits: %.3f sleeps %u ms\n", clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e9, us / 1000);
    }
    return usleep(us);
}

__attribute__((used, section("__DATA,__interpose"))) static struct { const void *new, *old; } interpose = {waits, usleep};

__attribute__((constructor)) static void start(void) {
    if (strcmp(getprogname(), "Civ6_Exe_Child")) return;
    const char *ms = getenv("CIV_LOAD_SLEEP_MS");
    instead = ms ? atoi(ms) * 1000 : 0;
    uint32_t game = 0;
    while (game < _dyld_image_count() && _dyld_get_image_header(game)->filetype != MH_EXECUTE) game++;
    if (game < _dyld_image_count()) site = (uintptr_t)_dyld_get_image_header(game) + AFTER_CALL;
}
