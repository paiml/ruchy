#include <stdbool.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    const char *s;
    size_t pos;
} Parser;

static bool skip_value(Parser *p);

static void skip_ws(Parser *p) {
    while (p->s[p->pos] == ' ' || p->s[p->pos] == '\t' || p->s[p->pos] == '\n' || p->s[p->pos] == '\r') {
        p->pos++;
    }
}

static bool expect_ch(Parser *p, char c) {
    skip_ws(p);
    if (p->s[p->pos] == c) {
        p->pos++;
        return true;
    }
    return false;
}

static bool parse_str(Parser *p, const char **out_start, size_t *out_len) {
    if (!expect_ch(p, '"')) return false;
    size_t start = p->pos;
    while (p->s[p->pos] != '\0') {
        if (p->s[p->pos] == '\\' && p->s[p->pos + 1] != '\0') {
            p->pos += 2;
        } else if (p->s[p->pos] == '"') {
            *out_start = p->s + start;
            *out_len = p->pos - start;
            p->pos++;
            return true;
        } else {
            p->pos++;
        }
    }
    return false;
}

static bool skip_object(Parser *p) {
    p->pos++;
    if (expect_ch(p, '}')) return true;
    for (;;) {
        const char *st = NULL;
        size_t ln = 0;
        if (!parse_str(p, &st, &ln) || !expect_ch(p, ':') || !skip_value(p)) return false;
        if (!expect_ch(p, ',')) return expect_ch(p, '}');
    }
}

static bool skip_array(Parser *p) {
    p->pos++;
    if (expect_ch(p, ']')) return true;
    for (;;) {
        if (!skip_value(p)) return false;
        if (!expect_ch(p, ',')) return expect_ch(p, ']');
    }
}

static bool skip_atom(Parser *p) {
    while (p->s[p->pos] != '\0' && p->s[p->pos] != ',' && p->s[p->pos] != '}' && p->s[p->pos] != ']' && p->s[p->pos] != ' ') {
        p->pos++;
    }
    return true;
}

static bool skip_value(Parser *p) {
    skip_ws(p);
    char c = p->s[p->pos];
    if (c == '\0') return false;
    if (c == '"') {
        const char *st = NULL;
        size_t ln = 0;
        return parse_str(p, &st, &ln);
    }
    if (c == '{') return skip_object(p);
    if (c == '[') return skip_array(p);
    return skip_atom(p);
}

static bool enter_key(Parser *p, const char *target) {
    if (!expect_ch(p, '{') || expect_ch(p, '}')) return false;
    size_t tlen = strlen(target);
    for (;;) {
        const char *ks = NULL;
        size_t kl = 0;
        if (!parse_str(p, &ks, &kl) || !expect_ch(p, ':')) return false;
        if (kl == tlen && memcmp(ks, target, tlen) == 0) return true;
        if (!skip_value(p) || !expect_ch(p, ',')) return false;
    }
}

int main(void) {
    const char *payload = "{\"service\":{\"region\":\"us-east-1\",\"replicas\":4,\"owner\":{\"team\":\"core\"}}}";
    Parser p = { payload, 0 };
    const char *val = NULL;
    size_t vlen = 0;
    if (enter_key(&p, "service") && enter_key(&p, "owner") && enter_key(&p, "team") && parse_str(&p, &val, &vlen)) {
        printf("Ok \"%.*s\"\n", (int)vlen, val);
    } else {
        printf("Err NotFound\n");
    }
    return 0;
}
