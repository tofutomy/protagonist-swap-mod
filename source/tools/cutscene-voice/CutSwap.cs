// CutSwap.cs - stage B of the private cutscene voice run (personal use only).
// For each scene in D:\VIctory-dev\cutvoice-work with stage A done: read its AWC from story000.rpf (READ ONLY),
// decode each touched channel (ffmpeg, as cutx did), check that stage A's .orig.raw spans equal that decode sample for
// sample, overlay the .new.raw spans, and swap in re-encoded Opus packets of the same length for the packets under each
// window (Swap.Do: 5 warm-up packets, input 120 samples ahead for the encoder delay, 3-byte silence packets kept).
// Writes <scene>\swap.bin (ranges: u64 abs, u32 len, u32 chan, u32 crc32 of the ORIGINAL bytes, then the new bytes),
// swap.log and _swap.done. QA per window: SNR of the decoded result against the wanted signal.
// Build: csc /optimize+ /platform:x64 CutSwap.cs ..\format\Swap.cs ..\format\Probe.cs ..\format\RoundTrip.cs ..\..\inject\cutx\Cx.cs
// Usage: CutSwap.exe <story000.rpf> <workRoot> <ffmpeg.exe> <k> <n> [scene ...]
using System; using System.IO; using System.Collections.Generic; using System.Text; using System.Linq;
public static class CutSwap {
  static System.Globalization.CultureInfo Inv = System.Globalization.CultureInfo.InvariantCulture;
  static uint[] T = MakeT();
  static uint[] MakeT() { var t = new uint[256]; for (uint i = 0; i < 256; i++) { uint c = i; for (int k = 0; k < 8; k++) c = (c & 1) != 0 ? 0xEDB88320u ^ (c >> 1) : c >> 1; t[i] = c; } return t; }
  static uint Crc(byte[] b, long o, int n) { uint c = 0xFFFFFFFFu; for (long i = o; i < o + n; i++) c = T[(c ^ b[i]) & 0xFF] ^ (c >> 8); return c ^ 0xFFFFFFFFu; }
  static short[] Raw(string p) { var b = File.ReadAllBytes(p); var s = new short[b.Length / 2]; Buffer.BlockCopy(b, 0, s, 0, s.Length * 2); return s; }
  static double Snr(short[] r, short[] t, long a, long b) { double e = 0, s = 0; for (long i = a; i < b && i < r.Length && i < t.Length; i++) { double d = (double)r[i] - t[i]; e += d * d; s += (double)r[i] * r[i]; } return 10 * Math.Log10((s + 1) / (e + 1)); }
  public static int Main(string[] args) {
    if (Crc(Encoding.ASCII.GetBytes("123456789"), 0, 9) != 0xCBF43926u) { Console.WriteLine("crc self-test failed"); return 2; }
    string rpf = args[0], root = args[1]; RT.FF = args[2]; int K = int.Parse(args[3]), N = int.Parse(args[4]); var only = new HashSet<string>(args.Skip(5));
    var scenes = Directory.GetDirectories(root).Select(Path.GetFileName).Where(s => s.Length == 9 && File.Exists(Path.Combine(root, s, "_done.txt"))).OrderBy(s => s).ToList();
    if (only.Count > 0) scenes = scenes.Where(only.Contains).ToList();
    scenes = scenes.Where((s, i) => i % N == K).ToList();
    var glog = new StreamWriter(Path.Combine(root, "stageB-" + K + ".log"), true) { AutoFlush = true };
    foreach (var sc in scenes) {
      string od = Path.Combine(root, sc);
      if (File.Exists(Path.Combine(od, "_swap.done"))) continue;
      var sw = System.Diagnostics.Stopwatch.StartNew(); var log = new StringBuilder();
      RT.Tmp = Path.Combine(root, "_btmp" + K, sc); Directory.CreateDirectory(RT.Tmp);
      int okW = 0, badW = 0, skipW = 0; long bytes = 0; var outR = new List<Tuple<long, int, int>>();
      try {
        long abs = Convert.ToInt64(sc, 16);
        var a = Cx.Head(Cx.Read(rpf, abs, 0x1000)); if (a.Err != null) throw new Exception(a.Err);
        var awc = Cx.Read(rpf, abs, a.Need); var bl = Probe.Blocks(awc, a); var pk = RT.Packets(awc, a, bl);
        var mod = (byte[])awc.Clone();
        var rows = File.ReadAllLines(Path.Combine(od, "win.tsv")).Skip(1).Select(l => l.Split('\t')).ToList();
        foreach (var grp in rows.GroupBy(r => int.Parse(r[0]))) {
          int c = grp.Key; var cont = RT.DecodeKept(pk, bl, c, "c" + c); var src = (short[])cont.Clone(); var wins = new List<long[]>();
          foreach (var r in grp) {
            if (r[4] != "ok") { skipW++; continue; }
            long A = long.Parse(r[2]), B = long.Parse(r[3]); string bp = Path.Combine(od, "ch" + c + "_" + A);
            var orig = Raw(bp + ".orig.raw"); var nw = Raw(bp + ".new.raw"); int mism = 0;
            for (int i = 0; i < orig.Length; i++) if (A + i >= cont.Length || cont[A + i] != orig[i]) mism++;
            if (mism > 0 || nw.Length != B - A) { log.AppendLine(string.Format("ch{0} win [{1},{2}) DROPPED: decode differs from stage A input in {3} samples (len new {4})", c, A, B, mism, nw.Length)); badW++; continue; }
            Array.Copy(nw, 0, src, A, nw.Length); wins.Add(new long[] { A, B });
          }
          foreach (var w in wins) {
            List<long[]> rg; var sb = new StringBuilder();
            try { mod = Swap.Do(mod, a, bl, c, src, w[0], w[1], 5, 120, sb, out rg); foreach (var x in rg) outR.Add(Tuple.Create(x[0], (int)x[1], c)); okW++; log.Append("ch" + c + " win [" + w[0] + "," + w[1] + ")\n" + sb); }
            catch (Exception e) { badW++; log.AppendLine("ch" + c + " win [" + w[0] + "," + w[1] + ") DROPPED: " + e.Message); }
          }
          // QA: decode the modified channel, compare with the wanted signal inside each window
          var pk2 = RT.Packets(mod, a, bl); var dec = RT.DecodeKept(pk2, bl, c, "m" + c);
          foreach (var w in wins) log.AppendLine(string.Format(Inv, "QA ch{0} [{1},{2}) SNR vs wanted {3:F1} dB, vs original {4:F1} dB", c, w[0], w[1], Snr(src, dec, w[0], w[1]), Snr(cont, dec, w[0], w[1])));
        }
        // differing bytes must all be inside the reported ranges
        long outside = 0; var inR = new bool[awc.Length]; foreach (var r in outR) for (long i = r.Item1; i < r.Item1 + r.Item2; i++) inR[i] = true;
        for (long i = 0; i < awc.Length; i++) if (awc[i] != mod[i] && !inR[i]) outside++;
        if (outside != 0) throw new Exception("bytes changed outside ranges: " + outside);
        // merge overlapping/touching ranges of the same file region (any channel: they never overlap across channels)
        var merged = new List<long[]>(); foreach (var r in outR.OrderBy(r => r.Item1)) { if (merged.Count > 0 && r.Item1 <= merged.Last()[1]) { merged.Last()[1] = Math.Max(merged.Last()[1], r.Item1 + r.Item2); } else merged.Add(new long[] { r.Item1, r.Item1 + r.Item2, r.Item3 }); }
        using (var f = new BinaryWriter(File.Create(Path.Combine(od, "swap.bin.part")))) {
          foreach (var m in merged) { int n = (int)(m[1] - m[0]); f.Write(abs + m[0]); f.Write(n); f.Write((int)m[2]); f.Write(Crc(awc, m[0], n)); f.Write(mod, (int)m[0], n); bytes += n; } }
        string bin = Path.Combine(od, "swap.bin"); if (File.Exists(bin)) File.Delete(bin); File.Move(bin + ".part", bin);
        log.AppendLine(string.Format("RESULT windows ok {0} dropped {1} skipped {2}; ranges {3} bytes {4}; {5:F1} s", okW, badW, skipW, merged.Count, bytes, sw.Elapsed.TotalSeconds));
        File.WriteAllText(Path.Combine(od, "swap.log"), log.ToString());
        File.WriteAllText(Path.Combine(od, "_swap.done"), string.Format("ok {0} dropped {1} ranges {2} bytes {3}\n", okW, badW, merged.Count, bytes));
        glog.WriteLine(DateTime.Now.ToString("HH:mm:ss") + " " + sc + string.Format(" ok {0} dropped {1} skipped {2} ranges {3} bytes {4} {5:F1}s", okW, badW, skipW, merged.Count, bytes, sw.Elapsed.TotalSeconds));
      } catch (Exception e) {
        log.AppendLine("SCENE FAILED: " + e); File.WriteAllText(Path.Combine(od, "swap.log"), log.ToString());
        glog.WriteLine(DateTime.Now.ToString("HH:mm:ss") + " " + sc + " FAILED " + e.Message);
      }
      try { Directory.Delete(RT.Tmp, true); } catch { }
    }
    glog.WriteLine("WORKER " + K + " DONE"); return 0;
  }
}
