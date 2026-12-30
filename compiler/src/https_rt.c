
#include <openssl/ssl.h>
#include <openssl/x509v3.h>
#ifdef _WIN32
#pragma comment(lib, "libssl.lib")
#pragma comment(lib, "libcrypto.lib")
#endif

/* Status-only HTTP/1.1 transport, matching http_get/http_post. No redirects
 * or proxy discovery. A failed handshake never falls back to plaintext. */
static inline int32_t sting_https_exchange(char const *host, int32_t port,
        char const *path, char const *body, sting_http_header_t const *extra) {
    char service[6], head[8192], status[1024];
    struct addrinfo hints = {0}, *addrs = NULL;
    SSL_CTX *ctx = NULL;
    SSL *tls = NULL;
    SOCKET sock = INVALID_SOCKET;
    int32_t result = -1;
    size_t length = body ? strlen(body) : 0;
    if (!host || !*host || port < 1 || port > 65535 || !sting_valid_path(path) ||
        length > 16777216 || (extra && !sting_valid_header(extra->name, extra->value))) return -1;
    for (size_t i = 0; host[i]; ++i) {
        char c = host[i];
        if (i >= 253 || !((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z')
            || (c >= '0' && c <= '9') || c == '.' || c == '-')) return -1;
    }
    int n = snprintf(head, sizeof(head),
        "%s %s HTTP/1.1\r\nHost: %s:%d\r\nConnection: close\r\nContent-Length: %lu\r\n%s%s%s%s\r\n",
        body ? "POST" : "GET", path, host, (int)port, (unsigned long)length,
        extra ? extra->name : "", extra ? ": " : "", extra ? extra->value : "", extra ? "\r\n" : "");
    if (n <= 0 || (size_t)n >= sizeof(head)) return -1;
#ifdef _WIN32
    WSADATA wsa;
    if (WSAStartup(MAKEWORD(2, 2), &wsa)) return -1;
#endif
    ctx = SSL_CTX_new(TLS_client_method());
    if (!ctx || SSL_CTX_set_min_proto_version(ctx, TLS1_2_VERSION) != 1 ||
        SSL_CTX_set_default_verify_paths(ctx) != 1) goto done;
    SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER, NULL);
    tls = SSL_new(ctx);
    if (!tls) goto done;
    struct in_addr ip;
    if (inet_pton(AF_INET, host, &ip) == 1) {
        if (X509_VERIFY_PARAM_set1_ip_asc(SSL_get0_param(tls), host) != 1) goto done;
    } else {
        SSL_set_hostflags(tls, X509_CHECK_FLAG_NO_PARTIAL_WILDCARDS);
        if (SSL_set1_host(tls, host) != 1 || SSL_set_tlsext_host_name(tls, host) != 1) goto done;
    }
    hints.ai_socktype = SOCK_STREAM;
    snprintf(service, sizeof(service), "%d", (int)port);
    if (getaddrinfo(host, service, &hints, &addrs) != 0) goto done;
    for (struct addrinfo *a = addrs; a; a = a->ai_next) {
        sock = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
        if (sock == INVALID_SOCKET) continue;
#ifdef _WIN32
        DWORD timeout = 5000;
#else
        struct timeval timeout = {5, 0};
#endif
        if (setsockopt(sock, SOL_SOCKET, SO_RCVTIMEO, (char const *)&timeout, sizeof(timeout)) == 0 &&
            setsockopt(sock, SOL_SOCKET, SO_SNDTIMEO, (char const *)&timeout, sizeof(timeout)) == 0 &&
            connect(sock, a->ai_addr, (int)a->ai_addrlen) == 0) break;
        closesocket(sock);
        sock = INVALID_SOCKET;
    }
#ifdef _WIN32
    /* OpenSSL takes an int even when Win64 uses a pointer-sized SOCKET. */
    if (sock > (SOCKET)INT32_MAX) goto done;
#endif
    if (sock == INVALID_SOCKET || SSL_set_fd(tls, (int)sock) != 1 ||
        SSL_connect(tls) != 1 || SSL_get_verify_result(tls) != X509_V_OK ||
        SSL_get0_peer_certificate(tls) == NULL) goto done;
    if (SSL_write(tls, head, n) != n) goto done;
    if (length && SSL_write(tls, body, (int)length) != (int)length) goto done;
    size_t used = 0;
    while (used < sizeof(status)) {
        int got = SSL_read(tls, status + used, (int)(sizeof(status) - used));
        if (got <= 0) break;
        used += (size_t)got;
        char *lf = (char *)memchr(status, '\n', used);
        if (!lf) continue;
        if (lf - status >= 14 && lf[-1] == '\r' &&
            (!memcmp(status, "HTTP/1.1 ", 9) || !memcmp(status, "HTTP/1.0 ", 9)) &&
            status[9] >= '1' && status[9] <= '5' && status[10] >= '0' && status[10] <= '9' &&
            status[11] >= '0' && status[11] <= '9' && status[12] == ' ') {
            result = (status[9]-'0')*100 + (status[10]-'0')*10 + status[11]-'0';
        }
        break;
    }
done:
    SSL_free(tls);
    SSL_CTX_free(ctx);
    if (sock != INVALID_SOCKET) closesocket(sock);
    if (addrs) freeaddrinfo(addrs);
#ifdef _WIN32
    WSACleanup();
#endif
    return result;
}
static inline int32_t https_get(char const *host, int32_t port, char const *path) {
    return sting_https_exchange(host, port, path, NULL, NULL);
}
static inline int32_t https_post(char const *host, int32_t port, char const *path, char const *body) {
    return sting_https_exchange(host, port, path, body, NULL);
}
static inline int32_t https_get_with_header(char const *host, int32_t port,
        sting_http_path_t path, sting_http_header_t header) {
    return sting_https_exchange(host, port, path.value, NULL, &header);
}
