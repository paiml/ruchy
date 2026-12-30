#include <stdbool.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    const char *s;
    size_t idx;
} JsonCursor;

static bool skip_any(JsonCursor *c);

static void ws(JsonCursor *c) {
    while (c->s[c->idx] == ' ' || c->s[c->idx] == '\t' || c->s[c->idx] == '\n' || c->s[c->idx] == '\r') {
        c->idx++;
    }
}

static bool take_ch(JsonCursor *c, char ch) {
    ws(c);
    if (c->s[c->idx] == ch) {
        c->idx++;
        return true;
    }
    return false;
}

static bool read_string(JsonCursor *c, const char **start, size_t *len) {
    if (!take_ch(c, '"')) return false;
    size_t s0 = c->idx;
    while (c->s[c->idx] != '\0') {
        if (c->s[c->idx] == '\\' && c->s[c->idx + 1] != '\0') {
            c->idx += 2;
        } else if (c->s[c->idx] == '"') {
            *start = c->s + s0;
            *len = c->idx - s0;
            c->idx++;
            return true;
        } else {
            c->idx++;
        }
    }
    return false;
}

static bool skip_obj(JsonCursor *c) {
    c->idx++;
    if (take_ch(c, '}')) return true;
    for (;;) {
        const char *st = NULL;
        size_t ln = 0;
        if (!read_string(c, &st, &ln) || !take_ch(c, ':') || !skip_any(c)) return false;
        if (!take_ch(c, ',')) return take_ch(c, '}');
    }
}

static bool skip_arr(JsonCursor *c) {
    c->idx++;
    if (take_ch(c, ']')) return true;
    for (;;) {
        if (!skip_any(c)) return false;
        if (!take_ch(c, ',')) return take_ch(c, ']');
    }
}

static bool skip_prim(JsonCursor *c) {
    while (c->s[c->idx] != '\0' && c->s[c->idx] != ',' && c->s[c->idx] != '}' && c->s[c->idx] != ']' && c->s[c->idx] != ' ') {
        c->idx++;
    }
    return true;
}

static bool skip_any(JsonCursor *c) {
    ws(c);
    char ch = c->s[c->idx];
    if (ch == '\0') return false;
    if (ch == '"') {
        const char *st = NULL;
        size_t ln = 0;
        return read_string(c, &st, &ln);
    }
    if (ch == '{') return skip_obj(c);
    if (ch == '[') return skip_arr(c);
    return skip_prim(c);
}

static bool field(JsonCursor *c, const char *name) {
    if (!take_ch(c, '{')) return false;
    size_t nlen = strlen(name);
    for (;;) {
        const char *ks = NULL;
        size_t kl = 0;
        if (!read_string(c, &ks, &kl) || !take_ch(c, ':')) return false;
        if (kl == nlen && memcmp(ks, name, nlen) == 0) return true;
        if (!skip_any(c) || !take_ch(c, ',')) return false;
    }
}

static bool element(JsonCursor *c, int target) {
    if (!take_ch(c, '[')) return false;
    for (int i = 0; i <= target; ++i) {
        if (i == target) return true;
        if (!skip_any(c) || !take_ch(c, ',')) return false;
    }
    return false;
}

int main(void) {
    const char *manifest = "{\"jobs\":[{\"id\":\"build\",\"ms\":120},{\"id\":\"verify\",\"ms\":85},{\"id\":\"pack\",\"ms\":40}]}";
    JsonCursor c = { manifest, 0 };
    const char *val = NULL;
    size_t vlen = 0;
    if (field(&c, "jobs") && element(&c, 1) && field(&c, "id") && read_string(&c, &val, &vlen)) {
        printf("Ok \"%.*s\"\n", (int)vlen, val);
    } else {
        printf("Err NotFound\n");
    }
    return 0;
}
