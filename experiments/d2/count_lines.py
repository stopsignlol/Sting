"""Count hand-parser lines for the D2 write-up.

SLOC is physical lines minus blank lines minus comment-only lines.
A comment-only line, after stripping, starts with //, ///, //!, /*, *, or */.
Lines that contain code and a trailing comment count as code.
"""

from pathlib import Path

ROOT = Path(__file__).resolve().parent
FILES = [
    ROOT / "src" / "lib.rs",
    ROOT / "src" / "elf.rs",
    ROOT / "src" / "tlv.rs",
    ROOT / "src" / "http.rs",
    ROOT / "tests" / "codecs.rs",
]


def classify(line: str) -> str:
    text = line.strip()
    if not text:
        return "blank"
    if text.startswith(("//", "/*", "*", "*/")):
        return "comment"
    return "code"


def main() -> None:
    print(f"{'file':<24} {'physical':>8} {'blank':>6} {'comment':>8} {'sloc':>6}")
    total = [0, 0, 0, 0]
    for path in FILES:
        counts = {"physical": 0, "blank": 0, "comment": 0, "code": 0}
        for line in path.read_text(encoding="utf-8").splitlines():
            counts["physical"] += 1
            counts[classify(line)] += 1
        sloc = counts["code"]
        print(
            f"{path.name:<24} {counts['physical']:>8} {counts['blank']:>6} "
            f"{counts['comment']:>8} {sloc:>6}"
        )
        total[0] += counts["physical"]
        total[1] += counts["blank"]
        total[2] += counts["comment"]
        total[3] += sloc
    print(
        f"{'TOTAL':<24} {total[0]:>8} {total[1]:>6} {total[2]:>8} {total[3]:>6}"
    )


if __name__ == "__main__":
    main()
