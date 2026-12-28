/* Injected in a test game (tools/menu_times.py ... probe): what the Mac's file layer costs.
 *
 * For every file name the game asks for the current folder (getcwd) and opens a text converter (iconv_open, which takes a lock
 * of the whole process), then closes it. Here each thread keeps its converters, and the folder's name is kept until chdir.
 * CIV_FILE_NAMES=iconv: only the converters.
 * A measurement, not a fix: settings made with iconvctl stay on a kept converter. */
#include <errno.h>
#include <iconv.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define KEPT 8
static _Thread_local struct { char to[24], from[24]; iconv_t cd; int busy; } kept[KEPT];
static _Atomic unsigned long opened, reused, folders;

static iconv_t open_kept(const char *to, const char *from) {
    int room = -1;
    for (int i = 0; i < KEPT; i++) {
        if (!kept[i].cd) { if (room < 0) room = i; continue; }
        if (!kept[i].busy && !strcmp(kept[i].to, to) && !strcmp(kept[i].from, from)) {
            iconv(kept[i].cd, 0, 0, 0, 0);
            kept[i].busy = 1, reused++;
            return kept[i].cd;
        }
    }
    iconv_t cd = iconv_open(to, from);
    opened++;
    if (cd != (iconv_t)-1 && room >= 0 && strlen(to) < 24 && strlen(from) < 24) {
        strcpy(kept[room].to, to), strcpy(kept[room].from, from);
        kept[room].cd = cd, kept[room].busy = 1;
    }
    return cd;
}

static int close_kept(iconv_t cd) {
    for (int i = 0; i < KEPT; i++) if (kept[i].cd == cd && cd) { kept[i].busy = 0; return 0; }
    return iconv_close(cd);
}

static pthread_rwlock_t lock = PTHREAD_RWLOCK_INITIALIZER;
static char folder[1024];

static char *folder_kept(char *out, size_t size) {
    static int only = -1;
    if (only < 0) only = getenv("CIV_FILE_NAMES") != 0;
    if (only) return getcwd(out, size);
    pthread_rwlock_rdlock(&lock);
    size_t n = strlen(folder);
    if (n && out && size > n) {
        memcpy(out, folder, n + 1);
        pthread_rwlock_unlock(&lock);
        folders++;
        return out;
    }
    pthread_rwlock_unlock(&lock);
    char *found = getcwd(out, size);
    if (found && strlen(found) < sizeof folder) {
        pthread_rwlock_wrlock(&lock);
        strcpy(folder, found);
        pthread_rwlock_unlock(&lock);
    }
    return found;
}

static int chdir_kept(const char *to) {
    pthread_rwlock_wrlock(&lock);
    folder[0] = 0;
    int r = chdir(to);
    pthread_rwlock_unlock(&lock);
    return r;
}

__attribute__((destructor)) static void said(void) {
    fprintf(stderr, "file_names: %lu converters opened, %lu reused, %lu times the kept folder\n", opened, reused, folders);
}

__attribute__((used, section("__DATA,__interpose"))) static struct { const void *new, *old; } interpose[] = {
    {open_kept, iconv_open}, {close_kept, iconv_close}, {folder_kept, getcwd}, {chdir_kept, chdir}};
