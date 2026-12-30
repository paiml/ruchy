#include <stdio.h>

int main(void) {
    const char *logfile = "/tmp/ruchy_vrc_037_append.log";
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
