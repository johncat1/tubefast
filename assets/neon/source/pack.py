import json,math,struct,io,numpy as np,cv2,sys,os
from PIL import Image
import OpenEXR
def rd(p):
    c=OpenEXR.File(p).channels();v=list(c)[0]
    return np.array(c[v].pixels).astype('f4') if len(c)==1 else np.stack([c[k].pixels for k in 'RGBA'],-1).astype('f4')
yaw,pit=math.radians(-19),math.radians(-13);PX=440/1.5
d=np.array([math.sin(yaw)*math.cos(pit),math.sin(pit),math.cos(yaw)*math.cos(pit)]);xx=np.cross([0,1,0],d);xx/=np.linalg.norm(xx);yy=np.cross(d,xx)
SX,SY,CAP=PX*xx[0],-PX*yy[0],PX*yy[1];K=SY/SX;OUT=150;S=OUT/CAP
ADV=json.load(open('g/adv.json'));recs=[]
def enc(im,q):
    b=io.BytesIO();im.save(b,'WEBP',quality=q,method=6);return b.getvalue()
def layer(n):
    a,b=rd(f'g/{n}_a.exr').copy(),rd(f'g/{n}_b.exr');lm=a[...,:3].mean(-1,keepdims=True);a[...,:3]=a[...,:3]*.60/(1+.55*lm)*np.array([.95,.86,1.12],'f4');L=b[...,:3].mean(-1);L=np.minimum(L*2.1/(1+L/1.5),3.2)
    if n=='rail':a[...,:3]*=.5
    M=np.float32([[1,0,0],[-K,1,K*220+0]]);return cv2.warpAffine(a,M,(440,440)),cv2.warpAffine(L,M,(440,440))
def add(ch,a,l,ox,oy,adv):
    al=a[...,3:].clip(0,1);col=(a[...,:3]/np.maximum(al,1e-3)).clip(0,1)**(1/2.2)
    A=enc(Image.fromarray((np.concatenate([col,al],-1)*255+.5).astype('u1'),'RGBA'),86);B=enc(Image.fromarray((np.sqrt((l/3.2).clip(0,1))*255+.5).astype('u1')).convert('RGB'),84)
    recs.append(struct.pack('<IfffHHII',ord(ch),adv,ox,oy,a.shape[1],a.shape[0],len(A),len(B))+A+B)
px0=220-.36*SX;py0=220+.5*CAP-.36*SY+K*220-K*px0
for ch in sorted(ADV):
    if ch in '.,':continue
    a,l=layer(ch);m=a[...,3]>.02;ys,xs=np.nonzero(m);x0,x1,y0,y1=max(xs.min()-2,0),min(xs.max()+3,440),max(ys.min()-2,0),min(ys.max()+3,440)
    w,h=round((x1-x0)*S),round((y1-y0)*S);A=cv2.resize(a[y0:y1,x0:x1],(w,h),interpolation=cv2.INTER_AREA);L=cv2.resize(l[y0:y1,x0:x1],(w,h),interpolation=cv2.INTER_AREA);add(ch,A,L,(x0-px0)/CAP,(y0-py0)/CAP,ADV[ch])
a,l=layer('rail');xl=px0;per=1.5*SX
ys=np.nonzero(a[...,3].max(1)>.02)[0];y0,y1=ys.min()-1,ys.max()+2;w,h=round(per*S),round((y1-y0)*S)
tx=(np.arange(440)-xl)%per;T=np.zeros((y1-y0,int(np.ceil(per)),4),'f4')
src=(np.arange(w)+.5)/w*per+xl;src=np.where(src>438,src-per,src);mx=np.repeat(src[None].astype('f4'),h,0);my=np.repeat(((np.arange(h)+.5)/h*(y1-y0)+y0-.5)[:,None].astype('f4'),w,1);R=cv2.remap(cv2.GaussianBlur(a,(0,0),.7),mx-.5,my,cv2.INTER_LINEAR)
add('_',R,np.zeros((h,w),'f4'),0,(y0-py0)/CAP,1.5)
out=sys.argv[1];open(out,'wb').write(struct.pack('<I',len(recs))+b''.join(recs));print(len(recs),os.path.getsize(out),K,SX/CAP)
json.dump(dict(step=SX/CAP),open('g/step.json','w'))
