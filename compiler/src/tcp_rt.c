/* M107: Bounded, thread-safe, loopback-default TCP socket runtime (Capability::Net).
 * Lazily emitted only when any `tcp_*` socket builtin is referenced.
 * Pure ISO C11 + POSIX sockets/pthreads or Win32 Winsock2. */

#define STING_TCP_MAX 64

#ifndef _WIN32
#ifndef MSG_NOSIGNAL
#define MSG_NOSIGNAL 0
#endif
#endif

typedef struct StingTcpSlot {
    int used;
    int kind; /* 0 = TCP, 1 = UDP */
    SOCKET fd;
} StingTcpSlot;

static StingTcpSlot sting_tcp_slots[STING_TCP_MAX];

#ifdef _WIN32
static INIT_ONCE sting_tcp_once = INIT_ONCE_STATIC_INIT;
static CRITICAL_SECTION sting_tcp_mu;
static int sting_tcp_startup;
static BOOL CALLBACK sting_tcp_init_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once; (void)param; (void)ctx;
    WSADATA wsa;
    sting_tcp_startup = WSAStartup(MAKEWORD(2, 2), &wsa);
    InitializeCriticalSection(&sting_tcp_mu);
    return TRUE;
}
static inline void sting_tcp_lock(void) {
    if (!InitOnceExecuteOnce(&sting_tcp_once, sting_tcp_init_cb, NULL, NULL)) abort();
    EnterCriticalSection(&sting_tcp_mu);
}
static inline void sting_tcp_unlock(void) {
    LeaveCriticalSection(&sting_tcp_mu);
}
#else
static pthread_mutex_t sting_tcp_mu = PTHREAD_MUTEX_INITIALIZER;
static inline void sting_tcp_lock(void) {
    pthread_mutex_lock(&sting_tcp_mu);
}
static inline void sting_tcp_unlock(void) {
    pthread_mutex_unlock(&sting_tcp_mu);
}
#endif

static int32_t sting_tcp_apply_timeout(SOCKET fd, int32_t ms) {
    if (ms < 1 || ms > 60000) return -1;
#ifdef _WIN32
    DWORD tv = (DWORD)ms;
    if (setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, (const char *)&tv, (int)sizeof(tv)) != 0) return -3;
    if (setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, (const char *)&tv, (int)sizeof(tv)) != 0) return -3;
#else
    struct timeval tv;
    tv.tv_sec = (long)(ms / 1000);
    tv.tv_usec = (long)((ms % 1000) * 1000);
    if (setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, (socklen_t)sizeof(tv)) != 0) return -3;
    if (setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, (socklen_t)sizeof(tv)) != 0) return -3;
#endif
    return 0;
}

static int32_t sting_tcp_alloc_slot(SOCKET fd, int kind) {
    sting_tcp_lock();
    for (int32_t i = 0; i < STING_TCP_MAX; i++) {
        if (!sting_tcp_slots[i].used) {
            sting_tcp_slots[i].used = 1;
            sting_tcp_slots[i].kind = kind;
            sting_tcp_slots[i].fd = fd;
            sting_tcp_unlock();
            return i;
        }
    }
    sting_tcp_unlock();
    return -2;
}

static int sting_tcp_get_fd(int32_t h, int want_kind, SOCKET *out_fd) {
    if (h < 0 || h >= STING_TCP_MAX) return 0;
    sting_tcp_lock();
    if (!sting_tcp_slots[h].used || sting_tcp_slots[h].kind != want_kind) {
        sting_tcp_unlock();
        return 0;
    }
    *out_fd = sting_tcp_slots[h].fd;
    sting_tcp_unlock();
    return 1;
}

static inline int32_t sting_tcp_listen_raw(int32_t port) {
    if (port < 0 || port > 65535) return -1;
    sting_tcp_lock();
    sting_tcp_unlock();
#ifdef _WIN32
    if (sting_tcp_startup != 0) return -3;
#endif
    SOCKET fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd == INVALID_SOCKET) return -3;
    int yes = 1;
#ifdef _WIN32
    (void)setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, (const char *)&yes, (int)sizeof(yes));
#else
    (void)setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, (socklen_t)sizeof(yes));
#endif
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons((uint16_t)port);
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) == SOCKET_ERROR) {
        closesocket(fd);
        return -3;
    }
    if (listen(fd, 16) == SOCKET_ERROR) {
        closesocket(fd);
        return -3;
    }
    (void)sting_tcp_apply_timeout(fd, 5000);
    int32_t slot = sting_tcp_alloc_slot(fd, 0);
    if (slot < 0) {
        closesocket(fd);
        return slot;
    }
    return slot;
}

static inline int32_t sting_tcp_local_port_raw(int32_t h) {
    SOCKET fd;
    if (!sting_tcp_get_fd(h, 0, &fd)) return -1;
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
#ifdef _WIN32
    int alen = (int)sizeof(addr);
#else
    socklen_t alen = (socklen_t)sizeof(addr);
#endif
    if (getsockname(fd, (struct sockaddr *)&addr, &alen) != 0) return -1;
    return (int32_t)ntohs(addr.sin_port);
}

static inline int32_t sting_tcp_accept_raw(int32_t h) {
    SOCKET lfd;
    if (!sting_tcp_get_fd(h, 0, &lfd)) return -4;
    struct sockaddr_in caddr;
#ifdef _WIN32
    int clen = (int)sizeof(caddr);
#else
    socklen_t clen = (socklen_t)sizeof(caddr);
#endif
    SOCKET cfd = accept(lfd, (struct sockaddr *)&caddr, &clen);
    if (cfd == INVALID_SOCKET) return -3;
    (void)sting_tcp_apply_timeout(cfd, 5000);
    int32_t slot = sting_tcp_alloc_slot(cfd, 0);
    if (slot < 0) {
        closesocket(cfd);
        return slot;
    }
    return slot;
}

static inline int32_t sting_tcp_connect_raw(const char *host, int32_t port) {
    if (!host || port < 1 || port > 65535) return -1;
    sting_tcp_lock();
    sting_tcp_unlock();
#ifdef _WIN32
    if (sting_tcp_startup != 0) return -3;
#endif
    char pbuf[16];
    snprintf(pbuf, sizeof(pbuf), "%d", (int)port);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_INET;
    hints.ai_socktype = SOCK_STREAM;
    struct addrinfo *res = NULL;
    if (getaddrinfo(host, pbuf, &hints, &res) != 0 || !res) return -3;
    SOCKET fd = socket(res->ai_family, res->ai_socktype, res->ai_protocol);
    if (fd == INVALID_SOCKET) {
        freeaddrinfo(res);
        return -3;
    }
    (void)sting_tcp_apply_timeout(fd, 5000);
    if (connect(fd, res->ai_addr, (int)res->ai_addrlen) == SOCKET_ERROR) {
        closesocket(fd);
        freeaddrinfo(res);
        return -3;
    }
    freeaddrinfo(res);
    int32_t slot = sting_tcp_alloc_slot(fd, 0);
    if (slot < 0) {
        closesocket(fd);
        return slot;
    }
    return slot;
}

static inline int32_t sting_tcp_read_raw(int32_t h, int32_t dst, int32_t max_bytes) {
    SOCKET fd;
    if (!sting_tcp_get_fd(h, 0, &fd)) return -4;
    if (max_bytes < 1) max_bytes = 1;
    if (max_bytes > 65536) max_bytes = 65536;
    StingBuf *b = sting_buf_slot(dst);
    if (!b) return -4;
    int32_t want = max_bytes > 4096 ? 4096 : max_bytes;
    unsigned char tmp[4096];
#ifdef _WIN32
    int got = recv(fd, (char *)tmp, (int)want, 0);
#else
    ssize_t got = recv(fd, tmp, (size_t)want, 0);
#endif
    if (got < 0) return -3;
    if (got == 0) return 0;
    int32_t n = (int32_t)got;
    b = sting_buf_slot(dst);
    if (!b || b->len > b->limit - n) return -5;
    for (int32_t i = 0; i < n; i++) {
        buf_push(dst, (int32_t)tmp[i]);
    }
    return n;
}

static inline int32_t sting_tcp_write_raw(int32_t h, int32_t src, int32_t off, int32_t len) {
    SOCKET fd;
    if (!sting_tcp_get_fd(h, 0, &fd)) return -4;
    StingBuf *b = sting_buf_slot(src);
    if (!b || off < 0 || len < 0 || off > b->len || len > b->len - off) return -1;
    int32_t sent = 0;
    while (sent < len) {
        const unsigned char *ptr = b->data + off + sent;
        int32_t rem = len - sent;
#ifdef _WIN32
        int w = send(fd, (const char *)ptr, (int)rem, 0);
#else
        ssize_t w = send(fd, ptr, (size_t)rem, MSG_NOSIGNAL);
#endif
        if (w <= 0) return -3;
        sent += (int32_t)w;
    }
    return sent;
}

static inline int32_t sting_tcp_set_timeout_ms_raw(int32_t h, int32_t ms) {
    SOCKET fd;
    if (!sting_tcp_get_fd(h, 0, &fd)) return -4;
    return sting_tcp_apply_timeout(fd, ms);
}

static inline void sting_tcp_close_raw(int32_t h) {
    if (h < 0 || h >= STING_TCP_MAX) return;
    SOCKET fd = INVALID_SOCKET;
    sting_tcp_lock();
    if (sting_tcp_slots[h].used && sting_tcp_slots[h].kind == 0) {
        fd = sting_tcp_slots[h].fd;
        sting_tcp_slots[h].used = 0;
        sting_tcp_slots[h].fd = INVALID_SOCKET;
    }
    sting_tcp_unlock();
    if (fd != INVALID_SOCKET) {
        closesocket(fd);
    }
}

/* M108: Bounded UDP datagrams sharing the 64-slot thread-safe handle table (kind=1). */
static inline int32_t sting_udp_bind_raw(int32_t port) {
    if (port < 0 || port > 65535) return -1;
    sting_tcp_lock();
    sting_tcp_unlock();
#ifdef _WIN32
    if (sting_tcp_startup != 0) return -3;
#endif
    SOCKET fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd == INVALID_SOCKET) return -3;
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons((uint16_t)port);
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) == SOCKET_ERROR) {
        closesocket(fd);
        return -3;
    }
    (void)sting_tcp_apply_timeout(fd, 5000);
    int32_t slot = sting_tcp_alloc_slot(fd, 1);
    if (slot < 0) {
        closesocket(fd);
        return slot;
    }
    return slot;
}

static inline int32_t sting_udp_local_port_raw(int32_t h) {
    SOCKET fd;
    if (!sting_tcp_get_fd(h, 1, &fd)) return -1;
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
#ifdef _WIN32
    int alen = (int)sizeof(addr);
#else
    socklen_t alen = (socklen_t)sizeof(addr);
#endif
    if (getsockname(fd, (struct sockaddr *)&addr, &alen) != 0) return -1;
    return (int32_t)ntohs(addr.sin_port);
}

static inline int32_t sting_udp_send_to_raw(int32_t h, const char *host, int32_t port, int32_t src, int32_t off, int32_t len) {
    SOCKET fd;
    if (!sting_tcp_get_fd(h, 1, &fd)) return -4;
    if (!host || port < 1 || port > 65535) return -1;
    if (off < 0 || len < 0 || len > 65507) return -1;
    StingBuf *b = sting_buf_slot(src);
    if (!b || off > b->len || len > b->len - off) return -1;
    char pbuf[16];
    snprintf(pbuf, sizeof(pbuf), "%d", (int)port);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_INET;
    hints.ai_socktype = SOCK_DGRAM;
    struct addrinfo *res = NULL;
    if (getaddrinfo(host, pbuf, &hints, &res) != 0 || !res) return -3;
#ifdef _WIN32
    int sent = sendto(fd, (const char *)(b->data + off), (int)len, 0, res->ai_addr, (int)res->ai_addrlen);
#else
    ssize_t sent = sendto(fd, b->data + off, (size_t)len, MSG_NOSIGNAL, res->ai_addr, res->ai_addrlen);
#endif
    freeaddrinfo(res);
    if (sent < 0) return -3;
    return (int32_t)sent;
}

static inline int32_t sting_udp_recv_from_raw(int32_t h, int32_t dst, int32_t max_bytes) {
    SOCKET fd;
    if (!sting_tcp_get_fd(h, 1, &fd)) return -4;
    if (max_bytes < 1) max_bytes = 1;
    if (max_bytes > 65536) max_bytes = 65536;
    StingBuf *b = sting_buf_slot(dst);
    if (!b) return -4;
    unsigned char stack_tmp[4096];
    unsigned char *buf = stack_tmp;
    int heaped = 0;
    if (max_bytes > 4096) {
        buf = (unsigned char *)malloc((size_t)max_bytes);
        if (!buf) return -5;
        heaped = 1;
    }
    struct sockaddr_in from;
#ifdef _WIN32
    int flen = (int)sizeof(from);
    int got = recvfrom(fd, (char *)buf, (int)max_bytes, 0, (struct sockaddr *)&from, &flen);
#else
    socklen_t flen = (socklen_t)sizeof(from);
    ssize_t got = recvfrom(fd, buf, (size_t)max_bytes, 0, (struct sockaddr *)&from, &flen);
#endif
    if (got < 0) {
        if (heaped) free(buf);
        return -3;
    }
    int32_t n = (int32_t)got;
    b = sting_buf_slot(dst);
    if (!b || b->len > b->limit - n) {
        if (heaped) free(buf);
        return -5;
    }
    for (int32_t i = 0; i < n; i++) {
        buf_push(dst, (int32_t)buf[i]);
    }
    if (heaped) free(buf);
    return n;
}

static inline void sting_udp_close_raw(int32_t h) {
    if (h < 0 || h >= STING_TCP_MAX) return;
    SOCKET fd = INVALID_SOCKET;
    sting_tcp_lock();
    if (sting_tcp_slots[h].used && sting_tcp_slots[h].kind == 1) {
        fd = sting_tcp_slots[h].fd;
        sting_tcp_slots[h].used = 0;
        sting_tcp_slots[h].kind = 0;
        sting_tcp_slots[h].fd = INVALID_SOCKET;
    }
    sting_tcp_unlock();
    if (fd != INVALID_SOCKET) {
        closesocket(fd);
    }
}
