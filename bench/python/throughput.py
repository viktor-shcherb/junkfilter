"""Throughput of the installed package on the benchmark set.

`cargo xtask throughput` runs this script with the interpreter of an
environment that holds the built wheel:

    python bench/python/throughput.py <runs> <documents-directory>

For each file of the benchmark set and each of the batch calls
`Filter.check` and `Filter.explain`, with the threshold of the file's
family, and `junkfilter.measure`, each over the whole file in one call,
it prints one line of JSON with the number of documents and bytes and
the time of one pass over the file in each run. Like the Rust driver, a
run times the pass nine times, each time repeating it for at least
10 ms, and keeps the best; one pass before the runs warms up the call.
"""

import json
import sys
import time
from collections.abc import Callable
from functools import partial
from pathlib import Path

import junkfilter

# Timed repetitions per run, of which the best counts.
REPETITIONS = 9
# A repetition lasts at least this long, in seconds.
REPETITION_TIME = 0.01


def seconds_per_pass(run_file: Callable[[], object]) -> float:
    """The best time of one call of `run_file` in one run."""
    best = float("inf")
    for _ in range(REPETITIONS):
        passes = 0
        start = time.perf_counter()
        elapsed = 0.0
        while elapsed < REPETITION_TIME:
            run_file()
            passes += 1
            elapsed = time.perf_counter() - start
        best = min(best, elapsed / passes)
    return best


def document_files(directory: Path) -> list[tuple[str, str, Path]]:
    """The files of the benchmark set: the name a report gives each, its
    family and its path."""
    return [
        (f"{folder.name}/{path.name}", folder.name, path)
        for folder in sorted(path for path in directory.iterdir() if path.is_dir())
        for path in sorted(folder.glob("*.jsonl"))
    ]


def main() -> None:
    runs = int(sys.argv[1])
    directory = Path(sys.argv[2])
    for name, family, path in document_files(directory):
        # Lines end at a line feed only: a document may hold other line
        # separators, unescaped.
        lines = path.read_text(encoding="utf-8").split("\n")
        texts = [json.loads(line)["text"] for line in lines if line]
        size = sum(len(text.encode("utf-8")) for text in texts)
        flt = junkfilter.Filter(family=family)
        calls: list[tuple[str, Callable[[], object]]] = [
            ("check", partial(flt.check, texts)),
            ("explain", partial(flt.explain, texts)),
            ("measure", partial(junkfilter.measure, texts)),
        ]
        for call, run_file in calls:
            run_file()
            seconds = [seconds_per_pass(run_file) for _ in range(runs)]
            line = {
                "call": call,
                "file": name,
                "documents": len(texts),
                "bytes": size,
                "seconds": seconds,
            }
            print(json.dumps(line), flush=True)


if __name__ == "__main__":
    main()
