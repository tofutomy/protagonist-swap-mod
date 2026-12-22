// RawScan.cs - READ ONLY. Walks a file region, inflates every 16-aligned zlib piece (78 da) and looks for u32 keys at any
// byte alignment, in raw bytes and in the inflated pieces. One thread, Windows background mode (idle CPU + low I/O).
// Usage: RawScan <file> <fromHex> <toHex> <keys.txt (hex u32 per line)> <out.tsv> [skipFrom-skipTo ...]
using System; using System.IO; using System.IO.Compression; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Globalization;
static class RawScan {
  [DllImport("kernel32")] static extern IntPtr GetCurrentProcess();
  [DllImport("kernel32")] static extern bool SetPriorityClass(IntPtr h, uint c);
  static HashSet<uint> K = new HashSet<uint>(); static bool[] F = new bool[65536]; static StreamWriter W; static long hits;
  static void Test(byte[] b, int n, long at, string kind) {
    for (int i = 0; i + 4 <= n; i++) if (F[b[i] | b[i + 1] << 8]) { uint v = BitConverter.ToUInt32(b, i); if (K.Contains(v)) { hits++; W.WriteLine("{0}\t{1:x}\t{2:x}\t{3:x8}", kind, at, i, v); } } }
  static int Main(string[] a) {
    bool bg = SetPriorityClass(GetCurrentProcess(), 0x00100000);
    foreach (var l in File.ReadAllLines(a[3])) if (l.Trim().Length > 0) { uint v = uint.Parse(l.Trim(), NumberStyles.HexNumber); K.Add(v); F[v & 0xffff] = true; }
    long p = long.Parse(a[1], NumberStyles.HexNumber), end = long.Parse(a[2], NumberStyles.HexNumber); var sk = new List<long[]>();
    for (int i = 5; i < a.Length; i++) { var s = a[i].Split('-'); sk.Add(new[] { long.Parse(s[0], NumberStyles.HexNumber), long.Parse(s[1], NumberStyles.HexNumber) }); }
    W = new StreamWriter(a[4]); const int CH = 8 << 20, OV = 1 << 17; var buf = new byte[CH + OV]; var o = new byte[65536]; long pieces = 0, infl = 0; var t0 = DateTime.Now;
    using (var fs = new FileStream(a[0], FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete, 1 << 16)) {
      if (end <= 0 || end > fs.Length) end = fs.Length; p &= ~15L;
      while (p < end) {
        bool jumped = false; foreach (var s in sk) if (p >= s[0] && p < s[1]) { p = s[1] & ~15L; jumped = true; } if (jumped) continue;
        fs.Position = p; int n = 0, want = (int)Math.Min(CH + OV, fs.Length - p); while (n < want) { int r = fs.Read(buf, n, want - n); if (r <= 0) break; n += r; }
        int lim = (int)Math.Min(CH, n); Test(buf, Math.Min(n, lim + 3), p, "raw");
        for (int i = 0; i + 8 < n && i < lim; i += 16) if (buf[i] == 0x78 && buf[i + 1] == 0xda) {
          int m = 0; try { using (var ms = new MemoryStream(buf, i + 2, n - i - 2)) using (var ds = new DeflateStream(ms, CompressionMode.Decompress)) { while (m < 65536) { int r = ds.Read(o, m, 65536 - m); if (r <= 0) break; m += r; } } } catch { }
          if (m > 16) { pieces++; infl += m; Test(o, m, p + i, "z"); } }
        p += CH; } }
    W.WriteLine("#done bg={0} pieces={1} inflatedMB={2} hits={3} secs={4:F0}", bg, pieces, infl >> 20, hits, (DateTime.Now - t0).TotalSeconds); W.Close(); return 0; }
}
