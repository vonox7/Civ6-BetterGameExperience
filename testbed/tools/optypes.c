/* DONE, kept as proof only: it showed the cause of the crash of multi_t107. That save is not used any more.
 * TESTBED ONLY, never part of BGE. Lets the game run saves made with Real Strategy, such as multi_t107, without that mod.
 *
 *   clang -dynamiclib -O2 -arch arm64 -o /tmp/optypes.dylib testbed/tools/optypes.c && codesign -f -s - /tmp/optypes.dylib
 *   CIV_NOTE=optypes CIV_INSERT=/tmp/optypes.dylib CIV_BENCH=d python3 testbed/civ.py bench multi_t107 5
 *
 * Always say so in CIV_NOTE. The save has AI operations of type 9, the game without the mod knows 7 types and counts them
 * past the end of an array (AI::Military+0x1a8): a random crash later. Here the array gets 16 entries.
 * Game 1.0.12.54, arm64. "optypes: done" in stdout.log means that it is active. */
#include <libkern/OSCacheControl.h>
#include <mach-o/dyld.h>
#include <mach/mach.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <dlfcn.h>
#include <sys/mman.h>
#include <unistd.h>
extern kern_return_t mach_vm_remap(vm_map_t, mach_vm_address_t *, mach_vm_size_t, mach_vm_offset_t, int, vm_map_t,
                                   mach_vm_address_t, boolean_t, vm_prot_t *, vm_prot_t *, vm_inherit_t);
/* As in shim.m: a MAP_JIT copy takes the place of the signed page. */
static int write_instruction(uint8_t *at, uint32_t with) {
    size_t size = getpagesize();
    uint8_t *page = (uint8_t *)((uintptr_t)at & ~(size - 1));
    uint8_t *copy = mmap(NULL, size, PROT_READ | PROT_WRITE | PROT_EXEC, MAP_PRIVATE | MAP_ANON | MAP_JIT, -1, 0);
    if (copy == MAP_FAILED) return -1;
    pthread_jit_write_protect_np(0);
    memcpy(copy, page, size);
    *(uint32_t *)(copy + (at - page)) = with;
    pthread_jit_write_protect_np(1);
    mach_vm_address_t target = (mach_vm_address_t)page;
    vm_prot_t current, maximum;
    kern_return_t kr = mach_vm_remap(mach_task_self(), &target, size, 0, VM_FLAGS_FIXED | VM_FLAGS_OVERWRITE,
                                     mach_task_self(), (mach_vm_address_t)copy, TRUE, &current, &maximum,
                                     VM_INHERIT_COPY);
    munmap(copy, size);
    sys_icache_invalidate(at, 4);
    return kr;
}

static void added(const struct mach_header *image, intptr_t slide) {
    Dl_info info;
    if (!dladdr(image, &info) || !strstr(info.dli_fname, "/GameCore_XP2.dll")) return;
    uint32_t *at = (uint32_t *)((char *)image + 0x84e690);
    int result = *at == 0xb9416a61 /* ldr w1, [x19, #0x168]: number of types */
        ? write_instruction((uint8_t *)at, 0x52800201 /* mov w1, #16 */) : -2;
    fprintf(stderr, "optypes: %s (%d)\n", result ? "FAILED" : "done", result);
}

__attribute__((constructor)) static void start(void) {
    if (!strcmp(getprogname(), "Civ6_Exe_Child")) _dyld_register_func_for_add_image(added);
}
