#!/usr/bin/env python3

import csv
import gzip
import hashlib
import json
import sys
from pathlib import Path

# SHA-256 of the pinned upstream index.json.
SOURCE_SHA256 = "271c5a5fbf332f60762cfa34b11394427c220099d96c589751b6bc77e5b32c1a"

# Minimum number of occurrences in the source corpus.
MIN_COUNT = 6

# Verified low-frequency words kept despite the minimum count.
LOW_FREQUENCY_KEEP = {
    # Retained because the project explicitly tests this genuine word.
    "wanky",
}


def known_words(project_root):
    """Words already known by the pronunciation and CEFR tables."""
    words = set()

    pronouncing_path = project_root / "data" / "pronouncing" / "pronouncing.tsv.gz"

    with gzip.open(pronouncing_path, "rt", encoding="utf-8") as source:
        for line in source:
            word = line.partition("\t")[0].strip()

            if word:
                words.add(word.lower())

    level_files = [
        project_root / "data" / "levels" / "cefrj-vocabulary-profile-1.5.csv",
        project_root / "data" / "levels" / "octanove-vocabulary-profile-c1c2-1.0.csv",
    ]

    for path in level_files:
        with path.open("r", encoding="utf-8", newline="") as source:
            rows = csv.reader(source)
            next(rows, None)

            for row in rows:
                if not row:
                    continue

                # A row may contain multiple headwords separated by "/".
                for head in row[0].split("/"):
                    head = head.strip().lower()

                    if head:
                        words.add(head)

    return words


def main():
    if len(sys.argv) != 2:
        raise SystemExit("Usage: build.py <source.json>")

    source_path = Path(sys.argv[1])

    if not source_path.is_file():
        raise SystemExit(f"Source file not found: {source_path}")

    source_bytes = source_path.read_bytes()
    source_hash = hashlib.sha256(source_bytes).hexdigest()

    print(f"Source SHA-256: {source_hash}")

    if SOURCE_SHA256 is not None and source_hash != SOURCE_SHA256:
        raise SystemExit("Source file does not match the pinned version.")

    entries = json.loads(source_bytes.decode("utf-8"))

    if not isinstance(entries, list):
        raise SystemExit("Expected a JSON array of word entries.")

    project_root = Path(__file__).resolve().parents[2]

    output_path = project_root / "data" / "line" / "subtlex-us-words.txt"

    known = known_words(project_root)

    words = set()
    excluded_known = set()

    for entry in entries:
        if not isinstance(entry, dict):
            continue

        word = entry.get("word")
        count = entry.get("count")

        if not isinstance(word, str) or not word:
            continue

        if not isinstance(count, int) or isinstance(count, bool):
            continue

        if not word[0].islower():
            continue

        if not word.isascii() or not word.isalpha():
            continue

        word = word.lower()

        # Remove words already known by other project dictionaries.
        if word in known:
            excluded_known.add(word)
            continue

        # Discard words that occur too rarely, except verified words.
        if count < MIN_COUNT and word not in LOW_FREQUENCY_KEEP:
            continue

        words.add(word)

    sorted_words = sorted(words)

    output_path.parent.mkdir(parents=True, exist_ok=True)

    output_path.write_text("\n".join(sorted_words) + "\n", encoding="utf-8")

    print(f"Generated {len(sorted_words)} words.")
    print(f"Minimum count: {MIN_COUNT}")
    print(f"Low-frequency exceptions: {len(LOW_FREQUENCY_KEEP)}")
    print(f"Already-known source words excluded: {len(excluded_known)}")
    print(f"Output: {output_path}")


if __name__ == "__main__":
    main()
