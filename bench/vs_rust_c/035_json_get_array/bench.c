#include <stdio.h>
#include <string.h>

int main(void) {
    const char *manifest = "{\"jobs\":[{\"id\":\"build\",\"ms\":120},{\"id\":\"verify\",\"ms\":85},{\"id\":\"pack\",\"ms\":40}]}";
    const char *needle = "\"id\":\"";
    const char *cur = manifest;
    for (int i = 0; i <= 1; ++i) {
        const char *pos = strstr(cur, needle);
        if (!pos) {
            printf("Err NotFound\n");
            return 0;
        }
        pos += strlen(needle);
        const char *end = strchr(pos, '"');
        if (!end) {
            printf("Err NotFound\n");
            return 0;
        }
        if (i == 1) {
            printf("Ok \"%.*s\"\n", (int)(end - pos), pos);
            return 0;
        }
        cur = end + 1;
    }
    return 0;
}
