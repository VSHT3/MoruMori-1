#!/usr/bin/env python3
"""strip.py SRC_DIR name,name,... : make the switches plain code. Those named are on, every other
f_* = 0, 0, 1 of params.rs is off and goes. Rewrites src/*.rs in place."""
import re, sys
from pathlib import Path
import tree_sitter_rust, tree_sitter
P = tree_sitter.Parser(tree_sitter.Language(tree_sitter_rust.language()))
src = Path(sys.argv[1]); on = set(filter(None, sys.argv[2].split(",")))
params = (src / "params.rs").read_text()
CONST = {n: int(n in on) for n in re.findall(r"\n    (f_\w+) = 0, 0, 1;", params)}
assert on <= set(CONST), on - set(CONST)
FN = dict(CONST)   # functions without arguments whose value is known

class R:
    """New text of a node; `value` if known (int or bool); `touched` if anything in it changed."""
    __slots__ = ("text", "value", "touched")
    def __init__(s, text, value=None, touched=False): s.text, s.value, s.touched = text, value, touched
def lit(v): return R({True: "true", False: "false"}[v] if isinstance(v, bool) else str(v), v, True)

REMOVE = object()
class File:
    def __init__(self, text):
        self.b = text.encode(); self.env = [{}]
    def t(self, n): return self.b[n.start_byte:n.end_byte].decode()
    def lookup(self, name):
        for e in reversed(self.env):
            if name in e: return e[name]
    def run(self):
        return self.join(P.parse(self.b).root_node).text
    def join(self, n, scope=False):
        """Children put together with what stood between them."""
        if scope: self.env.append({})
        parts, at, touched, over = [], n.start_byte, False, False
        for c in n.children:
            if over and c.type != "}":
                at = c.end_byte; continue
            gap = self.b[at:c.start_byte].decode()
            r = self.simp(c)
            if scope and r is not REMOVE and r.touched and c.type == "expression_statement" and not self.t(c).startswith(("return", "continue", "break")):
                last = r.text.rstrip().split("\n")[-1]
                # What stood in an `if` that always holds and leaves here.
                if re.match(r"(return\b.*|continue|break);$", last) and self.t(c.children[0]).startswith("if"): over = True
            if r is REMOVE:
                touched = True
                # The comments right above go with it, and the rest of its line.
                parts.append(gap)
                while parts and (parts[-1].strip() == "" or parts[-1].lstrip().startswith("//") and getattr(self, "own", True)):
                    if parts[-1].strip() == "" and parts[-1].count("\n") > 1: break
                    if parts[-1].strip() == "" and len(parts) > 1 and not parts[-2].lstrip().startswith("//"): break
                    if len(parts) == 1: break
                    parts.pop()
            else:
                parts += [gap, r.text]; touched |= r.touched
            at = c.end_byte
        parts.append(self.b[at:n.end_byte].decode())
        if scope: self.env.pop()
        return R("".join(parts), None, touched)
    def block_inside(self, text):
        """The statements of a block's text, a level less indented."""
        inner = text.strip(); assert inner[0] == "{" and inner[-1] == "}", inner
        inner = inner[1:-1].strip("\n").rstrip()
        lines = inner.split("\n")
        return "\n".join(l[4:] if l.startswith("    ") else l for l in lines).strip()
    def simp(self, n):
        k = n.type
        if k == "call_expression":
            f, a = n.child_by_field_name("function"), n.child_by_field_name("arguments")
            if f.type == "identifier" and a.named_child_count == 0 and self.t(f) in FN: return lit(FN[self.t(f)])
            return self.join(n)
        if k == "integer_literal":
            m = re.fullmatch(r"\d+", self.t(n)); return R(self.t(n), int(m[0]) if m else None)
        if k == "boolean_literal": return R(self.t(n), self.t(n) == "true")
        if k == "identifier":
            v = self.lookup(self.t(n)); return R(self.t(n)) if v is None else lit(v)
        if k == "parenthesized_expression":
            i = self.simp(n.named_children[0]) if n.named_child_count == 1 else self.join(n)
            if n.named_child_count != 1: return i
            if i.touched and (i.value is not None or re.fullmatch(r"[\w.]+(\([^()]*\))?", i.text)): return i
            return R("(" + i.text + ")", None, i.touched)
        if k == "unary_expression":
            op, x = self.t(n.children[0]), self.simp(n.children[1])
            if x.touched and x.value is not None:
                if op == "!" and isinstance(x.value, bool): return lit(not x.value)
                if op == "-" and x.value == 0: return lit(0)
            return R(op + x.text, None, x.touched)
        if k == "type_cast_expression":
            x = self.simp(n.child_by_field_name("value"))
            if x.touched and x.value is not None: return lit(int(x.value))
            return R(x.text + self.b[n.child_by_field_name("value").end_byte:n.end_byte].decode(), None, x.touched)
        if k == "binary_expression": return self.binary(n)
        if k == "let_chain": return self.chain(n)
        if k == "if_expression": return self.iff(n)
        if k == "match_expression":
            v = self.simp(n.child_by_field_name("value"))
            if v.touched and v.value is not None:
                arms = [a for a in n.child_by_field_name("body").named_children if a.type == "match_arm"]
                left = []
                for a in arms:
                    p = a.child_by_field_name("pattern"); pat = self.t(p.named_children[0] if p.named_children else p).strip()
                    if pat == "_" or pat == str(v.value) or self.t(p).startswith("_"):
                        left.append(a)
                        if self.t(p).strip() in ("_", str(v.value)): break
                if len(left) == 1: 
                    r = self.simp(left[0].child_by_field_name("value")); return R(r.text, r.value, True)
                out = ""
                for a in left:
                    c = a.child_by_field_name("pattern").child_by_field_name("condition"); b = self.simp(a.child_by_field_name("value")).text
                    out += f"if {self.simp(c).text} {{ {b} }} else " if c is not None else f"{{ {b} }}"
                return R(out, None, True)
            return self.join(n)
        if k == "use_declaration":
            m = re.fullmatch(r"use crate::params::(\w+);", self.t(n))
            return REMOVE if m and m[1] in CONST else R(self.t(n))
        if k == "expression_statement":
            c = n.children[0]; r = self.simp(c)
            if r is not REMOVE and r.touched and n.child_count == 1 and n.parent.type == "block" and n.parent.named_children[-1] == n:
                return R(r.text[1:] if r.text.startswith("\0") else r.text, None, True)
            if r is REMOVE: return REMOVE
            if r.touched and r.text.strip() in ("", "0", "false", "true"): return REMOVE
            if c.type == "if_expression" and getattr(r, "text", "").startswith("\0"): return R(r.text[1:], None, True)
            return R(r.text + self.b[c.end_byte:n.end_byte].decode(), None, r.touched)
        if k == "let_declaration":
            p, v = n.child_by_field_name("pattern"), n.child_by_field_name("value")
            mut = any(c.type == "mutable_specifier" for c in n.children)
            r = self.simp(v) if v is not None else None
            if r is not None and r.touched and r.value is not None and p.type == "identifier" and not mut:
                self.env[-1][self.t(p)] = r.value; return REMOVE
            if p.type == "identifier" and self.lookup(self.t(p)) is not None: self.env[-1][self.t(p)] = None
            if r is None or not r.touched: return R(self.t(n)) if r is None else R(self.t(n))
            # `let few = few;`
            if p.type == "identifier" and r.text.strip() == self.t(p) and not mut: return REMOVE
            return R(self.b[n.start_byte:v.start_byte].decode() + r.text + self.b[v.end_byte:n.end_byte].decode(), None, True)
        if k == "compound_assignment_expr":
            r, l = self.simp(n.child_by_field_name("right")), n.child_by_field_name("left")
            op = self.t(n.child_by_field_name("operator"))
            if r.touched and r.value in (0, False) and op in ("+=", "-=", "|="): return R("", None, True)
            return R(self.t(l) + " " + op + " " + r.text, None, r.touched)
        if k in ("block",): return self.join(n, True)
        if k in ("string_literal", "char_literal", "line_comment", "block_comment", "token_tree"): return R(self.t(n))
        if n.child_count == 0: return R(self.t(n))
        return self.join(n)
    def binary(self, n):
        l, r = self.simp(n.child_by_field_name("left")), self.simp(n.child_by_field_name("right"))
        op = self.t(n.child_by_field_name("operator")); touched = l.touched or r.touched
        gap = self.b[n.child_by_field_name("left").end_byte:n.child_by_field_name("right").start_byte].decode()
        whole = R(l.text + gap + r.text, None, touched)
        if not touched: return R(whole.text)
        a, b = l.value, r.value
        if op in ("&&", "||"):
            stop = op == "||"
            for x, y in ((l, r), (r, l)):
                if x.touched and isinstance(x.value, bool): return lit(stop) if x.value == stop else R(y.text, y.value, True)
            return whole
        if a is not None and b is not None and type(a) == type(b):
            f = {"==": lambda: a == b, "!=": lambda: a != b, "<": lambda: a < b, ">": lambda: a > b, "<=": lambda: a <= b, ">=": lambda: a >= b}
            if op in f: return lit(f[op]())
            a, b = int(a), int(b)
            g = {"+": lambda: a + b, "-": lambda: a - b, "*": lambda: a * b, "|": lambda: a | b, "&": lambda: a & b}
            if op in g and g[op]() >= 0: return lit(g[op]())
        if op == "*":
            for x, y in ((l, r), (r, l)):
                if x.touched and x.value == 0: return lit(0)
                if x.touched and x.value == 1: return R(y.text, y.value, True)
        if op == "/" and l.touched and a == 0: return lit(0)
        if op in ("+", "|") and l.touched and a == 0: return R(r.text, b, True)
        if op in ("+", "-", "|") and r.touched and b == 0: return R(l.text, a, True)
        if op == "-" and l.touched and a == 0: return R("-" + r.text, None, True)
        return whole
    def chain(self, n):
        out, touched = [], False
        for c in n.named_children:
            if c.type in ("line_comment", "block_comment"): out.append(("c", self.t(c))); continue
            if c.type == "let_condition":
                r = self.join(c)
            else: r = self.simp(c)
            touched |= r.touched
            if r.touched and r.value is False: return lit(False)
            if r.touched and r.value is True:
                while out and out[-1][0] == "c": out.pop()
                continue
            out.append(("e", r.text))
        if not touched: return R(self.t(n))
        multi = "\n" in self.t(n); text = ""
        for kind, x in out:
            if kind == "c": text += ("\n" if text else "") + x + "\n"
            else: text += ("\n&& " if multi and text else " && " if text else "") + x
        return R(text, None, True)
    def iff(self, n):
        c = n.child_by_field_name("condition"); r = self.chain(c) if c.type == "let_chain" else self.join(c) if c.type == "let_condition" else self.simp(c)
        body, alt = n.child_by_field_name("consequence"), n.child_by_field_name("alternative")
        stmt = n.parent.type in ("expression_statement",) or n.parent.type == "block" and n.parent.named_children[-1] != n
        def value(node):
            """A block as an expression, or as statements in the place of the if."""
            t = self.simp(node)
            inner = [x for x in node.named_children if "comment" not in x.type]
            if stmt: return R("\0" + self.block_inside(t.text), None, True)
            if len(inner) == 1 and inner[0].type not in ("expression_statement", "let_declaration"):
                x = self.simp(inner[0]); return R(x.text, x.value, True)
            return R(t.text, None, True)
        if r.touched and r.value is True: return value(body)
        if r.touched and r.value is False:
            if alt is None: return REMOVE
            e = alt.named_children[0]
            if e.type == "if_expression": x = self.iff(e); return x if x is REMOVE else R(x.text, x.value, True)
            return value(e)
        b = self.simp(body); text = "if " + r.text + " " + b.text; touched = r.touched or b.touched
        if alt is not None:
            e = alt.named_children[0]; x = self.iff(e) if e.type == "if_expression" else self.simp(e)
            if x is REMOVE: touched = True
            else:
                et = x.text[1:] if x.text.startswith("\0") else x.text
                if e.type == "if_expression" and x.touched and not et.startswith("if"): et = "{\n" + et + "\n}"
                text += " else " + et; touched |= x.touched
        return R(text if touched else self.t(n), None, touched)

files = [p for p in src.glob("**/*.rs") if p.name != "params.rs"]
texts = {p: p.read_text().replace("let mut answers = None;", "let mut answers: Option<Answers> = None;") for p in files}
for _ in range(8):
    before = dict(texts)
    for p in files: texts[p] = File(texts[p]).run().replace("\0", "")
    # Functions without arguments that have become constants.
    for p in files:
        for m in re.finditer(r"fn (\w+)\(\) -> (?:bool|i32) \{\s*(true|false|\d+)\s*\}", texts[p]):
            FN[m[1]] = {"true": True, "false": False}.get(m[2], int(m[2]) if m[2].isdigit() else None)
    if texts == before: break
for p in files: p.write_text(texts[p])
# The table loses its switches with the comments above them.
out, buf = [], []
for line in params.split("\n"):
    m = re.fullmatch(r"    (f_\w+) = 0, 0, 1;", line)
    if m and m[1] in CONST: buf = []; continue
    if line.strip().startswith("//") and line.startswith("    "): buf.append(line); continue
    out += buf + [line]; buf = []
(src / "params.rs").write_text("\n".join(out + buf))
print("done;", sum(len(re.findall(r"\bf_[a-z]+_\w+\(\)", t)) for t in texts.values()), "calls left:",
      sorted({x for t in texts.values() for x in re.findall(r"\b(f_[a-z]+_\w+)\(\)", t)}))
