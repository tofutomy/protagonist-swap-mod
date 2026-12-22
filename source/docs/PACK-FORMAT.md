# vicki-voice.pack, vicki-voice.ini and vicki-voice.log: format spec (VVPK v1.0)

Written 2026-12-13 against LOADING-PLAN.md (revised 2026-12-13). Spec only: nothing here is built or run yet.
Applies to the builder (`inject\buildpack.cs`, C#) and the DLL (`vicki-voice.dll`, Rust).

## 1. General rules

- Every integer is **little-endian**, unsigned, with no implicit padding. Offsets are in bytes from the start of the pack file unless a field says "blob-relative".
- `u8/u16/u32/u64` = 1/2/4/8 bytes. Hex in this document is `0x...`.
- **CRC32** is the zlib/IEEE one: reflected polynomial `0xEDB88320`, init `0xFFFFFFFF`, final XOR `0xFFFFFFFF`. Check value: CRC32 of ASCII `123456789` = `0xCBF43926`. Rust: crc32fast, or a 256-entry table built at startup. C#: a 256-entry table (do not depend on System.IO.Hashing).
- "abs" always means an absolute byte offset in `story000.rpf` (the outer file on disk). It never means an offset inside a nested archive.
- The pack file is read-only for the DLL. The DLL never writes it.

## 2. File layout

```
0x0000  Header                 128 bytes
0x0080  Guard table            guard_count  x 16 bytes   (16-aligned)
        Range table            range_count  x 24 bytes   (16-aligned start)
        Line table             line_count   x 24 bytes   (16-aligned start)
        Range-index table      rindex_count x 4 bytes    (16-aligned start)
        Probe table            probe_count  x 16 bytes   (16-aligned start, may be empty)
        zero padding up to blob_off
blob_off Blob                  blob_size bytes            (blob_off is a multiple of 4096)
```

Every section starts on a 16-byte boundary. The gap between sections is zero bytes. The blob starts at a multiple of 4096. `file_size` equals `blob_off + blob_size` exactly (no trailing bytes).

### 2.1 Header (128 bytes)

| Off | Type | Name | Value / meaning |
|---|---|---|---|
| 0x00 | u8[4] | magic | `56 56 50 4B` = ASCII `VVPK` |
| 0x04 | u16 | ver_major | 1. The DLL refuses any other major. |
| 0x06 | u16 | ver_minor | 0. The DLL accepts any minor (new minors only add fields in reserved space or new sections located by header fields). |
| 0x08 | u32 | header_size | 128 |
| 0x0C | u32 | flags | 0 in v1.0. The DLL logs unknown bits and goes on. |
| 0x10 | u64 | archive_size | expected size of story000.rpf in bytes (today 20,022,508,672) |
| 0x18 | u32 | guard_count | 64 |
| 0x1C | u32 | range_count | number of range entries |
| 0x20 | u32 | line_count | number of line entries |
| 0x24 | u32 | rindex_count | number of u32 entries in the range-index table |
| 0x28 | u64 | guard_off | file offset of the guard table (= 0x80) |
| 0x30 | u64 | range_off | file offset of the range table |
| 0x38 | u64 | line_off | file offset of the line table |
| 0x40 | u64 | rindex_off | file offset of the range-index table |
| 0x48 | u64 | probe_off | file offset of the probe table (valid even when probe_count = 0) |
| 0x50 | u32 | probe_count | number of probe entries (0 allowed) |
| 0x54 | u32 | reserved0 | 0 |
| 0x58 | u64 | blob_off | file offset of the blob, multiple of 4096 |
| 0x60 | u64 | blob_size | bytes in the blob, multiple of 16 |
| 0x68 | u64 | file_size | total pack size in bytes |
| 0x70 | u32 | build_time | Unix seconds (UTC) when the builder wrote the pack |
| 0x74 | u32 | tables_crc32 | CRC32 of file bytes `[0x80, blob_off)` (all tables and padding) |
| 0x78 | u32 | blob_crc32 | CRC32 of file bytes `[blob_off, blob_off + blob_size)` |
| 0x7C | u32 | header_crc32 | CRC32 of header bytes `[0x00, 0x7C)` |

`pack id` in the log is `header_crc32` as 8 hex digits. It changes whenever any table, the blob or the build time changes.

### 2.2 Guard table (16 bytes per entry, sorted by `abs` ascending)

| Off | Type | Name | Meaning |
|---|---|---|---|
| 0 | u64 | abs | start offset in story000.rpf |
| 8 | u32 | len | 1 ..= 65536 bytes |
| 12 | u32 | crc32 | CRC32 of the original bytes `[abs, abs+len)` |

Builder rule (v1): exactly 64 entries, each `len = 4096` (clipped at end of file).
- Entry 0: `abs = 0` (start of the RPF header and table of contents).
- 31 entries: the first 4096 bytes (clipped to the range length) of 31 pack ranges picked evenly across the sorted range table (index `round(k * (range_count-1) / 30)`, k = 0..30, de-duplicated). These prove the bytes we splice over are the ones we built against.
- 32 entries: 4096-aligned offsets drawn uniformly from `[0, archive_size - 4096]` with a fixed PRNG (any seed; the offsets themselves are what is stored).
- If fewer than 31 ranges exist, the rest are random ones, so the count stays 64. Duplicates are replaced by new random draws. Then sort by `abs`.

### 2.3 Range table (24 bytes per entry, sorted, non-overlapping)

| Off | Type | Name | Meaning |
|---|---|---|---|
| 0 | u64 | abs | start offset in story000.rpf |
| 8 | u32 | len | length in bytes, > 0 |
| 12 | u32 | crc32_orig | CRC32 of the original bytes `[abs, abs+len)` |
| 16 | u32 | line_index | index into the line table (the owning line, for logs and stats) |
| 20 | u32 | data_off16 | blob-relative offset of the replacement bytes, divided by 16 |

Invariants (the builder enforces them, the DLL checks them at load):
- `abs[i] + len[i] <= abs[i+1]` for every i. No overlaps, no duplicates. Because of this the end offsets `abs+len` are also ascending, which the lookup relies on.
- `abs + len <= archive_size`.
- `data_off16 * 16 + len <= blob_size`.
- `line_index < line_count`.
- Several ranges may point at the same `data_off16` (byte-identical takes share one conversion, LOADING-PLAN step 1.9). Their `len` must then be equal.
- The replacement has exactly `len` bytes. Same-size splicing only.

v1: one range per line, the AWC stream's data chunk (tag 0x55), the bytes the hard check approved.

### 2.4 Line table (24 bytes per entry, sorted by `awc_abs`, then `stream`)

| Off | Type | Name | Meaning |
|---|---|---|---|
| 0 | u32 | line_id | the line id from lines-lucia.tsv (hex text there, e.g. `1a5a540d` = 0x1a5a540d) |
| 4 | u32 | stream | the `stream` column of lines-lucia.tsv, stored as the integer the builder parsed (logs only) |
| 8 | u64 | awc_abs | AWC start offset in story000.rpf (`awc_abs` column, hex text there) |
| 16 | u32 | rindex_first | first index into the range-index table |
| 20 | u16 | rindex_count | number of range indices for this line (v1: 1) |
| 22 | u16 | line_flags | bit 0: replacement shared with another line (identical take). Other bits 0. |

Invariants: `rindex_first + rindex_count <= rindex_count(header)`. The same `line_id` may appear on more than one line entry if the game stores it in more than one AWC; the DLL keys stats by line index, logs by line_id.

### 2.5 Range-index table (4 bytes per entry)

A flat `u32` array of range indices. Line `k` owns `rindex[rindex_first .. rindex_first + rindex_count]`. Every value is `< range_count`. This indirection lets v2 add ranges to a line (format chunk +0x1a, 0x36, 0xb2 peak/envelope recomputes, same size) without needing a line's ranges to be contiguous in the abs-sorted range table. In v1 it is simply `rindex[k] = range index of line k`.

### 2.6 Probe table (16 bytes per entry, sorted by `hash` ascending; optional)

For the H4 DECODER probe. `probe_count = 0` is valid and disables DECODER classification.

| Off | Type | Name | Meaning |
|---|---|---|---|
| 0 | u64 | hash | FNV-1a 64 of one packet's bytes (offset basis 0xcbf29ce484222325, prime 0x100000001b3) |
| 8 | u32 | line_index | the line the packet belongs to |
| 12 | u16 | pkt_len | packet length in bytes |
| 14 | u8 | kind | 0 = Lucia original packet, 1 = Vicki replacement packet |
| 15 | u8 | reserved | 0 |

Builder rule: for each line, the first 4 non-silent packets (packet != `f8 ff fe`) of the original and of the replacement. Entries with equal `hash` are all kept (sorted by hash, then kind, then line_index); a hash that occurs with both kinds is ambiguous and logged as such.

### 2.7 Blob

The replacement bytes for each distinct `data_off16`, back to back. Each item starts at a 16-byte boundary (blob-relative); the gap after an item is zero bytes. The blob is raw: no per-item header.

## 3. Loading the pack (DLL, at startup, on the worker thread, before any splice can happen)

1. Open with `CreateFileW(GENERIC_READ, FILE_SHARE_READ)`; `CreateFileMappingW(PAGE_READONLY)`; `MapViewOfFile(FILE_MAP_READ, 0, 0, 0)` of the whole file.
   With `pack_load=ram` instead: `VirtualAlloc` file_size bytes and read the file in.
2. Check, in this order, and stop at the first failure (`PACK FAIL <reason>`, splicing stays off, hooks still install for logging):
   - actual size >= 128; magic; `ver_major == 1`; `header_size == 128`; `header_crc32`.
   - `file_size` == actual file size; `blob_off % 4096 == 0`; `blob_size % 16 == 0`; `blob_off + blob_size == file_size`.
   - each table offset `% 16 == 0`, and `off + count * entry_size <= blob_off`, tables in the order of section 2 and not overlapping.
   - `tables_crc32`.
   - the invariants of 2.3, 2.4, 2.5, plus `probe.line_index < line_count`.
3. With `pack_load=map`: touch one byte per 4096 of the whole mapping once (prefault), so hooks rarely page-fault. A page fault inside a hook is acceptable (the thread is already inside a file read) but not wanted.
4. With `verify_pack_blob=1` (default): compute `blob_crc32` on the worker thread. Mismatch = `PACK FAIL blob crc`.
5. Allocate here, never in hooks: the distinct-line bitset (`ceil(line_count/64)` AtomicU64), per-line splice counters (AtomicU32 x line_count), the log ring.

## 4. The startup guard (worker thread, after the pack loads)

1. Resolve the archive path: INI `archive=` if set, else `<directory of the game image>\pack\story000\story000.rpf` once the H1 thread has found the game image. (Today: `C:\VIctory\Game files\GTA6.Xbox.v1.0.2.1\pack\story000\story000.rpf`.)
2. Open it with our own handle: `CreateFileW(GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, OPEN_EXISTING, FILE_FLAG_RANDOM_ACCESS)`.
3. `GetFileSizeEx` must equal `archive_size`. Otherwise `GUARD FAIL size`.
4. `GetFileInformationByHandleEx(FileIdInfo)`: store `VolumeSerialNumber` (u64) and `FileId` (16 bytes) as the story000 identity. Same for audio.rpf (`audio_archive=` or `<game dir>\audio.rpf`) for stats only; a failure there is logged and only turns off audio stats.
5. For each of the 64 guard entries: read `[abs, abs+len)` with an OVERLAPPED offset (synchronous handle), CRC32, compare. All 64 must match. Otherwise `GUARD FAIL`.
6. Close the handle. On success the splice state becomes ARMED (or DRYRUN if `dry_run=1`). On any failure it stays OFF for the whole session, with the reason in the log.

The splice state is one `AtomicU8` the hooks read: 0 = OFF, 1 = DRYRUN, 2 = ARMED. Until the guard finishes it is OFF, so reads before that pass through untouched (logged as `MISSED ... reason=disarmed` only if they overlap a range).

## 5. Looking up a read window (hooks)

Input: the window `[o, o+n)` where `o` is the absolute file offset of the read and `n` is the number of bytes **actually transferred** (from `IoStatusBlock.Information` for H2, `*lpNumberOfBytesRead` or OVERLAPPED result for H1), not the number requested.

```
if state == OFF and log_level < 1: return
if n == 0 or range_count == 0: return
if o >= last_end or o + n <= range[0].abs: return          // fast reject, last_end = range[last].abs + range[last].len
i = first index with range[i].abs + range[i].len > o        // binary search on end offsets (ascending, see 2.3)
if i == range_count or range[i].abs >= o + n: return        // no overlap: almost every read ends here
// overlap: only now check identity
if not same_file(handle, story000_id): return               // GetFileInformationByHandleEx(FileIdInfo); compare volume serial + 16-byte FileId
while i < range_count and range[i].abs < o + n:
    s = range[i].abs; L = range[i].len
    lo = max(o, s); hi = min(o + n, s + L)
    full = (lo == s and hi == s + L)
    if full and verify == 1:
        if crc32(buf + (s - o), L) != range[i].crc32_orig: MISSED reason=crc; i++; continue
    if not full and partial == 0: MISSED reason=partial-off; i++; continue
    if state == ARMED: memcpy(buf + (lo - o), blob + range[i].data_off16*16 + (lo - s), hi - lo)
    log SPLICE (ARMED) or DRYRUN (DRYRUN); count
    i++
```

Rules:
- The identity check happens only after an overlap. No cache keyed by handle value (audio.rpf is read at the same offsets and handle values get reused).
- If the identity query itself fails: `MISSED reason=idquery`, no splice.
- **Nesting:** a per-thread depth counter (TlsAlloc slot, or a `const`-initialised `thread_local!` Cell, both allocation-free) is raised by H1 around its call to the original. If H2 runs with depth > 0, it does not splice; it only counts `nested` in its stats, and H1 does the splice after the original returns. This avoids a double splice and a false `crc` miss in H1.
- `crc32` on a hit costs about 15-25 microseconds for a 24 KB range. It runs only on full-cover overlaps of story000.
- With `log_reads=1`, the hooks also run the identity query on every read (not only overlaps) to count story000 / audio.rpf / other reads for the 30 s stats. With `log_reads=0` they count only overlaps.
- The hooks allocate nothing and do no file I/O apart from the identity query (one exception: the one-time `FIRST` line per hook per archive calls `GetFinalPathNameByHandleW` into a static buffer).

## 6. vicki-voice.ini

Plain text beside the DLL, read once at DLL load (no live reload). Lines `key=value`; whitespace around key and value is trimmed; `;` or `#` starts a comment line; a `[section]` line is ignored; keys are case-insensitive. Integers are decimal, or hex with `0x`. Unknown keys are logged (`INI unknown key <k>`) and ignored. A missing file means all defaults. A bad value logs `INI bad value <k>=<v>` and uses the default.

| Key | Default | Meaning |
|---|---|---|
| `enabled` | 1 | 0: the DLL logs one line (`VV disabled by ini`) and installs nothing. |
| `dry_run` | 0 | 1: full matching, CRC checks and logging, but never writes into a read buffer (state DRYRUN). Log lines say `DRYRUN` instead of `SPLICE`. |
| `splice` | 1 | 0: same as `dry_run=1` (kept for LOADING-PLAN's key name). |
| `hook_h1` | 1 | game ReadFile slot (game+0x6793970) |
| `hook_h2` | 1 | vodka.exe NtReadFile import slot |
| `hook_h4` | 0 | game XApuEnqueueCommand slot (game+0x6794158), log only. `xapu_probe` is an alias. Off by default since 2026-12-13 (review 1): it forwards a guessed 8-integer signature and its probe can clobber XMM0-3; turn on only after a register-preserving stub replaces it. |
| `log_level` | 2 | 0 errors only; 1 + startup, hook lines, MISSED, summaries, totals; 2 + `FIRST` lines and the first 3 SPLICE/DRYRUN lines per line; 3 every SPLICE/DRYRUN and every overlap |
| `log_reads` | 1 | 1: identity query on every read, for the per-archive read stats |
| `verify` | 1 | CRC32 of the original bytes before splicing a fully covered range |
| `partial` | 1 | splice partly covered ranges too (no CRC of their own; covered by `verify_ranges`) |
| `verify_ranges` | 1 | at startup, after the guard, read every range from story000.rpf and check its `crc32_orig`; any mismatch: state OFF. Log `RANGES n/n original CRC ok (<bytes> bytes) <ms> ms` or `RANGES FAIL ...` |
| `splice_async` | 0 | 0: a hit on a handle opened for asynchronous I/O (FileModeInformation without FILE_SYNCHRONOUS_IO_*) is not spliced but missed with reason `async` (the caller or its completion port may already own the buffer). 1: splice those too. Reads still pending when the original returns are never waited for and never spliced (reason `pending`, file not checked: querying an async handle would reset its event). |
| `pack` | `vicki-voice.pack` | path; relative = beside the DLL |
| `pack_load` | `map` | `map` (memory-mapped, prefaulted) or `ram` (read into memory) |
| `verify_pack_blob` | 1 | check `blob_crc32` at startup |
| `archive` | empty | absolute path of story000.rpf; empty = from the game image's directory |
| `audio_archive` | empty | absolute path of audio.rpf (stats only); empty = from the game image's directory |
| `h1_wait_ms` | 180000 | how long the H1/H4 thread waits for the slot to point into vodka.exe |
| `h1_settle_ms` | 3000 | after it does, how long to wait for VODKA's title hooks before swapping |
| `watchdog_ms` | 5000 | H1/H4 slot re-check period |
| `watchdog_max_reswaps` | 10 | after this many re-swaps the watchdog stops re-swapping and logs it. A re-entry into H1/H4 on the same thread (a re-hook that chains back to us) calls the first original seen, so a re-swap cannot loop. |
| `summary_secs` | 30 | stats period |
| `total_secs` | 300 | totals period (nothing is written at process exit any more: other threads may have died holding a lock) |
| `xapu_dump` | 20 | raw dumps of the first N XApu command structs |
| `xapu_dump_bytes` | 256 | bytes per dump |
| `xapu_layout` | empty | `ptr_off,len_off` (hex) of the packet pointer and length in the command struct, read from the first test's dump. Empty = dump only, no DECODER lines. |
| `log_ring` | 4096 | log ring slots (fixed-size binary records) |

Shipped file for the first test (`vicki-voice.ini`):

```
; vicki-voice: Lucia's lines in Vicki's voice
enabled=1
dry_run=0
hook_h1=1
hook_h2=1
hook_h4=1
log_level=2
log_reads=1
verify=1
partial=1
pack=vicki-voice.pack
archive=C:\VIctory\Game files\GTA6.Xbox.v1.0.2.1\pack\story000\story000.rpf
audio_archive=C:\VIctory\Game files\GTA6.Xbox.v1.0.2.1\audio.rpf
```

## 7. vicki-voice.log

Beside the DLL. Started anew when it is over 16 MB at load. Hooks push fixed-size binary records into a lock-free ring; one writer thread formats and appends them. If the ring is full the record is dropped and counted (`logdrop` in STATS and TOTAL).

Every line: `YYYY-MM-DD HH:MM:SS.mmm  <message>` (local time, two spaces, as in vicki-mod.log). Below only `<message>` is shown. Notation: `<tid>` decimal thread id; `<h>` handle as `0x` hex; offsets as `0x` lowercase hex without padding; lengths decimal; `<id>` line_id as 8 lowercase hex digits; `<mod>+0x<rva>` = module base name and offset, or `none`.

### 7.1 Startup
```
VV <dll_version> build <build_id> loaded; host <path> (pid <pid>)
VV disabled by ini
INI enabled=1 dry_run=0 h1=1 h2=1 h4=1 log_level=2 log_reads=1 verify=1 partial=1 pack=<path> archive=<path|auto>
INI unknown key <k>
INI bad value <k>=<v>
PACK <path> v<maj>.<min> id <header_crc32 8hex> lines <n> ranges <n> guards <n> probes <n> blob <n> bytes built <YYYY-MM-DD HH:MM:SS>Z load <map|ram> <ms> ms
PACK blob crc ok
PACK FAIL <reason>                   ; e.g. "magic", "version 2.0", "header crc", "size 123 want 456", "tables crc", "range 17 overlaps 18", "blob crc 0x.. want 0x..", "open error <winerr>"
ARCHIVE story000 <path> size <n> fileid <volserial 16hex>:<fileid 32hex>
ARCHIVE audio <path> size <n> fileid <volserial 16hex>:<fileid 32hex>
ARCHIVE FAIL <story000|audio> <path> error <winerr>
GUARD story000 size ok <n>
GUARD FAIL size <got> want <want>
GUARD 64/64 CRC ok <ms> ms
GUARD FAIL <k>/64 CRC ok; first bad #<i> abs 0x<abs> len <n> got 0x<crc> want 0x<crc>
STATE ARMED                          ; or: STATE DRYRUN
STATE OFF: <reason>                  ; reasons: pack fail, guard fail, archive not found (splice=0 gives DRYRUN, not OFF)
GAME base 0x<base> image <path> found after <ms> ms
```

### 7.2 Hook install
```
HOOK H2 NtReadFile slot 0x<addr> before 0x<val> (<mod>+0x<rva>) after 0x<val> (vicki-voice+0x<rva>) ok
HOOK H1 ReadFile slot 0x<addr> before 0x<val> (vodka+0x<rva>) after 0x<val> (vicki-voice+0x<rva>) waited <ms> ms ok
HOOK H4 XApuEnqueueCommand slot 0x<addr> before 0x<val> (<mod>+0x<rva>) after 0x<val> (vicki-voice+0x<rva>) waited <ms> ms ok
HOOK <H1|H2|H4> REFUSED slot 0x<addr> value 0x<val> points into <mod|none>, not vodka.exe
HOOK <H1|H4> TIMEOUT after <ms> ms: slot 0x<addr> value 0x<val> (<mod>+0x<rva>)
HOOK H2 FAIL import slot not found
HOOK <H1|H2|H4> off by ini
```

### 7.3 First archive handle per hook (log_level >= 2, once per hook per archive)
```
FIRST <H1|H2> <story000|audio> tid <tid> h <h> path <path> fileid <volserial 16hex>:<fileid 32hex>
```

### 7.4 Per splice
```
SPLICE <H1|H2> tid <tid> h <h> off 0x<o> len <n> -> line <id> [0x<lo>,0x<hi>) bytes=<hi-lo> crc=<ok|partial|off>
DRYRUN <H1|H2> tid <tid> h <h> off 0x<o> len <n> -> line <id> [0x<lo>,0x<hi>) bytes=<hi-lo> crc=<ok|partial|off>
```
`crc=ok` full cover and CRC matched; `partial` part of the range only; `off` verify=0. At log_level 2 only the first 3 per line index are written; the rest are counted.

### 7.5 Missed overlaps (log_level >= 1, first 20 per reason, then counted)
```
MISSED <H1|H2> tid <tid> h <h> off 0x<o> len <n> -> line <id> [0x<lo>,0x<hi>) reason=<reason>
```
Reasons: `disarmed` (state OFF), `crc got=0x<crc> want=0x<crc>`, `partial-off`, `idquery err=<winerr>`, `pending err=0x<status>` (the pending branch ran and the wait failed), `short` (the overlap lies past the bytes actually transferred), `nooffset` (H2 with null ByteOffset on a handle whose identity query failed).

### 7.6 Every `summary_secs` (30 s)
```
STATS t=<sec>s H1 story000 reads=<n> bytes=<n> overlaps=<n> spliced=<n> missed=<n> | audio reads=<n> bytes=<n> | other reads=<n> | nested=<n> logdrop=<n>
STATS t=<sec>s H2 ... (same fields)
SIZES t=<sec>s <H1|H2> story000 <=4K:<n> <=16K:<n> <=64K:<n> <=256K:<n> <=1M:<n> >1M:<n>
ALIGN t=<sec>s <H1|H2> story000 4K:<n> 512:<n> odd:<n>       ; by offset: multiple of 4096, of 512 only, neither
MISSES t=<sec>s <H1|H2> disarmed=<n> crc=<n> partial-off=<n> idquery=<n> pending=<n> short=<n> nooffset=<n>
WATCHDOG H1 slot intact checks=<n> lost=<n> reswaps=<n>
WATCHDOG H4 slot intact checks=<n> lost=<n> reswaps=<n>
```
Counters are since start (cumulative). Lines with all-zero counters are still written, so "no reads" is visible.

### 7.7 Watchdog (every `watchdog_ms`; silent while intact)
```
WATCHDOG <H1|H4> slot LOST 0x<addr> now 0x<val> (<mod>+0x<rva>) -> reswapped (<k>/<max>)
WATCHDOG <H1|H4> slot LOST 0x<addr> now 0x<val> (<mod>+0x<rva>) not in vodka.exe -> not reswapped
WATCHDOG <H1|H4> giving up after <max> reswaps
```
On a re-swap the new value becomes the "original" the hook calls.

### 7.8 DECODER probe (H4)
```
XAPU #<k> tid <tid> cmd 0x<ptr> raw <hex bytes, xapu_dump_bytes of them, no spaces>
DECODER layout unknown; dump only
DECODER layout ptr_off=0x<x> len_off=0x<x>
DECODER line <id>: VICKI packet
DECODER line <id>: LUCIA packet
DECODER line <id>: AMBIGUOUS packet      ; hash present with both kinds
```
DECODER lines need `xapu_layout` and a non-empty probe table. The hook reads `len` at `cmd+len_off` and the pointer at `cmd+ptr_off` before calling the original, hashes `len` bytes (only if `len` equals a `pkt_len` of some entry with that hash, and len <= 1275) and looks it up. First 3 per line and kind, then counted.

### 7.9 Totals (every `total_secs` and at unload)
```
TOTAL t=<sec>s splices=<n> lines=<distinct line indices spliced> bytes=<n> missed=<n> dryrun=<n> decoder vicki=<n> lucia=<n> ambiguous=<n> logdrop=<n>
```

## 8. Builder notes (C#)

- Write to `vicki-voice.pack.tmp`, fill in the CRCs and header last, then rename over `vicki-voice.pack`.
- Lines failing the hard check (size or any packet length) get no entries at all and stay Lucia; the builder writes them to its own log, not to the pack.
- Reading story000.rpf: `FileAccess.Read`, `FileShare.ReadWrite`, never any write access.
- A C# reader for checking a pack is the same validation as section 3 step 2; use it as a self-test after writing.

## 9. Verified vs unverified

Verified while writing this (2026-12-13, read-only):
- story000.rpf is `C:\VIctory\Game files\GTA6.Xbox.v1.0.2.1\pack\story000\story000.rpf`, 20,022,508,672 bytes; audio.rpf is `...\GTA6.Xbox.v1.0.2.1\audio.rpf`, 28,543,454,672 bytes; the game exe sits in `GTA6.Xbox.v1.0.2.1\` (so the `pack\story000\` relative default holds for this install).
- lines-lucia.tsv columns: `voice ctx var line_id bank bank_hash nested entry awc_abs stream seconds bytes`; line_id and awc_abs are hex text.
- vicki-mod.log line prefix format (`YYYY-MM-DD HH:MM:SS.mmm` + two spaces) from vicki-jumpsuit\src\lib.rs.

Unverified (design choices, untested):
- The whole format; no builder or DLL exists yet.
- Whether `stream` in lines-lucia.tsv is decimal or hex text (it is logs-only, so a wrong guess does not affect splicing).
- That the game image path seen by VODKA is the Game files folder (a prepared copy elsewhere would need `archive=` set; the shipped ini sets it).
- The H4 command layout, so DECODER lines; the probe-table approach depends on the first test's dump.
- CRC cost per hit (estimate) and that page faults on the mapped blob are harmless in the read path.
- The nesting rule assumes H2 can run inside H1 on the same thread; the run will show `nested` counts either way.
