import struct, sys
def dec(b, i=0):
    ib = b[i]; mt, ai = ib >> 5, ib & 31; i += 1
    if ai == 31:  # indefinite
        if mt == 5:
            d = {}
            while b[i] != 0xff:
                k, i = dec(b, i); v, i = dec(b, i); d[k] = v
            return d, i + 1
        if mt == 4:
            a = []
            while b[i] != 0xff:
                v, i = dec(b, i); a.append(v)
            return a, i + 1
    if ai < 24: n = ai
    elif ai == 24: n = b[i]; i += 1
    elif ai == 25:
        if mt == 7: return struct.unpack(">e", b[i:i+2])[0], i + 2
        n = struct.unpack(">H", b[i:i+2])[0]; i += 2
    elif ai == 26:
        if mt == 7: return round(struct.unpack(">f", b[i:i+4])[0], 3), i + 4
        n = struct.unpack(">I", b[i:i+4])[0]; i += 4
    elif ai == 27:
        if mt == 7: return struct.unpack(">d", b[i:i+8])[0], i + 8
        n = struct.unpack(">Q", b[i:i+8])[0]; i += 8
    if mt == 0: return n, i
    if mt == 1: return -1 - n, i
    if mt == 2: return f"<{n}B>", i + n
    if mt == 3: return b[i:i+n].decode(), i + n
    if mt == 4:
        a = []
        for _ in range(n): v, i = dec(b, i); a.append(v)
        return a, i
    if mt == 5:
        d = {}
        for _ in range(n): k, i = dec(b, i); v, i = dec(b, i); d[k] = v
        return d, i
    if mt == 7: return {20: False, 21: True, 22: None}.get(ai, ai), i
for line in open(sys.argv[1]):
    t, subj, h = line.split()
    d, _ = dec(bytes.fromhex(h))
    d.pop("type", None); d.pop("version", None); ts = d.pop("ts", None)
    print(t, subj.split(".")[-1], d)
