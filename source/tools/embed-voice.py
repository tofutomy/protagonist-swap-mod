# embed-voice.py <dll> <pack> <out.dll> - the one-file private build: the DLL, zero padding to 64 KiB, the voice
# pack, then u64 LE offset of the pack + b"VVPKTAIL" (read by voice::win::embedded_pack). Checks the result.
import sys, struct, hashlib, zlib
dll, pack, out = sys.argv[1:4]
d = open(dll, 'rb').read(); p = open(pack, 'rb').read()
assert d[:2] == b'MZ' and p[:4] == b'VVPK'
assert struct.unpack_from('<I', p, 0x7C)[0] == zlib.crc32(p[:0x7C]) & 0xFFFFFFFF, 'pack header crc'
off = (len(d) + 0xFFFF) // 0x10000 * 0x10000
blob = d + b'\0' * (off - len(d)) + p + struct.pack('<Q', off) + b'VVPKTAIL'
open(out, 'wb').write(blob)
r = open(out, 'rb').read(); o = struct.unpack_from('<Q', r, len(r) - 16)[0]
assert r[-8:] == b'VVPKTAIL' and r[o:len(r) - 16] == p and r[:len(d)] == d
print('one-file DLL %s: %d bytes (code %d + pack %d at 0x%x) sha256 %s' % (out, len(r), len(d), len(p), o, hashlib.sha256(r).hexdigest()))
