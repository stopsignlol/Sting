use std::path::PathBuf;

use d2_packet::elf::{self, ElfClass, ElfData, ElfError};
use d2_packet::http::{self, HttpError};
use d2_packet::tlv::{self, TlvError};

fn fixture(name: &str) -> Vec<u8> {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("fixtures");
    path.push(name);
    std::fs::read(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()))
}

#[test]
fn elf64_ls_header_matches_the_captured_bytes() {
    let bytes = fixture("elf64-ls-header.bin");
    let header = elf::parse_header(&bytes).unwrap();
    assert_eq!(header.ident.class, ElfClass::Elf64);
    assert_eq!(header.ident.data, ElfData::Little);
    assert_eq!(header.ident.version, 1);
    assert_eq!(header.ident.os_abi, 0);
    assert_eq!(header.ident.abi_version, 0);
    assert_eq!(header.ident.pad, [0; 7]);
    assert_eq!(header.file_type, 3);
    assert_eq!(header.machine, 62);
    assert_eq!(header.version, 1);
    assert_eq!(header.entry, 0x67d0);
    assert_eq!(header.phoff, 64);
    assert_eq!(header.shoff, 0x223c0);
    assert_eq!(header.flags, 0);
    assert_eq!(header.ehsize, 64);
    assert_eq!(header.phentsize, 56);
    assert_eq!(header.phnum, 13);
    assert_eq!(header.shentsize, 64);
    assert_eq!(header.shnum, 30);
    assert_eq!(header.shstrndx, 29);
    assert_eq!(elf::write_header(&header).unwrap(), bytes);
    assert!(matches!(
        elf::check_tables(&bytes, &header),
        Err(ElfError::TableOutOfBounds { .. })
    ));
}

#[test]
fn elf32_be_header_round_trips_and_bounds_checks() {
    let header_bytes = fixture("elf32-be-header.bin");
    let header = elf::parse_header(&header_bytes).unwrap();
    assert_eq!(header.ident.class, ElfClass::Elf32);
    assert_eq!(header.ident.data, ElfData::Big);
    assert_eq!(header.file_type, 1);
    assert_eq!(header.machine, 20);
    assert_eq!(header.entry, 0x1000_0000);
    assert_eq!(header.phoff, 52);
    assert_eq!(header.shoff, 0);
    assert_eq!(header.ehsize, 52);
    assert_eq!(header.phentsize, 32);
    assert_eq!(header.phnum, 1);
    assert_eq!(header.shentsize, 40);
    assert_eq!(header.shnum, 0);
    assert_eq!(header.shstrndx, 0);
    assert_eq!(elf::write_header(&header).unwrap(), header_bytes);
    assert!(matches!(
        elf::check_tables(&header_bytes, &header),
        Err(ElfError::TableOutOfBounds {
            which: "program headers",
            ..
        })
    ));

    let with_phdr = fixture("elf32-be-phdr.bin");
    let parsed = elf::parse_header(&with_phdr).unwrap();
    assert_eq!(parsed, header);
    assert!(elf::check_tables(&with_phdr, &parsed).is_ok());
}

#[test]
fn elf64_be_header_reads_64_bit_fields() {
    let bytes = fixture("elf64-be-header.bin");
    let header = elf::parse_header(&bytes).unwrap();
    assert_eq!(header.ident.class, ElfClass::Elf64);
    assert_eq!(header.ident.data, ElfData::Big);
    assert_eq!(header.file_type, 2);
    assert_eq!(header.machine, 62);
    assert_eq!(header.entry, 0x40_0000);
    assert_eq!(header.phoff, 64);
    assert_eq!(header.shoff, 0);
    assert_eq!(header.ehsize, 64);
    assert_eq!(header.phnum, 0);
    assert_eq!(header.shnum, 0);
    assert_eq!(elf::write_header(&header).unwrap(), bytes);
    assert!(elf::check_tables(&bytes, &header).is_ok());
}

#[test]
fn elf_rejects_bad_magic_truncation_class_and_ehsize() {
    let mut bytes = fixture("elf64-ls-header.bin");
    bytes[0] = 0;
    assert_eq!(elf::parse_header(&bytes), Err(ElfError::BadMagic));

    let short = fixture("elf64-ls-header.bin");
    assert!(matches!(
        elf::parse_header(&short[..63]),
        Err(ElfError::Truncated { need: 64, have: 63 })
    ));

    let mut bad_class = fixture("elf64-ls-header.bin");
    bad_class[4] = 3;
    assert_eq!(elf::parse_header(&bad_class), Err(ElfError::BadClass(3)));

    let mut bad_ehsize = fixture("elf64-ls-header.bin");
    bad_ehsize[52] = 52;
    bad_ehsize[53] = 0;
    assert_eq!(
        elf::parse_header(&bad_ehsize),
        Err(ElfError::EhsizeMismatch {
            expected: 64,
            got: 52
        })
    );
}

#[test]
fn elf32_write_rejects_a_value_past_32_bits() {
    let mut header = elf::parse_header(&fixture("elf32-be-header.bin")).unwrap();
    header.entry = 0x1_0000_0000;
    assert!(matches!(
        elf::write_header(&header),
        Err(ElfError::ValueTooWide {
            field: "e_entry",
            ..
        })
    ));
}

#[test]
fn tls_extension_block_parses_and_round_trips() {
    let bytes = fixture("tls-extensions.bin");
    let (block, consumed) = tlv::parse_extension_block(&bytes).unwrap();
    assert_eq!(consumed, bytes.len());
    assert_eq!(block.extensions.len(), 2);
    assert_eq!(block.extensions[0].type_code, 0);
    assert_eq!(
        block.extensions[0].data,
        [0x00, 0x0e, 0x00, 0x00, 0x0b]
            .into_iter()
            .chain(b"example.com".iter().copied())
            .collect::<Vec<u8>>()
    );
    assert_eq!(block.extensions[1].type_code, 43);
    assert_eq!(block.extensions[1].data, [0x02, 0x03, 0x04]);
    assert_eq!(tlv::write_extension_block(&block).unwrap(), bytes);
}

#[test]
fn tls_extension_block_rejects_bounds_errors() {
    let (empty, consumed) = tlv::parse_extension_block(&[0x00, 0x00]).unwrap();
    assert!(empty.extensions.is_empty());
    assert_eq!(consumed, 2);

    assert!(matches!(
        tlv::parse_extension_block(&[0x00]),
        Err(TlvError::Truncated { need: 2, have: 1 })
    ));
    assert!(matches!(
        tlv::parse_extension_block(&[0x00, 0x0a, 0x00, 0x00]),
        Err(TlvError::LengthExceedsBuffer {
            declared: 10,
            available: 2
        })
    ));
    let inner = [0x00, 0x06, 0x00, 0x01, 0x00, 0x05, 0x00, 0x00];
    assert!(matches!(
        tlv::parse_extension_block(&inner),
        Err(TlvError::LengthExceedsBuffer {
            declared: 5,
            available: 2
        })
    ));
    let duplicate = [
        0x00, 0x0a, 0x00, 0x01, 0x00, 0x01, 0xaa, 0x00, 0x01, 0x00, 0x01, 0xbb,
    ];
    assert_eq!(
        tlv::parse_extension_block(&duplicate),
        Err(TlvError::DuplicateType(1))
    );
}

#[test]
fn http_rfc9110_request_parses_and_round_trips() {
    let bytes = fixture("http-request.bin");
    let (request, consumed) = http::parse_request(&bytes).unwrap();
    assert_eq!(consumed, bytes.len());
    assert_eq!(request.method, "GET");
    assert_eq!(request.target, "/hello.txt");
    assert_eq!(request.version.major, 1);
    assert_eq!(request.version.minor, 1);
    assert_eq!(
        request
            .headers
            .iter()
            .map(|header| (header.name.as_str(), header.value.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("User-Agent", "curl/7.64.1"),
            ("Host", "www.example.com"),
            ("Accept-Language", "en, mi"),
        ]
    );
    assert_eq!(http::write_request(&request).unwrap(), bytes);

    let mut with_body = bytes.clone();
    with_body.extend_from_slice(b"not-a-body");
    let (again, consumed) = http::parse_request(&with_body).unwrap();
    assert_eq!(again, request);
    assert_eq!(consumed, bytes.len());
}

#[test]
fn http_trims_ows_and_rejects_malformed_framing() {
    let padded = b"GET / HTTP/1.0\r\nHost:\texample.com \r\n\r\n";
    let (request, _) = http::parse_request(padded).unwrap();
    assert_eq!(request.version.minor, 0);
    assert_eq!(request.headers[0].value, "example.com");
    assert_eq!(
        http::write_request(&request).unwrap(),
        b"GET / HTTP/1.0\r\nHost: example.com\r\n\r\n"
    );

    assert_eq!(
        http::parse_request(b"GET / HTTP/1.1\nHost: example.com\n\n"),
        Err(HttpError::BareLf)
    );
    let folded = b"GET / HTTP/1.1\r\nHost: example.com\r\n folded\r\n\r\n";
    assert_eq!(http::parse_request(folded), Err(HttpError::ObsFold));
    assert_eq!(
        http::parse_request(b"GET /hello.txt HTTP/1.1\r\nHost: example.com\r\n"),
        Err(HttpError::Truncated)
    );
    assert_eq!(
        http::parse_request(b"GET /hello.txt http/1.1\r\n\r\n"),
        Err(HttpError::BadVersion)
    );
}
