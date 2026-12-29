#!/usr/bin/env python3
"""Looks for anything private in the files that go out. The words come from private-words.txt beside this file, which is never committed."""
import getpass, re, socket, sys, zlib
from pathlib import Path
from PIL import Image
here = Path(__file__).resolve().parent; out = Path(sys.argv[1])
words = [w.strip() for w in (here / "private-words.txt").read_text().splitlines() if w.strip()]; assert words, "private-words.txt is empty"
mac = socket.gethostname().split(".")[0]
if mac.lower() not in ("mac", "localhost"): words.append(mac)
esc = lambda w: re.escape(w.encode())
rules = [rb"/Users/", rb"/private/(?:tmp|var)", rb"\.ts\.net", rb"tailscale", rb"[\w.+-]+@[\w-]+\.(?:com|org|net|me|io|dev)\b", rb"192\.168\.\d+", rb"github\.com[/:][\w-]+/coconut-island", esc(getpass.getuser())]
rules += [esc(w) if len(w) > 5 else rb"(?<![A-Za-z])" + esc(w) + rb"(?![A-Za-z])" for w in words]
bad = re.compile(b"|".join(b"(?:" + r + b")" for r in rules), re.I); found = 0; seen = 0
for f in sorted(p for p in out.rglob("*") if p.is_file()):
    d = f.read_bytes(); parts = [(str(f.relative_to(out)), d)]
    if f.name == "pdex.bin": parts = [("pdex.bin, unpacked", zlib.decompress(d[48:]))]
    if f.suffix == ".png": assert not Image.open(f).info.keys() - {"transparency"}, f"{f} carries notes"
    for name, d in parts:
        seen += 1
        if b"\0" in d[:4096]: d = b"\n".join(re.findall(rb"[\x20-\x7e]{5,}", d))
        for known in (b"marcello.cellosoft.com", b"github.com/marcello3d/pdemu"): d = d.replace(known, b"")  # where it is, which everybody may know
        for m in bad.finditer(d): found += 1; print("PRIVATE?", name, d[max(0, m.start() - 30):m.end() + 30])
if found: sys.exit(f"{found} things found: this must not go out")
print(f"nothing private in {seen} files")
