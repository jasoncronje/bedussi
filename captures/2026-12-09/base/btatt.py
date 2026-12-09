import struct, sys, time
EPOCH = 0x00dcddb30f2f8000
d = open(sys.argv[1], 'rb').read()
off = 16
while off + 24 <= len(d):
    olen, ilen, flags, drops, ts = struct.unpack('>IIIIq', d[off:off+24]); off += 24
    pkt = d[off:off+ilen]; off += ilen
    op = flags & 0xffff
    if op not in (4, 5) or len(pkt) < 9: continue
    h, alen = struct.unpack('<HH', pkt[:4]); h &= 0x0fff
    llen, cid = struct.unpack('<HH', pkt[4:8])
    if cid != 4: continue
    att = pkt[8:]
    code = att[0]
    if code in (0x12, 0x52, 0x1b) and len(att) >= 3:
        ah = struct.unpack('<H', att[1:3])[0]
        t = time.strftime('%H:%M:%S', time.localtime((ts - EPOCH) / 1e6))
        kind = {0x12: 'W', 0x52: 'w', 0x1b: 'N'}[code]
        print(t, 'tx' if op == 4 else 'rx', kind, f'h{h:x} a{ah:x}', att[3:].hex())
