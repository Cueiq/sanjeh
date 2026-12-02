#!/usr/bin/env python3
"""Builds `data/words/english-words.txt.gz` from dwyl's english-words.

Downloads `words_alpha.txt` (https://github.com/dwyl/english-words, the
Unlicense; its notice is in `data/words/NOTICE.md`), keeps the lowercase
ASCII words, sorts them by bytes — the lookup halves the lines, so the order
must be byte order — and gzips them. One word a line, no headers: the list
is read by binary search.
"""

import gzip
from pathlib import Path
from string import ascii_lowercase
from urllib.request import urlopen

SOURCE = "https://raw.githubusercontent.com/dwyl/english-words/master/words_alpha.txt"
OUT = Path(__file__).resolve().parents[2] / "data" / "words" / "english-words.txt.gz"


def main() -> None:
    text = urlopen(SOURCE).read().decode("ascii")
    words = set()
    for line in text.split("\n"):
        word = line.strip()
        if word and all(c in ascii_lowercase for c in word):
            words.add(word)
    words = sorted(words)
    raw = gzip.compress(("\n".join(words) + "\n").encode("ascii"), compresslevel=9, mtime=0)
    OUT.write_bytes(raw)
    print(f"{len(words)} words -> {OUT} ({OUT.stat().st_size} bytes gzipped)")


if __name__ == "__main__":
    main()
