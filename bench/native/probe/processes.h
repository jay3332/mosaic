// Which processes belong to a program on Linux, and how much processor time they have used.
#include <ctype.h>
#include <dirent.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/types.h>
#include <time.h>

enum { MOST_PROCESSES = 256 };

/// All processes that belong to a program: what it started, and what is in its session. Returns how many there are.
static int processes_of(pid_t program, pid_t *found) {
    static struct { pid_t id, parent, session; bool ours; } all[32768];
    int count = 0, ours = 0;
    DIR *dir = opendir("/proc");
    for (struct dirent *entry; (entry = readdir(dir));) {
        if (!isdigit((unsigned char)entry->d_name[0]) || count == 32768) continue;
        char path[300], line[1024];
        snprintf(path, sizeof path, "/proc/%s/stat", entry->d_name);
        FILE *file = fopen(path, "r");
        if (!file) continue;
        size_t length = fread(line, 1, sizeof line - 1, file);
        fclose(file);
        line[length] = 0;
        // The name is in parentheses and may contain anything, so read on after the last one.
        char *rest = strrchr(line, ')'), state;
        int parent, group, session;
        if (!rest || sscanf(rest + 1, " %c %d %d %d", &state, &parent, &group, &session) != 4 || state == 'Z') continue;
        all[count].id = atoi(entry->d_name);
        all[count].parent = parent;
        all[count].session = session;
        all[count].ours = all[count].id == program || session == program;
        count++;
    }
    closedir(dir);
    for (bool more = true; more;) {
        more = false;
        for (int i = 0; i < count; i++)
            for (int j = 0; !all[i].ours && j < count; j++)
                if (all[j].ours && all[i].parent == all[j].id) more = all[i].ours = true;
    }
    for (int i = 0; i < count && ours < MOST_PROCESSES; i++)
        if (all[i].ours) found[ours++] = all[i].id;
    return ours;
}

/// Milliseconds of processor time that all threads of some processes have used until now, also those that have ended.
static double processor_time_of(const pid_t *ids, int count) {
    double sum = 0;
    for (int i = 0; i < count; i++) {
        clockid_t clock;
        struct timespec t;
        if (!clock_getcpuclockid(ids[i], &clock) && !clock_gettime(clock, &t)) sum += t.tv_sec * 1e3 + t.tv_nsec / 1e6;
    }
    return sum;
}
