"""Exercise the actual Sting driver against a private loopback TLS endpoint."""
import os
from pathlib import Path
import socket
import ssl
import subprocess
import sys
import tempfile
import threading

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    cert, key = root / "cert.pem", root / "key.pem"
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
                    "-days", "1", "-subj", "/CN=localhost",
                    "-addext", "subjectAltName=DNS:localhost",
                    "-keyout", key, "-out", cert], check=True, stderr=subprocess.PIPE)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(cert, key)
    listener = socket.socket()
    listener.bind(("127.0.0.1", 0))
    listener.listen()
    listener.settimeout(8)
    port = listener.getsockname()[1]
    seen = []

    def serve():
        for _ in range(5):
            raw, _ = listener.accept()
            raw.settimeout(5)
            try:
                with context.wrap_socket(raw, server_side=True) as conn:
                    data = b""
                    while b"\r\n\r\n" not in data:
                        chunk = conn.recv(8192)
                        if not chunk:
                            raise EOFError()
                        data += chunk
                    if data.startswith(b"POST "):
                        while not data.endswith(b"hello"):
                            chunk = conn.recv(8192)
                            if not chunk:
                                raise EOFError()
                            data += chunk
                    seen.append(data)
                    conn.sendall(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n")
            except ssl.SSLError:
                seen.append(None)

    src = root / "client.sting"
    src.write_text(r"""
fn main() -> i32 needs(net, proc) {
    if arg_count() > 1 {
        assert(https_get("localhost", PORT, "/") == -1);
        return 0;
    }
    assert(https_get("localhost", PORT, "/bad\n") == -1);
    assert(https_get("127.0.0.1", PORT, "/") == -1);
    assert(https_get("localhost", PORT, "/ping") == 201);
    assert(https_post("localhost", PORT, "/send", "hello") == 201);
    let h = http_header("X-Test", "value").unwrap();
    let p = http_path("/typed").unwrap();
    assert(https_get_with_header("localhost", PORT, p, h) == 201);
    return 0;
}
""".replace("PORT", str(port)))
    exe = root / "client"
    subprocess.run([sys.argv[1], src, "-o", exe], check=True, timeout=30)
    thread = threading.Thread(target=serve, daemon=True)
    thread.start()
    env = dict(os.environ, SSL_CERT_FILE=str(root / "missing"), SSL_CERT_DIR=str(root))
    subprocess.run([exe, "untrusted"], check=True, env=env, timeout=12)
    env["SSL_CERT_FILE"] = str(cert)
    subprocess.run([exe], check=True, env=env, timeout=12)
    thread.join(10)
    listener.close()
    assert len(seen) == 5 and seen[:2] == [None, None], seen
    assert seen[2].startswith(b"GET /ping ")
    assert seen[3].startswith(b"POST /send ") and seen[3].endswith(b"hello")
    assert seen[4].startswith(b"GET /typed ") and b"X-Test: value\r\n" in seen[4]
