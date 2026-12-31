import bpy,sys,math,numpy as np
from mathutils import Vector
from fontTools.ttLib import TTFont
from fontTools.pens.recordingPen import DecomposingRecordingPen
from shapely.geometry import Polygon,MultiPolygon,LineString,Point
from shapely.ops import unary_union
import shapely.affinity as af
FT=TTFont('../../fonts/big-shoulders-display-latin-800.ttf');GS=FT.getGlyphSet();CM=FT.getBestCmap();UPM=FT['head'].unitsPerEm;CAPH=FT['OS/2'].sCapHeight/UPM
SPP=int(sys.argv[2]) if len(sys.argv)>2 else 96
RES=440;SPAN=1.5;DEP=.20
def outline(ch):
    p=DecomposingRecordingPen(GS);GS[CM[ord(ch)]].draw(p);loops=[];cur=[]
    for op,a in p.value:
        if op=='moveTo':cur=[a[0]]
        elif op=='lineTo':cur.append(a[0])
        elif op=='qCurveTo':
            pts=list(a);s=cur[-1]
            for i in range(len(pts)-1):
                c=pts[i];e=pts[i+1] if i==len(pts)-2 else ((pts[i][0]+pts[i+1][0])/2,(pts[i][1]+pts[i+1][1])/2)
                for k in range(1,13):
                    t=k/12;cur.append(((1-t)**2*s[0]+2*t*(1-t)*c[0]+t*t*e[0],(1-t)**2*s[1]+2*t*(1-t)*c[1]+t*t*e[1]))
                s=e
        elif op=='curveTo':
            s=cur[-1];b,c,e=a
            for k in range(1,17):
                t=k/16;cur.append(tuple((1-t)**3*s[j]+3*t*(1-t)**2*b[j]+3*t*t*(1-t)*c[j]+t**3*e[j] for j in(0,1)))
        elif op in('closePath','endPath'):loops.append([(x/UPM/CAPH,y/UPM/CAPH) for x,y in cur])
    g=None
    for l in loops:
        q=Polygon(l).buffer(0);g=q if g is None else g.symmetric_difference(q)
    return g,GS[CM[ord(ch)]].width/UPM/CAPH
def polys(g): return [g] if isinstance(g,Polygon) else [q for q in getattr(g,'geoms',[]) if isinstance(q,Polygon)]
def solid(g,z0,z1,mat,name,bev=0):
    cu=bpy.data.curves.new(name,'CURVE');cu.dimensions='2D';cu.fill_mode='BOTH';cu.extrude=(z1-z0)/2-bev;cu.bevel_depth=bev;cu.bevel_resolution=2;cu.offset=-bev
    for q in polys(g):
        for r in [q.exterior,*q.interiors]:
            c=list(r.coords)[:-1];s=cu.splines.new('POLY');s.points.add(len(c)-1);[setattr(s.points[i],'co',(x,y,0,1)) for i,(x,y) in enumerate(c)];s.use_cyclic_u=True
    o=bpy.data.objects.new(name,cu);o.location.z=(z0+z1)/2;cu.materials.append(mat);bpy.context.collection.objects.link(o);return o
def tube(pts,r,mat,name='tube',cyc=False):
    cu=bpy.data.curves.new(name,'CURVE');cu.dimensions='3D';cu.bevel_depth=r;cu.bevel_resolution=6;cu.use_fill_caps=True;s=cu.splines.new('POLY');s.points.add(len(pts)-1);[setattr(s.points[i],'co',(*p,1)) for i,p in enumerate(pts)];s.use_cyclic_u=cyc;s.use_smooth=True
    o=bpy.data.objects.new(name,cu);cu.materials.append(mat);bpy.context.collection.objects.link(o);return o
def metal(name,col,rough,wet=.8,scale=9):
    m=bpy.data.materials.new(name);m.use_nodes=True;n=m.node_tree.nodes;l=m.node_tree.links;b=n['Principled BSDF'];b.inputs['Metallic'].default_value=.85
    tc=n.new('ShaderNodeTexCoord');ns=n.new('ShaderNodeTexNoise');ns.inputs['Scale'].default_value=scale;ns.inputs['Detail'].default_value=9;ns.inputs['Roughness'].default_value=.68;l.new(tc.outputs['Object'],ns.inputs['Vector'])
    r=n.new('ShaderNodeValToRGB');r.color_ramp.elements[0].position=.36;r.color_ramp.elements[1].position=.66;r.color_ramp.elements[0].color=(*[c*.35 for c in col],1);r.color_ramp.elements[1].color=(*col,1);e=r.color_ramp.elements.new(.74);e.color=(.16,.075,.035,1);l.new(ns.outputs['Fac'],r.inputs['Fac']);l.new(r.outputs['Color'],b.inputs['Base Color'])
    mr=n.new('ShaderNodeMapRange');mr.inputs['From Min'].default_value=.3;mr.inputs['From Max'].default_value=.75;mr.inputs['To Min'].default_value=rough*.55;mr.inputs['To Max'].default_value=min(1,rough*2);l.new(ns.outputs['Fac'],mr.inputs['Value']);l.new(mr.outputs['Result'],b.inputs['Roughness'])
    vo=n.new('ShaderNodeTexVoronoi');vo.inputs['Scale'].default_value=62;vo.inputs['Randomness'].default_value=1;l.new(tc.outputs['Object'],vo.inputs['Vector']);dr=n.new('ShaderNodeMapRange');dr.interpolation_type='SMOOTHSTEP';dr.inputs['From Min'].default_value=.10;dr.inputs['From Max'].default_value=.36;dr.inputs['To Min'].default_value=1;dr.inputs['To Max'].default_value=0;l.new(vo.outputs['Distance'],dr.inputs['Value'])
    b1=n.new('ShaderNodeBump');b1.inputs['Strength'].default_value=.25;b1.inputs['Distance'].default_value=.01;l.new(ns.outputs['Fac'],b1.inputs['Height']);l.new(b1.outputs['Normal'],b.inputs['Normal'])
    b2=n.new('ShaderNodeBump');b2.inputs['Strength'].default_value=.45;b2.inputs['Distance'].default_value=.012;l.new(dr.outputs['Result'],b2.inputs['Height']);b.inputs['Coat Weight'].default_value=wet;b.inputs['Coat Roughness'].default_value=.04;l.new(b2.outputs['Normal'],b.inputs['Coat Normal']);return m
def setup():
    bpy.ops.wm.read_factory_settings(use_empty=True);s=bpy.context.scene;s.render.engine='CYCLES';s.cycles.device='CPU';s.cycles.samples=SPP;s.cycles.use_denoising=True;s.cycles.max_bounces=6;s.render.film_transparent=True;s.view_settings.view_transform='Raw';s.render.image_settings.file_format='OPEN_EXR';s.render.image_settings.color_depth='16';s.render.image_settings.color_mode='RGBA';s.cycles.sample_clamp_indirect=8;s.render.use_persistent_data=True
    w=bpy.data.worlds.new('w');s.world=w;w.use_nodes=True;n=w.node_tree.nodes;l=w.node_tree.links;t=n.new('ShaderNodeTexEnvironment');t.image=bpy.data.images.load('g/city.hdr');mp=n.new('ShaderNodeMapping');tc=n.new('ShaderNodeTexCoord');mp.inputs['Rotation'].default_value=(math.pi/2,0,math.radians(20));l.new(tc.outputs['Generated'],mp.inputs['Vector']);l.new(mp.outputs['Vector'],t.inputs['Vector']);l.new(t.outputs['Color'],n['Background'].inputs['Color'])
    cam=bpy.data.cameras.new('c');cam.type='ORTHO';cam.ortho_scale=SPAN;o=bpy.data.objects.new('c',cam);s.collection.objects.link(o);s.camera=o
    yaw,pit=math.radians(-19),math.radians(-13);d=Vector((math.sin(yaw)*math.cos(pit),math.sin(pit),math.cos(yaw)*math.cos(pit)));tgt=Vector((.36,.5,0));o.location=tgt+d*6;xx=Vector((0,1,0)).cross(d).normalized();yy=d.cross(xx);from_m=__import__('mathutils').Matrix((xx,yy,d)).transposed();o.rotation_euler=from_m.to_euler();s.render.resolution_x=s.render.resolution_y=RES
    M={};M['steel']=metal('steel',(.085,.10,.135),.26);M['rim']=metal('rim',(.34,.37,.44),.20,.9,14);M['inn']=metal('inn',(.035,.04,.055),.32,.6)
    g=bpy.data.materials.new('glass');g.use_nodes=True;n=g.node_tree.nodes;l=g.node_tree.links;b=n['Principled BSDF'];b.inputs['Base Color'].default_value=(.42,.44,.5,1);b.inputs['Roughness'].default_value=.05;b.inputs['Coat Weight'].default_value=1;b.inputs['Coat Roughness'].default_value=.02;b.inputs['Emission Color'].default_value=(1,1,1,1);lw=n.new('ShaderNodeLayerWeight');lw.inputs['Blend'].default_value=.5;mr=n.new('ShaderNodeMapRange');mr.inputs['From Min'].default_value=0;mr.inputs['From Max'].default_value=.85;mr.inputs['To Min'].default_value=1;mr.inputs['To Max'].default_value=.10;l.new(lw.outputs['Facing'],mr.inputs['Value']);mu=n.new('ShaderNodeMath');mu.operation='MULTIPLY';mu.inputs[1].default_value=0;mu.name='power';l.new(mr.outputs['Result'],mu.inputs[0]);l.new(mu.outputs[0],b.inputs['Emission Strength']);M['glass']=g
    k=bpy.data.materials.new('cap');k.use_nodes=True;b=k.node_tree.nodes['Principled BSDF'];b.inputs['Base Color'].default_value=(.01,.01,.012,1);b.inputs['Roughness'].default_value=.35;M['cap']=k
    return s,M
def shoot(s,name):
    p=bpy.data.materials['glass'].node_tree.nodes['power'].inputs[1];bg=s.world.node_tree.nodes['Background'].inputs['Strength']
    for tag,e,w in(('a',0,.33),('b',9,0)):
        p.default_value=e;bg.default_value=w;s.render.filepath=f'g/{name}_{tag}.exr';bpy.ops.render.render(write_still=True)
def letter(ch,M):
    g,adv=outline(ch);g=g.buffer(.012).buffer(-.012);inner=g.buffer(-.016);solid(g.difference(inner),0,DEP,M['steel'],'wall');solid(g.buffer(.007).difference(g.buffer(-.022)),DEP-.012,DEP+.012,M['rim'],'rim',.005);solid(g.buffer(-.004),0,.012,M['inn'],'back')
    z=DEP*.80;r=.0135;core=g.buffer(-.046);core=core.buffer(-.012).buffer(.024).buffer(-.012)
    for q in polys(core):
        for ring in [q.exterior,*q.interiors]:
            if ring.length<.16:continue
            L=ring.length;N=int(L/.008);P=[ring.interpolate(i/N,normalized=True) for i in range(N)];P=[(p.x,p.y) for p in P];i0=min(range(N),key=lambda i:P[i][1]*1.0-P[i][0]*.25);P=P[i0:]+P[:i0];gp=max(3,int(.030/.008));P=P[gp:-gp] if L>.4 else P[2:-2]
            pts=[(x,y,z) for x,y in P];a,b=pts[0],pts[-1];lead=lambda p:[(p[0],p[1],z-.03*k) for k in range(5,0,-1)]
            tube(lead(a)+pts+lead(b)[::-1],r,M['glass'])
            for e,nx in((a,pts[3]),(b,pts[-4])):
                tube([(e[0],e[1],z-.006),(e[0],e[1],.012)],r*1.35,M['cap']);
                dx,dy=nx[0]-e[0],nx[1]-e[1];tube([(e[0]-dx*.15,e[1]-dy*.15,z),(e[0]+dx*.7,e[1]+dy*.7,z)],r*1.14,M['cap'])
            for f in np.arange(.12,.95,max(.12,.42/L)):
                p=ring.interpolate((f*L+ring.project(Point(P[0])))%L);tube([(p.x,p.y,z-.002),(p.x,p.y,.01)],.0045,M['rim']);
                q0,q1=ring.interpolate((f*L+ring.project(Point(P[0]))-.005)%L),ring.interpolate((f*L+ring.project(Point(P[0]))+.005)%L);tube([(q0.x,q0.y,z),(q1.x,q1.y,z)],r*1.16,M['rim'])
    return adv
def chevron(M):
    b=Polygon([(.10,.14),(.44,.5),(.10,.86),(-.02,.86),(.30,.5),(-.02,.14)]);solid(b.buffer(.05),0,.05,M['steel'],'pl',.008);tube([(.05,.16,-.0),(.05,.16,.10),(.05,.16,.12)]+[(.05+.32*k/20,.16+.34*k/20,.12) for k in range(1,21)]+[(.37-.32*k/20,.5+.34*k/20,.12) for k in range(1,21)]+[(.05,.84,.0)],.024,M['glass'])
def rail(M):
    for y in(.24,.74):
        o=solid(Polygon([(-3,y-.035),(3,y-.035),(3,y+.035),(-3,y+.035)]),-.09,-.02,M['steel'],'rl',.006)
        for x in np.arange(-3,3,.375):bpy.ops.mesh.primitive_cylinder_add(vertices=6,radius=.017,depth=.02,location=(x,y,-.012));bpy.context.object.data.materials.append(M['rim'])
    tube([(x,.50+.035*math.sin(x*4.19)+.0,-.05) for x in np.arange(-3,3,.03)],.012,M['cap']);tube([(x,.46-.05*math.sin(x*4.19+1),-.06) for x in np.arange(-3,3,.03)],.009,M['cap'])
if __name__=='__main__':
    import json,os
    A=json.load(open('g/adv.json')) if os.path.exists('g/adv.json') else {}
    for ch in sys.argv[1]:
        nm={'>':'chev','_':'rail'}.get(ch,ch)
        if os.path.exists(f'g/{nm}_b.exr') and len(sys.argv)<4:continue
        s,M=setup();
        if ch=='>':chevron(M)
        elif ch=='_':rail(M)
        else:A[ch]=letter(ch,M)
        shoot(s,nm)
    if len(sys.argv)<4: 
        B=json.load(open('g/adv.json')) if os.path.exists('g/adv.json') else {};B.update(A);json.dump(B,open('g/adv.json','w'))
