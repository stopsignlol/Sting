
/* Non-owning views. Validate again at the I/O boundary because a str can
 * refer to mutable storage owned by the caller. */
typedef struct { char const *value; } sting_http_path_t;
typedef struct { char const *name; char const *value; } sting_http_header_t;

static inline char const *http_path_str(sting_http_path_t p) { return p.value; }
static inline char const *http_header_name(sting_http_header_t h) { return h.name; }
static inline char const *http_header_value(sting_http_header_t h) { return h.value; }

static inline int sting_valid_path(char const *s) {
    if (!s || s[0] != '/' || s[1] == '/') return 0;
    for (size_t i = 0; s[i]; ++i) {
        unsigned char c = (unsigned char)s[i];
        if (i >= 2047 || c < 33 || c > 126 || c == '#' || c == '\\') return 0;
        if (c == '%') {
            for (int j = 0; j < 2; ++j) {
                char d = s[++i];
                if (i >= 2047 || !d || !strchr("0123456789abcdefABCDEF", d)) return 0;
            }
        }
    }
    return 1;
}

static inline int sting_valid_header(char const *name, char const *value) {
    char lower[128];
    size_t i;
    if (!name || !*name || !value) return 0;
    for (i = 0; name[i]; ++i) {
        unsigned char c = (unsigned char)name[i];
        if (i >= sizeof(lower)-1 || !((c >= 'a' && c <= 'z') ||
            (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') ||
            strchr("!#$%&'*+-.^_\x60|~", c))) return 0;
        lower[i] = (char)((c >= 'A' && c <= 'Z') ? c + 32 : c);
    }
    lower[i] = 0;
    if (!strcmp(lower, "host") || !strcmp(lower, "connection") ||
        !strcmp(lower, "transfer-encoding") || !strcmp(lower, "content-length") ||
        !strcmp(lower, "upgrade") || !strcmp(lower, "expect") || !strcmp(lower, "trailer")) return 0;
    for (i = 0; value[i]; ++i) {
        if (i >= 4096 || value[i] < 32 || value[i] > 126) return 0;
    }
    return 1;
}
