#!/usr/bin/env python3
"""Makes the sounds for the test: plain, and packed as ADPCM in one and two channels."""
import json
import math,struct
IX=[-1,-1,-1,-1,2,4,6,8]*2
ST=[7,8,9,10,11,12,13,14,16,17,19,21,23,25,28,31,34,37,41,45,50,55,60,66,73,80,88,97,107,118,130,143,157,173,190,209,230,253,279,307,337,371,408,449,494,544,598,658,724,796,876,963,1060,1166,1282,1411,1552,1707,1878,2066,2272,2499,2749,3024,3327,3660,4026,4428,4871,5358,5894,6484,7132,7845,8630,9493,10442,11487,12635,13899,15289,16818,18500,20350,22385,24623,27086,29794,32767]
def step(p,i,n):
    s=ST[i]; d=s>>3
    if n&1:d+=s>>2
    if n&2:d+=s>>1
    if n&4:d+=s
    p=max(-32768,min(32767,p-d if n&8 else p+d)); return p,max(0,min(88,i+IX[n]))
def enc(p,i,v):
    return min(range(16),key=lambda n:abs(step(p,i,n)[0]-v))
def make(ch,n,path):
    src=[[int(12000*math.sin(k*.05)+3000*math.sin(k*.31)) for k in range(n)],[int(9000*math.sin(k*.023)) for k in range(n)]][:ch]
    BA=512*ch; per=(BA//ch-4)*2+1; out=b''; dec=[[] for _ in range(ch)]; idx=[0]*ch
    for b in range(0,n-per+1,per):
        P=[src[c][b] for c in range(ch)]; hd=b''; nib=[[] for _ in range(ch)]
        for c in range(ch): hd+=struct.pack('<hBB',P[c],idx[c],0); dec[c].append(P[c])
        for k in range(1,per):
            for c in range(ch): q=enc(P[c],idx[c],src[c][b+k]); nib[c].append(q); P[c],idx[c]=step(P[c],idx[c],q); dec[c].append(P[c])
        body=b''
        for g in range(0,per-1,8):
            for c in range(ch): z=nib[c][g:g+8]; body+=bytes(z[j]|z[j+1]<<4 for j in range(0,8,2))
        out+=hd+body
    fmt=struct.pack('<HHIIHHHH',0x11,ch,44100,44100*BA//per,BA,4,2,per); fact=struct.pack('<I',len(dec[0]))
    riff=b'WAVEfmt '+struct.pack('<I',len(fmt))+fmt+b'fact'+struct.pack('<I',4)+fact+b'data'+struct.pack('<I',len(out))+out
    open(path,'wb').write(b'RIFF'+struct.pack('<I',len(riff))+riff); return dec,per,BA
if __name__ == '__main__':
    from pathlib import Path; import wave
    here = Path(__file__).resolve().parent / 'Source' / 'sounds'; here.mkdir(parents=True, exist_ok=True); want = {}
    for name, ch in (('packed', 1), ('both', 2)): want[name] = make(ch, 20000, here / (name + '.wav'))[0]
    tone = [int(12000 * math.sin(k * .05)) for k in range(11025)]; w = wave.open(str(here / 'tone.wav'), 'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(22050); w.writeframes(struct.pack('<11025h', *tone)); w.close(); want['tone'] = [tone]
    json.dump(want, open(Path(__file__).resolve().parent / 'sounds.json', 'w'))
