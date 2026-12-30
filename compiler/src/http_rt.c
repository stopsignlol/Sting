/* Cranelift HTTP GET runtime. Same logic as the C backend helpers.
   Linked with Cranelift objects; the Sting program is not compiled as C. */
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define _CRT_SECURE_NO_WARNINGS
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#pragma comment(lib, "ws2_32.lib")
#else
#define _POSIX_C_SOURCE 200809L
#include <arpa/inet.h>
#include <netdb.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <unistd.h>
typedef int SOCKET;
typedef int WSADATA;
#define INVALID_SOCKET (-1)
#define closesocket close
#define MAKEWORD(a, b) 0
#define WSAStartup(v, p) 0
#define WSACleanup() ((void)0)
#endif
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static SOCKET sting_tcp_connect(char const *host, int32_t port) {
    WSADATA wsa;
    SOCKET s;
    struct sockaddr_in addr;
    if (!host || host[0] == '\0') {
        fprintf(stderr, "error: missing tcp host\n");
        exit(1);
    }
    if (port < 1 || port > 65535) {
        fprintf(stderr, "error: invalid tcp port\n");
        exit(1);
    }
    if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) {
        fprintf(stderr, "error: WSAStartup failed\n");
        exit(1);
    }
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_port = htons((unsigned short)port);
    if (inet_pton(AF_INET, host, &addr.sin_addr) != 1) {
        struct addrinfo hints;
        struct addrinfo *res;
        int err;
        memset(&hints, 0, sizeof(hints));
        hints.ai_family = AF_INET;
        hints.ai_socktype = SOCK_STREAM;
        hints.ai_protocol = IPPROTO_TCP;
        res = NULL;
        err = getaddrinfo(host, NULL, &hints, &res);
        if (err != 0 || res == NULL || res->ai_addr == NULL
            || res->ai_addrlen < sizeof(struct sockaddr_in)) {
            fprintf(stderr, "error: host not found\n");
            if (res != NULL) {
                freeaddrinfo(res);
            }
            WSACleanup();
            exit(1);
        }
        memcpy(&addr, res->ai_addr, sizeof(struct sockaddr_in));
        addr.sin_family = AF_INET;
        addr.sin_port = htons((unsigned short)port);
        freeaddrinfo(res);
    }
    s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    if (s == INVALID_SOCKET) {
        fprintf(stderr, "error: socket failed\n");
        WSACleanup();
        exit(1);
    }
    if (connect(s, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        fprintf(stderr, "error: connection refused\n");
        closesocket(s);
        WSACleanup();
        exit(1);
    }
    return s;
}

static void sting_tcp_close(SOCKET s) {
    closesocket(s);
    WSACleanup();
}

static int sting_http_content_length(char const *h, int n) {
    int i;
    for (i = 0; i + 15 < n; i++) {
        int k;
        int same = 1;
        char const *lit = "content-length:";
        for (k = 0; k < 15; k++) {
            char c = h[i + k];
            char d = lit[k];
            if (c >= 'A' && c <= 'Z') {
                c = (char)(c - 'A' + 'a');
            }
            if (c != d) {
                same = 0;
                break;
            }
        }
        if (same) {
            int v = 0;
            int any = 0;
            i += 15;
            while (i < n && (h[i] == ' ' || h[i] == '\t')) {
                i++;
            }
            while (i < n && h[i] >= '0' && h[i] <= '9') {
                any = 1;
                v = v * 10 + (h[i] - '0');
                i++;
                if (v > 1048576) {
                    return v;
                }
            }
            if (any) {
                return v;
            }
        }
    }
    return -1;
}

static int sting_http_ci_eq(char const *h, int n, int i, char const *lit, int litlen) {
    int k;
    if (i < 0 || i + litlen > n) {
        return 0;
    }
    for (k = 0; k < litlen; k++) {
        char c = h[i + k];
        char d = lit[k];
        if (c >= 'A' && c <= 'Z') {
            c = (char)(c - 'A' + 'a');
        }
        if (c != d) {
            return 0;
        }
    }
    return 1;
}

static int sting_http_is_chunked(char const *h, int n) {
    int i;
    for (i = 0; i + 18 <= n; i++) {
        if (sting_http_ci_eq(h, n, i, "transfer-encoding:", 18)) {
            int j = i + 18;
            while (j < n && h[j] != '\r' && h[j] != '\n') {
                if (sting_http_ci_eq(h, n, j, "chunked", 7)) {
                    char next = (j + 7 < n) ? h[j + 7] : '\r';
                    if (next == '\r' || next == '\n' || next == ',' || next == ' ' || next == '\t' || next == ';') {
                        return 1;
                    }
                }
                j++;
            }
        }
    }
    return 0;
}

static int sting_hex_digit(char c) {
    if (c >= '0' && c <= '9') {
        return c - '0';
    }
    if (c >= 'a' && c <= 'f') {
        return c - 'a' + 10;
    }
    if (c >= 'A' && c <= 'F') {
        return c - 'A' + 10;
    }
    return -1;
}

static int sting_http_decode_chunked(char *body, int raw_len) {
    char *src;
    char *dst;
    char *end;
    src = body;
    dst = body;
    end = body + raw_len;
    while (1) {
        int size;
        int digits;
        int d;
        size = 0;
        digits = 0;
        if (src >= end) {
            fprintf(stderr, "error: invalid http chunk\n");
            exit(1);
        }
        while (src < end) {
            d = sting_hex_digit(*src);
            if (d < 0) {
                break;
            }
            digits = 1;
            if (size > 65536) {
                fprintf(stderr, "error: invalid http chunk\n");
                exit(1);
            }
            size = size * 16 + d;
            src++;
        }
        if (!digits) {
            fprintf(stderr, "error: invalid http chunk\n");
            exit(1);
        }
        while (src < end && *src != '\r') {
            src++;
        }
        if (src + 1 >= end || src[0] != '\r' || src[1] != '\n') {
            fprintf(stderr, "error: invalid http chunk\n");
            exit(1);
        }
        src += 2;
        if (size == 0) {
            return (int)(dst - body);
        }
        if (src + size + 2 > end) {
            fprintf(stderr, "error: invalid http chunk\n");
            exit(1);
        }
        if (dst != src) {
            memmove(dst, src, (size_t)size);
        }
        dst += size;
        src += size;
        if (src[0] != '\r' || src[1] != '\n') {
            fprintf(stderr, "error: invalid http chunk\n");
            exit(1);
        }
        src += 2;
    }
}

static void sting_http_reject_crlf(char const *s, char const *what) {
    if (!s) {
        return;
    }
    if (strchr(s, '\r') != NULL || strchr(s, '\n') != NULL) {
        fprintf(stderr, "error: invalid http %s\n", what);
        exit(1);
    }
}

static int sting_http_exchange(
    char const *host,
    int32_t port,
    char const *path,
    char const *method,
    char const *body,
    char const *hdr_name,
    char const *hdr_value,
    char *resp,
    int cap,
    int *status_out,
    char **body_out,
    int *body_len_out
) {
    SOCKET s;
    char req[1024];
    int nreq;
    int got;
    int r;
    int status;
    char *blank;
    int header_len;
    int cl;
    int body_len;
    int post;
    unsigned blen;
    if (!path || path[0] == '\0') {
        path = "/";
    }
    if (path[0] != '/' || strchr(path, '\r') != NULL || strchr(path, '\n') != NULL) {
        fprintf(stderr, "error: invalid http path\n");
        exit(1);
    }
    if (!method || method[0] == '\0') {
        method = "GET";
    }
    if (!body) {
        body = "";
    }
    if ((hdr_name && !hdr_value) || (!hdr_name && hdr_value)) {
        fprintf(stderr, "error: invalid http header\n");
        exit(1);
    }
    if (hdr_name) {
        if (hdr_name[0] == '\0') {
            fprintf(stderr, "error: invalid http header\n");
            exit(1);
        }
        sting_http_reject_crlf(hdr_name, "header");
        sting_http_reject_crlf(hdr_value, "header");
    }
    post = strcmp(method, "POST") == 0;
    blen = (unsigned)strlen(body);
    if (post) {
        if (hdr_name) {
            nreq = snprintf(
                req,
                sizeof(req),
                "POST %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\nContent-Length: %u\r\n%s: %s\r\n\r\n",
                path,
                host,
                port,
                blen,
                hdr_name,
                hdr_value
            );
        } else {
            nreq = snprintf(
                req,
                sizeof(req),
                "POST %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\nContent-Length: %u\r\n\r\n",
                path,
                host,
                port,
                blen
            );
        }
    } else if (hdr_name) {
        nreq = snprintf(
            req,
            sizeof(req),
            "GET %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\n%s: %s\r\n\r\n",
            path,
            host,
            port,
            hdr_name,
            hdr_value
        );
    } else {
        nreq = snprintf(
            req,
            sizeof(req),
            "GET %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\n\r\n",
            path,
            host,
            port
        );
    }
    if (nreq < 0 || nreq >= (int)sizeof(req)) {
        fprintf(stderr, "error: http request too long\n");
        exit(1);
    }
    if (post && blen > 0) {
        if (nreq + (int)blen >= (int)sizeof(req)) {
            fprintf(stderr, "error: http request too long\n");
            exit(1);
        }
        memcpy(req + nreq, body, blen);
        nreq += (int)blen;
    }
    s = sting_tcp_connect(host, port);
    if (send(s, req, nreq, 0) != nreq) {
        fprintf(stderr, "error: tcp send failed\n");
        sting_tcp_close(s);
        exit(1);
    }
    got = 0;
    while (got < cap - 1) {
        r = recv(s, resp + got, cap - 1 - got, 0);
        if (r <= 0) {
            break;
        }
        got += r;
    }
    sting_tcp_close(s);
    if (got < 12) {
        fprintf(stderr, "error: not an HTTP response\n");
        exit(1);
    }
    resp[got] = '\0';
    if (strncmp(resp, "HTTP/1.", 7) != 0
        || resp[7] < '0' || resp[7] > '9'
        || resp[8] != ' '
        || resp[9] < '0' || resp[9] > '9'
        || resp[10] < '0' || resp[10] > '9'
        || resp[11] < '0' || resp[11] > '9') {
        fprintf(stderr, "error: not an HTTP response\n");
        exit(1);
    }
    status = (resp[9] - '0') * 100 + (resp[10] - '0') * 10 + (resp[11] - '0');
    blank = strstr(resp, "\r\n\r\n");
    if (blank == NULL) {
        header_len = got;
        body_len = 0;
        *body_out = resp + got;
    } else {
        header_len = (int)(blank - resp);
        *body_out = blank + 4;
        body_len = got - (header_len + 4);
        if (body_len < 0) {
            body_len = 0;
        }
        if (sting_http_is_chunked(resp, header_len)) {
            body_len = sting_http_decode_chunked(*body_out, body_len);
        } else {
            cl = sting_http_content_length(resp, header_len);
            if (cl >= 0 && cl < body_len) {
                body_len = cl;
            }
        }
    }
    *status_out = status;
    *body_len_out = body_len;
    return got;
}

int32_t http_get(char const *host, int32_t port, char const *path) {
    char resp[2048];
    int status;
    char *body;
    int body_len;
    sting_http_exchange(host, port, path, "GET", NULL, NULL, NULL, resp, (int)sizeof(resp), &status, &body, &body_len);
    (void)body;
    (void)body_len;
    return (int32_t)status;
}

int32_t http_get_byte(char const *host, int32_t port, char const *path, int32_t index) {
    char resp[2048];
    int status;
    char *body;
    int body_len;
    sting_http_exchange(host, port, path, "GET", NULL, NULL, NULL, resp, (int)sizeof(resp), &status, &body, &body_len);
    (void)status;
    if (index < 0 || index >= body_len) {
        fprintf(stderr, "error: http body index out of range\n");
        exit(1);
    }
    return (int32_t)(unsigned char)body[index];
}

int32_t http_post(char const *host, int32_t port, char const *path, char const *body) {
    char resp[2048];
    int status;
    char *resp_body;
    int body_len;
    sting_http_exchange(host, port, path, "POST", body, NULL, NULL, resp, (int)sizeof(resp), &status, &resp_body, &body_len);
    (void)resp_body;
    (void)body_len;
    return (int32_t)status;
}

int32_t http_post_byte(
    char const *host,
    int32_t port,
    char const *path,
    char const *req_body,
    int32_t index
) {
    char resp[2048];
    int status;
    char *body;
    int body_len;
    sting_http_exchange(host, port, path, "POST", req_body, NULL, NULL, resp, (int)sizeof(resp), &status, &body, &body_len);
    (void)status;
    if (index < 0 || index >= body_len) {
        fprintf(stderr, "error: http body index out of range\n");
        exit(1);
    }
    return (int32_t)(unsigned char)body[index];
}

int32_t http_get_header(
    char const *host,
    int32_t port,
    char const *path,
    char const *name,
    char const *value
) {
    char resp[2048];
    int status;
    char *body;
    int body_len;
    sting_http_exchange(host, port, path, "GET", NULL, name, value, resp, (int)sizeof(resp), &status, &body, &body_len);
    (void)body;
    (void)body_len;
    return (int32_t)status;
}

int32_t http_post_header(
    char const *host,
    int32_t port,
    char const *path,
    char const *body,
    char const *name,
    char const *value
) {
    char resp[2048];
    int status;
    char *resp_body;
    int body_len;
    sting_http_exchange(host, port, path, "POST", body, name, value, resp, (int)sizeof(resp), &status, &resp_body, &body_len);
    (void)resp_body;
    (void)body_len;
    return (int32_t)status;
}
