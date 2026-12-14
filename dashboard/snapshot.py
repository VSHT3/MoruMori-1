"""Publish this checkout's cumulative results, without its raw games."""
import json
import os
import uuid
from pathlib import Path

from server import ROOT, local_stats


def main():
    os.chdir(ROOT)
    results = local_stats()
    identity = Path('data/source')
    if not identity.exists():
        identity.parent.mkdir(exist_ok=True)
        identity.write_text(uuid.uuid4().hex + '\n')
    source = uuid.UUID(identity.read_text().strip()).hex
    path = Path('results') / f'{source}.json'
    path.parent.mkdir(exist_ok=True)
    if path.exists():
        old = json.loads(path.read_text())
        if (any(results[key] < old[key] for key in ('games', 'terminal', 'positions'))
                or sum(m['games'] for m in results['matches']) < sum(m['games'] for m in old['matches'])):
            raise SystemExit('Missing game history. Restore the original logs before sharing.')
    temp = path.with_suffix('.tmp')
    temp.write_text(json.dumps(results, separators=(',', ':')) + '\n')
    temp.replace(path)
    print(path)


if __name__ == '__main__':
    main()
