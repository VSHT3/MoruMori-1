#!/usr/bin/env python3
"""The winners of a factorial as plain code on main, without a trace of the other switches.

    harvest.py --rules REF --onto REF --out DIR [--strip strip.py] [--reference TUNE_ENGINE] name,name,...

strip.py, beside this script, makes switches constant and simplifies what follows from that, but it
leaves behind what the losers brought along: helpers, fields, arguments, and
main's own lines written another way. So this script strips the tree of the
rules twice, once with every switch off and once with the winners on. What
differs between the two is the winners' code. It is put into the tree of
--onto, together with those of the common pieces that go with it by name, and
with more of them where the compiler asks. If the result does not play like the
switched build, the piece that is missing is found by halving. Then rustc's own
warnings about unused things are carried out, constants and fields that have
become constant are folded, new lines are formatted, and the names of switches
are taken out of comments.

DIR becomes a whole tree that can be built. What is left for a person is
printed at the end with file and line. With --reference (a tune build of
--rules) the bench, some searches and a short game are compared on the way;
the proof is prove.py's. --explain only says what each winner is and does in
this set. Needs rustfmt, tree-sitter and tree-sitter-rust, as strip.py does;
run it with the Python that has them. --cargo is the command that builds, for a
lock."""
import argparse, difflib, fcntl, json, os, re, shlex, subprocess, sys, time
from pathlib import Path
import tree_sitter, tree_sitter_rust

# Builds that are only compared: less optimised, and only what changed is compiled again.
QUICK = {"CARGO_PROFILE_RELEASE_LTO": "off", "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "32", "CARGO_PROFILE_RELEASE_INCREMENTAL": "true", "CARGO_PROFILE_RELEASE_OPT_LEVEL": "2"}
PARSER = tree_sitter.Parser(tree_sitter.Language(tree_sitter_rust.language()))
ROOT = Path(__file__).resolve().parent.parent
ITEMS = {"function_item", "const_item", "static_item", "struct_item", "enum_item", "type_item", "mod_item", "use_declaration",
         "field_declaration", "field_initializer", "shorthand_field_initializer", "let_declaration", "expression_statement", "macro_invocation"}


def walk(node):
    todo = [node]
    while todo:
        n = todo.pop(); yield n
        todo += reversed(n.children)


def parse(text):
    return PARSER.parse(text.encode()).root_node


def names(text):
    """The identifiers of a piece of code, without comments and strings."""
    text = re.sub(r"//[^\n]*", "", text)
    text = re.sub(r'"(\\.|[^"\\])*"', "", text)
    return set(re.findall(r"[A-Za-z_]\w*", text))


def smooth(text):
    """Without the empty lines that stripping leaves."""
    lines = [l for l in text.split("\n") if l == "" or l.strip()]
    out = []
    for l in lines:
        if l == "" and out and (out[-1] == "" or out[-1].rstrip().endswith("{")):
            continue
        if l.strip() in ("}", "})") and out and out[-1] == "":
            out.pop()
        out.append(l)
    return "\n".join(out)


def tree_of(ref, into):
    into.mkdir(parents=True, exist_ok=True)
    tar = subprocess.run(["git", "archive", ref], cwd=ROOT, check=True, capture_output=True).stdout
    subprocess.run(["tar", "x", "-C", into], input=tar, check=True)


def sources(tree):
    return {str(p.relative_to(tree / "src")): p.read_text() for p in sorted((tree / "src").rglob("*.rs"))}


def opcodes(a, b):
    """The differences, lines added or taken out moved so that each begins and ends where a piece of code does:
    of `}`, `fn x() {`, ... the closing brace belongs to the end, not to the front."""
    ops = [list(o[1:]) for o in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes() if o[0] != "equal"]
    def whole(lines):
        depth = low = 0
        for c in "".join(re.sub(r"//.*|'.'", "", l) for l in lines):
            depth += (c in "{([") - (c in "})]"); low = min(low, depth)
        first = next((l for l in lines if l.strip()), "")
        return (low == 0 and depth == 0, -(len(first) - len(first.lstrip())), lines[0].strip() != "")
    for i, (a1, a2, b1, b2) in enumerate(ops):
        if (a1 == a2) == (b1 == b2): continue
        text, s, e = (b, b1, b2) if a1 == a2 else (a, a1, a2)
        up = min(a1 - (ops[i - 1][1] if i else 0), b1 - (ops[i - 1][3] if i else 0))
        down = min((ops[i + 1][0] if i + 1 < len(ops) else len(a)) - a2, (ops[i + 1][2] if i + 1 < len(ops) else len(b)) - b2)
        shifts, k = [0], 0
        while k < up and text[s - k - 1] == text[e - k - 1]: k += 1; shifts.append(-k)
        k = 0
        while k < down and text[s + k] == text[e + k]: k += 1; shifts.append(k)
        k = max(shifts, key=lambda k: (*whole(text[s + k:e + k]), -abs(k)))
        ops[i] = [x + k for x in ops[i]]
    return [tuple(o) for o in ops]


def items(texts):
    """What the files declare for others: functions, constants, types, fields, parameters."""
    out = set(re.findall(r"(?m)^    (\w+) = [^;]*;$", texts.get("params.rs", "")))
    for t in texts.values():
        for n in walk(parse(t)):
            if n.type in ("function_item", "const_item", "static_item", "struct_item", "enum_item", "type_item", "field_declaration", "mod_item"):
                out.add(n.child_by_field_name("name").text.decode())
    return out


def variables(texts):
    """For every function (file, name) the variables it binds."""
    out = {}
    def bound(n, into):
        if n.type in ("identifier", "shorthand_field_identifier"):
            into.add(n.text.decode())
        for c in n.named_children:
            if n.type not in ("tuple_struct_pattern", "struct_pattern") or c != n.named_children[0]:
                bound(c, into)
    for f, t in texts.items():
        root = parse(t); at = places(root)
        for n in walk(root):
            p = n.child_by_field_name("pattern")
            if p is not None: bound(p, out.setdefault((f, at.get(n.start_point[0], "")), set()))
            if n.type == "closure_parameters": bound(n, out.setdefault((f, at.get(n.start_point[0], "")), set()))
    return out


class Piece:
    """A place where the stripped tree without winners differs from main."""
    def __init__(self, main, plain, m, t, where):
        self.m, self.t, self.where = m, t, where
        self.text = "\n".join(plain[t[0]:t[1]])
        self.wanted, self.made, self.chain = False, None, [self]


def split(plain, root, m1, m2, t1, t2):
    """Lines that main does not have, cut into items, fields and statements."""
    if m1 != m2:
        return [(m1, m2, t1, t2)]
    node = root
    while True:
        inner = [c for c in node.children if c.start_point[0] <= t1 and c.end_point[0] >= t2 - 1 and c.child_count]
        # A child that is the added lines itself is one piece, not a container.
        inner = [c for c in inner if c.start_point[0] < t1 or c.end_point[0] > t2 - 1]
        if not inner:
            break
        node = inner[0]
    cuts, at = [], t1
    for c in node.children:
        if c.type in ("line_comment", "block_comment", "attribute_item", ",", ";", "{", "}"):
            continue
        end = c.end_point[0] + (c.end_point[1] > 0)
        if t1 <= c.start_point[0] and at < end <= t2:
            # Children on one line stay together.
            if cuts and c.start_point[0] < cuts[-1][1]:
                cuts[-1][1] = end
            else:
                cuts.append([at, end])
            at = end
    if not cuts:
        return [(m1, m2, t1, t2)]
    cuts[-1][1] = t2
    return [(m1, m2, a, b) for a, b in cuts]


def places(root):
    """The function or item that each line stands in."""
    out = {}
    def go(n, name):
        if n.type == "impl_item":
            name = n.child_by_field_name("type").text.decode() + "::"
        if n.type in ("function_item", "struct_item", "const_item"):
            name = (name if name.endswith("::") else "") + n.child_by_field_name("name").text.decode()
        for line in range(n.start_point[0], n.end_point[0] + 1):
            if n.type in ("function_item", "struct_item", "const_item"):
                out[line] = name
        for c in n.children:
            go(c, name)
    go(root, "")
    return out


class Harvest:
    def __init__(self, main, none, won):
        self.main, self.files = main, {}
        self.common, self.winners = [], []
        for f in sorted(set(main) | set(none) | set(won)):
            a, b, c = (t.get(f, "").split("\n") for t in (main, none, won))
            root = parse("\n".join(b)); at = places(root)
            here = lambda t1, t2: (f, next((at[i] for i in range(t1, t2) if i in at and b[i].strip() and not b[i].strip().startswith("//")), at.get(t1, "")))
            pieces = [Piece(a, b, (m1, m2), (t1, t2), here(t1, t2)) for o in opcodes(a, b) for m1, m2, t1, t2 in split(b, root, *o)]
            new = [((t1, t2), (s1, s2)) for t1, t2, s1, s2 in opcodes(b, c)]
            # Pieces of which only several together open as many brackets as they close belong together.
            net = lambda ls: sum((x in "{([") - (x in "})]") for x in "".join(re.sub(r"//.*|'.'|\"(\\.|[^\"\\])*\"", "", l) for l in ls))
            chain, open_ = [], 0
            for p in pieces:
                open_ += net(b[p.t[0]:p.t[1]]) - net(a[p.m[0]:p.m[1]]); chain.append(p); p.chain = chain
                if open_ == 0: chain = []
            self.files[f] = (a, b, c, pieces, new)
            self.common += pieces
            self.winners += [(f, at.get(t[0], ""), "\n".join(c[s[0]:s[1]])) for t, s in new]
            for p in pieces:
                # What a winner changes itself has to be there.
                p.wanted = any(p.t[0] < t[1] and t[0] < p.t[1] or t[0] == t[1] and p.t[0] < t[0] < p.t[1]
                               or p.t[0] == p.t[1] and t[0] < p.t[0] < t[1] for t, _ in new)
        known, was, is_ = set().union(*(names(t) for t in main.values())), variables(main), [variables(none), variables(won)]
        self.items = (items(none) | items(won)) - items(main)
        # Words that main uses for something else are looked for only where they are declared or follow a dot.
        self.common_words = self.items & known
        self.vars = {w: set().union(*(v.get(w, set()) for v in is_)) - was.get(w, set()) for w in set(is_[0]) | set(is_[1])}
        self.asked = set().union(set(), *(self.keys(w[2], w[:2]) for w in self.winners))
        # Functions of the rules whose inside a winner changes: whoever calls them is needed.
        self.changed = {at.split("::")[-1] for f, at, _ in self.winners if at.split("::")[-1] in self.items}
        self.known, self.careful = items(main), []
        self.close()

    def keys(self, text, where):
        """New names in a piece of code; variables count only for the function they stand in."""
        found = names(text)
        return ({n for n in found & self.items if n not in self.common_words or re.search(rf"(?m)(\.|\bfn |\bconst ){n}\b|^\s*(pub )?{n}[:,]", text)}
                | {(where, n) for n in found & self.vars.get(where, set())})

    def makes(self, p):
        """The new names that a piece writes to. The compiler does not miss that; what is only declared it asks for itself."""
        if p.made is None:
            code = re.sub(r"//[^\n]*", "", p.text)
            p.made = {k for k in self.keys(p.text, p.where) if (lambda n: re.search(
                rf"(?<!let )(?<!mut )\b{n}(\[[^\]]*\]|\.\w+)*\s*([-+*/|&^]|<<|>>)?=(?!=)|\b{n}(\[[^\]]*\])*\.(push|clear|fill|clone_from|insert|remove|extend|swap|truncate|resize|pop|set|note)\w*\("
                rf"|&mut (\w+\.)*{n}\b", code))(k if isinstance(k, str) else k[1])}
        return p.made

    def inside_new(self, p):
        """In a function or type that main does not have: the compiler asks for it as a whole, if anybody calls it."""
        return any(x in self.items and x not in self.common_words for x in p.where[1].split("::") if x)

    def close(self):
        """What the compiler does not miss: every common piece that writes to what the wanted ones speak of; that reads
        a local variable they bring, as main asked something else there; that calls a function a winner changes; that
        sets a field of main's which main does not set there, in a function where winners are at work."""
        busy = {(f, at) for f, at, _ in self.winners}
        sets = lambda p: p.m[0] == p.m[1] and p.where in busy and any(x in self.known for x in re.findall(r"(?m)^\s*self\.[^=;(]*?\.?(\w+) = ", p.text))
        calls = re.compile(rf"\b({'|'.join(self.changed) or '!'})\(")
        for p in self.common:
            if calls.search(re.sub(r"//[^\n]*", "", p.text)) and not self.inside_new(p): p.wanted = True
            elif not p.wanted and sets(p): p.wanted = True; self.careful.append(p)
        while True:
            for p in self.common:
                if p.wanted:
                    for q in p.chain: q.wanted = True
            for p in self.common:
                if p.wanted:
                    self.asked |= self.keys(p.text, p.where)
            local = {k for k in self.asked if not isinstance(k, str)}
            more = [p for p in self.common if not p.wanted and not self.inside_new(p) and (self.makes(p) & self.asked or self.keys(p.text, p.where) & local)]
            if not more:
                return
            for p in more:
                p.wanted = True

    def want(self, test):
        before = sum(p.wanted for p in self.common)
        for p in self.common:
            if not p.wanted and test(p):
                p.wanted = True
        self.close()
        return sum(p.wanted for p in self.common) - before

    def trees(self):
        out = {}
        for f, (a, b, c, pieces, new) in self.files.items():
            edits = [(p.t, a[p.m[0]:p.m[1]], 0) for p in pieces if not p.wanted] + [(t, c[s[0]:s[1]], 1) for t, s in new]
            # At one point: what main had there comes before what is new.
            edits.sort(key=lambda e: (e[0][0], e[0][1], e[2]))
            lines, at = [], 0
            for (t1, t2), text, _ in edits:
                lines += b[at:t1] + text; at = max(at, t2)
            text = "\n".join(lines + b[at:])
            if f in self.main or text.strip():
                out[f] = text
        return out


class Tree:
    """The tree on the disk, and rustc's opinion of it."""
    def __init__(self, path, cargo, target, lock=None):
        self.path, self.cargo, self.target, self.lock, self.held = path, cargo, target, lock, None

    def hold(self):
        """The machine's build lock: kept over many short builds, or each would wait behind somebody's long one."""
        if self.lock and not self.held:
            f = open(self.lock, "a"); fcntl.flock(f, fcntl.LOCK_EX); self.held = (f, time.time())

    def let_go(self, after=0):
        if self.held and time.time() - self.held[1] >= after:
            self.held[0].close(); self.held = None; time.sleep(0.3)

    def write(self, texts):
        for p in (self.path / "src").rglob("*.rs"):
            if str(p.relative_to(self.path / "src")) not in texts:
                p.unlink()
        for f, t in texts.items():
            p = self.path / "src" / f
            if not p.exists() or p.read_text() != t:
                p.write_text(t)
        self.texts = dict(texts)

    def run(self, *args, quick=False):
        env = dict(os.environ, **(QUICK if quick else {})); self.hold()
        r = subprocess.run([*self.cargo, *args, "--target-dir", str(self.target) + "-quick" * quick], cwd=self.path, text=True, capture_output=True, env=env)
        self.let_go(60); return r

    def check(self, *args):
        """(errors, warnings) as rustc's messages."""
        for f in self.texts:
            os.utime(self.path / "src" / f)
            break
        r = self.run("check", "--release", "--message-format=json", *args)
        said = [json.loads(l)["message"] for l in r.stdout.split("\n") if l.startswith("{") and '"compiler-message"' in l]
        return [m for m in said if m["level"] == "error" and m["spans"]], [m for m in said if m["level"] == "warning" and m["spans"]]

    def where(self, span):
        f = str(Path(span["file_name"]).relative_to("src")) if span["file_name"].startswith("src/") else None
        return f, span["byte_start"], span["byte_end"]


def up(node):
    while node is not None:
        yield node
        node = node.parent


def outer(root, start, end, kinds):
    """The innermost node of one of these kinds around a span."""
    best, n = None, root
    while n is not None:
        if n.type in kinds: best = n
        n = next((c for c in n.children if c.start_byte <= start and c.end_byte >= end), None)
    return best


def walk_from(node, start):
    """`walk`, but without what ends before `start`."""
    todo = [node]
    while todo:
        n = todo.pop()
        if n.end_byte > start or not start:
            yield n
            todo += reversed(n.children)


def whole_lines(b, n):
    """A node with the comments and attributes above it, a comma behind it, and its line ends."""
    first, p = n, n.prev_sibling
    while p is not None and p.type in ("line_comment", "attribute_item") and b[p.end_byte - (p.type == "line_comment" and b[p.end_byte - 1:p.end_byte] == b"\n"):first.start_byte].count(b"\n") <= 1:
        if b[b.rfind(b"\n", 0, p.start_byte) + 1:p.start_byte].strip():
            break
        first, p = p, p.prev_sibling
    s, e = first.start_byte, n.end_byte
    while e < len(b) and b[e:e + 1] in b",; ":
        e += 1
    line = b.rfind(b"\n", 0, s) + 1
    if not b[line:s].strip() and b[e:e + 1] == b"\n":
        s, e = line, e + 1
        # Between two empty lines only one stays.
        if b[max(0, s - 2):s] == b"\n\n" and b[e:e + 1] == b"\n":
            e += 1
    return s, e


def simpler(text):
    """What strip.py leaves half done: blocks in blocks, patterns that always or never fit, functions without a body."""
    # What stands before the function of the last finding was looked at already; at the end all is, once more.
    since = 0
    while True:
        b, root = text.encode(), parse(text); found, within = None, {}
        for n in walk_from(root, since):
            if n.type == "block" and n.named_child_count == 1 and n.children[0].type == "{":
                i = n.named_children[0]
                i = i.children[0] if i.type == "expression_statement" and i.child_count == 1 else i
                if i.type == "block" and i.children[0].type == "{":
                    found = (n.start_byte, n.end_byte, i.text); break
            if n.type == "let_condition":
                p, v = n.child_by_field_name("pattern"), n.child_by_field_name("value")
                if p.type == "tuple_pattern" and v.type == "tuple_expression" and p.named_child_count == v.named_child_count:
                    pairs = list(zip(p.named_children, v.named_children))
                    fixed = [(x, y) for x, y in pairs if x.text in (b"true", b"false") and y.text in (b"true", b"false")]
                    if any(x.text != y.text for x, y in fixed):
                        i = outer(root, n.start_byte, n.end_byte, {"if_expression"}); alt = i.child_by_field_name("alternative")
                        if i.child_by_field_name("condition").start_byte <= n.start_byte and n.end_byte <= i.child_by_field_name("condition").end_byte:
                            if alt is None and i.parent.type == "expression_statement": found = (*whole_lines(b, i.parent), b"")
                            elif alt is not None: found = (i.start_byte, i.end_byte, alt.named_children[0].text)
                            if found: break
                    elif fixed and len(pairs) - len(fixed) == 1:
                        x, y = next(q for q in pairs if q not in fixed)
                        found = (n.start_byte, n.end_byte, b"let " + x.text + b" = " + y.text); break
            if n.type == "call_expression" and re.search(rb"\.or_else\(\|\| (None|\{\s*(return )?None;?\s*\})\)$", n.text) and (g := n.child_by_field_name("function")).type == "field_expression" and g.child_by_field_name("field").text == b"or_else":
                # Nothing to fall back on.
                found = (g.child_by_field_name("value").end_byte, n.end_byte, b""); break
            if n.type == "match_arm" and (g := n.child_by_field_name("pattern").child_by_field_name("condition")) is not None and g.text in (b"false", b"true"):
                p = n.child_by_field_name("pattern")
                found = (*whole_lines(b, n), b"") if g.text == b"false" else (p.named_children[0].end_byte, p.end_byte, b""); break
            if n.type == "match_expression":
                arms = [c for c in n.child_by_field_name("body").named_children if "comment" not in c.type]
                if len(arms) == 1 and arms[0].child_by_field_name("pattern").text == b"_" or len(arms) > 1 and len({c.child_by_field_name("value").text for c in arms}) == 1 \
                        and all(c.child_by_field_name("pattern").child_by_field_name("condition") is None and not names(re.sub(r"\b[A-Z]\w*", "", c.child_by_field_name("pattern").text.decode())) & names(c.child_by_field_name("value").text.decode()) for c in arms) and pure(n.child_by_field_name("value").text.decode()):
                    found = (n.start_byte, n.end_byte, arms[0].child_by_field_name("value").text); break
            if n.type == "if_expression" and (alt := n.child_by_field_name("alternative")) is not None and alt.named_children[0].type == "block" and alt.named_children[0].text == n.child_by_field_name("consequence").text \
                    and n.child_by_field_name("condition").type not in ("let_condition", "let_chain") and pure(n.child_by_field_name("condition").text.decode()):
                body = alt.named_children[0]
                found = (n.start_byte, n.end_byte, body.named_children[0].text if body.named_child_count == 1 and body.named_children[0].type != "expression_statement" else body.text); break
            if n.type == "let_declaration" and (v := n.child_by_field_name("value")) is not None and (p := n.child_by_field_name("pattern")).type == "identifier":
                if v.type == "identifier" and v.text == p.text and not any(c.type == "mutable_specifier" for c in n.children):
                    found = (*whole_lines(b, n), b""); break
                if any(c.type == "mutable_specifier" for c in n.children) and pure(v.text.decode()):
                    fn = outer(root, n.start_byte, n.end_byte, {"function_item"})
                    # All that the function holds, listed once.
                    if fn is not None and fn.id not in within:
                        inside = list(walk(fn)); lets = [x.child_by_field_name("pattern").text for x in inside if x.type == "let_declaration"]
                        within[fn.id] = inside, lets
                    if fn is not None: inside, lets = within[fn.id]
                    if fn is not None and lets.count(p.text) == 1:
                        # Only ever read to be written again: it serves nobody.
                        own = [x for x in inside if x.type == "expression_statement" and x.children[0].type in ("assignment_expression", "compound_assignment_expr")
                               and x.children[0].child_by_field_name("left").text == p.text and pure(x.children[0].child_by_field_name("right").text.decode())]
                        uses = [x for x in inside if x.type in ("identifier", "shorthand_field_identifier") and x.text == p.text]
                        spoken = [m for x in inside if x.type == "macro_invocation" and (m := re.search(rf"\b{p.text.decode()}\b", x.text.decode()))]
                        if own and not spoken and all(x.start_byte == p.start_byte or any(o.start_byte <= x.start_byte < o.end_byte for o in own) for x in uses):
                            for s, e in sorted((whole_lines(b, x) for x in [*own, n]), reverse=True): b = b[:s] + b[e:]
                            text = b.decode(); found = "again"; break
            if n.type == "if_expression" and n.child_by_field_name("alternative") is None and not n.child_by_field_name("consequence").named_children and n.parent.type == "expression_statement" and pure(n.child_by_field_name("condition").text.decode()):
                found = (*whole_lines(b, n.parent), b""); break
            if n.type == "let_declaration" and n.child_by_field_name("pattern").type == "tuple_pattern" and (v := n.child_by_field_name("value")) is not None:
                p = n.child_by_field_name("pattern"); left = [c for c in p.children if c.type not in ("(", ")", ",")]
                if all(c.type == "_" for c in left) and pure(v.text.decode()):
                    found = (*whole_lines(b, n), b""); break
                if v.type == "tuple_expression" and v.named_child_count == len(left):
                    keep = [(x, y) for x, y in zip(left, v.named_children) if x.type != "_" or not pure(y.text.decode())]
                    if len(keep) < len(left):
                        one = lambda q: q[0] if len(q) == 1 else b"(" + b", ".join(q) + b")"
                        found = (p.start_byte, v.end_byte, one([x.text for x, _ in keep]) + b" = " + one([y.text for _, y in keep])); break
            if n.type == "binary_expression":
                # Nothing, shifted or masked, is nothing.
                l, op, r = n.child_by_field_name("left").text, n.child_by_field_name("operator").text, n.child_by_field_name("right").text
                gone = lambda x: re.fullmatch(rb"0(u64|i32|usize)?", x) is not None
                if gone(l) and op in (b">>", b"<<", b"&", b"*") and pure(r.decode()) or gone(r) and op in (b"&", b"*") and pure(l.decode()): found = (n.start_byte, n.end_byte, b"0"); break
                if gone(l) and gone(r) and op in (b"!=", b"=="): found = (n.start_byte, n.end_byte, b"true" if op == b"==" else b"false"); break
            if n.type == "if_expression" and n.child_by_field_name("condition").text == b"false":
                alt = n.child_by_field_name("alternative")
                if alt is None and n.parent.type == "expression_statement": found = (*whole_lines(b, n.parent), b""); break
                if alt is not None: found = (n.start_byte, n.end_byte, alt.named_children[0].text); break
            if n.type == "parenthesized_expression" and n.parent.type == "binary_expression" and n.named_children[0].type in ("unary_expression", "call_expression", "identifier", "field_expression", "integer_literal"):
                i = n.named_children[0]
                if i.type != "unary_expression" or n.parent.child_by_field_name("operator").text in (b"&&", b"||"):
                    found = (n.start_byte, n.end_byte, i.text); break
            if n.type == "function_item" and not n.child_by_field_name("body").named_children and n.child_by_field_name("return_type") is None and n.parent.parent is not None and n.parent.parent.type == "impl_item" and n.parent.parent.child_by_field_name("trait") is None:
                name = n.child_by_field_name("name").text
                calls = [s for s in walk(root) if s.type == "expression_statement" and s.children[0].type == "call_expression"
                         and (g := s.children[0].child_by_field_name("function")).type == "field_expression" and g.child_by_field_name("field").text == name]
                if text.count(name.decode() + "(") == len(calls) + 1:
                    for s, e in sorted((whole_lines(b, x) for x in calls + [n]), reverse=True): b = b[:s] + b[e:]
                    text = b.decode(); found = "again"; break
        if found is None:
            if not since: return text
            since = 0; continue
        fn = outer(root, n.start_byte, n.end_byte, {"function_item"})
        since = fn.start_byte if fn is not None and found != "again" else 0
        if found != "again": text = (b[:found[0]] + found[2] + b[found[1]:]).decode()


def constant_fields(texts, new):
    """Fields that only new code declares, that every initializer sets to the same nothing, and that nobody changes."""
    declared, given, changed, code = {}, {}, set(), "\n".join(re.sub(r"//[^\n]*", "", t) for t in texts.values())
    for f, t in texts.items():
        for n in walk(parse(t)):
            if n.type == "field_declaration": declared.setdefault(n.child_by_field_name("name").text.decode(), []).append(n.start_point[0] in new.get(f, ()))
            elif n.type == "field_initializer": given.setdefault(n.child_by_field_name("field").text.decode(), set()).add(n.child_by_field_name("value").text.decode())
            elif n.type == "shorthand_field_initializer": changed.add(n.text.decode())
    out = {}
    for x, where in declared.items():
        if where != [True] or x in changed or len(given.get(x, ())) != 1 or (v := next(iter(given[x]))) not in ("0", "1", "false", "true", "Move::NONE"): continue
        code_ = re.sub(rf"\.{x} = {re.escape(v)};", ";", code)
        if re.search(rf"\.{x}(\[[^\]]*\])*\s*([-+*/|&^]|<<|>>)?=(?!=)|&mut [\w.]*\.{x}\b|\b{x}:? *[,}}] *[^\n]*}} = |\.{x}\.(push|clear|fill|clone_from|insert|take|replace)\(", code_): continue
        out[x] = v
    return out


def folder(strip):
    """strip.py's own simplifier, for the constants that are left once the losers' statements are gone: `let screens = 0;`,
    `0 & to`, a field that is always 0. It takes the literals 0, 1, true and false of new lines for known."""
    code = Path(strip).read_text(); code = code[:code.index("files = [p for p in src.glob")]
    code = re.sub(r"(?m)^src = .*$|^params = .*$|^assert .*$", "", code).replace('sys.argv[2]', '""'); code = re.sub(r"(?m)^CONST = .*$", "CONST = {}", code)
    space = {"__name__": "strip"}; exec(compile(code, strip, "exec"), space)
    base, R, lit = space["File"], space["R"], space["lit"]
    class Fold(base):
        def __init__(self, text, new, fields):
            super().__init__(text); self.new, self.fields = new, fields
        def simp(self, n):
            fresh = n.start_point[0] in self.new
            if fresh and n.type == "integer_literal" and n.parent.type == "let_declaration" and re.fullmatch(r"[01]_?(u|i)(8|16|32|64|size)", self.t(n)): return lit(int(self.t(n)[0]))
            if fresh and n.type == "integer_literal" and self.t(n) in ("0", "1") and n.parent.type in ("binary_expression", "let_declaration", "parenthesized_expression", "if_expression"): return lit(int(self.t(n)))
            if fresh and n.type == "boolean_literal" and n.parent.type in ("binary_expression", "let_declaration", "unary_expression", "if_expression", "parenthesized_expression", "let_chain"): return lit(self.t(n) == "true")
            if n.type == "field_expression" and not (n.parent.type == "assignment_expression" and n.parent.child_by_field_name("left") == n) and (n.parent.type != "call_expression" or n.parent.child_by_field_name("function") != n):
                v = self.fields.get(self.t(n.child_by_field_name("field")))
                if v is not None: return R(v, {"0": 0, "1": 1, "false": False, "true": True}.get(v), True)
            if fresh and n.type == "call_expression" and self.t(n).endswith(".is_none()"):
                x = self.simp(n.child_by_field_name("function").child_by_field_name("value"))
                if x.text == "Move::NONE": return lit(True)
            r = super().simp(n)
            if n.type == "let_declaration" and r is not space["REMOVE"]: return r
            return r
        def binary(self, n):
            r = super().binary(n)
            if self.t(n.child_by_field_name("operator")) == "&" and not isinstance(r.value, bool):
                for side in ("left", "right"):
                    x = self.simp(n.child_by_field_name(side))
                    if x.touched and x.value == 0 and x.value is not False: return lit(0)
            return r
    return lambda text, new, fields: Fold(text, new, fields).run().replace("\0", "")


def fold(tree, main, strip):
    """One round over the new lines. True if something changed and the compiler agrees."""
    run, new = folder(strip), {}
    for f, t in tree.texts.items():
        if t != main.get(f): new[f] = {x for _, _, b1, b2 in opcodes(main.get(f, "").split("\n"), t.split("\n")) for x in range(b1, b2)}
    was, fields = dict(tree.texts), constant_fields(tree.texts, new)
    texts = {f: simpler(smooth(run(t, new[f], fields))) if f in new else t for f, t in was.items() if f != "params.rs"} | {"params.rs": was["params.rs"]}
    texts = {f: re.sub(r"(\w|\)) \* 128 / 128\b", r"\1", t) if f in new else t for f, t in texts.items()}
    changed = texts != was
    if changed:
        tree.write(texts); errors, _ = tree.check()
        if errors:
            if os.environ.get("DEBUG"): print("folding refused:", "\n".join(m["rendered"] for m in errors)[:3000])
            tree.write(was); changed = False
    news = lambda: {f: {x for _, _, b1, b2 in opcodes(main.get(f, "").split("\n"), t.split("\n")) for x in range(b1, b2)} for f, t in tree.texts.items() if t != main.get(f)}
    good = dict(tree.texts); texts = passed_on(dict(good), news())
    if texts != good:
        tree.write(texts)
        if tree.check()[0]: tree.write(good)
        else: changed = True
    while True:
        good, done = dict(tree.texts), False
        for f, at in unread(good, news()):
            b = good[f].encode(); n = outer(PARSER.parse(b).root_node, at, at + 1, {"field_declaration"}); s, e = whole_lines(b, n)
            tree.write({**good, f: (b[:s] + b[e:]).decode()})
            if unset(tree): tree.write(good)
            else: done = changed = True; break
        if not done: return changed


def unread(texts, new):
    """Fields of new code that are set and never read; rustc is silent where a method sets them."""
    declared, code = {}, "\n".join(re.sub(r"//[^\n]*", "", t) for t in texts.values())
    for f, t in texts.items():
        for n in walk(parse(t)):
            if n.type == "field_declaration": declared.setdefault(n.child_by_field_name("name").text.decode(), []).append((f, n.start_byte, n.start_point[0] in new.get(f, ())))
    out = []
    for x, where in declared.items():
        if len(where) != 1 or not where[0][2]: continue
        rest = re.sub(rf"(?m)^(\s*)[\w.]+\.{x}(\[[^\]]*\])* = ", r"\1", re.sub(rf"(?m)^\s*[\w.]+\.{x}\.(clear|fill)\([^;]*\);", "", code))
        if not re.search(rf"\.{x}\b", rest) and not re.search(rf"\b{x}\b[^\n;{{}}]*\}} = ", rest): out.append((where[0][0], where[0][1]))
    return out


def passed_on(texts, new):
    """Calls of new functions that only call another with their own arguments, written as that other call."""
    for f, t in list(texts.items()):
        for fn in [n for n in walk(parse(t)) if n.type == "function_item" and n.start_point[0] in new.get(f, ())]:
            body = fn.child_by_field_name("body").named_children; name = fn.child_by_field_name("name").text.decode()
            if len(body) != 1 or body[0].type != "call_expression" or body[0].child_by_field_name("function").type != "field_expression": continue
            params = [p for p in fn.child_by_field_name("parameters").named_children if "comment" not in p.type]
            if not params or params[0].type != "self_parameter" or re.search(r"\bself\b", body[0].text.decode()): continue
            args = [p.child_by_field_name("pattern").text.decode() for p in params[1:]]; b = t.encode(); hits = []
            words = re.findall(r"\w+", body[0].text.decode())
            if any(words.count(a) != 1 for a in args): continue
            for n in walk(parse(t)):
                if n.type != "call_expression" or (g := n.child_by_field_name("function")).type != "field_expression" or g.child_by_field_name("field").text.decode() != name: continue
                given = [x.text.decode() for x in n.child_by_field_name("arguments").named_children if "comment" not in x.type]
                if len(given) == len(args) and n.text != body[0].text:
                    known = dict(zip(args, given)); hits.append((n.start_byte, n.end_byte, re.sub(r"\w+", lambda m: known.get(m[0], m[0]), body[0].text.decode()).encode()))
            for s, e, x in sorted(hits, reverse=True): b = b[:s] + x + b[e:]
            if hits: texts[f] = t = b.decode()
    return texts


def pure(text):
    return not re.search(r"&mut |\.(push|pop|make|insert|fill|clear|set\w*|learn\w*|search|qsearch|next|take|replace)\(|\?|[^=!<>]=[^=]", text)


def tidy(tree, main_vocabulary, byhand):
    """Carries out rustc's warnings about unused things until there are none it knows how to handle."""
    refused, keys = set(), {}
    for _ in range(80):
        errors, warnings = tree.check()
        if errors or not warnings:
            return errors
        groups = []        # for each warning [(file, start, end, new bytes)]
        def cut(f, s, e, new=b""):
            groups[-1].append((f, s, e, new))
        data = {f: t.encode() for f, t in tree.texts.items()}
        roots = {f: PARSER.parse(b).root_node for f, b in data.items()}
        left = []
        for m in warnings:
            groups.append([])
            if (key := (m["message"], *(tree.texts.get(tree.where(s)[0], "")[max(0, s["byte_start"] - 60):s["byte_end"] + 60] for s in m["spans"] if s["is_primary"]))) in refused:
                left.append(m); continue
            keys[len(groups) - 1] = key
            code, spans = (m["code"] or {}).get("code", ""), [s for s in m["spans"] if s["is_primary"]]
            easy = [s for c in m["children"] for s in c["spans"] if s.get("suggestion_applicability") == "MachineApplicable" and s["suggested_replacement"] is not None]
            if code in ("unused_mut", "unused_imports", "unused_parens", "unused_braces") and easy:
                for s in easy:
                    f, a, b = tree.where(s); cut(f, a, b, s["suggested_replacement"].encode())
                continue
            done = False
            for s in spans:
                f, a, b = tree.where(s)
                if f is None:
                    continue
                root, src = roots[f], data[f]; name = src[a:b].decode()
                if code == "dead_code" and "never read" in m["message"] and "field" in m["message"]:
                    # Only the declaration: what still sets the field, the compiler then names (`unset`).
                    n = outer(root, a, b, {"field_declaration"})
                    if n is not None:
                        cut(f, *whole_lines(src, n)); done = True
                elif code == "dead_code" and f == "params.rs":
                    line = src.rfind(b"\n", 0, a) + 1; end = src.find(b"\n", a) + 1
                    while src[src.rfind(b"\n", 0, line - 1) + 1:line].strip().startswith(b"//") and not src[src.rfind(b"\n", 0, line - 1) + 1:line].strip().startswith(b"// ---"):
                        line = src.rfind(b"\n", 0, line - 1) + 1
                    cut(f, line, end); done = True
                elif code == "dead_code":
                    n = outer(root, a, b, {"function_item", "const_item", "static_item", "struct_item", "enum_item", "type_item"})
                    if n is not None:
                        cut(f, *whole_lines(src, n)); done = True
                        # An impl that has nothing left goes too, and one of a struct that goes.
                        if n.type in ("struct_item", "enum_item"):
                            for i in walk(root):
                                if i.type == "impl_item" and i.child_by_field_name("type").text.decode() == name:
                                    cut(f, *whole_lines(src, i))
                elif code in ("unused_variables", "unused_assignments"):
                    p = outer(root, a, b, {"parameter"}); inside = outer(root, a, b, {"slice_pattern", "tuple_pattern"})
                    if code == "unused_variables" and inside is not None and p is None:
                        cut(f, a, b, b"_"); continue
                    fn = outer(root, a, b, {"function_item"})
                    if code == "unused_variables" and p is not None and fn is not None and p.start_byte > fn.start_byte and p.parent.parent == fn:
                        params = [c for c in fn.child_by_field_name("parameters").named_children if "comment" not in c.type]
                        i, own = params.index(p), params[0].type == "self_parameter"
                        fname = fn.child_by_field_name("name").text.decode()
                        def drop(g, items, k):
                            if k + 1 < len(items): cut(g, items[k].start_byte, items[k + 1].start_byte)
                            elif k: cut(g, items[k - 1].end_byte, items[k].end_byte)
                            else: cut(g, items[k].start_byte, items[k].end_byte)
                        drop(f, params, i)
                        for g, r in roots.items():
                            for n in walk(r):
                                if n.type != "call_expression": continue
                                c = n.child_by_field_name("function"); called = c.child_by_field_name("field") if c.type == "field_expression" else c.child_by_field_name("name") if c.type == "scoped_identifier" else c
                                if called is None or called.text.decode() != fname: continue
                                owner = lambda x: next((y.child_by_field_name("type").text.decode() for y in up(x) if y.type == "impl_item"), "")
                                if c.type == "scoped_identifier" and (path := c.child_by_field_name("path").text.decode()) != owner(fn) and not (path == "Self" and owner(n) == owner(fn)): continue
                                args = [x for x in n.child_by_field_name("arguments").named_children if "comment" not in x.type]
                                k = i - (own and c.type == "field_expression")
                                if len(args) == len(params) - (own and c.type == "field_expression"): drop(g, args, k)
                        done = True
                    else:
                        n = outer(root, a, b, {"let_declaration", "expression_statement"})
                        if n is not None and n.type == "let_declaration" and n.child_by_field_name("pattern").type == "identifier":
                            v = n.child_by_field_name("value")
                            if v is None or v.type == "closure_expression" or pure(v.text.decode()):
                                cut(f, *whole_lines(src, n)); done = True
                            elif swap := re.fullmatch(r"(?:std::)?mem::replace\(&mut ([\w.]+), (.*)\)", v.text.decode(), re.S):
                                cut(f, n.start_byte, n.end_byte, f"{swap[1]} = {swap[2]};".encode()); done = True
                        elif n is not None and n.type == "expression_statement" and n.children[0].type in ("assignment_expression", "compound_assignment_expr"):
                            if pure(n.children[0].child_by_field_name("right").text.decode()):
                                cut(f, *whole_lines(src, n)); done = True
            if not done:
                left.append(m)
        if not any(groups):
            byhand += [f"src/{tree.where(m['spans'][0])[0]}:{m['spans'][0]['line_start']}: rustc: {m['message']}" for m in left]
            return []
        def carried_out(chosen):
            texts, cuts = dict(tree.texts), {}
            for f, s, e, new in (c for g in chosen for c in g):
                if not any(a < e and s < b or (a, b) == (s, e) for a, b, _ in cuts.get(f, [])):
                    cuts.setdefault(f, []).append((s, e, new))
            for f, list_ in cuts.items():
                b = texts[f].encode()
                for s, e, new in sorted(list_, reverse=True):
                    b = b[:s] + new + b[e:]
                texts[f] = b.decode()
            return emptied(texts, main_vocabulary)
        was = dict(tree.texts); tree.write(carried_out(groups))
        if unset(tree):
            # One of them broke it: by halves then, and what does not work alone is for a person.
            good = []
            def add(some):
                tree.write(was); tree.write(carried_out([groups[i] for i in good + some]))
                if not unset(tree): good.extend(some)
                elif len(some) == 1: refused.add(keys[some[0]])
                else: add(some[:len(some) // 2]); add(some[len(some) // 2:])
            some = [i for i, g in enumerate(groups) if g]
            if len(some) == 1: refused.add(keys[some[0]])
            else: add(some[:len(some) // 2]); add(some[len(some) // 2:])
            tree.write(was)
            if good: tree.write(carried_out([groups[i] for i in good])); unset(tree)
    return []


def unset(tree):
    """Takes out the statements and initializers that set a field which is gone. The errors that remain."""
    while True:
        errors, _ = tree.check(); cuts = {}
        for m in errors:
            if not re.match(r"no field |struct .* has no field named", m["message"]): return errors
            f, a, b = tree.where(m["spans"][0]); src = tree.texts[f].encode(); root = PARSER.parse(src).root_node
            n = outer(root, a, b, {"field_initializer", "shorthand_field_initializer", "expression_statement"})
            if n is None: return errors
            if n.type == "expression_statement":
                c = n.children[0]; l = c.child_by_field_name("left") if c.type in ("assignment_expression", "compound_assignment_expr") else None
                rest = c.child_by_field_name("right").text.decode() if l is not None else ""
                clears = c.type == "call_expression" and re.fullmatch(r"[\w.]+\.(clear|fill)\([^()]*\)", c.text.decode())
                if not clears and (l is None or not l.start_byte <= a < l.end_byte or not pure(rest)): return errors
            cuts.setdefault(f, set()).add(whole_lines(src, n))
        if not cuts: return errors
        texts = dict(tree.texts)
        for f, list_ in cuts.items():
            b = texts[f].encode()
            for s, e in sorted(list_, reverse=True): b = b[:s] + b[e:]
            texts[f] = b.decode()
        tree.write(texts)


def emptied(texts, main_vocabulary):
    """Without empty impl blocks and without files of which nothing is left."""
    for f, t in list(texts.items()):
        for n in reversed([n for n in walk(parse(t)) if n.type == "impl_item" and n.child_by_field_name("trait") is None and not n.child_by_field_name("body").named_children]):
            b = texts[f].encode(); s, e = whole_lines(b, n); texts[f] = (b[:s] + b[e:]).decode()
        code = [n for n in parse(texts[f]).children if n.type not in ("line_comment", "block_comment", "attribute_item", "use_declaration") and not (n.type == "mod_item" and b"test" in n.child_by_field_name("name").text)]
        if not code and f not in main_vocabulary:
            del texts[f]
            mod = Path(f).stem
            for g in texts:
                texts[g] = re.sub(rf"(?m)^(pub )?mod {mod};\n", "", texts[g]); texts[g] = re.sub(rf"(?m)^use crate::{mod}::[^;]*;\n", "", texts[g])
    return texts


def plain_words(line):
    """A comment without the names of switches where the sentence can do without them."""
    line = re.sub(r"`f_\w+`: (\w)", lambda m: m[1].upper(), line)
    line = re.sub(r" \((?:with |for |kept for |only )?`f_\w+`(?: only)?\)", "", line)
    line = re.sub(r",? (?:for|with|of|by) `f_\w+`(?=[.,;:)]|$)", "", line)
    return re.sub(r"(//[/!]?) ?\(`f_\w+`\)", r"\1", line)


def polish(tree, main, byhand):
    """Formats the lines that main does not have, spaces them, and looks at their comments."""
    for f, text in list(tree.texts.items()):
        if text == main.get(f): continue
        old = main.get(f, "").split("\n"); lines = text.split("\n")
        added = lambda ls: set(x for _, _, b1, b2 in opcodes(old, ls) for x in range(b1, b2))
        r = subprocess.run(["rustfmt", "--edition", "2024", "--config", "max_width=120,use_small_heuristics=Max", "--emit", "stdout"], input=text, text=True, capture_output=True)
        if r.returncode == 0:
            new = added(lines); nice = r.stdout.split("\n"); out, at = [], 0
            for a1, a2, b1, b2 in opcodes(lines, nice):
                # Only where every line it touches is new.
                if all(i in new for i in range(a1, a2)) and (a1 < a2 or a1 in new and a1 - 1 in new):
                    out += lines[at:a1] + nice[b1:b2]; at = a2
            lines = out + lines[at:]
        else:
            byhand.append(f"src/{f}: not formatted: {r.stderr.strip()[:160]}")
        new, out = added(lines), []
        for i, l in enumerate(lines):
            if i in new and "//" in l:
                word = plain_words(l)
                if word != l and word.strip(" /.!") == "":
                    # Only the name of the switch stood here.
                    if word.strip().endswith(".") and out and "//" in out[-1]: out[-1] += "."
                    continue
                l = word
            if i in new and (m := re.match(r"\s*//[/!]? ?([.,:;]) ?(.*)$", l)) and out and "//" in out[-1]:
                out[-1] += m[1]; l = l[:len(l) - len(l.lstrip())] + re.match(r"\s*(//[/!]?)", l)[1] + " " + m[2]
                if not m[2]: continue
            if l == "" and out and out[-1] == "" and (i in new or i - 1 in new): continue
            if (i in new or i - 1 in new) and out and re.fullmatch(r" *\}", out[-1]) and re.match(r" *(///|#\[inline|(pub )?(const )?fn )", l) and len(l) - len(l.lstrip()) == len(out[-1]) - 1:
                out.append("")
            elif (i in new or i - 1 in new) and out and out[-1] == "}" and l and l[0] not in "} #": out.append("")
            out.append(l)
        for i in added(out):
            if "//" in out[i] and re.search(r"\bf_[a-z]+_\w+|\bswitch(es)?\b|\brules? of\b|\brules? is on\b", out[i]):
                byhand.append(f"src/{f}:{i + 1}: speaks of a switch or rule: {out[i].strip()}")
            elif any(x not in main.get("params.rs", "") for x in re.findall(r"\bf_[a-z]+_\w+", out[i].split("//")[0])):
                byhand.append(f"src/{f}:{i + 1}: SWITCH LEFT: {out[i].strip()}")
        fresh = added(out)
        for n in walk(parse("\n".join(out))):
            at = n.start_point[0]
            if at not in fresh: continue
            if n.type == "let_declaration" and (v := n.child_by_field_name("value")) is not None and v.type == "identifier" and (fn := next((x for x in up(n) if x.type == "function_item"), None)) is not None \
                    and any(x.type == "let_declaration" and x.start_byte > n.start_byte and v.text.decode() in names(x.child_by_field_name("pattern").text.decode()) for x in walk(fn)):
                continue  # The old value of something that gets a new one.
            if n.type == "let_declaration" and (v := n.child_by_field_name("value")) is not None and b"mut" not in n.text and v.text != b"0" and (re.fullmatch(r"\(?(-?((\w+::)*[A-Z][A-Z_]*|\d+)(, )?)+\)?", v.text.decode()) or v.type == "identifier"):
                byhand.append(f"src/{f}:{at + 1}: only another name now: {' '.join(n.text.decode().split())}" if v.type == "identifier" else f"src/{f}:{at + 1}: always this constant now: {' '.join(n.text.decode().split())}")
            if n.type == "block" and n.named_child_count > 1 and all("comment" in c.type for c in n.named_children[:-1]) and n.named_children[-1].text in (b"None", b"0", b"false"):
                byhand.append(f"src/{f}:{at + 1}: only the comment of a loser is left in this branch")
        tree.texts[f] = "\n".join(out)
    tree.write(tree.texts)


def explain(strip, work, rules, on):
    """What each winner is, what it changes in this set, and whether that is what it changes alone."""
    from concurrent.futures import ThreadPoolExecutor
    params = (work / "rules/src/params.rs").read_text()
    def text(set_):
        key = ",".join(sorted(set_)); d = work / ("x" + str(abs(hash(key)))); d.mkdir(exist_ok=True)
        subprocess.run(["cp", "-r", work / "rules/src", d], check=True)
        r = subprocess.run([sys.executable, strip, d / "src", key], text=True, capture_output=True)
        out = [l.strip() for f, t in sources(d).items() if f != "params.rs" for l in smooth(t).split("\n")]
        subprocess.run(["rm", "-rf", d]); return out if not r.returncode else None
    def change(a, b):
        return sorted(l for a1, a2, b1, b2 in opcodes(a, b) for l in a[a1:a2] + ["+" + x for x in b[b1:b2]]) if a and b else None
    with ThreadPoolExecutor(2) as ex:
        none, won = ex.submit(text, []), ex.submit(text, on)
        jobs = [(w, ex.submit(text, [w]), ex.submit(text, [x for x in on if x != w])) for w in on]
        for w, alone, without in jobs:
            here, single = change(without.result(), won.result()), change(none.result(), alone.result())
            m = re.search(rf"((?:    //[^\n]*\n)*)    {w} = ", params)
            say = " ".join(l.strip(" /") for l in (m[1] if m else "").split("\n")).strip()
            note = "NO EFFECT IN THIS SET" if not here else "" if here == single else f"reads differently here than alone ({len(here)} lines, alone {len(single)}): it meets another winner"
            print(f"  {w}: {say}" + (f"\n      {note}" if note else ""), flush=True)


def played(exe, on):
    """What a build prints on the bench and on a few searches: a short look, prove.py is the long one."""
    game = "e2e4 c7c5 g1f3 d7d6 d2d4 c5d4 f3d4 g8f6 b1c3 a7a6 c1e3 e7e5 d4b3 c8e6 f2f3 f8e7 d1d2 e8g8 e1c1 b8d7".split()
    says = [f"setoption name {x} value 1" for x in on] + ["bench"]
    for k in (6, 8, 10, 12): says += ["position startpos moves " + " ".join(game[:k]), "go depth 11"]
    says += ["ucinewgame", "setoption name MultiPV value 4", "position startpos moves " + " ".join(game), "go depth 9", "setoption name MultiPV value 1"]
    # An ending of pawns, one of rooks, and a game move by move on the node clock, for what goes from move to move.
    says += ["position fen 8/5pk1/3p2p1/2pP3p/2P1P2P/5KP1/8/8 w - - 0 1", "go depth 16", "position fen 8/1r3pk1/6p1/R6p/5P2/4K1PP/8/8 b - - 0 1", "go depth 12"]
    says += ["setoption name NodeTime value 500", "ucinewgame"]
    for k in range(0, 20, 2): says += ["position startpos moves " + " ".join(game[:k]), f"go wtime {3000 - 100 * k} btime {3000 - 100 * k} winc 60 binc 60"]
    says += ["setoption name NodeTime value 0"]
    p = subprocess.Popen([exe], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1); out = []
    for c in says:
        p.stdin.write(c + "\n"); p.stdin.flush()
        while c.startswith("go") or c == "bench":
            l = p.stdout.readline()
            if not l: return out + ["it died"]
            m = re.match(r"(\d+) nodes \d+ nps", l)
            if m: out.insert(0, m[1])
            elif c != "bench": out.append(re.sub(r" (nps|time) \d+", "", l.strip()))
            if m or l.startswith("bestmove"): break
    p.stdin.write("quit\n"); p.stdin.flush(); p.wait(20)
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("winners"); ap.add_argument("--rules", required=True); ap.add_argument("--onto", default="origin/main")
    ap.add_argument("--strip", default=str(Path(__file__).resolve().with_name("strip.py"))); ap.add_argument("--out", required=True); ap.add_argument("--reference")
    ap.add_argument("--always", default="", help="switches that --onto already has as plain code: on in both strips")
    ap.add_argument("--quick", action="store_true", help="skip the optimised build at the end, somebody builds the tree elsewhere anyway")
    ap.add_argument("--lock", help="a lock file (flock) held while it builds, for at most a minute at a time")
    ap.add_argument("--cargo", default="cargo"); ap.add_argument("--explain", action="store_true", help="only say what each winner is and does in this set; builds nothing")
    a = ap.parse_args()
    began, out = time.time(), Path(a.out).resolve()
    listed = lambda text: [w.partition("=")[0] for w in text.replace(" ", ",").split(",") if w and not w.endswith("=0")]
    always = listed(a.always); on = [w for w in listed(a.winners) if w not in always]
    work = out.parent / (out.name + ".parts"); say = lambda *x: print(f"[{time.time() - began:4.0f} s]", *x, flush=True)
    if a.explain:
        tree_of(a.rules, work / "rules"); explain(a.strip, work, a.rules, on); return
    strips = {}
    for part, names_on in (("none", ",".join(always)), ("won", ",".join(always + on))):
        tree_of(a.rules, work / part)
        r = subprocess.run([sys.executable, a.strip, work / part / "src", names_on], text=True, capture_output=True)
        if r.returncode: sys.exit(f"strip failed: {r.stderr[-1500:]}")
        strips[part] = {f: smooth(t) for f, t in sources(work / part).items()}
    tree_of(a.onto, out); before = sources(out); say("stripped twice")
    h = Harvest(before, strips["none"], strips["won"]); byhand = []
    say(f"{len(h.winners)} places are the winners', {sum(p.wanted for p in h.common)} of {len(h.common)} common pieces go with them")
    tree = Tree(out, shlex.split(a.cargo), out.parent / "target-check", a.lock)

    by_name, blunt = [p for p in h.common if p.wanted or h.keys(p.text, p.where) & h.asked], set()
    def compiled(quiet=False):
        """The tree of the wanted pieces on the disk, with more of them as long as the compiler misses something."""
        while True:
            texts = h.trees()
            tree.write({f: simpler(t) if t != before.get(f) else t for f, t in texts.items()}); errors, _ = tree.check()
            if not errors: return
            # What the errors name, first where it is declared in the same function, then anywhere; at last the whole function.
            n, said = 0, set()
            for m in errors:
                f, s, e = tree.where(m["spans"][0]); root = parse(tree.texts[f]); at = places(root).get(tree.texts[f].encode()[:s].count(b"\n"), "")
                if os.environ.get("DEBUG") and not quiet: print("      ", at, "|", m["message"], "|", m["spans"][0]["text"][0]["text"].strip()[:100] if m["spans"][0]["text"] else "")
                # The first name is what is missing, what follows is where. Without a name: those on the line in question.
                for x in re.findall(r"`([A-Za-z_]\w*)`", m["message"])[:1] or sorted(names(" ".join(t["text"] for t in m["spans"][0]["text"]))):
                    var = rf"\b(let|mut|for|if let|Some)\b[^=;]*\b{x}\b|(?m:^\s*{x},$)"; item = rf"\b(fn|const|struct|enum|use|static|mod|type)\b[^=;]*\b{x}\b|(?m:^\s*(pub )?{x}[:,])"
                    k = h.want(lambda p: p.where == (f, at) and re.search(var + "|" + item, p.text)) or h.want(lambda p: re.search(item, p.text))
                    # A variable of main's that a wanted piece took away: the pieces that take its other uses away.
                    k = k or h.want(lambda p: p.where == (f, at) and any(re.search(rf"\b{x}\b", l) for l in h.files[f][0][p.m[0]:p.m[1]]))
                    n += k
                    if k: said.add(x)
            if not n:
                spans = [s for m in errors for c in [m, *m["children"]] for s in c["spans"] if s["file_name"].startswith("src/")]
                fns = {(f, places(parse(tree.texts[f])).get(tree.texts[f].encode()[:s].count(b"\n"), "")) for f, s, _ in map(tree.where, spans)}
                was = {id(p) for p in h.common if p.wanted}; n = h.want(lambda p: p.where in fns); blunt.update(id(p) for p in h.common if p.wanted and id(p) not in was); said = {"everything in " + x[1] for x in fns}
            if not n:
                print("\n".join(m["rendered"] for m in errors)); sys.exit("does not compile, and no piece is left to add")
            if not quiet: say(f"{len(errors)} errors about {', '.join(sorted(said))[:200]}: {n} more pieces")

    right = played(a.reference, always + on) if a.reference else None
    builds, safe = 0, []
    def equal(quick=True):
        nonlocal builds
        r = tree.run("build", "--release", quick=quick); builds += 1
        if r.returncode: sys.exit(r.stderr[-3000:])
        tree.let_go()
        return right is None or played(str(tree.target) + "-quick" * quick + "/release/MoruMori-1", []) == right

    def on_disk():
        """The tree of exactly the wanted pieces. True if it compiles."""
        texts = h.trees(); tree.write({f: simpler(t) if t != before.get(f) else t for f, t in texts.items()})
        return not tree.check()[0]

    compiled(); say(f"compiles with {sum(p.wanted for p in h.common)} common pieces")
    if right:
        # What the repair brought along and nothing needs: groups that can be left out as far as the compiler sees.
        tries, named = 0, set(map(id, by_name))
        def spare(group):
            nonlocal tries
            if not group: return
            for p in group: p.wanted = False
            tries += 1
            if on_disk(): return
            for p in group: p.wanted = True
            if len(group) > 1: spare(group[:len(group) // 2]); spare(group[len(group) // 2:])
        if blunt:
            spare([p for p in h.common if p.wanted and id(p) in blunt])
            on_disk(); say(f"{sum(p.wanted for p in h.common)} pieces are enough for the compiler ({tries} tries)")
        while not equal():
            # With every common piece the tree is the stripped one. The first pieces in order that make it right end with one that is needed.
            was = [p for p in h.common if p.wanted]
            # Those that go by a name the winners use are the likelier ones.
            rest = sorted((p for p in h.common if not p.wanted), key=lambda p: id(p) not in named)
            def with_first(k):
                for p in h.common: p.wanted = False
                for p in was + rest[:k]: p.wanted = True
                compiled(quiet=True)
            low, high = 0, len(rest)
            while high - low > 1:
                t = time.time(); with_first((low + high) // 2)
                if os.environ.get("DEBUG"): say(f"  first {(low + high) // 2} of {len(rest)}: compiled in {time.time() - t:.0f} s")
                low, high = (low, (low + high) // 2) if equal() else ((low + high) // 2, high)
            p = rest[high - 1]
            for q in h.common: q.wanted = False
            for q in was + [p]: q.wanted = True
            if not on_disk(): compiled(quiet=True)
            blunt.clear(); say(f"needed, though the compiler does not miss it: {p.where[1] or p.where[0]}: {' '.join(p.text.split())[:100] or 'lines of main that go'}")
            if len(rest) == 1 and not equal(): sys.exit("even with every common piece it does not play like the switched build: strip.py is at fault")
        say(f"plays like the switched build, {sum(p.wanted for p in h.common)} common pieces, {builds} builds so far")
        if h.careful:
            for p in h.careful: p.wanted = False
            if on_disk() and equal(): safe = [f"src/{p.where[0]}: {p.where[1]}: kept to be safe, it seems to play the same without: {' '.join(p.text.split())[:120]}" for p in h.careful]
            for p in h.careful: p.wanted = True
            on_disk()
    for _ in range(6):
        del byhand[:]; errors = tidy(tree, before, byhand); good = dict(tree.texts)
        if errors: print("\n".join(m["rendered"] for m in errors)); sys.exit("tidying broke it")
        if not fold(tree, before, a.strip): break
        if right and not equal(): tree.write(good); say("folding constants changes what it plays: left as it was"); break
    polish(tree, before, byhand); del byhand[:]
    if errors := tidy(tree, before, byhand): print("\n".join(m["rendered"] for m in errors)); sys.exit("polishing broke it")
    polish(tree, before, byhand)
    if not equal(quick=a.quick): byhand.append("AFTER TIDYING IT PLAYS DIFFERENTLY: one of the unused things was used")
    errors, _ = tree.check("--tests")
    for _ in range(3):
        # Tests of what is gone go too, if main does not have them.
        cuts = {}
        for m in errors:
            f, s, e = tree.where(m["spans"][0]); src = tree.texts[f].encode(); root = PARSER.parse(src).root_node
            n = outer(root, s, e, {"function_item"}) if f in before else outer(root, s, e, {"mod_item"})
            if n is not None and n.child_by_field_name("name").text.decode() + ("(" if f in before else "") not in before.get(f, ""): cuts.setdefault(f, set()).add(whole_lines(src, n))
        if not cuts: break
        texts = dict(tree.texts)
        for f, list_ in cuts.items():
            b = texts[f].encode()
            for s, e in sorted(list_, reverse=True): b = b[:s] + b[e:]
            texts[f] = b.decode()
        tree.write(emptied(texts, before)); errors, _ = tree.check("--tests")
    byhand += [f"{m['spans'][0]['file_name']}:{m['spans'][0]['line_start']}: test: {m['message']}" for m in errors]
    say("compiled and tidied")
    mine = played(str(tree.target) + "-quick" * a.quick + "/release/MoruMori-1", [])[0]
    diff = [sum(1 for l in difflib.unified_diff(before.get(f, "").split("\n"), tree.texts.get(f, "").split("\n"), n=0) if l[0] == s and l[:3] != s * 3) for s in "+-" for f in sorted(set(before) | set(tree.texts))]
    k = len(diff) // 2
    say(f"bench {mine}" + (f", switched {right[0]}" if right else "") + f"; +{sum(diff[:k])} -{sum(diff[k:])} lines against {a.onto}")
    byhand += safe
    # Main's own fields that an old rule leaves behind when it goes.
    lines = lambda ts: {f: set(range(t.count("\n") + 1)) for f, t in ts.items()}
    named_ = lambda ts: {re.match(r"(?:pub(?:\(crate\))? )?(\w+)", ts[f].encode()[at:].decode())[1] for f, at in unread(ts, lines(ts))}
    byhand += [f"field `{x}`: written but no longer read" for x in sorted(named_(tree.texts) - named_(before))]
    byhand += [f"field `{x}`: always {v} now" for x, v in sorted(constant_fields(tree.texts, lines(tree.texts)).items()) if x not in constant_fields(before, lines(before))]
    print("For a person:" if byhand else "Nothing left for a person.")
    print("\n".join("  " + x for x in dict.fromkeys(byhand)))


if __name__ == "__main__":
    main()
