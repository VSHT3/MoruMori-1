#!/usr/bin/env python3
"""test.py IMAGE OUT [x64|arm64] [kvm|tcg] [cpu=MODEL] [smp=N] [text] [game=N] [bench]

Starts the picture of the stick in QEMU with free firmware (OVMF, AAVMF), hits
keys, reads the program's own letters from pictures of the screen and keeps
pictures in OUT. The computer inside is not told that it is watched. `text`
takes the graphics card away and talks over the serial line.
Needs Linux with qemu, edk2 firmware and Pillow.
"""
import json
import os
import re
import socket
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
IMAGE, OUT = sys.argv[1], sys.argv[2]
WORDS = sys.argv[3:]
OPTIONS = dict(w.split("=") for w in WORDS if "=" in w)
ARM = "arm64" in WORDS
TEXT = "text" in WORDS
FIRMWARE = {
    False: [("/usr/share/edk2/x64/OVMF_CODE.4m.fd", "/usr/share/edk2/x64/OVMF_VARS.4m.fd"),
            ("/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_VARS_4M.fd")],
    True: [("/usr/share/edk2/aarch64/QEMU_EFI.fd", "/usr/share/edk2/aarch64/QEMU_VARS.fd"),
           ("/usr/share/AAVMF/AAVMF_CODE.fd", "/usr/share/AAVMF/AAVMF_VARS.fd")],
}[ARM]
COLOURS = {(0xE6, 0xE2, 0xD8), (0x98, 0xA0, 0xAB), (0xF0, 0xC8, 0x60)}


def letters():
    lines = open(f"{HERE}/font.txt", encoding="utf-8").read().splitlines()
    found = {}
    for band in range(0, len(lines), 10):
        for i, c in enumerate(lines[band].split(" ")):
            found["".join(row[6 * i:6 * i + 5] for row in lines[band + 1:band + 10])] = c
    found["." * 45] = " "
    return found


LETTERS = letters()


def flash(source, name):
    """The firmware's chip; a virtual ARM computer wants 64 MB."""
    path = f"{OUT}/{name}"
    data = open(source, "rb").read()
    with open(path, "wb") as f:
        f.write(data.ljust(64 << 20, b"\0") if ARM else data)
    return path


class Computer:
    def __init__(self):
        os.makedirs(OUT, exist_ok=True)
        code, store = next(p for p in FIRMWARE if os.path.exists(p[0]))
        code, store = flash(code, "code.fd"), flash(store, "vars.fd")
        kvm = "kvm" in WORDS
        # The firmware for ARM does not start on QEMU's "max".
        cpu = OPTIONS.get("cpu", "host" if kvm else "cortex-a72" if ARM else "max")
        command = ["qemu-system-aarch64" if ARM else "qemu-system-x86_64", "-machine", "virt" if ARM else "q35",
                   "-accel", "kvm" if kvm else "tcg", "-cpu", cpu, "-smp", OPTIONS.get("smp", "1"), "-m", "1024",
                   "-drive", f"if=pflash,format=raw,readonly=on,file={code}", "-drive", f"if=pflash,format=raw,file={store}",
                   "-drive", f"if=none,id=stick,format=raw,readonly=on,file={IMAGE}",
                   "-device", "qemu-xhci", "-device", "usb-storage,drive=stick,removable=on", "-device", "usb-kbd",
                   "-net", "none", "-display", "none", "-qmp", f"unix:{OUT}/qmp,server=on,wait=off"]
        if TEXT:
            command += ["-vga", "none"] if not ARM else []
        else:
            command += ["-device", "ramfb"] if ARM else ["-vga", "std"]
        # Pipes: the line sends byte by byte, and a socket is full after a few
        # hundred of those; QEMU then throws the rest away.
        for end in ("in", "out"):
            os.mkfifo(f"{OUT}/line.{end}")
        command += ["-chardev", f"pipe,id=line,path={OUT}/line", "-serial", "chardev:line"]
        self.line_in, self.line_out = (os.open(f"{OUT}/line.{end}", os.O_RDWR | os.O_NONBLOCK) for end in ("in", "out"))
        self.process = subprocess.Popen(command)
        self.qmp = self.connect("qmp").makefile("rw")
        self.qmp.readline()
        self.ask("qmp_capabilities")
        self.said = b""

    def connect(self, name):
        s = socket.socket(socket.AF_UNIX)
        for _ in range(100):
            try:
                s.connect(f"{OUT}/{name}")
                return s
            except OSError:
                time.sleep(0.1)
        sys.exit("QEMU did not start")

    def ask(self, what, **arguments):
        self.qmp.write(json.dumps({"execute": what, "arguments": arguments}) + "\n")
        self.qmp.flush()
        while True:
            answer = json.loads(self.qmp.readline())
            if "return" in answer or "error" in answer:
                assert "return" in answer, answer
                return answer["return"]

    def type(self, text, enter=True):
        if TEXT:
            self.said = b""
            for c in text + "\r" * enter:
                os.write(self.line_in, c.encode())
                time.sleep(0.05)
            return
        for c in text:
            code = {" ": "spc", "-": "minus", "=": "equal", "/": "slash"}.get(c, c.lower())
            self.hit(*(["shift"] if c.isupper() else []), code)
        if enter:
            self.hit("ret")

    def hit(self, *codes):
        self.ask("send-key", keys=[{"type": "qcode", "data": c} for c in codes], **{"hold-time": 40})
        time.sleep(0.12)

    def look(self, name=None):
        """The text on the screen, as one string; keeps the picture if named."""
        try:
            while part := os.read(self.line_out, 65536):
                self.said += part
        except BlockingIOError:
            pass
        if TEXT:
            # Without the orders to the terminal; the newest drawing counts.
            plain = re.sub(rb"\x1b\[[0-9;?=]*[A-Za-z]", b"", self.said.split(b"\x1b[2J")[-1]).decode("utf-8", "replace")
            if name:
                open(f"{OUT}/{name}.txt", "w").write(plain)
                open(f"{OUT}/{name}.ansi", "wb").write(self.said)
            return re.sub(r"\s+", " ", plain)
        from PIL import Image
        path = f"{OUT}/{name or 'now'}.png"
        self.ask("screendump", filename=os.path.abspath(path), format="png")
        picture = Image.open(path).convert("RGB")
        width, height = picture.size
        square = min(height * 9 // 10 // 8, width * 6 // 10 // 8)
        margin = (height - 8 * square) // 2
        x0 = max(margin, square // 3) + 8 * square + square // 3
        dot = max(1, min((width - x0) // (36 * 6), height // (36 * 11)))
        pixels, ends = picture.load(), (0, dot - 1)
        cells = (width - x0) // (6 * dot)
        lines, y = [], margin
        lit = [[all(pixels[x + e, y] in COLOURS for e in ends) for x in range(x0, x0 + cells * 6 * dot, dot)] for y in range(height)]
        while y + 9 * dot <= height:
            # A dot is lit in all its corners; the slopes between dots are not.
            rows = [[a and b for a, b in zip(lit[y + r * dot], lit[y + (r + 1) * dot - 1])] for r in range(9)]
            line = ""
            for c in range(cells):
                key = "".join("#" if on else "." for row in rows for on in (row[6 * c:6 * c + 5] + [False] * 5)[:5])
                line += LETTERS.get(key, "\0")
            if line.strip() and "\0" not in line and re.search(r"\w", line):
                lines.append(line.rstrip())
                y += 9 * dot
            else:
                y += 1
        return re.sub(r"\s+", " ", " ".join(lines))

    def wait(self, pattern, seconds, name=None):
        end = time.time() + seconds
        while time.time() < end:
            text = self.look()
            if found := re.search(pattern, text):
                return self.look(name) and found if name else found
            if self.process.poll() is not None:
                sys.exit("the computer went off")
            time.sleep(0.25)
        self.look("lost")
        line = re.sub(rb"\x1b\[[0-9;?=]*[A-Za-z]", b"", self.said).decode("utf-8", "replace")
        sys.exit(f"waited {seconds} s for {pattern!r}, saw: {text}\non the serial line: {line[-600:]}")


def main():
    slow = 1 if "kvm" in WORDS else 12
    computer, start = Computer(), time.time()
    try:
        computer.wait("Your move, White", 60 * slow, "greeting")
        print(f"greeting after {time.time() - start:.1f} s")
        if "bench" in WORDS:
            computer.type("bench")
            found = computer.wait(r"bench: (\d+) nodes in (\d+) ms, (\d+) nodes", 240 * slow, "bench")
            print("bench", *found.groups())
        moves = int(OPTIONS.get("game", 0))
        if moves:
            computer.type("new")
            computer.wait("A new game", 20 * slow)
            computer.type("level 4")
            computer.wait("Level 4: a blink", 20 * slow)
        for n in range(1, moves + 1):
            computer.type("hint")
            found = computer.wait(r"^(?=.*Your move).* I would play ([^ ]+)\.|(Checkmate|Stalemate|Draw)", 30 * slow)
            if found[2]:
                break
            if n == 1:
                print("a hint on all cores:", re.search(r"depth.* kn/s", computer.look("hint"))[0])
            computer.type(found[1].rstrip("+#"))
            computer.wait(r"^(?=.*Your move).* I play |Checkmate|Stalemate|Draw", 30 * slow,
                          f"move{n:02}" if n % 10 == 0 or n == 1 else None)
        if moves:
            print(f"played {n} moves:", computer.look("game"))
            computer.type("undo")
            computer.wait("Taken back", 20 * slow)
        computer.type("off")
        for _ in range(100):
            if computer.process.poll() is not None:
                print("switched off")
                break
            time.sleep(0.1)
        else:
            sys.exit("did not switch off")
    finally:
        computer.process.kill()
        for name in ("code.fd", "vars.fd", "qmp", "line.in", "line.out", "now.png"):
            if os.path.exists(f"{OUT}/{name}"):
                os.remove(f"{OUT}/{name}")


main()
