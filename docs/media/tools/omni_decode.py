"""An independent .omni decoder, written only from the field reference in docs/omni-format.md.

    python3 omni_decode.py recording.omni

It shares no code with omni: if it decodes a file to its last byte with every CRC matching, the
published specification is complete. It is a checking tool, not a library: it trusts its input.
"""
import sys, zlib
b = open(sys.argv[1], "rb").read()
pos = 0
def u8():
    global pos; v = b[pos]; pos += 1; return v
def uv():
    r = s = 0
    while True:
        x = u8(); r |= (x & 0x7F) << s; s += 7
        if not x & 0x80: return r
def iv():
    z = uv(); return (z >> 1) ^ -(z & 1)
def pstr():
    global pos; n = uv(); s = b[pos:pos+n].decode(); pos += n; return s
table = []
def istr():
    i = uv()
    if i == len(table): table.append(pstr())
    return table[i]
assert b[:8] == b"OMNI\x89REC" and b[8] == 1; pos = 9
L = uv(); start = pos
host = [pstr(), pstr(), pstr(), pstr(), uv(), uv() - 1, uv(), uv() - 1]
assert pos == start + L and zlib.crc32(b[start:pos]) == int.from_bytes(b[pos:pos+4], "little"); pos += 4
print("header", L, "B:", host)
prev = dict(ts=0, up=0, cores=[], mem=0, swap=0, rx=0, tx=0, procs={})
f = 0
while pos < len(b):
    L = uv(); start = pos
    ts = prev["ts"] + iv(); up = prev["up"] + iv(); cus = uv()
    n = uv(); base = prev["cores"] if n == len(prev["cores"]) else [0] * n
    cores = [base[i] + iv() for i in range(n)]; total = uv(); load = [uv() for _ in range(3)]
    mem = prev["mem"] + iv(); mt = uv(); swap = prev["swap"] + iv(); st = uv()
    rxr, txr = uv(), uv(); rx = prev["rx"] + iv(); tx = prev["tx"] + iv()
    disks = [(istr(), istr(), uv(), uv()) for _ in range(uv())]
    sens = [(istr(), iv() / 10) for _ in range(uv())]
    np_ = uv(); pid = 0; procs = {}; known = 0
    for _ in range(np_):
        pid += iv(); tag = u8()
        if tag & 0b1000:
            p = dict(prev["procs"][pid]); p["cpu"] += iv(); p["mem"] += iv(); known += 1
        else:
            p = dict(parent=uv() - 1, name=istr(), start=uv(), cpu=uv(), mem=uv())
        p["state"] = tag & 7; procs[pid] = p
    assert pos == start + L, (pos, start + L)
    assert zlib.crc32(b[start:pos]) == int.from_bytes(b[pos:pos+4], "little"); pos += 4
    print(f"frame {f}: {L} B, ts {ts}, {n} cores, total {total/100}%, load {[x/100 for x in load]}, "
          f"{len(disks)} disks, {len(sens)} sensors, {np_} processes ({known} known), strings {len(table)}")
    prev = dict(ts=ts, up=up, cores=cores, mem=mem, swap=swap, rx=rx, tx=tx, procs=procs); f += 1
print("decoded", f, "frames, ends at", pos, "of", len(b))
