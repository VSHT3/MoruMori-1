"""Measurements from HISTORY.md that the models table does not show.

`against(current, bench)` lists every measured candidate whose opponent is the current release:
rows of the tables in "Experiments and lessons" whose section names that release's network
(or its bench) as the opponent, and any version entry reporting "Against <current> on the
clock". `rounds()` lists the training-loop rounds with the positions each was trained on.
Nothing is estimated here: rows without a figure are skipped, and fields the source does not
give stay None.
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
_ELO = re.compile(r'^\**([+-]?\d+(?:\.\d+)?) \+/- (\d+(?:\.\d+)?)\**$')
_CLOCK = re.compile(r'Against (\d+\.\d+\.\d+) on the clock: \*\*([+-]?\d+(?:\.\d+)?) \+/- (\d+(?:\.\d+)?) Elo\*\* '
                    r'\((\d+) wins, (\d+) losses, (\d+) draws; (\d+) games at (\d[\d.+/]*\d)')


def _sections(history):
    """(intro, tables) for each bold-led section of free text; a table is (header, rows)."""
    sections = []
    for block in re.split(r'\n\s*\n', history):
        text = block.strip()
        if text.startswith('**'):
            sections.append([' '.join(text.split()), []])
        elif text.startswith('|') and sections:
            lines = [line.strip() for line in text.splitlines() if line.strip().startswith('|')]
            cells = [[c.strip() for c in line.strip('|').split('|')] for line in lines]
            if len(cells) > 2 and set(''.join(cells[1])) <= set('-: '):
                sections[-1][1].append((cells[0], cells[2:]))
        elif text.startswith('#'):
            sections.append(['', []])  # a heading ends the previous section
    return sections


def _number(text):
    return int(text.replace(',', ''))


def _name(cell):
    cell = cell.replace('`', '').replace('**', '')
    match = re.fullmatch(r'(.+?) \((.+)\)', cell)
    return (match[1], match[2]) if match else (cell, None)


def against(current, bench=None):
    history = (ROOT / 'HISTORY.md').read_text()
    opponent = re.compile(rf'\bthe {re.escape(current)} network\b' +
                          (rf'|\bbench {bench:,}\b|\bbench {bench}\b' if bench else ''))
    result = []
    for intro, tables in _sections(history):
        if not tables or not opponent.search(intro):
            continue
        title = re.match(r'\*\*(.+?)\*\*', intro)
        title = title[1].rstrip('.') if title else None
        date = re.search(r'\b(20\d\d-\d\d-\d\d)\b', intro)
        games = re.search(r'\b(\d[\d,]*) games each(?: at (\d[\d,]*) nodes\b)?', intro)
        nodes = games and games[2]
        if not nodes:
            per_move = re.search(r'\b(\d[\d,]*) nodes per move\b', intro)
            nodes = per_move and per_move[1]
        clock = f'{_number(nodes):,} nodes' if nodes else None
        for header, rows in tables:
            columns = [i for i in range(1, len(header))
                       if any(i < len(row) and _ELO.match(row[i]) for row in rows)]
            if not columns:
                continue
            named = [i for i in columns if current in header[i]]
            column = (named or columns)[-1]
            if len(columns) > 1 and not named:
                continue  # more than one Elo column and none names the opponent: ambiguous
            count = header.index('Games') if 'Games' in header else None
            reading = header.index('Reading') if 'Reading' in header else (
                len(header) - 1 if len(header) - 1 > column and not header[-1] else None)
            positions = header.index('Positions') if 'Positions' in header else None
            for row in rows:
                elo = _ELO.match(row[column]) if column < len(row) else None
                if not elo:
                    continue
                name, note = _name(row[0])
                n = row[count] if count is not None and count < len(row) else None
                result.append(dict(
                    name=name, note=note, group=title, date=date and date[1],
                    elo=float(elo[1]), margin=float(elo[2]),
                    games=_number(n) if n and re.fullmatch(r'[\d,]+', n) else games and _number(games[1]),
                    wins=None, losses=None, draws=None, clock=clock,
                    positions=row[positions] if positions is not None else None,
                    reading=row[reading] if reading is not None and reading < len(row) else None,
                    bold=row[column].startswith('**')))
    for match in re.finditer(r'^### (\d+\.\d+\.\d+) \(([^)]*)\)(.*?)(?=^### |^## |\Z)', history, re.M | re.S):
        version, date, text = match[1], match[2], ' '.join(match[3].split())
        for found in _CLOCK.finditer(text):
            if found[1] != current or version == current:
                continue
            result.append(dict(
                name='v' + version, note='release candidate', group=f'{version} entry', date=date,
                elo=float(found[2]), margin=float(found[3]), games=int(found[7]),
                wins=int(found[4]), losses=int(found[5]), draws=int(found[6]), clock=found[8],
                positions=None, reading=None, bold=True))
    return result


def rounds():
    """Training-loop rounds: name, positions trained on, and what the loop did with it."""
    history = (ROOT / 'HISTORY.md').read_text()
    result = []
    for intro, tables in _sections(history):
        for header, rows in tables:
            if header[0] != 'Round' or 'Positions' not in header:
                continue
            at = header.index('Positions')
            for row in rows:
                if at < len(row) and re.fullmatch(r'[\d.]+M', row[at]):
                    result.append(dict(name=row[0], positions=row[at], status=row[-1] or None))
    return result
