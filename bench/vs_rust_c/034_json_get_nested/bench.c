#include <stdio.h>
#include <string.h>

int main(void) {
    const char *payload = "{\"service\":{\"region\":\"us-east-1\",\"replicas\":4,\"owner\":{\"team\":\"core\"}}}";
    const char *needle = "\"team\":\"";
    const char *pos = strstr(payload, needle);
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
    printf("Ok \"%.*s\"\n", (int)(end - pos), pos);
    return 0;
}
