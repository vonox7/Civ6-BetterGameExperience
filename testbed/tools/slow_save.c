// For autosave_check.py (CIV_INSERT): the thread of background_saves takes 3 s longer, between writing its temporary file and
// giving it the final name. So whatever happens "while an autosave is written" happens then for certain.
#include <pthread.h>
#include <string.h>
#include <unistd.h>

static int slow_fsync(int fd) {
    char name[64] = "";
    pthread_getname_np(pthread_self(), name, sizeof name);
    if (!strcmp(name, "BGE autosave")) usleep(3000000);
    return fsync(fd);
}

__attribute__((used, section("__DATA,__interpose"))) static const struct { const void *new, *old; } replaced[] = {{(const void *)slow_fsync, (const void *)fsync}};
