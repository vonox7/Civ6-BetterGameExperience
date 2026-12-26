/* Says what a thread that never leaves one function of the exe is working on. arm64, testbed only, only reads.
 *
 *   clang -dynamiclib -O2 -arch arm64 -o "$T/builds/hangprobe.dylib" testbed/tools/hangprobe.c && codesign -f -s - "$T/builds/hangprobe.dylib"
 *   CIV_PROBE=a86fa0-a870c8 CIV_INSERT="$T/builds/hangprobe.dylib" CIV_BENCH=c python3 testbed/civ.py bench <save> 2
 *
 * CIV_PROBE: the function, as offsets in the exe. Once a thread was in it in 8 looks in a row, a quarter of a second apart, it is stopped for a
 * moment: lines "HP" of the run's stdout.log show registers, stack, the memory behind x0, x1, x2, x19 to x22 and the texts reachable from
 * there. The default is the insert into the table of Control:RegisterCallback (x0 table, x1 event, x2 Lua reference, x19 Lua state,
 * x21 control). Checks blocks with malloc_size only after the thread goes on, as it may hold the allocator's lock. */
#include <mach-o/dyld.h>
#include <mach/mach.h>
#include <malloc/malloc.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
extern kern_return_t mach_vm_read_overwrite(vm_map_t, mach_vm_address_t, mach_vm_size_t, mach_vm_address_t, mach_vm_size_t *);
static uintptr_t base, lo, hi;
static int get(uintptr_t a, void *to, size_t n) { mach_vm_size_t got = 0; return a > 0x10000 && !mach_vm_read_overwrite(mach_task_self(), a, n, (mach_vm_address_t)to, &got) && got == n; }
static uint64_t word(uintptr_t a) { uint64_t v = 0; return get(a, &v, 8) ? v : 0; }
static void words(const char *what, uintptr_t a, int n) {
    fprintf(stderr, "HP %s %lx:", what, a);
    for (int i = 0; i < n; i++) fprintf(stderr, " %llx", word(a + 8 * i));
    fprintf(stderr, "\n");
}
static uintptr_t seen[4096]; static int nseen, ntext;
/* Texts within `size` bytes of a, and behind the pointers there. */
static void texts(const char *from, uintptr_t a, int size, int depth) {
    if (a < 0x100000000 || a >> 47 || nseen >= 4096 || ntext > 500) return;
    for (int i = 0; i < nseen; i++) if (seen[i] == a) return;
    seen[nseen++] = a;
    unsigned char b[512];
    if (size > (int)sizeof b) size = sizeof b;
    while (size >= 16 && !get(a, b, size)) size /= 2;
    if (size < 16) return;
    for (int i = 0, n; i < size; i += n + 1) {
        for (n = 0; i + n < size && b[i + n] >= 32 && b[i + n] < 127; n++) {}
        if (n >= 6) { fprintf(stderr, "HP text %s +%d: %.*s\n", from, i, n, b + i); ntext++; }
    }
    if (depth) for (int i = 0; i + 8 <= size; i += 8) { uintptr_t p; memcpy(&p, b + i, 8); char name[160]; snprintf(name, sizeof name, "%s>%x", from, i); texts(name, p & ~7ull, 256, depth - 1); }
}
static void block(const char *what, uintptr_t a) { fprintf(stderr, "HP block %s %lx: malloc_size %zu\n", what, a, a > 0x10000 ? malloc_size((void *)a) : 0); }
static void show(thread_t t) {
    arm_thread_state64_t s, later; mach_msg_type_number_t n = ARM_THREAD_STATE64_COUNT;
    if (thread_suspend(t)) return;
    thread_get_state(t, ARM_THREAD_STATE64, (thread_state_t)&s, &n);
    uint32_t table[4] = {0}; get(s.__x[0], table, 16);
    uintptr_t keys = word(s.__x[0] + 16), values = word(s.__x[0] + 24);
    static uint32_t k[2][4096]; uint32_t cap = table[0] < 4096 ? table[0] : 4096;
    get(keys, k[0], cap * 4); get(values, k[1], cap * 4);
    uintptr_t fp = s.__fp, back[32]; int depth = 0;
    for (; depth < 32 && fp; depth++) { back[depth] = word(fp + 8) & 0x7fffffffffff; uintptr_t up = word(fp); if (up <= fp) break; fp = up; }
    static uint64_t stack[24]; uintptr_t top = word(s.__x[19] + 0x48), frame = word(s.__x[19] + 0x50);
    for (int i = 0; i < 24; i++) stack[i] = word(frame - 16 + 8 * i);
    thread_resume(t);
    fprintf(stderr, "HP pc %llx lr %llx", s.__pc - base, (s.__lr & 0x7fffffffffff) - base);
    for (int i = 0; i < 29; i++) fprintf(stderr, " x%d=%llx", i, s.__x[i]);
    fprintf(stderr, "\nHP stack:"); for (int i = 0; i < depth; i++) fprintf(stderr, " %lx", back[i] - base);
    fprintf(stderr, "\nHP table capacity %u count %u longest %u keys %lx values %lx\nHP entries:", table[0], table[1], table[2], keys, values);
    for (uint32_t i = 0; i < cap; i++) fprintf(stderr, " %x=%x", k[0][i], k[1][i]);
    fprintf(stderr, "\nHP lua frame %lx top %lx:", frame, top); for (int i = 0; i < 24; i++) fprintf(stderr, " %llx", stack[i]); fprintf(stderr, "\n");
    words("control", s.__x[21], 56); words("lua state", s.__x[19], 24);
    fflush(stderr);
    texts("control", s.__x[21], 512, 2);
    ntext = 0;
    /* The Lua stack below and in this frame: 16 bytes for each value, functions among them. */
    for (int i = 0; i < 60; i++) { char name[32]; snprintf(name, sizeof name, "lua%d", -i); texts(name, word(frame + 8 + 64 - 16 * i), 256, 3); if (ntext > 450) ntext = 450; }
    block("control", s.__x[21]); block("keys", keys); block("values", values);
    n = ARM_THREAD_STATE64_COUNT; sleep(1); thread_get_state(t, ARM_THREAD_STATE64, (thread_state_t)&later, &n);
    fprintf(stderr, "HP a second later: pc %llx x0 %llx x1 %llx x2 %llx\nHP done\n", later.__pc - base, later.__x[0], later.__x[1], later.__x[2]);
    fflush(stderr);
}
static void *look(void *unused) {
    thread_t last = 0; int times = 0;
    for (;; usleep(250000)) {
        thread_act_array_t l; mach_msg_type_number_t n; thread_t in = 0;
        if (task_threads(mach_task_self(), &l, &n)) continue;
        for (mach_msg_type_number_t i = 0; i < n; i++) {
            arm_thread_state64_t s; mach_msg_type_number_t c = ARM_THREAD_STATE64_COUNT;
            if (!thread_get_state(l[i], ARM_THREAD_STATE64, (thread_state_t)&s, &c) && s.__pc >= lo && s.__pc < hi) in = l[i];
            else mach_port_deallocate(mach_task_self(), l[i]);
        }
        vm_deallocate(mach_task_self(), (vm_address_t)l, n * sizeof *l);
        times = in && in == last ? times + 1 : in != 0; last = in;
        if (times == 8) { show(in); return unused; }
    }
}
__attribute__((constructor)) static void start(void) {
    if (strcmp(getprogname(), "Civ6_Exe_Child")) return;
    uint32_t i = 0; while (i < _dyld_image_count() && _dyld_get_image_header(i)->filetype != MH_EXECUTE) i++;
    base = (uintptr_t)_dyld_get_image_header(i);
    const char *range = getenv("CIV_PROBE");
    if (!range || sscanf(range, "%lx-%lx", &lo, &hi) != 2) { lo = 0xa86fa0; hi = 0xa870c8; }
    lo += base; hi += base;
    pthread_t t; pthread_create(&t, 0, look, 0);
    fprintf(stderr, "HP ready\n");
}
