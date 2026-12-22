# textall.py - English text tables -> en-all.tsv (entry, index, key, text). Fixes TextRes.cs: the slot's string index is
# little-endian from +11 (not a big-endian u24 at +9, which wrapped at 255 and lost 43% of the strings).
import struct,glob,os
n=bad=0; out=open(r'D:\VIctory-dev\subs\en-all.tsv','w',encoding='utf-8',newline='\n'); out.write('entry\tindex\tkey\ttext\n')
for f in sorted(glob.glob(r'D:\VIctory-dev\subs\raw\*.bin')):
    b=open(f,'rb').read()
    if b[0x10:0x14]!=b'0DRP': continue
    P=lambda o:struct.unpack_from('<Q',b,o)[0]-0x50000000
    d=P(0x38); D={}
    for i in range(struct.unpack_from('<I',b,0x48)[0]): t,s=struct.unpack_from('<II',b,d+16*i); D[t]=(s,P(d+16*i+8))
    S=[]
    for i in range(D[0xa8478889][0]//16):
        s=D[0x10][1]+(struct.unpack_from('<I',b,D[0xa8478889][1]+16*i+10)[0]>>4); S.append(b[s:b.index(b'\0',s)].decode('utf-8','replace'))
    R=[]
    for g in range(D[0x101][0]//0x110):
        go=D[0x101][1]+g*0x110
        for k in range(16):
            if b[go+k]&0x80: continue
            so=go+16+16*k; R.append((struct.unpack_from('<H',b,so+11)[0],struct.unpack_from('<I',b,so)[0]))
    R.sort(); bad+=len({r[0] for r in R if r[0]<len(S)})!=len(S)
    for i,key in R:
        if i<len(S): n+=1; out.write('%s\t%d\t%08x\t%s\n'%(os.path.basename(f)[:-4],i,key,S[i].replace('\t',' ').replace('\n',' ').replace('\r',' ')))
out.close(); print('strings',n,'tables with unreached strings',bad)
