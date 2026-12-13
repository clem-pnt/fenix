"""Recolor default avatars: background -> warm palette, keeping the white bird (alpha recovered from the red channel)."""
import zlib,struct,sys
PAL=[(0xe7,0x6f,0x51),(0xe9,0xa0,0x3b),(0xc2,0x5b,0x3f),(0xd6,0x45,0x7a),(0x6f,0x9a,0x7a),(0x2f,0x8f,0x9d)]
def dec(p):
    d=open(p,'rb').read();i=8;idat=b'';
    while i<len(d):
        n,t=struct.unpack('>I4s',d[i:i+8])
        if t==b'IHDR':w,h=struct.unpack('>II',d[i+8:i+16])
        if t==b'IDAT':idat+=d[i+8:i+8+n]
        i+=12+n
    r=zlib.decompress(idat);s=w*3;rows=[];prev=bytearray(s);o=0
    for _ in range(h):
        f=r[o];line=bytearray(r[o+1:o+1+s]);o+=1+s
        for x in range(s):
            a=line[x-3] if x>=3 else 0;b=prev[x];c=prev[x-3] if x>=3 else 0
            if f==1:line[x]=(line[x]+a)&255
            elif f==2:line[x]=(line[x]+b)&255
            elif f==3:line[x]=(line[x]+((a+b)>>1))&255
            elif f==4:
                pa=abs(b-c);pb=abs(a-c);pc=abs(a+b-2*c)
                pr=a if pa<=pb and pa<=pc else (b if pb<=pc else c)
                line[x]=(line[x]+pr)&255
        rows.append(line);prev=line
    return w,h,rows
def enc(w,h,rows,p):
    raw=b''.join(b'\0'+bytes(r) for r in rows)
    def ch(t,b):
        c=struct.pack('>I',len(b))+t+b;return c+struct.pack('>I',zlib.crc32(t+b))
    open(p,'wb').write(b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+ch(b'IDAT',zlib.compress(raw,9))+ch(b'IEND',b''))
src,dst=sys.argv[1],sys.argv[2]
for k in range(6):
    w,h,rows=dec(f'{src}/default-avatar-{k}.png')
    bg=tuple(rows[0][0:3]);new=PAL[k];out=[]
    # alpha per pixel from the channel where bg is furthest from 255
    ch=max(range(3),key=lambda c:255-bg[c]);den=255-bg[ch]
    for r in rows:
        o=bytearray(len(r))
        for x in range(0,len(r),3):
            a=(r[x+ch]-bg[ch])/den;a=1-a if False else a
            a=min(1,max(0,a))
            for c in range(3):o[x+c]=round(new[c]*(1-a)+255*a)
        out.append(o)
    enc(w,h,out,f'{dst}/{k}.png')
