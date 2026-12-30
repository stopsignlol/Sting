"""Write the D2 fixture bytes.

The parsers do not use this script. It records where the bytes came from
so the fixtures can be rebuilt and checked against the specs.
"""

import struct
from pathlib import Path

OUT = Path(__file__).resolve().parent

# First 64 bytes of /bin/ls on the WSL distro "Paxel", captured 2026-12-21.
# Decoded with Python's struct module against the ELF64 header layout.
ELF64_LS_HEADER = bytes.fromhex(
    "7f454c46020101000000000000000000"
    "03003e0001000000d067000000000000"
    "4000000000000000c023020000000000"
    "00000000400038000d0040001e001d00"
)

# ELF64 big-endian header. Exercises the 64-bit big-endian integer path,
# which the captured /bin/ls header does not. No program or section tables.
ELF64_BE_HEADER = bytes([0x7F, 0x45, 0x4C, 0x46, 2, 2, 1, 0, 0]) + bytes(7)
ELF64_BE_HEADER += struct.pack(
    ">HHIQQQIHHHHHH",
    2,
    62,
    1,
    0x400000,
    64,
    0,
    0,
    64,
    56,
    0,
    64,
    0,
    0,
)

# ELF32 big-endian relocatable header, System V ABI field widths.
# e_type=ET_REL, e_machine=EM_PPC, one program-header slot, no sections.
ELF32_BE_HEADER = bytes([0x7F, 0x45, 0x4C, 0x46, 1, 2, 1, 0, 0]) + bytes(7)
ELF32_BE_HEADER += struct.pack(
    ">HHIIIIIHHHHHH",
    1,
    20,
    1,
    0x10000000,
    52,
    0,
    0,
    52,
    32,
    1,
    40,
    0,
    0,
)

# RFC 8446 extension block. Two extensions:
# server_name (type 0) for "example.com", RFC 6066;
# supported_versions (type 43) containing TLS 1.3 (0x0304).
SERVER_NAME = bytes.fromhex("000e00000b") + b"example.com"
assert len(SERVER_NAME) == 16
SUPPORTED_VERSIONS = bytes.fromhex("020304")
assert len(SUPPORTED_VERSIONS) == 3


def extension(type_code: int, data: bytes) -> bytes:
    return struct.pack(">HH", type_code, len(data)) + data


TLS_BODY = extension(0, SERVER_NAME) + extension(43, SUPPORTED_VERSIONS)
TLS_EXTENSIONS = struct.pack(">H", len(TLS_BODY)) + TLS_BODY

# RFC 9110 section 3.9 request, with the CRLF endings required by RFC 9112.
HTTP_REQUEST = (
    b"GET /hello.txt HTTP/1.1\r\n"
    b"User-Agent: curl/7.64.1\r\n"
    b"Host: www.example.com\r\n"
    b"Accept-Language: en, mi\r\n"
    b"\r\n"
)


def main() -> None:
    files = {
        "elf64-ls-header.bin": ELF64_LS_HEADER,
        "elf64-be-header.bin": ELF64_BE_HEADER,
        "elf32-be-header.bin": ELF32_BE_HEADER,
        "elf32-be-phdr.bin": ELF32_BE_HEADER + bytes(32),
        "tls-extensions.bin": TLS_EXTENSIONS,
        "http-request.bin": HTTP_REQUEST,
    }
    if len(ELF64_LS_HEADER) != 64 or len(ELF64_BE_HEADER) != 64:
        raise SystemExit("ELF64 header fixture is not 64 bytes")
    if len(ELF32_BE_HEADER) != 52:
        raise SystemExit(f"ELF32 header is {len(ELF32_BE_HEADER)} bytes")
    for name, data in files.items():
        (OUT / name).write_bytes(data)
        print(f"{name}: {len(data)} bytes")


if __name__ == "__main__":
    main()
