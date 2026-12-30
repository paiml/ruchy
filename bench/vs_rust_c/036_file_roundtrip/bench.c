#include <stdio.h>

int main(void) {
    const char *path = "/tmp/ruchy_vrc_036_roundtrip.txt";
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
