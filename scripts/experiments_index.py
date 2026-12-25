#!/usr/bin/env python3
"""The index at the top of EXPERIMENTS.md: one line for each record.

  experiments_index.py           write the index anew from the records
  experiments_index.py --check   change nothing; exit 1 if the index is not up to date

A record is a `###` heading, or a row of an "Idea | Result | Verdict" table that has no heading of its own.
Its verdict is read from its last "Verdict:" line, or from the last cell of its row. Where that does not
say it in one of the words below, BY_HAND does, together with the word the script had found: when the record
changes, the pair no longer fits and the script asks for a new look.
"""
import re
import sys
from pathlib import Path

FILE = Path(__file__).resolve().parent.parent / "EXPERIMENTS.md"
BEGIN, END = "<!-- index: scripts/experiments_index.py -->", "<!-- end of index -->"

# What a record may say, and the word the index uses for it.
WORDS = {
    "adopted": "adopted", "fixed": "adopted", "taken in": "adopted",
    "rejected": "rejected", "removed": "rejected", "not taken": "rejected", "none adopted": "rejected",
    "nothing adopted": "rejected", "nothing to gain": "rejected", "nothing to choose": "rejected",
    "not worth it": "rejected", "not pursued": "rejected", "retired": "rejected", "no rule": "rejected",
    "inconclusive": "inconclusive", "not confirmed": "inconclusive", "not adopted": "inconclusive",
    "open": "open", "passed": "open", "passes": "open", "promising": "open", "not played": "open",
    "superseded": "superseded",
    "measurement": "measured", "diagnosis": "measured", "noted": "measured", "kept": "measured",
}
WORD = re.compile(r"\b(" + "|".join(sorted(WORDS, key=len, reverse=True)) + r")\b", re.I)

# Start of the record: (what the script finds, what a reader found).
BY_HAND = {
    "SPSA tune of all": ("rejected", "adopted"),
    "Tracing single wrong moves": ("?", "measured"),
    "How good our move ordering is": ("?", "rejected"),
    "Switches with nothing visible": ("?", "inconclusive"),
    "Two new searches written": ("?", "adopted"),
    "The same at `tm_soft` 85": ("?", "inconclusive"),
    "The same 768 net on": ("open", "superseded"),
    "Threat inputs and piece states": ("open", "superseded"),
    "Format 3 at small data": ("?", "rejected"),
    "The same at full size": ("open", "adopted"),
    "Threat inputs v2, pilot": ("?", "adopted"),
    "Widths 256 to 1024": ("?", "superseded"),
    "1024 against 768 hidden": ("open", "superseded"),
    "Network file format 3": ("open", "adopted"),
    "Format 3 with four": ("open", "adopted"),
    "What the first layer's rounding": ("?", "measured"),
    "The mean of six": ("?", "measured"),
    "... as target of a net from scratch": ("?", "measured"),
    "... from scratch, 768 wide": ("?", "rejected"),
    "A labeller: position plus": ("open", "adopted"),
    "A labeller of attention": ("open", "measured"),
    "Result teachers": ("rejected", "adopted"),
    "The labeller's students with 8": ("rejected", "adopted"),
    "The last stage's recipe": ("open", "adopted"),
    "Did the stage hurt": ("?", "measured"),
    "Threats and 8 king buckets": ("open", "superseded"),
    "Where the gap to the outside": ("?", "measured"),
    "A last stage on v027 for": ("?", "adopted"),
    "Threat inputs on the labeller's": ("open", "adopted"),
    "A labeller on all 5,000-node": ("?", "adopted"),
    "Better on results": ("?", "rejected"),
    "A net taught by our own": ("?", "rejected"),
    "2500 nodes per position": ("adopted", "superseded"),
    "1250 against 2500 nodes": ("adopted", "superseded"),
    "625 against 2500 nodes": ("adopted", "superseded"),
    "312 against 625 nodes": ("adopted", "superseded"),
    "Rescore 0.2.4's 377M": ("inconclusive", "rejected"),
    "Side positions from the search tree": ("?", "rejected"),
    "Parts of Reckless's search": ("?", "measured"),
    "The ruler beside the top five": ("?", "measured"),
    "Which clock separates": ("?", "adopted"),
    "Cheaper pairs": ("?", "measured"),
    "What `labc` does to the scale": ("?", "measured"),
    "Format-3 evaluation speed": ("measured", "adopted"),
    "Threat inputs v2: engine": ("?", "adopted"),
}

NAME = re.compile(r"`((?:test|exp|search|experiment|tune|speed|inputs|time|feature|rules|see|play|try|tt|fix|rc|net|own|data/tree)[/-][\w./-]+"
                  r"|f_\w+|--[\w-]+)`")
NOT_NAMES = {"--features", "--version", "--eager", "--loss", "exp/plain.bin"}
FILLER = set("a an and as at by for from in it of on one or per the to with".split())


def plain(text):
    return re.sub(r"[^a-z0-9_.]+", " ", text.lower()).split()


def short(text, limit=110):
    """The start of a row's first cell, letter for letter, so that a search finds it."""
    text = text.removeprefix("**").split("**")[0]
    return text if len(text) <= limit else text[:limit].rsplit(" ", 1)[0]


def has_heading(row, titles):
    """Whether a heading starts with a word of the row's name and holds all of them.

    The name is the part before a colon or a bracket.
    """
    name = set(plain(re.split(r"[:(]", row)[0])) - FILLER
    for title in titles:
        words = [word for word in plain(title) if word not in FILLER]
        if name <= set(words) and words[0] in name and (len(name) > 1 or "`" in row.split(" ")[0]):
            return True
    return False


def names(title, body):
    """Branches first, then switches, unless the title has a switch of its own."""
    found = [n for n in dict.fromkeys(NAME.findall(body)) if n not in title and n not in NOT_NAMES]
    branches = [n for n in found if not n.startswith(("f_", "--"))]
    switches = [] if re.search(r"`(f_|--|.* --)", title) else [n for n in found if n not in branches]
    return ", ".join(f"`{n}`" for n in (branches + switches)[:5])


def verdict(entry):
    said = re.split(r"\bVerdict\b", entry)
    hit = WORD.search(" ".join(said[-1].split())[:200]) if len(said) > 1 else re.search(r"\b(Adopted|Open)\b", entry)
    return WORDS[hit[1].lower()] if hit else "?"


def records(text):
    """(section, title, body, verdict) of every record, in the order of the file."""
    for part in re.split(r"^## ", text, flags=re.M)[1:]:
        section, body = part.split("\n", 1)
        if section == "Adding an entry":
            continue
        head, *entries = re.split(r"^### ", body, flags=re.M)
        entries = [entry.split("\n", 1) for entry in entries]
        if "| Idea | Result | Verdict |" not in head:
            yield section, section, head, "open"
        for row in re.findall(r"^\| (?!Idea \|)(.+) \|$", head, flags=re.M):
            cells = row.split(" | ")
            if not has_heading(cells[0], [title for title, _ in entries]):
                yield section, short(cells[0]), row, verdict("Verdict " + cells[-1])
        for title, entry in entries:
            yield section, title, entry, verdict(entry)


def index(text):
    lines, unclear, used, section = [], [], set(), None
    for where, title, body, word in records(text):
        for start, (found, right) in BY_HAND.items():
            if title.startswith(start):
                used.add(start)
                word = right if found == word else "?"
        if word == "?":
            unclear.append(title)
        if where != section:
            section = where
            lines += ["", f"**{section}**", "", "| Record | Other names | Verdict |", "|---|---|---|"]
        lines.append(f"| {title} | {names(title, body)} | {word} |")
    unclear += [f"{start} (in BY_HAND, not in the file)" for start in BY_HAND.keys() - used]
    return "\n".join(lines[1:]) + "\n", unclear


def main():
    text = FILE.read_text(encoding="utf-8")
    before, rest = text.split(BEGIN + "\n", 1)
    old, after = rest.split(END, 1)
    new, unclear = index(after)
    for title in unclear:
        print(f"verdict unclear: {title}")
    if unclear:
        sys.exit("Give the record a line \"Verdict: adopted\" (or rejected, inconclusive, open, a measurement), "
                 "or correct BY_HAND.")
    if "--check" not in sys.argv:
        FILE.write_text(f"{before}{BEGIN}\n{new}{END}{after}", encoding="utf-8")
    elif new != old:
        for line in sorted(set(new.splitlines()) - set(old.splitlines())):
            print(f"not in the index: {line}")
        for line in sorted(set(old.splitlines()) - set(new.splitlines())):
            print(f"no such record:   {line}")
        sys.exit("Run scripts/experiments_index.py and commit the index.")
    count = sum(line.startswith("| ") for line in new.splitlines()) - new.count("| Record |")
    print(f"{count} records in the index")


if __name__ == "__main__":
    main()
