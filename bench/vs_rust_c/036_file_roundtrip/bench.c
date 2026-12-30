#include <stdio.h>
#include <stdlib.h>

int main(void) {
    char fallback[256];
    const char *path = getenv("RUCHY_VRC_WORKFILE");
    if (!path || path[0] == '\0') {
        const char *dir = getenv("TMPDIR");
        if (!dir || dir[0] == '\0') {
            dir = ".";
        }
        snprintf(fallback, sizeof(fallback), "%s/ruchy_vrc_036.tmp", dir);
        path = fallback;
    }

    FILE *wf = fopen(path, "wb");
    if (!wf) return 1;
    fputs("alpha:10,beta:20,gamma:30", wf);
    fclose(wf);

    FILE *rf = fopen(path, "rb");
    if (!rf) return 1;
    char buf[128];
    size_t n = fread(buf, 1, sizeof(buf) - 1, rf);
    buf[n] = '\0';
    fclose(rf);
    remove(path);

    printf("Ok \"%s\"\n", buf);
    return 0;
}
