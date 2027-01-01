"""Dog Ear's pictures, modelled and rendered in Blender (5.3), into the current folder.

    Blender -b -P brand.py -- <1 to 4> <draft | final | icon | mask | cut | paper | amber | cover0 to cover7>

1 is a page of sound (not used), 2 the pages cut to a wave, 3 the dog and 4 the logo. `icon` and
`mask` are for 4: the app icon, and the one with room for a phone to cut it to a shape. `cut` is
for 3 and 4: the dog on nothing, with its shadow, and the logo on nothing. `paper` and `amber` are
for 2: the strip of pages the player fills, as it is ahead of you and behind you. `cover0` to
`cover7` are for 4: the slab without its bars, in one of the app's cover colours.
"""
import bpy, sys, math, numpy as np, random
which=sys.argv[-2]; final=sys.argv[-1]=="final"
bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene; sc.render.engine='CYCLES'
p=bpy.context.preferences.addons['cycles'].preferences
try:
    p.compute_device_type='METAL'; p.get_devices()
    for d in p.devices: d.use=True
    sc.cycles.device='GPU'
except Exception as e: print("cpu",e)
sc.cycles.samples=256 if final else 48; sc.cycles.use_denoising=True
sc.render.resolution_x,sc.render.resolution_y=(1600,1000) if final else (640,400)
sc.view_settings.view_transform='AgX'; sc.view_settings.look='AgX - Medium High Contrast'
def lin(h): 
    c=[int(h[i:i+2],16)/255 for i in (0,2,4)]
    return [x/12.92 if x<=.04045 else ((x+.055)/1.055)**2.4 for x in c]+[1]
def mat(name,col,rough=.5,metal=0,emit=0,bump=0,scale=300,coat=0,sss=0):
    m=bpy.data.materials.new(name); m.use_nodes=True; n=m.node_tree; b=n.nodes['Principled BSDF']
    b.inputs['Base Color'].default_value=lin(col); b.inputs['Roughness'].default_value=rough; b.inputs['Metallic'].default_value=metal
    b.inputs['Coat Weight'].default_value=coat
    if emit: b.inputs['Emission Color'].default_value=lin(col); b.inputs['Emission Strength'].default_value=emit
    if sss: b.inputs['Subsurface Weight'].default_value=sss; b.inputs['Subsurface Radius'].default_value=(.05,.03,.02)
    if bump:
        t=n.nodes.new('ShaderNodeTexNoise'); t.inputs['Scale'].default_value=scale; t.inputs['Detail'].default_value=6
        c=n.nodes.new('ShaderNodeTexCoord'); n.links.new(c.outputs['Object'],t.inputs['Vector'])
        q=n.nodes.new('ShaderNodeBump'); q.inputs['Strength'].default_value=bump; q.inputs['Distance'].default_value=.004
        n.links.new(t.outputs['Fac'],q.inputs['Height']); n.links.new(q.outputs['Normal'],b.inputs['Normal'])
    return m
AMBER='FFB52E'
def obj(name,v,f,mats,smooth=True):
    me=bpy.data.meshes.new(name); me.from_pydata([tuple(x) for x in v],[],f); me.update()
    o=bpy.data.objects.new(name,me); sc.collection.objects.link(o)
    for m in mats: me.materials.append(m)
    if smooth: me.shade_smooth()
    return o
def grid(n,m): return [(i*(m+1)+j,(i+1)*(m+1)+j,(i+1)*(m+1)+j+1,i*(m+1)+j+1) for i in range(n) for j in range(m)]
def rrect(w,h,r,n=220):
    u=np.linspace(-1,1,n+1); U,V=np.meshgrid(u,u,indexing='ij'); U=U.ravel();V=V.ravel()
    t=np.maximum(abs(U),abs(V)); s=np.where(t>0,1/np.maximum(t,1e-9),0); dx=U*s*w/2; dy=V*s*h/2
    def sd(k):
        qx=abs(dx*k)-w/2+r; qy=abs(dy*k)-h/2+r
        return np.hypot(np.maximum(qx,0),np.maximum(qy,0))+np.minimum(np.maximum(qx,qy),0)-r
    lo=np.zeros_like(t); hi=np.ones_like(t)*1.001
    for _ in range(30):
        mid=(lo+hi)/2; ins=sd(mid)<0; lo=np.where(ins,mid,lo); hi=np.where(ins,hi,mid)
    return np.stack([dx*lo*t,dy*lo*t,np.zeros_like(t)],1),grid(n,n)
def fold(v,pt,nrm,r,th):
    nx,ny=np.array(nrm)/np.hypot(*nrm); d=(v[:,0]-pt[0])*nx+(v[:,1]-pt[1])*ny; o=v.copy()
    a=np.clip(d/r,0,th); rest=np.maximum(d-th*r,0)
    along=np.where(d>0,r*np.sin(a)+rest*np.cos(th),d); z=np.where(d>0,r*(1-np.cos(a))+rest*np.sin(th),0)
    o[:,0]+=(along-d)*nx; o[:,1]+=(along-d)*ny; o[:,2]+=z; return o
def thick(o,t,off=-1,bev=0,back=1):
    m=o.modifiers.new('s','SOLIDIFY'); m.thickness=t; m.offset=off; m.material_offset=back; m.use_even_offset=False
    if bev:
        b=o.modifiers.new('b','BEVEL'); b.width=bev; b.segments=4; b.limit_method='ANGLE'; b.angle_limit=math.radians(50)
def area(loc,to,size,power,col='FFFFFF',sy=None):
    l=bpy.data.lights.new('a','AREA'); l.energy=power; l.size=size; l.color=lin(col)[:3]
    if sy: l.shape='RECTANGLE'; l.size_y=sy
    o=bpy.data.objects.new('a',l); sc.collection.objects.link(o); o.location=loc; aim(o,to); return o
from mathutils import Vector
def aim(o,to): o.rotation_euler=(Vector(to)-o.location).to_track_quat('-Z','Y').to_euler()
def cam(loc,to,lens=70,f=None,focus=None,up=None):
    c=bpy.data.cameras.new('c'); c.lens=lens; o=bpy.data.objects.new('c',c); sc.collection.objects.link(o); o.location=loc; aim(o,to); sc.camera=o
    if up:
        from mathutils import Matrix
        z=(o.location-Vector(to)).normalized(); x=Vector(up).cross(z).normalized(); y=z.cross(x); o.rotation_euler=Matrix((x,y,z)).transposed().to_euler()
    if f: c.dof.use_dof=True; c.dof.aperture_fstop=f; c.dof.focus_distance=(Vector(focus or to)-o.location).length
def world(col,s=1):
    w=bpy.data.worlds.new('w'); sc.world=w; w.use_nodes=True; b=w.node_tree.nodes['Background']; b.inputs[0].default_value=lin(col); b.inputs[1].default_value=s
def floor(col,rough=.6,z=0,wall=None):
    v=[]; prof=[(-9,0)]+[(3+1.5*math.sin(a),1.5*(1-math.cos(a))) for a in np.linspace(0,math.pi/2,24)]+[(4.5,9)]
    if wall is None: prof=[(-9,0),(30,0)]
    for x in(-20,20): v+=[(x,y,z+h) for y,h in prof]
    k=len(prof); return obj('floor',v,[(i,i+k,i+k+1,i+1) for i in range(k-1)],[mat('floor',col,rough)])
def capsule(x,y,z,h,w,m,d=.01,rot=0):
    v,f=rrect(w,h,w/2*.98,10); v+=np.array([x,y,z]); o=obj('bar',v,f,[m]); thick(o,d,1,d*.3,0); return o
random.seed(4)
def wave(t,seed=0): return abs(math.sin(t*2.1+seed)*.6+math.sin(t*5.3+seed*2)*.35+math.sin(t*11.7+seed)*.22)

if which=='1':
    world('2A2119',.35); floor('17120E',.55)
    paper=mat('paper','F3E9D6',.8,bump=.35,scale=90); under=mat('under',AMBER,.6,bump=.2,scale=90); ink=mat('ink','2B2622',.7)
    cover=mat('cover','16283A',.55,bump=.4,scale=160)
    v,f=rrect(3.12,4.32,.1,60); o=obj('cover',v+np.array([.02,0,.01]),f,[cover]); thick(o,.07,1,.02,0)
    for i in range(46):
        v,f=rrect(3+random.uniform(-.012,.012),4.2+random.uniform(-.01,.01),.05,40); v[:,2]+=.09+i*.0095
        o=obj('pg',v,f,[paper]); thick(o,.007,1,0,0)
    top=.09+46*.0095+.004
    v,f=rrect(3,4.2,.05,300); v=fold(v,(.62,1.35),(1,1.05),.05,math.radians(163)); v[:,2]+=top
    o=obj('top',v,f,[paper,under]); thick(o,.007,-1)
    for row in range(9):
        y=1.5-row*.4; x=-1.18; n=0
        end=1.2 if row not in(3,8) else .35
        while x<end:
            h=.05+.23*wave(x*3+row*1.7,row)
            if (x-.62)*1+(y+h/2-1.35)*1.05< -.12 : capsule(x,y,top+.001,h,.032,ink if row!=2 or x>-.1 else under,.003)
            x+=.066
    area((-2.5,2.8,3.2),(0,.6,0),1.0,150,'FFDDAE'); area((4,-3,4),(0,0,0),3,40,'9DB7E0'); area((1.8,3.6,.9),(.9,1.4,.5),.5,14,'FFB040')
    cam((1.7,-3.2,4.3),(.12,.72,.45),60,1.6,(.5,.9,.55),up=(-.22,1,0))
if which=='2' and sys.argv[-1] in('paper','amber'):
    world('3A3F47',.7); page=mat('page','F4EEE2',.75,bump=.3,scale=80) if sys.argv[-1]=='paper' else mat('page',AMBER,.5,emit=.1,bump=.2,scale=80)
    n=72
    for i in range(n):
        end=min(1,(i+1.5)/7,(n-i+.5)/7); h=.16+1.0*end*(.12+.88*min(1,wave(i*.61,1.9)))
        v,f=rrect(.34,h,.03,24); q=np.stack([-v[:,2]+(i-n/2+.5)*.1,-v[:,0],v[:,1]+h/2],1)
        o=obj('p',q,f,[page]); thick(o,.036,0,.006,0)
    area((-5,-5,5),(0,0,.5),3,520,'FFF1DC'); area((6,-3,3),(0,0,.5),3,330,'9FC0FF' if sys.argv[-1]=='paper' else 'FFE2B0')
    a=math.radians(27); cam((20*math.sin(a),-20*math.cos(a),.6),(0,0,.6)); c=sc.camera.data; c.type='ORTHO'; c.ortho_scale=7.2*math.cos(a)+.12
    sc.render.film_transparent=True; sc.render.resolution_x,sc.render.resolution_y=1440,270; sc.cycles.samples=256
elif which=='2':
    world('23262C',.5); floor('1B1D21',.35,0,1)
    paper=mat('paper','F4EEE2',.75,bump=.3,scale=80,sss=.05); amb=mat('amb',AMBER,.55,bump=.2,scale=80); amb2=mat('amb2','FFD27A',.55)
    n=47
    for i in range(n):
        t=(i-n/2)/n; env=math.exp(-(t*2.3)**2); h=.32+2.0*env*(.28+.72*min(1,wave(i*.43,1.1)))
        k=30; hot= i==27
        if hot: h=2.2
        v,f=rrect(1.35,h,.03,200 if hot else 24)
        if hot: v=fold(v,(.675-.62,h/2),(1,.95),.035,math.radians(152))
        q=np.stack([v[:,2]*(1 if hot else -1),-v[:,0],v[:,1]+h/2],1)   # stand it up, facing -x..x
        q[:,0]+=(i-n/2+.5)*.098
        o=obj('p',q,f,[amb,amb2] if hot else [paper]); thick(o,.03 if not hot else .022,0,.004,1 if hot else 0)
    area((-3.5,-3,4.5),(0,0,.8),2,230,'FFF1DC'); area((4.5,1.5,3),(0,0,.8),1.6,150,'9FC0FF'); area((0,-5,1),(0,0,1),3,25)
    cam((5.6,-6.6,3.4),(.32,0,.93),58,4,(.5,-.5,1.6))
if which=='3':
    world('30343A',.6); floor('3C5A6B',.7,-.35,None)
    a=mat('a','EFE3CD',.8,bump=.5,scale=70); back=mat('back','E3A03A',.75,bump=.4,scale=70); dark=mat('dark','1E1A18',.25,coat=.6)
    # a triangle, point down, as a dense sheet
    n=260; P=np.array([(-1.62,1.05),(1.62,1.05),(0,-1.42)]); v=[];idx={}
    for i in range(n+1):
        for j in range(n+1-i):
            idx[i,j]=len(v); b=(n-i-j)/n; v.append((*(P[0]*b+P[1]*i/n+P[2]*j/n),0))
    f=[]
    for i in range(n):
        for j in range(n-i):
            f.append((idx[i,j],idx[i+1,j],idx[i,j+1]))
            if j<n-i-1: f.append((idx[i+1,j],idx[i+1,j+1],idx[i,j+1]))
    v=np.array(v)
    v=fold(v,(0,-.98),(0,-1),.03,math.radians(168))
    v=fold(v,(.62,1.05),(1,.36),.05,math.radians(150)); v=fold(v,(-.62,1.05),(-1,.36),.05,math.radians(163))
    v[:,2]-=.20*np.sqrt(v[:,0]**2+.0009)
    f=[(p,r,q) for p,q,r in f]
    f=f if np.cross(v[f[0][1]]-v[f[0][0]],v[f[0][2]]-v[f[0][0]])[2]>0 else [(p,r,q) for p,q,r in f]
    o=obj('dog',v,f,[back,a]); thick(o,.022,-1)
    def blob(x,y,z,sx,sy,sz):
        bpy.ops.mesh.primitive_uv_sphere_add(segments=64,ring_count=32,location=(x,y,z)); s=bpy.context.object; s.scale=(sx,sy,sz); s.data.materials.append(dark); s.data.shade_smooth()
    blob(.30,.18,-.055,.075,.085,.05); blob(-.30,.18,-.055,.075,.085,.05); blob(0,-.80,.06,.17,.12,.09)
    area((-2.6,3.2,3.6),(0,0,0),.9,190,'FFE9C8'); area((4,-1,3),(0,0,0),3,60,'A8C8F0')
    cam((0,-1.7,7.9),(0,-.1,0),74,up=(-.10,1,0))
if which=='4':
    world('0E1116',.6); floor('0C0E12',.28,0,None)
    tint=sys.argv[-1][5:] if sys.argv[-1].startswith('cover') else ''
    body=mat('body',['2F7078','8E3A40','3E529C','65802F','96602A','6C4088','2F744F','55677E'][int(tint)] if tint else '4A5562',.38,1,bump=.12,scale=500); brass=mat('brass','F2A62B',.24,1,bump=.05,scale=500); glow=mat('glow',AMBER,.3,emit=1.6)
    v,f=rrect(2.6,2.6,.5,320); v=fold(v,(.62,.78),(1,1),.1,math.radians(158)); v[:,2]+=.24
    o=obj('slab',v,f,[body,brass]); thick(o,.11,-1,0 if sys.argv[-1] in('icon','mask','cut') or tint else .018)
    # sound: a ring of bars standing out of the face, and play in the middle
    for i in range(-6,7):
        ic=sys.argv[-1] in('icon','mask','cut'); x=(-.02 if ic else -.22)+i*(.15 if ic else .135); by=-.32 if ic else -.2; h=.16+(1.12 if ic else .95)*math.exp(-(i/3.6)**2)*(.45+.55*wave(i*1.3+.9,.4))
        if not tint and (x-.62)+(by+h/2-.78)<-.16: capsule(x,by,.241,h,.078 if ic else .062,glow,.012)
    area((-2.2,4.2,4.2),(0,0,0),3.2,420,'DDE8FF',1.6); area((-4.5,-1,3),(0,0,0),2,120,'8FB0E8',3); area((3.5,2.5,2.2),(0,0,.2),.7,110,'FFD9A0',2.5); area((0,-4,2.5),(0,0,0),3,45,'7FA0E0',.6)
    cam((-1.35,-3.8,6.9),(.0,.06,.1),66,6,up=(.18,1,0))
mode=sys.argv[-1]
if mode in('icon','mask'):
    sc.render.resolution_x=sc.render.resolution_y=1024; sc.cycles.samples=256
    bpy.data.objects.remove(sc.camera); cam((0,-.9,11),(0,0,.2),147 if mode=='icon' else 104,None,up=(0,1,0))
    area((0,2.5,6),(0,.2,0),3,260,'C9DBFF')
if which=='4' and (mode=='cut' or mode.startswith('cover')):
    sc.render.resolution_x=sc.render.resolution_y=384 if tint else 112; sc.cycles.samples=256; sc.render.film_transparent=True
    bpy.data.objects.remove(bpy.data.objects['floor']); bpy.data.objects.remove(sc.camera); cam((0,-.4,11),(0,0,.2),147,None,up=(0,1,0))
    area((0,2.5,6),(0,.2,0),3,260,'C9DBFF')
elif mode=='cut':
    sc.render.resolution_x=sc.render.resolution_y=640; sc.cycles.samples=256; sc.render.film_transparent=True
    bpy.data.objects['floor'].is_shadow_catcher=True
    bpy.data.objects.remove(sc.camera); cam((0,-1.7,7.9),(0,-.16,0),78,up=(-.10,1,0))
if mode in('paper','amber') or which=='4' and (mode=='cut' or tint):
    sc.render.image_settings.file_format='WEBP'; sc.render.image_settings.color_mode='RGBA'; sc.render.image_settings.quality=88
sc.render.filepath=__import__('os').path.join(__import__('os').getcwd(),which+('_'+mode if mode!='draft' else '')+('.webp' if sc.render.image_settings.file_format=='WEBP' else '.png'))
bpy.ops.render.render(write_still=True)
