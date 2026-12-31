import numpy as np,cv2
rng=np.random.default_rng(11);H,W=1024,2048
im=np.zeros((H,W,3),'f4');v=np.linspace(1,-1,H)[:,None]
im+=np.exp(-((v)/.35)**2)[...,None]*np.array([.10,.045,.13])+np.clip(v,0,1)[...,None]*np.array([.012,.018,.045])
C=[(1,.05,.32),(.03,.75,1),(1,.38,.06),(.45,.12,1),(.9,.95,1),(.05,1,.7)]
for layer in range(3):
    x=0
    while x<W:
        w=int(rng.uniform(40,130));top=int(H/2-rng.uniform(60,330)*(1-.2*layer));cv2.rectangle(im,(x,top),(x+w,H),[(.006,.008,.016),(.01,.01,.02),(.014,.016,.028)][layer],-1)
        for yy in range(top+8,H//2+60,11):
            for xx in range(x+5,x+w-6,9):
                if rng.random()<.33: cv2.rectangle(im,(xx,yy),(xx+4,yy+5),[float(c) for c in np.array([(1,.72,.38),(.6,.8,1),(1,.5,.7)][rng.integers(3)])*rng.uniform(.4,2.2)],-1)
        x+=w+int(rng.uniform(0,30))
for _ in range(46):
    c=np.array(C[rng.integers(len(C))])*rng.uniform(5,17);x,y=int(rng.uniform(0,W)),int(H/2+rng.uniform(-250,70));w,h=(int(rng.uniform(12,34)),int(rng.uniform(70,190))) if rng.random()<.6 else (int(rng.uniform(60,180)),int(rng.uniform(16,46)))
    cv2.rectangle(im,(x,y),(x+w,y+h),[float(q) for q in c],-1)
low=im[H//2:][::1];im[H//2+70:]=cv2.GaussianBlur(cv2.flip(im[:H//2-70],0),(0,0),9,sigmaY=40)*.45
im=im+cv2.GaussianBlur(im,(0,0),28)*.5
cv2.imwrite('g/city.hdr',im[...,::-1])
cv2.imwrite('g/city.png',(np.clip(im,0,1)**.45*255)[...,::-1])
