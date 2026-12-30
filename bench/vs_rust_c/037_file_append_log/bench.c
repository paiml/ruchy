#include <stdio.h>
#include <stdlib.h>

int main(void) {
    char fallback[256];
    const char *logfile = getenv("RUCHY_VRC_WORKFILE");
    if (!logfile || logfile[0] == '\0') {
        const char *dir = getenv("TMPDIR");
        if (!dir || dir[0] == '\0') {
            dir = ".";
        }
        snprintf(fallback, sizeof(fallback), "%s/ruchy_vrc_037.tmp", dir);
        logfile = fallback;
    }

    FILE *f = fopen(logfile, "wb");
    if (!f) return 1;
    fputs("boot;", f);
    fclose(f);

    const char *chunks[2] = {"ready;", "done"};
    for (int i = 0; i < 2; ++i) {
        FILE *af = fopen(logfile, "ab");
        if (!af) return 1;
        fputs(chunks[i], af);
        fclose(af);
    }

    FILE *rf = fopen(logfile, "rb");
    if (!rf) return 1;
    char buf[128];
    size_t n = fread(buf, 1, sizeof(buf) - 1, rf);
    buf[n] = '\0';
    fclose(rf);
    remove(logfile);

    printf("Ok \"%s\"\n", buf);
    return 0;
}
