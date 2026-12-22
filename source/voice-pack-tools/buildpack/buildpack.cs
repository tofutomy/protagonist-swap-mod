// buildpack.cs - builds vicki-voice.pack (VVPK v1.0, see ..\PACK-FORMAT.md) from the converted Lucia-as-Vicki WAVs,
// and verifies a built pack offline. Personal research tool, 2026-12-13.
// Read-only on the game: story000.rpf is opened with FileAccess.Read + FileShare.ReadWrite only.
// Writes only: the pack (.tmp then rename), the report TSV, the builder log, and temp files under buildpack\tmp.
// C# 5 (csc from .NET Framework 4.x). Build: build.ps1
using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Diagnostics;
using System.Collections.Generic;
using System.Collections.Concurrent;
using System.Globalization;

static class C {
  public const string Rpf = @"C:\VIctory\Game files\GTA6.Xbox.v1.0.2.1\pack\story000\story000.rpf";
  public const string Ff = @"C:\VIctory\tools\downloads\ffmpeg\x\ffmpeg-9.1-essentials_build\bin\ffmpeg.exe";
  public const string Tsv = @"C:\VIctory\research\voice\lines-lucia.tsv";
  public const string AwcCsv = @"C:\VIctory\research\voice\awc-story000.csv";
  public const string Wavs = @"C:\VIctory\research\voice\dataset\lucia-as-vicki";
  public const string Tmp = @"C:\VIctory\research\voice\inject\buildpack\tmp";
  public const float PeakCap = 0.79f;
  public const int Shift = 120;
  // suspect conversions (review 2 finding 3): a line needing more gain than this stays Lucia
  public const double MaxGainDb = 10.0;
  // ... or more than SoftGainDb of gain together with a peak cut deeper than MaxCutDb
  public const double SoftGainDb = 6.0, MaxCutDb = -6.0;
  // timing check (review 2 finding 4): loudness envelopes in 2.5 ms blocks, searched over +-100 ms
  public const int EnvHop = 120, EnvLags = 40;
  public static double MaxAlignMs = 10.0;   // --max-align-ms (0 = report only)
  public static double MinEnvCorr = 0.6;    // the lag is trusted only when the envelopes correlate at least this well
  public static readonly CultureInfo Inv = CultureInfo.InvariantCulture;
}

// ---------------- checksums ----------------
static class Crc {
  static readonly uint[] T = Make();
  static uint[] Make() { var t = new uint[256]; for (uint i = 0; i < 256; i++) { uint r = i; for (int k = 0; k < 8; k++) r = (r & 1) != 0 ? (r >> 1) ^ 0xEDB88320u : r >> 1; t[i] = r; } return t; }
  public static uint Update(uint c, byte[] b, int off, int len) { for (int i = 0; i < len; i++) c = T[(c ^ b[off + i]) & 0xff] ^ (c >> 8); return c; }
  public static uint Of(byte[] b, int off, int len) { return Update(0xFFFFFFFFu, b, off, len) ^ 0xFFFFFFFFu; }
  public static ulong Fnv(byte[] b) { ulong h = 0xcbf29ce484222325UL; foreach (var x in b) { h ^= x; h *= 0x100000001b3UL; } return h; }
}

// ---------------- AWC ----------------
class Chunk { public int Tag, Size, Off; }
class Strm { public int Index; public uint Id; public List<Chunk> Chunks = new List<Chunk>(); public Chunk Get(int t) { foreach (var c in Chunks) if (c.Tag == t) return c; return null; } }
class AwcHdr { public string Err; public ushort Flags; public Dictionary<uint, Strm> ById = new Dictionary<uint, Strm>(); public int Count; }

static class Awc {
  public static void ReadAt(FileStream fs, long at, byte[] b, int off, int len) {
    fs.Seek(at, SeekOrigin.Begin); int n = 0; while (n < len) { int r = fs.Read(b, off + n, len - n); if (r <= 0) throw new IOException("short read at 0x" + (at + n).ToString("x")); n += r; } }
  public static byte[] Read(FileStream fs, long at, int len) { var b = new byte[len]; ReadAt(fs, at, b, 0, len); return b; }
  public static AwcHdr Header(FileStream fs, long abs, long size) {
    var h = new AwcHdr();
    try {
      var b16 = Read(fs, abs, 16);
      if (b16[0] != 0x41 || b16[1] != 0x44 || b16[2] != 0x41 || b16[3] != 0x54) { h.Err = "awc magic"; return h; }
      h.Flags = BitConverter.ToUInt16(b16, 6); int n = BitConverter.ToInt32(b16, 8); h.Count = n;
      if (h.Flags != 0xff02) { h.Err = "awc flags " + h.Flags.ToString("x4"); return h; }
      if (n <= 0 || 16L + 4L * n > size) { h.Err = "awc stream count"; return h; }
      var ids = Read(fs, abs + 16, 4 * n); int total = 0; var cc = new int[n];
      for (int i = 0; i < n; i++) { cc[i] = (int)(BitConverter.ToUInt32(ids, 4 * i) >> 29); total += cc[i]; }
      if (16L + 4L * n + 8L * total > size) { h.Err = "awc header size"; return h; }
      var ci = Read(fs, abs + 16 + 4 * n, 8 * total); int p = 0;
      for (int i = 0; i < n; i++) {
        var s = new Strm { Index = i, Id = BitConverter.ToUInt32(ids, 4 * i) & 0x1fffffff };
        for (int c = 0; c < cc[i]; c++) { ulong v = BitConverter.ToUInt64(ci, p); p += 8; s.Chunks.Add(new Chunk { Tag = (int)(v >> 56), Size = (int)((v >> 28) & 0x0fffffff), Off = (int)(v & 0x0fffffff) }); }
        if (!h.ById.ContainsKey(s.Id)) h.ById[s.Id] = s; else h.ById[s.Id] = null; // duplicate id => ambiguous
      }
    } catch (Exception e) { h.Err = "awc read " + e.Message; }
    return h; }
  // packets of a 0x55 chunk: 2048-byte blocks, u16 len + packet, zero pad. Returns null + err if malformed.
  public static List<byte[]> Packets(byte[] d, int off, int size, List<int> perBlock, out string err) {
    var pk = new List<byte[]>(); err = null;
    for (int b0 = 0; b0 < size; b0 += 2048) { int o = off + b0, e = off + Math.Min(b0 + 2048, size); int k = 0;
      while (o + 2 <= e) { int L = BitConverter.ToUInt16(d, o); if (L == 0) break; if (o + 2 + L > e) { err = "packet crosses block " + (b0 / 2048); return null; }
        var x = new byte[L]; Array.Copy(d, o + 2, x, 0, L); pk.Add(x); o += 2 + L; k++; }
      for (int q = o; q < e; q++) if (d[q] != 0) { err = "nonzero pad in block " + (b0 / 2048); return null; }
      perBlock.Add(k); }
    return pk; }
  public static byte[] Pack(List<int> perBlock, List<byte[]> pk, int size, out string err) {
    var outb = new byte[size]; int k = 0; err = null;
    for (int bi = 0; bi < perBlock.Count; bi++) { int o = bi * 2048, e = Math.Min(o + 2048, size);
      for (int j = 0; j < perBlock[bi]; j++) { var x = pk[k++]; if (o + 2 + x.Length > e) { err = "block " + bi + " overflows at packet " + (k - 1); return null; }
        outb[o] = (byte)x.Length; outb[o + 1] = (byte)(x.Length >> 8); Array.Copy(x, 0, outb, o + 2, x.Length); o += 2 + x.Length; } }
    return outb; }
  public static bool IsSilence(byte[] p) { return p.Length == 3 && p[0] == 0xf8 && p[1] == 0xff && p[2] == 0xfe; }
  // Opus frame duration in units of 0.5 ms from the TOC config (RFC 6716 table 2); code bits ignored
  public static int FrameHalfMs(byte toc) { int c = toc >> 3;
    if (c < 12) return new[] { 20, 40, 80, 120 }[c & 3];
    if (c < 16) return new[] { 20, 40 }[c & 1];
    return new[] { 5, 10, 20, 40 }[c & 3]; }
}

// ---------------- audio helpers ----------------
static class Au {
  public static float[] ReadRawF32(string path) { var b = File.ReadAllBytes(path); var x = new float[b.Length / 4]; Buffer.BlockCopy(b, 0, x, 0, x.Length * 4); return x; }
  public static void WriteRawF32(string path, float[] x) { var b = new byte[x.Length * 4]; Buffer.BlockCopy(x, 0, b, 0, b.Length); File.WriteAllBytes(path, b); }
  static readonly uint[] OT = MakeOT();
  static uint[] MakeOT() { var t = new uint[256]; for (uint i = 0; i < 256; i++) { uint r = i << 24; for (int k = 0; k < 8; k++) r = (r & 0x80000000) != 0 ? (r << 1) ^ 0x04C11DB7 : (r << 1); t[i] = r; } return t; }
  static void Page(Stream o, byte[] data, int htype, long gran, int seq) {
    var segs = new List<byte>(); int n = data.Length; while (n >= 255) { segs.Add(255); n -= 255; } segs.Add((byte)n);
    var p = new MemoryStream(); var w = new BinaryWriter(p);
    w.Write(new byte[] { 0x4f, 0x67, 0x67, 0x53, 0 }); w.Write((byte)htype); w.Write(gran); w.Write(0x564f4943); w.Write(seq); w.Write(0); w.Write((byte)segs.Count); w.Write(segs.ToArray()); w.Write(data);
    var b = p.ToArray(); uint c = 0; foreach (var x in b) c = (c << 8) ^ OT[((c >> 24) ^ x) & 0xff]; BitConverter.GetBytes(c).CopyTo(b, 22); o.Write(b, 0, b.Length); }
  // Ogg Opus from raw packets (pre-skip 0, mono, 48 kHz) - same as research\voice\codec\oggopus.cs
  public static void WriteOgg(List<byte[]> pk, string path) {
    using (var f = File.Create(path)) {
      var h = new MemoryStream(); var w = new BinaryWriter(h); w.Write(Encoding.ASCII.GetBytes("OpusHead")); w.Write((byte)1); w.Write((byte)1); w.Write((ushort)0); w.Write((uint)48000); w.Write((short)0); w.Write((byte)0);
      Page(f, h.ToArray(), 2, 0, 0);
      var t = new MemoryStream(); w = new BinaryWriter(t); w.Write(Encoding.ASCII.GetBytes("OpusTags")); w.Write(4); w.Write(Encoding.ASCII.GetBytes("test")); w.Write(0);
      Page(f, t.ToArray(), 0, 0, 1);
      long g = 0; for (int i = 0; i < pk.Count; i++) { g += 960; Page(f, pk[i], i == pk.Count - 1 ? 4 : 0, g, 2 + i); } } }
  public static List<byte[]> OggPackets(string path, out int preskip) {
    var b = File.ReadAllBytes(path); int p = 0; var pk = new List<byte[]>(); var cur = new List<byte>(); preskip = -1; int idx = 0;
    while (p + 27 <= b.Length) { if (BitConverter.ToUInt32(b, p) != 0x5367674f) throw new Exception("bad ogg page");
      int ns = b[p + 26]; int q = p + 27 + ns;
      for (int i = 0; i < ns; i++) { int L = b[p + 27 + i]; for (int k = 0; k < L; k++) cur.Add(b[q + k]); q += L;
        if (L < 255) { var x = cur.ToArray(); cur.Clear(); if (idx == 0) preskip = BitConverter.ToUInt16(x, 10); else if (idx > 1) pk.Add(x); idx++; } }
      p = q; }
    return pk; }
  public static string Ffmpeg(string args) {
    var psi = new ProcessStartInfo(C.Ff, "-hide_banner -nostdin -loglevel error -y " + args) { UseShellExecute = false, CreateNoWindow = true, RedirectStandardError = true };
    using (var p = Process.Start(psi)) {
      var err = p.StandardError.ReadToEndAsync();
      if (!p.WaitForExit(120000)) { try { p.Kill(); } catch { } return "ffmpeg timeout"; }
      p.WaitForExit(); string e = err.Result;
      if (p.ExitCode != 0) return "ffmpeg exit " + p.ExitCode + ": " + e.Trim().Replace("\r", " ").Replace("\n", " ").Replace("\t", " ");
      return null; } }
  // RMS over the given frames (960 samples each) limited to n samples
  public static double Rms(float[] x, bool[] use, int n) { double s = 0; long c = 0;
    for (int k = 0; k < use.Length; k++) { if (!use[k]) continue; int a = k * 960, e = Math.Min(Math.Min((k + 1) * 960, n), x.Length); for (int i = a; i < e; i++) { s += x[i] * (double)x[i]; c++; } }
    return c > 0 ? Math.Sqrt(s / c) : 0; }
  public static float Peak(float[] x, int n) { float m = 0; for (int i = 0; i < Math.Min(n, x.Length); i++) { float v = Math.Abs(x[i]); if (v > m) m = v; } return m; }
  public static double Corr(float[] a, float[] b, int n) { double sab = 0, saa = 0, sbb = 0; n = Math.Min(n, Math.Min(a.Length, b.Length));
    for (int i = 0; i < n; i++) { sab += a[i] * (double)b[i]; saa += a[i] * (double)a[i]; sbb += b[i] * (double)b[i]; }
    return sab / Math.Sqrt(Math.Max(saa * sbb, 1e-24)); }
  public static double Db(double v) { return 20 * Math.Log10(Math.Max(v, 1e-9)); }
  // Log-loudness envelope: RMS per hop-sample block over the first n samples, in log10, mean removed.
  static double[] Env(float[] x, int n, int hop) { int m = Math.Max(1, n / hop); var e = new double[m]; double mean = 0;
    for (int k = 0; k < m; k++) { double s = 0; int a = k * hop, b = Math.Min(a + hop, Math.Min(n, x.Length)); for (int i = a; i < b; i++) s += x[i] * (double)x[i];
      e[k] = Math.Log10(1e-4 + Math.Sqrt(s / hop)); mean += e[k]; }
    mean /= m; for (int k = 0; k < m; k++) e[k] -= mean; return e; }
  // Lag (in blocks) of b against a that best lines up their envelopes; positive = b is late. corr = normalized correlation at that lag, corr0 at lag 0.
  public static int EnvLag(float[] a, float[] b, int n, int hop, int maxLag, out double corr, out double corr0) {
    var ea = Env(a, n, hop); var eb = Env(b, n, hop); int m = Math.Min(ea.Length, eb.Length); int best = 0; corr = -2; corr0 = 0;
    for (int L = -maxLag; L <= maxLag; L++) { double sab = 0, saa = 0, sbb = 0;
      for (int i = 0; i < m; i++) { int j = i + L; if (j < 0 || j >= m) continue; sab += ea[i] * eb[j]; saa += ea[i] * ea[i]; sbb += eb[j] * eb[j]; }
      double c = sab / Math.Sqrt(Math.Max(saa * sbb, 1e-24)); if (L == 0) corr0 = c; if (c > corr) { corr = c; best = L; } }
    return best; }
}

// ---------------- one line ----------------
class Job { public string Wav, AwcHex, IdHex; public long AwcAbs; public uint Id; public int Stream = -1; public string StreamText = ""; public long AwcSize; }
class Result {
  public Job J; public bool Ok; public string Reason = "";
  public long RangeAbs; public int Len; public uint CrcOrig; public byte[] Data; public List<byte[]> OrigPk, NewPk;
  public int Packets, Silent, Smp, ConvSmp48, StreamIndex = -1; public double GainDb, PeakScaleDb, ActOrigDb; public int TocMismatch; public long Ms;
  public double AlignMs = double.NaN, EnvCorr = double.NaN, EnvCorr0 = double.NaN; public string Status;
}

static class Line {
  static string Tag(Job j) { return j.AwcHex + "_" + j.IdHex; }
  public static Result Process(Job j, FileStream fs, Func<long, AwcHdr> hdr, string tmp) {
    var r = new Result { J = j }; var sw = Stopwatch.StartNew();
    try { Run(j, r, fs, hdr, tmp); } catch (Exception e) { r.Ok = false; r.Reason = "exception " + e.GetType().Name + ": " + e.Message.Replace("\t", " ").Replace("\r", " ").Replace("\n", " "); }
    r.Ms = sw.ElapsedMilliseconds; return r; }
  static Result Fail(Result r, string why) { r.Ok = false; r.Reason = why; return r; }

  // Reads the stream's original packets; shared by build and verify.
  public static string Locate(Job j, FileStream fs, AwcHdr h, out Strm s, out byte[] fmt, out byte[] data, out long dataAbs) {
    s = null; fmt = null; data = null; dataAbs = 0;
    if (h.Err != null) return h.Err;
    if (!h.ById.TryGetValue(j.Id, out s)) return "stream not found";
    if (s == null) return "stream id duplicated in awc";
    var f = s.Get(0x76); var d = s.Get(0x55);
    if (f == null || d == null) return "no format/data chunk";
    if (f.Size < 0x20) return "format chunk small";
    if ((long)d.Off + d.Size > j.AwcSize || (long)f.Off + f.Size > j.AwcSize) return "chunk outside awc";
    fmt = Awc.Read(fs, j.AwcAbs + f.Off, f.Size);
    if (fmt[0x1c] != 0x0b) return "not opus (codec 0x" + fmt[0x1c].ToString("x2") + ")";
    dataAbs = j.AwcAbs + d.Off; data = Awc.Read(fs, dataAbs, d.Size);
    return null; }

  static void Run(Job j, Result r, FileStream fs, Func<long, AwcHdr> hdr, string tmp) {
    Strm s; byte[] fmt, data; long dataAbs;
    string e = Locate(j, fs, hdr(j.AwcAbs), out s, out fmt, out data, out dataAbs);
    if (e != null) { Fail(r, e); return; }
    r.StreamIndex = s.Index;
    var per = new List<int>(); string perr;
    var orig = Awc.Packets(data, 0, data.Length, per, out perr);
    if (orig == null) { Fail(r, "parse " + perr); return; }
    int N = orig.Count; int smp = (int)BitConverter.ToUInt32(fmt, 0);
    r.Packets = N; r.Smp = smp; r.Len = data.Length; r.RangeAbs = dataAbs; r.CrcOrig = Crc.Of(data, 0, data.Length); r.OrigPk = orig;
    if (N == 0 || smp <= 0 || (long)N * 960 < smp) { Fail(r, "parse packets " + N + " vs samples " + smp); return; }
    var sil = new bool[N]; var act = new bool[N]; byte origToc = 0; bool haveToc = false;
    for (int k = 0; k < N; k++) { sil[k] = Awc.IsSilence(orig[k]); act[k] = !sil[k]; if (!sil[k]) { if (!haveToc) { origToc = orig[k][0]; haveToc = true; } } else r.Silent++; }
    if (!haveToc) { Fail(r, "original all silence"); return; }

    string tg = Tag(j); string fo = Path.Combine(tmp, tg + "-o.ogg"), fc = Path.Combine(tmp, tg + "-c.raw"), fd = Path.Combine(tmp, tg + "-o.raw"), fi = Path.Combine(tmp, tg + "-in.raw"), fe = Path.Combine(tmp, tg + "-enc.opus");
    try {
      Au.WriteOgg(orig, fo);
      // one ffmpeg: converted wav -> 48 kHz f32, original Opus -> f32
      e = Au.Ffmpeg("-threads 1 -i \"" + j.Wav + "\" -i \"" + fo + "\" -map 0:a -ac 1 -ar 48000 -f f32le \"" + fc + "\" -map 1:a -ac 1 -ar 48000 -f f32le \"" + fd + "\"");
      if (e != null) { Fail(r, "decode " + e); return; }
      var conv = Au.ReadRawF32(fc); var od = Au.ReadRawF32(fd); r.ConvSmp48 = conv.Length;
      if (conv.Length < smp / 4) { Fail(r, "converted wav too short " + conv.Length + " vs " + smp); return; }
      // timing: does the converted voice start where Lucia's does? (muting silent frames and lip sync assume it)
      double ec, ec0; int lag = Au.EnvLag(od, conv, smp, C.EnvHop, C.EnvLags, out ec, out ec0);
      r.AlignMs = lag * C.EnvHop / 48.0; r.EnvCorr = ec; r.EnvCorr0 = ec0;
      if (C.MaxAlignMs > 0 && ec >= C.MinEnvCorr && Math.Abs(r.AlignMs) > C.MaxAlignMs) { Fail(r, "timing offset " + r.AlignMs.ToString("F1", C.Inv) + " ms vs Lucia (envelope corr " + ec.ToString("F2", C.Inv) + ")"); return; }
      // pad / trim to the format sample count, then gate
      int len = N * 960; var g = new float[len + 960];
      Array.Copy(conv, g, Math.Min(conv.Length, smp));
      for (int k = 0; k < N; k++) if (sil[k]) Array.Clear(g, k * 960, 960);
      double ro = Au.Rms(od, act, smp), rc = Au.Rms(g, act, smp);
      r.ActOrigDb = Au.Db(ro);
      if (rc < 1e-5) { Fail(r, "converted silent"); return; }
      if (ro < 1e-5) { Fail(r, "original silent"); return; }
      double gain = ro / rc; r.GainDb = Au.Db(gain);
      if (r.GainDb > 18 || r.GainDb < -18) { Fail(r, "gain out of range " + r.GainDb.ToString("F1", C.Inv) + " dB"); return; }
      for (int i = 0; i < g.Length; i++) g[i] = (float)(g[i] * gain);
      float pk = Au.Peak(g, g.Length); double ps = 1.0;
      if (pk > C.PeakCap) { ps = C.PeakCap / pk; for (int i = 0; i < g.Length; i++) g[i] = (float)(g[i] * ps); }
      r.PeakScaleDb = Au.Db(ps);
      if (r.GainDb > C.MaxGainDb || (r.GainDb > C.SoftGainDb && r.PeakScaleDb < C.MaxCutDb)) { Fail(r, "suspect conversion gain +" + r.GainDb.ToString("F1", C.Inv) + " dB peak cut " + r.PeakScaleDb.ToString("F1", C.Inv) + " dB"); return; }
      // advance by the encoder lookahead
      var input = new float[len]; Array.Copy(g, C.Shift, input, 0, len);
      Au.WriteRawF32(fi, input);
      e = Au.Ffmpeg("-threads 1 -f f32le -ar 48000 -ac 1 -i \"" + fi + "\" -c:a libopus -b:a 64k -vbr off -application lowdelay -frame_duration 20 \"" + fe + "\"");
      if (e != null) { Fail(r, "encode " + e); return; }
      int pre; var enc = Au.OggPackets(fe, out pre);
      if (pre != C.Shift) { Fail(r, "preskip " + pre); return; }
      if (enc.Count < N) { Fail(r, "too few packets " + enc.Count + " < " + N); return; }
      var nw = new List<byte[]>(N);
      for (int k = 0; k < N; k++) {
        var p = sil[k] ? orig[k] : enc[k];
        if (p.Length != orig[k].Length) { Fail(r, "packet length " + k + ": " + orig[k].Length + "->" + p.Length); return; }
        if (!sil[k]) {
          if ((p[0] & 0x07) != (orig[k][0] & 0x07) || Awc.FrameHalfMs(p[0]) != 40) { Fail(r, "toc " + k + ": " + orig[k][0].ToString("x2") + "->" + p[0].ToString("x2")); return; }
          if (p[0] != orig[k][0]) r.TocMismatch++;
        }
        nw.Add(p); }
      string err; var outb = Awc.Pack(per, nw, data.Length, out err);
      if (outb == null) { Fail(r, "pack " + err); return; }
      if (outb.Length != data.Length) { Fail(r, "size"); return; }
      // hard re-check: reparse our chunk, same packets per block and lengths
      var per2 = new List<int>(); var back = Awc.Packets(outb, 0, outb.Length, per2, out err);
      if (back == null || back.Count != N || !per2.SequenceEqual(per)) { Fail(r, "reparse " + err); return; }
      for (int k = 0; k < N; k++) if (back[k].Length != orig[k].Length) { Fail(r, "reparse length " + k); return; }
      r.Data = outb; r.NewPk = nw; r.Ok = true;
    } finally { foreach (var f in new[] { fo, fc, fd, fi, fe }) { try { File.Delete(f); } catch { } } }
  }
}

// ---------------- pack structures ----------------
class Guard { public ulong Abs; public uint Len, Crc; }
class RangeE { public ulong Abs; public uint Len, CrcOrig, LineIndex, DataOff16; }
class LineE { public uint LineId, Stream; public ulong AwcAbs; public uint RFirst; public ushort RCount, Flags; }
class ProbeE { public ulong Hash; public uint LineIndex; public ushort PktLen; public byte Kind; }

class PackView {
  public byte[] H; public long FileSize; public ulong ArchiveSize; public uint GuardCount, RangeCount, LineCount, RCount, ProbeCount;
  public ulong GuardOff, RangeOff, LineOff, RIndexOff, ProbeOff, BlobOff, BlobSize; public uint BuildTime, TablesCrc, BlobCrc, HeaderCrc;
  public Guard[] Guards; public RangeE[] Ranges; public LineE[] Lines; public uint[] RIndex; public ProbeE[] Probes; public string Path;
}

static class PackIO {
  static ulong A16(ulong x) { return (x + 15) & ~15UL; }
  public static void Write(string path, ulong archiveSize, List<Guard> guards, List<RangeE> ranges, List<LineE> lines, List<uint> rindex, List<ProbeE> probes, List<byte[]> blobItems, List<ulong> blobOffs, ulong blobSize) {
    ulong guardOff = 0x80, rangeOff = A16(guardOff + 16UL * (ulong)guards.Count), lineOff = A16(rangeOff + 24UL * (ulong)ranges.Count);
    ulong rindexOff = A16(lineOff + 24UL * (ulong)lines.Count), probeOff = A16(rindexOff + 4UL * (ulong)rindex.Count), tabEnd = probeOff + 16UL * (ulong)probes.Count;
    ulong blobOff = (tabEnd + 4095) & ~4095UL; ulong fileSize = blobOff + blobSize;
    var tab = new byte[blobOff - 0x80];
    using (var ms = new MemoryStream(tab)) using (var w = new BinaryWriter(ms)) {
      ms.Position = (long)(guardOff - 0x80); foreach (var g in guards) { w.Write(g.Abs); w.Write(g.Len); w.Write(g.Crc); }
      ms.Position = (long)(rangeOff - 0x80); foreach (var r in ranges) { w.Write(r.Abs); w.Write(r.Len); w.Write(r.CrcOrig); w.Write(r.LineIndex); w.Write(r.DataOff16); }
      ms.Position = (long)(lineOff - 0x80); foreach (var l in lines) { w.Write(l.LineId); w.Write(l.Stream); w.Write(l.AwcAbs); w.Write(l.RFirst); w.Write(l.RCount); w.Write(l.Flags); }
      ms.Position = (long)(rindexOff - 0x80); foreach (var x in rindex) w.Write(x);
      ms.Position = (long)(probeOff - 0x80); foreach (var p in probes) { w.Write(p.Hash); w.Write(p.LineIndex); w.Write(p.PktLen); w.Write(p.Kind); w.Write((byte)0); }
    }
    uint tablesCrc = Crc.Of(tab, 0, tab.Length);
    string tmp = path + ".tmp";
    uint blobCrc = 0xFFFFFFFFu;
    using (var fs = new FileStream(tmp, FileMode.Create, FileAccess.ReadWrite, FileShare.None, 1 << 20)) {
      fs.Write(new byte[128], 0, 128); fs.Write(tab, 0, tab.Length);
      var zero = new byte[16]; ulong pos = 0;
      for (int i = 0; i < blobItems.Count; i++) {
        if (blobOffs[i] != pos) throw new Exception("blob layout");
        var it = blobItems[i]; fs.Write(it, 0, it.Length); blobCrc = Crc.Update(blobCrc, it, 0, it.Length);
        int pad = (int)(A16((ulong)it.Length) - (ulong)it.Length); if (pad > 0) { fs.Write(zero, 0, pad); blobCrc = Crc.Update(blobCrc, zero, 0, pad); }
        pos += A16((ulong)it.Length); }
      if (pos != blobSize) throw new Exception("blob size");
      blobCrc ^= 0xFFFFFFFFu;
      var h = new byte[128];
      using (var ms = new MemoryStream(h)) using (var w = new BinaryWriter(ms)) {
        w.Write(new byte[] { 0x56, 0x56, 0x50, 0x4B }); w.Write((ushort)1); w.Write((ushort)0); w.Write(128u); w.Write(0u);
        w.Write(archiveSize); w.Write((uint)guards.Count); w.Write((uint)ranges.Count); w.Write((uint)lines.Count); w.Write((uint)rindex.Count);
        w.Write(guardOff); w.Write(rangeOff); w.Write(lineOff); w.Write(rindexOff); w.Write(probeOff); w.Write((uint)probes.Count); w.Write(0u);
        w.Write(blobOff); w.Write(blobSize); w.Write(fileSize); w.Write((uint)DateTimeOffset.UtcNow.ToUnixTimeSeconds()); w.Write(tablesCrc); w.Write(blobCrc);
      }
      BitConverter.GetBytes(Crc.Of(h, 0, 0x7C)).CopyTo(h, 0x7C);
      fs.Position = 0; fs.Write(h, 0, 128); fs.Flush(true);
      if (fs.Length != (long)fileSize) throw new Exception("file size " + fs.Length + " != " + fileSize);
    }
    if (File.Exists(path)) File.Delete(path);
    File.Move(tmp, path);
  }

  // Section 3 validation. Returns null on success, else the PACK FAIL reason. checkBlob = verify_pack_blob.
  public static string Load(string path, bool checkBlob, out PackView v) {
    v = new PackView { Path = path };
    using (var fs = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read)) {
      long size = fs.Length; v.FileSize = size;
      if (size < 128) return "size < 128";
      var h = new byte[128]; Awc.ReadAt(fs, 0, h, 0, 128); v.H = h;
      if (h[0] != 0x56 || h[1] != 0x56 || h[2] != 0x50 || h[3] != 0x4B) return "magic";
      if (BitConverter.ToUInt16(h, 4) != 1) return "ver_major";
      if (BitConverter.ToUInt32(h, 8) != 128) return "header_size";
      v.HeaderCrc = BitConverter.ToUInt32(h, 0x7C); if (Crc.Of(h, 0, 0x7C) != v.HeaderCrc) return "header_crc32";
      v.ArchiveSize = BitConverter.ToUInt64(h, 0x10); v.GuardCount = BitConverter.ToUInt32(h, 0x18); v.RangeCount = BitConverter.ToUInt32(h, 0x1C); v.LineCount = BitConverter.ToUInt32(h, 0x20); v.RCount = BitConverter.ToUInt32(h, 0x24);
      v.GuardOff = BitConverter.ToUInt64(h, 0x28); v.RangeOff = BitConverter.ToUInt64(h, 0x30); v.LineOff = BitConverter.ToUInt64(h, 0x38); v.RIndexOff = BitConverter.ToUInt64(h, 0x40); v.ProbeOff = BitConverter.ToUInt64(h, 0x48);
      v.ProbeCount = BitConverter.ToUInt32(h, 0x50); v.BlobOff = BitConverter.ToUInt64(h, 0x58); v.BlobSize = BitConverter.ToUInt64(h, 0x60);
      ulong fsz = BitConverter.ToUInt64(h, 0x68); v.BuildTime = BitConverter.ToUInt32(h, 0x70); v.TablesCrc = BitConverter.ToUInt32(h, 0x74); v.BlobCrc = BitConverter.ToUInt32(h, 0x78);
      if (fsz != (ulong)size) return "file_size " + fsz + " actual " + size;
      if (v.BlobOff % 4096 != 0) return "blob_off align"; if (v.BlobSize % 16 != 0) return "blob_size align"; if (v.BlobOff + v.BlobSize != fsz) return "blob end";
      var secs = new[] { new { O = v.GuardOff, N = (ulong)v.GuardCount * 16 }, new { O = v.RangeOff, N = (ulong)v.RangeCount * 24 }, new { O = v.LineOff, N = (ulong)v.LineCount * 24 }, new { O = v.RIndexOff, N = (ulong)v.RCount * 4 }, new { O = v.ProbeOff, N = (ulong)v.ProbeCount * 16 } };
      ulong prevEnd = 0x80;
      foreach (var sct in secs) { if (sct.O % 16 != 0) return "table align"; if (sct.O < prevEnd) return "table order/overlap"; if (sct.O + sct.N > v.BlobOff) return "table past blob"; prevEnd = sct.O + sct.N; }
      if (v.GuardOff != 0x80) return "guard_off";
      var tab = new byte[v.BlobOff - 0x80]; Awc.ReadAt(fs, 0x80, tab, 0, tab.Length);
      if (Crc.Of(tab, 0, tab.Length) != v.TablesCrc) return "tables_crc32";
      Func<ulong, int> T = o => (int)(o - 0x80);
      v.Guards = new Guard[v.GuardCount]; for (int i = 0; i < v.GuardCount; i++) { int o = T(v.GuardOff) + 16 * i; v.Guards[i] = new Guard { Abs = BitConverter.ToUInt64(tab, o), Len = BitConverter.ToUInt32(tab, o + 8), Crc = BitConverter.ToUInt32(tab, o + 12) }; }
      v.Ranges = new RangeE[v.RangeCount]; for (int i = 0; i < v.RangeCount; i++) { int o = T(v.RangeOff) + 24 * i; v.Ranges[i] = new RangeE { Abs = BitConverter.ToUInt64(tab, o), Len = BitConverter.ToUInt32(tab, o + 8), CrcOrig = BitConverter.ToUInt32(tab, o + 12), LineIndex = BitConverter.ToUInt32(tab, o + 16), DataOff16 = BitConverter.ToUInt32(tab, o + 20) }; }
      v.Lines = new LineE[v.LineCount]; for (int i = 0; i < v.LineCount; i++) { int o = T(v.LineOff) + 24 * i; v.Lines[i] = new LineE { LineId = BitConverter.ToUInt32(tab, o), Stream = BitConverter.ToUInt32(tab, o + 4), AwcAbs = BitConverter.ToUInt64(tab, o + 8), RFirst = BitConverter.ToUInt32(tab, o + 16), RCount = BitConverter.ToUInt16(tab, o + 20), Flags = BitConverter.ToUInt16(tab, o + 22) }; }
      v.RIndex = new uint[v.RCount]; for (int i = 0; i < v.RCount; i++) v.RIndex[i] = BitConverter.ToUInt32(tab, T(v.RIndexOff) + 4 * i);
      v.Probes = new ProbeE[v.ProbeCount]; for (int i = 0; i < v.ProbeCount; i++) { int o = T(v.ProbeOff) + 16 * i; v.Probes[i] = new ProbeE { Hash = BitConverter.ToUInt64(tab, o), LineIndex = BitConverter.ToUInt32(tab, o + 8), PktLen = BitConverter.ToUInt16(tab, o + 12), Kind = tab[o + 14] }; }
      // zero gaps between sections
      ulong[] ends = { v.GuardOff + (ulong)v.GuardCount * 16, v.RangeOff + (ulong)v.RangeCount * 24, v.LineOff + (ulong)v.LineCount * 24, v.RIndexOff + (ulong)v.RCount * 4, v.ProbeOff + (ulong)v.ProbeCount * 16 };
      ulong[] nexts = { v.RangeOff, v.LineOff, v.RIndexOff, v.ProbeOff, v.BlobOff };
      for (int s = 0; s < 5; s++) for (ulong q = ends[s]; q < nexts[s]; q++) if (tab[T(q)] != 0) return "nonzero gap at 0x" + q.ToString("x");
      if (BitConverter.ToUInt32(h, 0x54) != 0) return "reserved0";
      // guard invariants
      for (int i = 0; i < v.GuardCount; i++) { var g = v.Guards[i]; if (g.Len < 1 || g.Len > 65536) return "guard len"; if (g.Abs + g.Len > v.ArchiveSize) return "guard past archive"; if (i > 0 && v.Guards[i - 1].Abs > g.Abs) return "guard order"; }
      // 2.3
      for (int i = 0; i < v.RangeCount; i++) { var r = v.Ranges[i];
        if (r.Len == 0) return "range len 0 #" + i;
        if (i + 1 < v.RangeCount && r.Abs + r.Len > v.Ranges[i + 1].Abs) return "range overlap #" + i;
        if (r.Abs + r.Len > v.ArchiveSize) return "range past archive #" + i;
        if ((ulong)r.DataOff16 * 16 + r.Len > v.BlobSize) return "range past blob #" + i;
        if (r.LineIndex >= v.LineCount) return "range line_index #" + i; }
      var shareLen = new Dictionary<uint, uint>();
      foreach (var r in v.Ranges) { uint l; if (shareLen.TryGetValue(r.DataOff16, out l)) { if (l != r.Len) return "shared data_off16 with different len"; } else shareLen[r.DataOff16] = r.Len; }
      // 2.4 / 2.5
      for (int i = 0; i < v.LineCount; i++) { var l = v.Lines[i];
        if ((ulong)l.RFirst + l.RCount > v.RCount) return "line rindex #" + i;
        if (i > 0) { var p = v.Lines[i - 1]; if (p.AwcAbs > l.AwcAbs || (p.AwcAbs == l.AwcAbs && p.Stream > l.Stream)) return "line order #" + i; } }
      foreach (var x in v.RIndex) if (x >= v.RangeCount) return "rindex value";
      foreach (var p in v.Probes) if (p.LineIndex >= v.LineCount) return "probe line_index";
      for (int i = 1; i < v.ProbeCount; i++) { var a = v.Probes[i - 1]; var b = v.Probes[i]; if (a.Hash > b.Hash || (a.Hash == b.Hash && (a.Kind > b.Kind || (a.Kind == b.Kind && a.LineIndex > b.LineIndex)))) return "probe order"; }
      if (checkBlob) {
        fs.Position = (long)v.BlobOff; var buf = new byte[1 << 20]; uint c = 0xFFFFFFFFu; ulong left = v.BlobSize;
        while (left > 0) { int n = fs.Read(buf, 0, (int)Math.Min((ulong)buf.Length, left)); if (n <= 0) return "blob short"; c = Crc.Update(c, buf, 0, n); left -= (ulong)n; }
        if ((c ^ 0xFFFFFFFFu) != v.BlobCrc) return "blob_crc32"; }
    }
    return null; }
  public static byte[] Blob(PackView v, RangeE r) {
    using (var fs = new FileStream(v.Path, FileMode.Open, FileAccess.Read, FileShare.Read)) return Awc.Read(fs, (long)v.BlobOff + (long)r.DataOff16 * 16, (int)r.Len); }
}

// ---------------- main ----------------
static class Program {
  static StreamWriter Log; static readonly object LogLock = new object();
  static void L(string s) { string line = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss.fff", C.Inv) + "  " + s; lock (LogLock) { Console.WriteLine(line); if (Log != null) { Log.WriteLine(line); Log.Flush(); } } }
  static string Arg(string[] a, string k, string def) { for (int i = 0; i + 1 < a.Length; i++) if (a[i] == k) return a[i + 1]; return def; }

  static int Main(string[] args) {
    try { Process.GetCurrentProcess().PriorityClass = ProcessPriorityClass.BelowNormal; } catch { }
    if (args.Length < 1) { Console.WriteLine("usage: buildpack build --out <pack> [--report <tsv>] [--log <log>] [--workers N] [--minage-sec 120] [--limit N]\n       buildpack verify --pack <pack> [--sample 50] [--report <tsv>] [--log <log>]"); return 2; }
    string mode = args[0];
    string outPath = Arg(args, "--out", Arg(args, "--pack", @"C:\VIctory\research\voice\inject\out\vicki-voice.pack"));
    string logPath = Arg(args, "--log", Path.ChangeExtension(outPath, mode == "verify" ? ".verify.log" : ".build.log"));
    Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(logPath)));
    Log = new StreamWriter(logPath, mode == "verify", new UTF8Encoding(false));
    try { return mode == "build" ? Build(args, outPath) : mode == "verify" ? Verify(args, outPath) : 2; }
    catch (Exception e) { L("FATAL " + e); return 1; }
    finally { Log.Dispose(); } }

  static Dictionary<string, long> AwcSizes() {
    var d = new Dictionary<string, long>();
    foreach (var ln in File.ReadLines(C.AwcCsv).Skip(1)) { var f = ln.Split(','); if (f.Length < 4) continue; string abs = f[2].Trim('"'); long sz; if (long.TryParse(f[3].Trim('"'), out sz)) d[abs] = sz; }
    return d; }
  static Dictionary<string, string> TsvStreams() { // key awc_abs_lineid -> stream text (first row); conflicting values marked
    var d = new Dictionary<string, string>(); var hdr = File.ReadLines(C.Tsv).First().Split('\t');
    int ia = Array.IndexOf(hdr, "awc_abs"), ii = Array.IndexOf(hdr, "line_id"), isx = Array.IndexOf(hdr, "stream");
    foreach (var ln in File.ReadLines(C.Tsv).Skip(1)) { var f = ln.Split('\t'); if (f.Length <= Math.Max(ia, Math.Max(ii, isx))) continue;
      string k = f[ia].ToLowerInvariant() + "_" + f[ii].ToLowerInvariant(); string old; if (!d.TryGetValue(k, out old)) d[k] = f[isx]; else if (old != f[isx] && !old.StartsWith("!")) d[k] = "!" + old + "|" + f[isx]; }
    return d; }

  static int Build(string[] args, string outPath) {
    var total = Stopwatch.StartNew();
    string report = Arg(args, "--report", Path.ChangeExtension(outPath, ".report.tsv"));
    int workers = int.Parse(Arg(args, "--workers", Math.Max(1, Environment.ProcessorCount - 2).ToString()));
    int minAge = int.Parse(Arg(args, "--minage-sec", "120")); int limit = int.Parse(Arg(args, "--limit", "0"));
    C.MaxAlignMs = double.Parse(Arg(args, "--max-align-ms", "10"), C.Inv); C.MinEnvCorr = double.Parse(Arg(args, "--min-env-corr", "0.6"), C.Inv);
    Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(outPath))); Directory.CreateDirectory(C.Tmp);
    L("BUILD start; out " + outPath + " workers " + workers + " minage " + minAge + "s limit " + limit);
    long archiveSize = new FileInfo(C.Rpf).Length; L("archive " + C.Rpf + " size " + archiveSize);
    var sizes = AwcSizes(); var streams = TsvStreams(); L("tables: awc-story000 " + sizes.Count + " AWCs, tsv " + streams.Count + " (awc,line) pairs");
    DateTime cut = DateTime.UtcNow.AddSeconds(-minAge);
    var re = new System.Text.RegularExpressions.Regex(@"^lucia_([0-9a-f]+)_([0-9a-f]{8})\.wav$");
    var files = new DirectoryInfo(C.Wavs).GetFiles("lucia_*.wav"); int young = 0;
    var jobs = new List<Job>(); var pre = new List<Result>(); var missing = new List<Result>(); var haveWav = new HashSet<string>();
    foreach (var fi in files.OrderBy(f => f.Name, StringComparer.Ordinal)) {
      var m0 = re.Match(fi.Name); if (m0.Success) haveWav.Add(m0.Groups[1].Value + "_" + m0.Groups[2].Value);
      if (fi.LastWriteTimeUtc >= cut) { young++;
        if (m0.Success) missing.Add(new Result { J = new Job { Wav = fi.FullName, AwcHex = m0.Groups[1].Value, IdHex = m0.Groups[2].Value }, Status = "missing", Reason = "wav younger than " + minAge + "s (still being written?)" });
        continue; }
      var j = new Job { Wav = fi.FullName }; var m = re.Match(fi.Name);
      if (!m.Success) { pre.Add(new Result { J = j, Reason = "bad file name" }); continue; }
      j.AwcHex = m.Groups[1].Value; j.IdHex = m.Groups[2].Value; j.AwcAbs = Convert.ToInt64(j.AwcHex, 16); j.Id = Convert.ToUInt32(j.IdHex, 16);
      string st; if (!streams.TryGetValue(j.AwcHex + "_" + j.IdHex, out st)) { pre.Add(new Result { J = j, Reason = "not in lines-lucia.tsv" }); continue; }
      j.StreamText = st; int sv; if (int.TryParse(st, NumberStyles.Integer, C.Inv, out sv)) j.Stream = sv;
      long sz; if (!sizes.TryGetValue(j.AwcHex, out sz)) { pre.Add(new Result { J = j, Reason = "awc not in awc-story000.csv" }); continue; }
      j.AwcSize = sz; if (j.AwcAbs + sz > archiveSize) { pre.Add(new Result { J = j, Reason = "awc past archive end" }); continue; }
      if ((j.Id & 0xE0000000u) != 0) { pre.Add(new Result { J = j, Reason = "line_id over 29 bits" }); continue; }
      jobs.Add(j); }
    int noWav = 0;
    foreach (var k in streams.Keys.OrderBy(x => x, StringComparer.Ordinal)) { if (haveWav.Contains(k)) continue; noWav++; int u = k.IndexOf('_');
      missing.Add(new Result { J = new Job { Wav = "lucia_" + k + ".wav", AwcHex = k.Substring(0, u), IdHex = k.Substring(u + 1), StreamText = streams[k] }, Status = "missing", Reason = "no converted wav" }); }
    if (limit > 0 && jobs.Count > limit) jobs = jobs.Take(limit).ToList();
    L("wavs " + files.Length + ", younger than " + minAge + "s (left alone) " + young + ", pre-skipped " + pre.Count + ", to process " + jobs.Count + "; tsv lines with no converted wav " + noWav);
    L(string.Format(C.Inv, "checks: gain > {0} dB, or > {1} dB with a peak cut beyond {2} dB -> skipped; timing offset > {3} ms (when envelope corr >= {4}) -> skipped{5}", C.MaxGainDb, C.SoftGainDb, C.MaxCutDb, C.MaxAlignMs, C.MinEnvCorr, C.MaxAlignMs > 0 ? "" : " (timing check off: report only)"));

    var hdrs = new ConcurrentDictionary<long, Lazy<AwcHdr>>();
    var allFs = new ConcurrentBag<FileStream>();
    var tfs = new ThreadLocal<FileStream>(() => { var f = new FileStream(C.Rpf, FileMode.Open, FileAccess.Read, FileShare.ReadWrite, 4096, FileOptions.RandomAccess); allFs.Add(f); return f; });
    var results = new ConcurrentBag<Result>(); int done = 0; int okc = 0; var swp = Stopwatch.StartNew();
    var po = new ParallelOptions { MaxDegreeOfParallelism = workers };
    // AWC headers are read once per AWC (cached); jobs are in file-name order, so lines of one AWC run together
    Parallel.ForEach(Partitioner.Create(jobs, EnumerablePartitionerOptions.NoBuffering), po, j => {
      var fs = tfs.Value;
      Func<long, AwcHdr> h = abs => hdrs.GetOrAdd(abs, a => new Lazy<AwcHdr>(() => Awc.Header(fs, a, j.AwcSize))).Value;
      var r = Line.Process(j, fs, h, C.Tmp);
      if (r.Ok) Interlocked.Increment(ref okc);
      results.Add(r); int d = Interlocked.Increment(ref done);
      if (d % 500 == 0 || d == jobs.Count) L(string.Format(C.Inv, "progress {0}/{1} ok {2} {3:F0}s ({4:F1} lines/s)", d, jobs.Count, okc, swp.Elapsed.TotalSeconds, d / Math.Max(swp.Elapsed.TotalSeconds, 0.001)));
    });
    foreach (var f in allFs) f.Dispose();
    double tProc = swp.Elapsed.TotalSeconds;
    var all = results.ToList(); var ok = all.Where(r => r.Ok).ToList();

    // ---- assemble ----
    var swa = Stopwatch.StartNew();
    var lines = ok.OrderBy(r => r.J.AwcAbs).ThenBy(r => (uint)(r.J.Stream < 0 ? 0 : r.J.Stream)).ThenBy(r => r.J.Id).ToList();
    // overlap guard (should never happen: one data chunk per stream)
    var byAbs = lines.OrderBy(r => r.RangeAbs).ToList(); var drop = new HashSet<Result>();
    for (int i = 1; i < byAbs.Count; i++) if (byAbs[i - 1].RangeAbs + byAbs[i - 1].Len > byAbs[i].RangeAbs) { drop.Add(byAbs[i]); byAbs[i].Ok = false; byAbs[i].Reason = "range overlaps another line"; }
    if (drop.Count > 0) { lines = lines.Where(r => !drop.Contains(r)).ToList(); byAbs = byAbs.Where(r => !drop.Contains(r)).ToList(); }
    var lineIndex = new Dictionary<Result, int>(); for (int i = 0; i < lines.Count; i++) lineIndex[lines[i]] = i;
    // blob with dedup of identical replacements
    var blobItems = new List<byte[]>(); var blobOffs = new List<ulong>(); var dedup = new Dictionary<string, int>(); var itemOf = new Dictionary<Result, int>(); var users = new List<int>(); ulong bpos = 0;
    foreach (var r in byAbs) { string key = r.Len + ":" + Crc.Fnv(r.Data).ToString("x16"); int it;
      if (dedup.TryGetValue(key, out it) && blobItems[it].SequenceEqual(r.Data)) { users[it]++; }
      else { it = blobItems.Count; dedup[key] = it; blobItems.Add(r.Data); blobOffs.Add(bpos); users.Add(1); bpos += ((ulong)r.Len + 15) & ~15UL; }
      itemOf[r] = it; }
    var ranges = new List<RangeE>(); var rangeIdxOf = new Dictionary<Result, int>();
    foreach (var r in byAbs) { rangeIdxOf[r] = ranges.Count; ranges.Add(new RangeE { Abs = (ulong)r.RangeAbs, Len = (uint)r.Len, CrcOrig = r.CrcOrig, LineIndex = (uint)lineIndex[r], DataOff16 = (uint)(blobOffs[itemOf[r]] / 16) }); }
    var lt = new List<LineE>(); var rindex = new List<uint>();
    foreach (var r in lines) { lt.Add(new LineE { LineId = r.J.Id, Stream = (uint)(r.J.Stream < 0 ? 0 : r.J.Stream), AwcAbs = (ulong)r.J.AwcAbs, RFirst = (uint)rindex.Count, RCount = 1, Flags = (ushort)(users[itemOf[r]] > 1 ? 1 : 0) }); rindex.Add((uint)rangeIdxOf[r]); }
    var probes = new List<ProbeE>();
    foreach (var r in lines) { uint li = (uint)lineIndex[r];
      foreach (var kind in new byte[] { 0, 1 }) { var pk = kind == 0 ? r.OrigPk : r.NewPk; int c = 0;
        foreach (var p in pk) { if (Awc.IsSilence(p)) continue; probes.Add(new ProbeE { Hash = Crc.Fnv(p), LineIndex = li, PktLen = (ushort)p.Length, Kind = kind }); if (++c == 4) break; } } }
    probes = probes.OrderBy(p => p.Hash).ThenBy(p => p.Kind).ThenBy(p => p.LineIndex).ToList();
    // guards
    var guards = new List<Guard>(); var gset = new HashSet<ulong>();
    using (var fs = new FileStream(C.Rpf, FileMode.Open, FileAccess.Read, FileShare.ReadWrite, 4096, FileOptions.RandomAccess)) {
      Action<ulong, uint> addG = (abs, len) => { if (gset.Contains(abs)) return; gset.Add(abs); var b = Awc.Read(fs, (long)abs, (int)len); guards.Add(new Guard { Abs = abs, Len = len, Crc = Crc.Of(b, 0, b.Length) }); };
      addG(0, (uint)Math.Min(4096L, archiveSize));
      if (ranges.Count > 0) for (int k = 0; k <= 30; k++) { int idx = (int)Math.Round(k * (ranges.Count - 1) / 30.0, MidpointRounding.AwayFromZero); var r = ranges[idx]; addG(r.Abs, Math.Min(4096u, r.Len)); }
      var rng = new Random(0x5656504B); ulong maxPage = (ulong)(archiveSize - 4096) / 4096;
      while (guards.Count < 64) { ulong pg = (ulong)(rng.NextDouble() * (maxPage + 1)); if (pg > maxPage) pg = maxPage; addG(pg * 4096, 4096); }
    }
    guards = guards.OrderBy(g => g.Abs).ToList();
    PackIO.Write(outPath, (ulong)archiveSize, guards, ranges, lt, rindex, probes, blobItems, blobOffs, bpos);
    double tAsm = swa.Elapsed.TotalSeconds;
    // ---- self-test (section 3) ----
    var swv = Stopwatch.StartNew(); PackView v; string fail = PackIO.Load(outPath, true, out v);
    L(fail == null ? string.Format(C.Inv, "SELFTEST pack valid (section 3 incl. blob crc) in {0:F1}s; id {1:x8}", swv.Elapsed.TotalSeconds, v.HeaderCrc) : "SELFTEST PACK FAIL " + fail);

    // ---- report ----
    var allRes = pre.Concat(all).OrderBy(r => Path.GetFileName(r.J.Wav), StringComparer.Ordinal).ToList();
    using (var w = new StreamWriter(report, false, new UTF8Encoding(false))) {
      w.WriteLine("wav\tawc_abs\tline_id\tstream_tsv\tstream_index\tstatus\treason\tpackets\tsilent\tsamples\tconv_samples48\tdata_abs\tdata_len\tgain_db\tpeak_scale_db\torig_active_dbfs\ttoc_diff\tshared\tms\talign_ms\tenv_corr\tenv_corr_lag0");
      Func<double, string, string> F = (x, f) => double.IsNaN(x) ? "" : x.ToString(f, C.Inv);
      foreach (var r in allRes.Concat(missing)) {
        string shared = r.Ok && itemOf.ContainsKey(r) && users[itemOf[r]] > 1 ? "1" : "0";
        w.WriteLine(string.Join("\t", new[] { Path.GetFileName(r.J.Wav), r.J.AwcHex ?? "", r.J.IdHex ?? "", r.J.StreamText, r.StreamIndex.ToString(), r.Status ?? (r.Ok ? "ok" : "skipped"), r.Reason,
          r.Packets.ToString(), r.Silent.ToString(), r.Smp.ToString(), r.ConvSmp48.ToString(), r.RangeAbs > 0 ? r.RangeAbs.ToString("x") : "", r.Len.ToString(),
          r.GainDb.ToString("F2", C.Inv), r.PeakScaleDb.ToString("F2", C.Inv), r.ActOrigDb.ToString("F1", C.Inv), r.TocMismatch.ToString(), shared, r.Ms.ToString(),
          F(r.AlignMs, "F1"), F(r.EnvCorr, "F3"), F(r.EnvCorr0, "F3") })); } }
    // ---- summary ----
    int nAll = allRes.Count, nOk = lines.Count;
    int nTsv = streams.Count, nYoungTsv = missing.Count(r => r.Reason.StartsWith("wav younger") && streams.ContainsKey(r.J.AwcHex + "_" + r.J.IdHex));
    L(string.Format(C.Inv, "RESULT lines considered {0}, ok {1}, skipped {2} ({3:F2}%)", nAll, nOk, nAll - nOk, 100.0 * (nAll - nOk) / Math.Max(1, nAll)));
    int nSkipTsv = allRes.Count(r => !r.Ok && r.J.AwcHex != null && streams.ContainsKey(r.J.AwcHex + "_" + r.J.IdHex));
    L(string.Format(C.Inv, "RESULT tsv lines {0}: in pack {1} ({2:F1}%), stay Lucia {3}: no converted wav {4}, wav too new {5}, skipped by checks {6}{7}",
      nTsv, nOk, 100.0 * nOk / Math.Max(1, nTsv), nTsv - nOk, noWav, nYoungTsv, nSkipTsv, limit > 0 ? ", not processed (--limit) " + (nTsv - nOk - noWav - nYoungTsv - nSkipTsv) : ""));
    foreach (var gr in allRes.Where(r => !r.Ok).GroupBy(r => ReasonClass(r.Reason)).OrderByDescending(g => g.Count())) L("  skip " + gr.Count() + "  " + gr.Key + "   e.g. " + Path.GetFileName(gr.First().J.Wav) + ": " + gr.First().Reason);
    var al = all.Where(r => !double.IsNaN(r.AlignMs)).ToList();
    if (al.Count > 0) L(string.Format(C.Inv, "timing: {0} lines measured; |offset| <= 2.5 ms {1}, <= 10 ms {2}, > 10 ms {3} (of which envelope corr < {4}: {5}, kept); envelope corr median {6:F2}",
      al.Count, al.Count(r => Math.Abs(r.AlignMs) <= 2.5), al.Count(r => Math.Abs(r.AlignMs) <= 10), al.Count(r => Math.Abs(r.AlignMs) > 10), C.MinEnvCorr, al.Count(r => Math.Abs(r.AlignMs) > 10 && r.EnvCorr < C.MinEnvCorr), Median(al.Select(r => r.EnvCorr))));
    int streamMatch = ok.Count(r => r.J.Stream == r.StreamIndex), streamNum = ok.Count(r => r.J.Stream >= 0);
    L("tsv stream column (decimal) equals AWC stream index for " + streamMatch + " of " + streamNum + " ok lines");
    L(string.Format(C.Inv, "gain dB: min {0:F1} median {1:F1} max {2:F1}; peak-limited lines {3} (median cut {4:F1} dB); lines with silence slots {5}; toc differs (bandwidth) in {6} lines",
      ok.Count > 0 ? ok.Min(r => r.GainDb) : 0, Median(ok.Select(r => r.GainDb)), ok.Count > 0 ? ok.Max(r => r.GainDb) : 0, ok.Count(r => r.PeakScaleDb < -0.001), Median(ok.Where(r => r.PeakScaleDb < -0.001).Select(r => r.PeakScaleDb)), ok.Count(r => r.Silent > 0), ok.Count(r => r.TocMismatch > 0)));
    L(string.Format(C.Inv, "PACK {0}: {1} bytes; lines {2} ranges {3} guards {4} probes {5} blob {6} bytes ({7} items, {8} lines share an item)", outPath, new FileInfo(outPath).Length, lt.Count, ranges.Count, guards.Count, probes.Count, bpos, blobItems.Count, lt.Count(x => (x.Flags & 1) != 0)));
    L(string.Format(C.Inv, "TIMES process {0:F1}s ({1:F2} lines/s, {2} workers), assemble+write {3:F1}s, total {4:F1}s; report {5}", tProc, jobs.Count / Math.Max(tProc, 0.001), workers, tAsm, total.Elapsed.TotalSeconds, report));
    return fail == null ? 0 : 1; }

  static string ReasonClass(string r) { if (r == null) return ""; int i = r.IndexOfAny(new[] { ':', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9' }); string s = i > 0 ? r.Substring(0, i).Trim() : r; return s.Length > 0 ? s : r; }
  static double Median(IEnumerable<double> xs) { var a = xs.OrderBy(x => x).ToArray(); return a.Length == 0 ? 0 : a[a.Length / 2]; }

  // ---------------- verify ----------------
  static int Verify(string[] args, string packPath) {
    var total = Stopwatch.StartNew(); int sample = int.Parse(Arg(args, "--sample", "50"));
    string report = Arg(args, "--report", Path.ChangeExtension(packPath, ".verify.tsv"));
    Directory.CreateDirectory(C.Tmp);
    L("VERIFY " + packPath + " sample " + sample);
    PackView v; string fail = PackIO.Load(packPath, true, out v);
    if (fail != null) { L("PACK FAIL " + fail); return 1; }
    L(string.Format(C.Inv, "PACK valid v1.0 id {0:x8} lines {1} ranges {2} guards {3} probes {4} blob {5} file {6}", v.HeaderCrc, v.LineCount, v.RangeCount, v.GuardCount, v.ProbeCount, v.BlobSize, v.FileSize));
    long archiveSize = new FileInfo(C.Rpf).Length; int bad = 0;
    L("archive size " + archiveSize + (archiveSize == (long)v.ArchiveSize ? " = header archive_size" : " != header " + v.ArchiveSize)); if (archiveSize != (long)v.ArchiveSize) bad++;
    var sizes = AwcSizes();
    using (var fs = new FileStream(C.Rpf, FileMode.Open, FileAccess.Read, FileShare.ReadWrite, 4096, FileOptions.RandomAccess)) {
      // guards
      int gok = 0; foreach (var g in v.Guards) { var b = Awc.Read(fs, (long)g.Abs, (int)g.Len); if (Crc.Of(b, 0, b.Length) == g.Crc) gok++; }
      L("GUARD " + gok + "/" + v.GuardCount + " CRC ok against story000.rpf"); if (gok != v.GuardCount) bad++;
      // every range: original chunk length per AWC header, and crc of original bytes
      var hdrs = new Dictionary<ulong, AwcHdr>(); int lenOk = 0, crcOk = 0, blobLenOk = 0; var swr = Stopwatch.StartNew();
      for (int i = 0; i < v.LineCount; i++) { var l = v.Lines[i]; var r = v.Ranges[v.RIndex[l.RFirst]];
        AwcHdr h; if (!hdrs.TryGetValue(l.AwcAbs, out h)) { long sz; sizes.TryGetValue(l.AwcAbs.ToString("x"), out sz); h = Awc.Header(fs, (long)l.AwcAbs, sz); hdrs[l.AwcAbs] = h; }
        Strm s; if (h.Err == null && h.ById.TryGetValue(l.LineId, out s) && s != null) { var d = s.Get(0x55);
          if (d != null && (ulong)l.AwcAbs + (ulong)d.Off == r.Abs && (uint)d.Size == r.Len) lenOk++; }
        var ob = Awc.Read(fs, (long)r.Abs, (int)r.Len); if (Crc.Of(ob, 0, ob.Length) == r.CrcOrig) crcOk++;
        if ((ulong)r.DataOff16 * 16 + r.Len <= v.BlobSize) blobLenOk++; }
      L(string.Format(C.Inv, "RANGES: {0}/{1} start and length equal the stream's original 0x55 chunk per the AWC header; {2}/{1} crc32_orig match the archive bytes; {3}/{1} replacement inside blob ({4:F1}s)", lenOk, v.LineCount, crcOk, blobLenOk, swr.Elapsed.TotalSeconds));
      if (lenOk != v.LineCount || crcOk != v.LineCount) bad++;
      // sample decode
      var rng = new Random(50); var idx = Enumerable.Range(0, (int)v.LineCount).OrderBy(x => rng.Next()).Take(sample).OrderBy(x => x).ToList();
      int pass = 0;
      using (var w = new StreamWriter(report, false, new UTF8Encoding(false))) {
        w.WriteLine("line_index\tawc_abs\tline_id\tlen_equal\tpkt_lengths_equal\tsamples_fmt\tdecoded_samples\tdur_s\tpeak_spliced\tactive_dbfs_spliced\tactive_dbfs_lucia\tactive_dbfs_conv_raw\tlevel_diff_db\tcorr_vs_conv\tcorr_vs_lucia\tpass\tnote");
        foreach (int li in idx) {
          var l = v.Lines[li]; var r = v.Ranges[v.RIndex[l.RFirst]]; string note = ""; string tg = "v_" + l.AwcAbs.ToString("x") + "_" + l.LineId.ToString("x8");
          var h = hdrs[l.AwcAbs]; Strm s = h.ById[l.LineId]; var fch = s.Get(0x76); var dch = s.Get(0x55);
          var fmt = Awc.Read(fs, (long)l.AwcAbs + fch.Off, fch.Size); int smp = (int)BitConverter.ToUInt32(fmt, 0);
          // the spliced AWC view: original chunk bytes with the pack's bytes copied over [abs, abs+len)
          var orig = Awc.Read(fs, (long)l.AwcAbs + dch.Off, dch.Size); var spliced = (byte[])orig.Clone();
          var rep = PackIO.Blob(v, r); long rel = (long)r.Abs - ((long)l.AwcAbs + dch.Off); Array.Copy(rep, 0, spliced, rel, rep.Length);
          bool lenEq = rep.Length == orig.Length && rel == 0;
          var p1 = new List<int>(); var p2 = new List<int>(); string e1, e2; var po = Awc.Packets(orig, 0, orig.Length, p1, out e1); var ps = Awc.Packets(spliced, 0, spliced.Length, p2, out e2);
          bool pktEq = po != null && ps != null && po.Count == ps.Count && p1.SequenceEqual(p2) && po.Zip(ps, (a, b) => a.Length == b.Length).All(x => x);
          string fo = Path.Combine(C.Tmp, tg + "-o.ogg"), fsp = Path.Combine(C.Tmp, tg + "-s.ogg"), ro = Path.Combine(C.Tmp, tg + "-o.raw"), rs = Path.Combine(C.Tmp, tg + "-s.raw"), rc = Path.Combine(C.Tmp, tg + "-c.raw");
          string wav = Path.Combine(C.Wavs, "lucia_" + l.AwcAbs.ToString("x") + "_" + l.LineId.ToString("x8") + ".wav");
          double dur = 0, pk = 0, aS = 0, aL = 0, aC = 0, cC = 0, cL = 0; int dec = 0; bool okLine = false;
          try {
            Au.WriteOgg(po, fo); Au.WriteOgg(ps, fsp);
            string t = (smp / 48000.0).ToString("F6", C.Inv);
            string e = Au.Ffmpeg("-threads 1 -i \"" + fsp + "\" -i \"" + fo + "\" -i \"" + wav + "\" -map 0:a -ac 1 -ar 48000 -t " + t + " -f f32le \"" + rs + "\" -map 1:a -ac 1 -ar 48000 -t " + t + " -f f32le \"" + ro + "\" -map 2:a -ac 1 -ar 48000 -f f32le \"" + rc + "\"");
            if (e != null) note = e;
            else {
              var xs = Au.ReadRawF32(rs); var xo = Au.ReadRawF32(ro); var xc = Au.ReadRawF32(rc); dec = xs.Length; dur = dec / 48000.0;
              var act = po.Select(p => !Awc.IsSilence(p)).ToArray();
              var xcg = new float[smp]; Array.Copy(xc, xcg, Math.Min(xc.Length, smp)); for (int k = 0; k < act.Length; k++) if (!act[k] && k * 960 < smp) Array.Clear(xcg, k * 960, Math.Max(0, Math.Min(960, smp - k * 960)));
              pk = Au.Peak(xs, smp); aS = Au.Db(Au.Rms(xs, act, smp)); aL = Au.Db(Au.Rms(xo, act, smp)); aC = Au.Db(Au.Rms(xcg, act, smp));
              cC = Au.Corr(xs, xcg, smp); cL = Au.Corr(xs, xo, smp);
              okLine = lenEq && pktEq && dec == smp && pk <= 0.85 && (Math.Abs(aS - aL) <= 1.0 || (aS - aL < 0 && aS - aL > -8 && pk >= 0.70)) && cC >= 0.5 && cC > Math.Abs(cL) + 0.2;
            }
          } finally { foreach (var f in new[] { fo, fsp, ro, rs, rc }) { try { File.Delete(f); } catch { } } }
          if (okLine) pass++;
          w.WriteLine(string.Join("\t", new[] { li.ToString(), l.AwcAbs.ToString("x"), l.LineId.ToString("x8"), lenEq ? "1" : "0", pktEq ? "1" : "0", smp.ToString(), dec.ToString(), dur.ToString("F3", C.Inv), pk.ToString("F3", C.Inv),
            aS.ToString("F1", C.Inv), aL.ToString("F1", C.Inv), aC.ToString("F1", C.Inv), (aS - aL).ToString("F2", C.Inv), cC.ToString("F3", C.Inv), cL.ToString("F3", C.Inv), okLine ? "1" : "0", note }));
        } }
      L("SAMPLE " + pass + "/" + idx.Count + " pass (len equal, packet lengths equal, decoded samples == format samples, peak <= 0.85 after the codec, active level within 1 dB of Lucia or lower only because the 0.79 peak cap bit (decoded peak >= 0.70, cut < 8 dB), corr vs converted >= 0.5 and > |corr vs Lucia| + 0.2); details " + report);
      if (pass != idx.Count) bad++;
    }
    L(string.Format(C.Inv, "VERIFY done in {0:F1}s; {1}", total.Elapsed.TotalSeconds, bad == 0 ? "ALL CHECKS PASS" : bad + " check group(s) failed"));
    return bad == 0 ? 0 : 1; }
}
