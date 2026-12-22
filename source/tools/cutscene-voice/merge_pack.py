# merge_pack.py - stage C (PRIVATE, personal use only): add the cutscene ranges (stage B swap.bin files) to the
# working gameplay pack and write a NEW pack file (VVPK v1.0, PACK-FORMAT.md / pack.rs rules). The old pack is only read.
# Every new range's original bytes are re-read from story000.rpf (read-only) and must match the CRC stage B stored.
# New lines: line_id 0xC5000000 + n (made up), stream = channel, awc_abs = scene start. Old data_off16 stay valid
# (old blob first, new bytes appended). Guards are kept (they check original game bytes, unchanged).
# Then the result is parsed back with the same checks as pack.rs.
# Usage: python -E -s merge_pack.py <old.pack> <story000.rpf> <workRoot> <out.pack>
import sys, os, glob, struct, zlib, time, mmap
old_p, rpf_p, root, out_p = sys.argv[1:5]
crc = lambda b: zlib.crc32(b) & 0xFFFFFFFF
al = lambda v, a: (v + a - 1) // a * a

f = open(old_p, 'rb'); M = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
H = M[:128]; assert H[:4] == b'VVPK' and struct.unpack_from('<H', H, 4)[0] == 1
archive_size, gc, rc, lc, ic = struct.unpack_from('<QIIII', H, 0x10)
guard_off, range_off, line_off, rindex_off, probe_off = struct.unpack_from('<QQQQQ', H, 0x28)
pc, = struct.unpack_from('<I', H, 0x50); blob_off, blob_size, file_size = struct.unpack_from('<QQQ', H, 0x58)
assert crc(H[:0x7C]) == struct.unpack_from('<I', H, 0x7C)[0], 'old header crc'
guards = [struct.unpack_from('<QII', M, guard_off + 16 * k) for k in range(gc)]
ranges = [list(struct.unpack_from('<QIIII', M, range_off + 24 * k)) for k in range(rc)]       # abs len crc line off16
lines = [list(struct.unpack_from('<IIQIHH', M, line_off + 24 * k)) for k in range(lc)]        # id stream awc first count flags
rindex = list(struct.unpack_from('<%dI' % ic, M, rindex_off))
probes = [list(struct.unpack_from('<QIHBx', M, probe_off + 16 * k)) for k in range(pc)]        # hash line len kind
print('old pack: guards %d ranges %d lines %d rindex %d probes %d blob %d' % (gc, rc, lc, ic, pc, blob_size), flush=True)

# ---------- new ranges ----------
rpf = open(rpf_p, 'rb'); new = []
for b in sorted(glob.glob(os.path.join(root, '*', 'swap.bin'))):
    sc = os.path.basename(os.path.dirname(b)); d = open(b, 'rb').read(); p = 0
    while p < len(d):
        ab, n, ch, c0 = struct.unpack_from('<QIiI', d, p); p += 20; rep = d[p:p + n]; p += n
        rpf.seek(ab); orig = rpf.read(n)
        if crc(orig) != c0: raise SystemExit('CRC mismatch vs story000 at 0x%x (%s)' % (ab, sc))
        if orig == rep: continue
        new.append((ab, n, c0, int(sc, 16), ch, rep))
new.sort()
for i in range(1, len(new)):
    if new[i - 1][0] + new[i - 1][1] > new[i][0]: raise SystemExit('new ranges overlap at 0x%x' % new[i][0])
old_sorted = sorted((r[0], r[0] + r[1]) for r in ranges); import bisect
starts = [s for s, e in old_sorted]
for ab, n, *_ in new:
    i = bisect.bisect_right(starts, ab + n - 1) - 1
    if i >= 0 and old_sorted[i][1] > ab: raise SystemExit('new range 0x%x overlaps a gameplay range' % ab)
print('new ranges %d, %.1f MB, from %d scenes' % (len(new), sum(x[1] for x in new) / 2 ** 20, len({x[3] for x in new})), flush=True)

# ---------- rebuild tables ----------
# line objects: (awc_abs, stream, old_index or None, id, flags, [range objects]); range object = [abs, len, crc, off16]
L = []
for k, l in enumerate(lines):
    L.append([l[2], l[1], k, l[0], l[5], [ranges[rindex[j]] for j in range(l[3], l[3] + l[4])]])
blob_new = bytearray(); base16 = blob_size // 16
for n_, (ab, n, c0, awc, ch, rep) in enumerate(new):
    off16 = base16 + len(blob_new) // 16; blob_new += rep; blob_new += b'\0' * (al(len(blob_new), 16) - len(blob_new))
    L.append([awc, ch, None, 0xC5000000 + n_, 0, [[ab, n, c0, 0, off16]]])
L.sort(key=lambda x: (x[0], x[1]))
old2new = {}
allr = []
for li, x in enumerate(L):
    if x[2] is not None: old2new[x[2]] = li
    for r in x[5]: r[3] = li; allr.append(r)
allr.sort(key=lambda r: r[0])
ridx = {id(r): k for k, r in enumerate(allr)}
rin = []; firsts = []
for x in L: firsts.append(len(rin)); rin += [ridx[id(r)] for r in x[5]]
for p in probes: p[1] = old2new[p[1]]
probes.sort(key=lambda p: (p[0], p[3], p[1]))

gc2, rc2, lc2, ic2, pc2 = len(guards), len(allr), len(L), len(rin), len(probes)
go = 0x80; ro = al(go + gc2 * 16, 16); lo = al(ro + rc2 * 24, 16); io = al(lo + lc2 * 24, 16); po = al(io + ic2 * 4, 16)
bo = al(max(po + pc2 * 16, 1), 4096); bsz = blob_size + len(blob_new)
T = bytearray(bo)
for k, g in enumerate(guards): struct.pack_into('<QII', T, go + 16 * k, *g)
for k, r in enumerate(allr): struct.pack_into('<QIIII', T, ro + 24 * k, r[0], r[1], r[2], r[3], r[4])
for k, x in enumerate(L): struct.pack_into('<IIQIHH', T, lo + 24 * k, x[3], x[1], x[0], firsts[k], len(x[5]), x[4])
struct.pack_into('<%dI' % ic2, T, io, *rin)
for k, p in enumerate(probes): struct.pack_into('<QIHBx', T, po + 16 * k, *p)
T[0:4] = b'VVPK'; struct.pack_into('<HHII', T, 4, 1, 0, 128, 0)
struct.pack_into('<QIIII', T, 0x10, archive_size, gc2, rc2, lc2, ic2)
struct.pack_into('<QQQQQ', T, 0x28, go, ro, lo, io, po); struct.pack_into('<II', T, 0x50, pc2, 0)
struct.pack_into('<QQQ', T, 0x58, bo, bsz, bo + bsz); struct.pack_into('<I', T, 0x70, int(time.time()))
struct.pack_into('<I', T, 0x74, crc(bytes(T[0x80:bo])))
bc = zlib.crc32(M[blob_off:blob_off + blob_size]); bc = zlib.crc32(bytes(blob_new), bc) & 0xFFFFFFFF
struct.pack_into('<I', T, 0x78, bc); struct.pack_into('<I', T, 0x7C, crc(bytes(T[:0x7C])))
tmp = out_p + '.part'
with open(tmp, 'wb') as o:
    o.write(T); CH = 64 << 20
    for s in range(blob_off, blob_off + blob_size, CH): o.write(M[s:min(s + CH, blob_off + blob_size)])
    o.write(blob_new)

# ---------- parse back with pack.rs's checks ----------
g = open(tmp, 'rb'); Q = mmap.mmap(g.fileno(), 0, access=mmap.ACCESS_READ); h = Q[:128]
assert crc(h[:0x7C]) == struct.unpack_from('<I', h, 0x7C)[0]
a_s, gc_, rc_, lc_, ic_ = struct.unpack_from('<QIIII', h, 0x10); go_, ro_, lo_, io_, po_ = struct.unpack_from('<QQQQQ', h, 0x28)
pc_, = struct.unpack_from('<I', h, 0x50); bo_, bs_, fs_ = struct.unpack_from('<QQQ', h, 0x58)
assert fs_ == len(Q) and bo_ % 4096 == 0 and bs_ % 16 == 0 and bo_ + bs_ == fs_
assert crc(Q[0x80:bo_]) == struct.unpack_from('<I', h, 0x74)[0], 'tables crc'
bc2 = 0
for s in range(bo_, fs_, 64 << 20): bc2 = zlib.crc32(Q[s:min(s + (64 << 20), fs_)], bc2)
assert bc2 & 0xFFFFFFFF == struct.unpack_from('<I', h, 0x78)[0], 'blob crc'
ends = [(go_ + gc_ * 16, ro_), (ro_ + rc_ * 24, lo_), (lo_ + lc_ * 24, io_), (io_ + ic_ * 4, po_), (po_ + pc_ * 16, bo_)]
for e, nx in ends: assert e <= nx and not any(Q[e:nx]), 'gap/order'
R = [struct.unpack_from('<QIIII', Q, ro_ + 24 * k) for k in range(rc_)]
for k, r in enumerate(R):
    assert r[1] > 0 and r[0] + r[1] <= a_s and r[4] * 16 + r[1] <= bs_ and r[3] < lc_
    if k: assert R[k - 1][0] + R[k - 1][1] <= r[0], 'range order %d' % k
LL = [struct.unpack_from('<IIQIHH', Q, lo_ + 24 * k) for k in range(lc_)]
for k, l in enumerate(LL):
    assert l[3] + l[4] <= ic_
    if k: assert (LL[k - 1][2], LL[k - 1][1]) <= (l[2], l[1]), 'line order %d' % k
RI = struct.unpack_from('<%dI' % ic_, Q, io_); assert max(RI) < rc_
PP = [struct.unpack_from('<QIHB', Q, po_ + 16 * k) for k in range(pc_)]
for k, p in enumerate(PP):
    assert p[1] < lc_
    if k: assert (PP[k - 1][0], PP[k - 1][3], PP[k - 1][1]) <= (p[0], p[3], p[1]), 'probe order'
# every new range's bytes in the blob equal stage B's replacement, and its owning line points back at it
byabs = {r[0]: k for k, r in enumerate(R)}
for ab, n, c0, awc, ch, rep in new:
    k = byabs[ab]; r = R[k]; assert r[1] == n and r[2] == c0 and Q[bo_ + r[4] * 16: bo_ + r[4] * 16 + n] == rep
    l = LL[r[3]]; assert k in RI[l[3]:l[3] + l[4]] and l[2] == awc
# old ranges: same bytes as before
for r in ranges[::997]:
    k = byabs[r[0]]; rr = R[k]; assert rr[1] == r[1] and rr[2] == r[2]
    assert Q[bo_ + rr[4] * 16: bo_ + rr[4] * 16 + rr[1]] == M[blob_off + r[4] * 16: blob_off + r[4] * 16 + r[1]]
Q.close(); g.close()
if os.path.exists(out_p): os.remove(out_p)
os.rename(tmp, out_p)
print('wrote %s: ranges %d lines %d probes %d blob %d bytes, file %d bytes, id %08x' % (out_p, rc2, lc2, pc2, bsz, bo + bsz, struct.unpack_from('<I', T, 0x7C)[0]))
