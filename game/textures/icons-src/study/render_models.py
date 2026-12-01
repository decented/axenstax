"""Blender source for the HUD style study. Run in background with -- <output folder>."""
import math
import sys
from pathlib import Path

import bpy
from mathutils import Vector

out = Path(sys.argv[sys.argv.index("--") + 1])
out.mkdir(parents=True, exist_ok=True)
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.cycles.samples = 20
scene.cycles.use_denoising = True
scene.render.threads_mode = "FIXED"
scene.render.threads = 1
scene.render.film_transparent = True
scene.render.resolution_x = scene.render.resolution_y = 192
scene.render.resolution_percentage = 100
scene.view_settings.view_transform = "AgX"
scene.view_settings.look = "AgX - Medium High Contrast"
scene.world = bpy.data.worlds.new("Soft studio fill")
scene.world.use_nodes = True
scene.world.node_tree.nodes["Background"].inputs[0].default_value = (.65,.73,.85,1)
scene.world.node_tree.nodes["Background"].inputs[1].default_value = .65
materials = {}

def colour(hex_value):
    rgb = [int(hex_value[i:i+2], 16)/255 for i in (0,2,4)]
    return tuple((v / 12.92 if v < .04045 else ((v+.055)/1.055)**2.4) for v in rgb) + (1,)

def surface(hex_value, metal=0, rough=.48, alpha=1, glow=0):
    key = (hex_value, metal, rough, alpha, glow)
    if key not in materials:
        m = bpy.data.materials.new(hex_value)
        m.use_nodes = True
        node = m.node_tree.nodes.get("Principled BSDF")
        rgb = colour(hex_value)
        for name, value in [("Base Color",rgb), ("Metallic",metal), ("Roughness",rough),
                            ("Alpha",alpha), ("Emission Color",rgb), ("Emission Strength",glow)]:
            node.inputs[name].default_value = value
        m.diffuse_color = rgb
        materials[key] = m
    return materials[key]

def finish(obj, name, mat, bevel=0):
    obj.name = name
    for collection in list(obj.users_collection):
        collection.objects.unlink(obj)
    group.objects.link(obj)
    obj.data.materials.append(mat)
    if bevel:
        b = obj.modifiers.new("Broken edges", "BEVEL")
        b.width, b.segments = bevel, 3
        obj.modifiers.new("Weighted corner normals","WEIGHTED_NORMAL")
    return obj

def box(name, xyz, dims, mat, bevel=.04, turn=0):
    bpy.ops.mesh.primitive_cube_add(size=1,location=xyz)
    obj = bpy.context.object
    obj.dimensions = dims
    bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    obj.rotation_euler.z = turn
    return finish(obj,name,mat,bevel)

def mesh(name, vertices, faces, mat, bevel=0):
    data = bpy.data.meshes.new(name)
    data.from_pydata(vertices,[],faces)
    data.update()
    obj = bpy.data.objects.new(name,data)
    return finish(obj,name,mat,bevel)

def loft(name, rings, mat, bevel=0):
    n=len(rings[0])
    faces=[tuple(reversed(range(n)))]
    for k in range(len(rings)-1):
        for i in range(n):
            j=(i+1)%n
            faces.append((k*n+i,k*n+j,(k+1)*n+j,(k+1)*n+i))
    faces.append(tuple(range((len(rings)-1)*n,len(rings)*n)))
    return mesh(name,[v for ring in rings for v in ring],faces,mat,bevel)

def ring(rx, ry, z, sides=12, x=0, y=0, phase=0):
    return [(x+rx*math.cos(2*math.pi*i/sides+phase), y+ry*math.sin(2*math.pi*i/sides+phase),z) for i in range(sides)]

def stroke(name, points, radius, mat, closed=False):
    curve=bpy.data.curves.new(name,"CURVE")
    curve.dimensions="3D"
    curve.resolution_u=8
    curve.bevel_depth=radius
    curve.bevel_resolution=2
    curve.use_fill_caps=True
    spline=curve.splines.new("POLY")
    spline.points.add(len(points)-1)
    for p,xyz in zip(spline.points,points):
        p.co=(*xyz,1)
    spline.use_cyclic_u=closed
    return finish(bpy.data.objects.new(name,curve),name,mat)

def turf():
    earth=surface("805437")
    box("Deep soil",(0,0,-.12),(1.7,1.7,1.35),earth,.10)
    # Uneven sod follows the same footprint as the earth.
    outline=[(-.84,-.74),(-.69,-.86),(-.22,-.86),(.11,-.86),(.48,-.86),(.72,-.84),(.86,-.69),(.86,-.25),(.86,.20),(.86,.70),(.70,.86),(-.70,.86),(-.86,.70),(-.86,-.30)]
    depths=[.31,.28,.37,.20,.30,.27,.35,.25,.34,.30,.33,.30,.34,.25]
    loft("Living sod", [[(x,y,z) for (x,y),z in zip(outline,depths)],[(x,y,.68) for x,y in outline]],surface("779442"),.045)
    for i,(x,z,w) in enumerate([(-.50,-.22,.30),(.20,.04,.25),(.42,-.51,.18),(-.47,-.55,.12)]):
        verts=[(x-w/2,-.854,z),(x-.02,-.856,z+.07),(x+w/2,-.854,z+.025),(x+.025,-.853,z-.045)]
        mesh("Flint in soil",verts,[(0,1,2,3)],surface(["BC9865","AB8158","AA8057","CAA977"][i]))
    for x,y,h,lean in [(-.46,.12,.33,-.14),(-.41,.12,.28,.14),(-.44,.11,.35,.035),(.39,.27,.19,.10),(.37,.28,.22,-.08)]:
        loft("Grass blade",[ring(.072,.036,.65,4,x,y),ring(.059,.027,.68+h*.42,4,x+lean*.42,y),ring(.004,.004,.67+h,4,x+lean,y+.02)],surface("638C37"))

def stone():
    outline=[(-.80,-.65),(-.60,-.85),(.34,-.85),(.70,-.74),(.85,-.47),(.85,.57),(.55,.83),(-.55,.83),(-.84,.54)]
    rings=[[(x*s,y*s,z+dz) for (x,y),dz in zip(outline,[.04,0,.02,.035,0,.05,.02,0,.02])] for s,z in [(.91,-.76),(1,-.57),(1,.38),(.91,.68)]]
    obj=loft("Split quarry stone",rings,surface("839094"),.032)
    obj.data.materials.append(surface("697A80"));obj.data.materials.append(surface("9EA8A6"))
    for i in [2,5,10,13]: obj.data.polygons[i].material_index=1
    obj.data.polygons[-1].material_index=2
    for start,end in [((-.54,-.27,.70),(-.10,.09,.71)),((-.10,.09,.71),(.05,.11,.71)),((.05,.11,.71),(.33,.48,.70))]:
        stroke("Quarried fissure",[start,end],.025,surface("5E7074"))
    stroke("Mineral seam",[(-.53,-.853,.18),(-.22,-.853,.08),(-.06,-.853,.10),(.28,-.853,-.05)],.022,surface("ADB4A7"))

def log(green=False):
    sides=13
    bark=surface("55402C" if not green else "4E5232")
    obj=loft("Riven oak bark",[ring(.70,.69,-.77,sides),ring(.73,.70,-.67,sides),ring(.67,.66,.72,sides),ring(.64,.64,.78,sides)],bark,.022)
    for col in (["796045","85603E","63482E"] if not green else ["637448","606947","655435"]):
        obj.data.materials.append(surface(col))
    for p in obj.data.polygons[1:-1]: p.material_index=(p.index*7%11)%4
    wood=surface("CB985F" if not green else "BCB575")
    loft("Sawn end grain",[ring(.616,.615,.77,sides),ring(.616,.615,.795,sides)],wood)
    for i,r in enumerate([.42,.24,.073]):
        stroke("Annual ring",ring(r,r*.90,.802,24,-.05,.018,phase=i*.15),.018 if i<2 else .023,surface("89603D" if not green else "727E49"),True)
    for x,y,dx,dy in [(.44,-.52,.08,.045),(-.17,-.66,.12,0),(.70,-.01,-.01,.04)]:
        stroke("Bark fissure",[(x+dx,y+dy,-.64),(x,y,-.18),(x+.035,y,.20),(x-.012,y+.01,.50)],.018,bark)
    if green:
        for x,y,z,ang in [(.48,-.49,.11,-.06),(.53,-.48,.28,.06)]:
            leaf=loft("Fresh oak leaf",[ring(.038,.023,z,6,x,y),ring(.14,.065,z+.13,6,x+.10,y-.035),ring(.008,.006,z+.32,6,x+.29,y-.07)],surface("90AD3A"))
            leaf.rotation_euler.z=ang

def glass():
    tint=surface("8ECAD2",.18,.19,.31)
    box("Glass volume",(0,0,0),(1.5,1.5,1.5),tint,.045)
    edge=surface("73B2BF",.46,.26)
    for ax in range(3):
        for a in [-.72,.72]:
            for b in [-.72,.72]:
                pair=[]
                for t in [-.70,.70]:
                    xyz=[a,b];xyz.insert(ax,t);pair.append(xyz)
                stroke("Polished edge",pair,.026,edge)
    for x,z,length in [(-.54,.12,.42),(-.34,.04,.22),(.14,-.18,.25)]:
        stroke("Glancing reflection",[(x,-.753,z),(x+length,-.753,z+length*.9)],.030,surface("D5F4E9",0,.18,.85))

def hearth():
    for i in range(8):
        a=math.tau*i/8
        box("Hearthstone %d"%i,(.63*math.cos(a),.63*math.sin(a),-.26+.025*math.cos(3*a)),(.57,.34,.38),surface(["6A7679","879091","717E80","8E9189"][i%4]),.10,a+math.pi/2)
    for i in [-1,1]:
        box("Charred oak",(0,i*.13,-.17),(.99,.24,.23),surface("483A32"),.06,i*.48)
    # Build each tongue round a curving spine so the flame reads from more than one side.
    def flame(name,x,y,h,w,mat,drift):
        profile=[(0,.62,0),(.17,.98,-.08),(.38,.90,-.21),(.58,.58,.06),(.73,.44,.38),(.87,.24,.80),(1,.015,1)]
        rings=[ring(w*r,w*r*.71,-.18+h*z,9,x+drift*lean,y+.08*z*z,phase=z*.45) for z,r,lean in profile]
        obj=loft(name,rings,mat,.006)
        for face in obj.data.polygons:
            face.use_smooth=True
    for x,y in [(-.37,-.21),(.32,-.22),(.08,.30)]:
        box("Glowing ember",(x,y,-.095),(.16,.13,.10),surface("DC6224",0,.65,1,.25),.036,.3)
    flame("Copper flame",-.23,.05,.82,.25,surface("DA5A1D",0,.65,1,.18),-.16)
    flame("Amber flame",.09,.04,1.25,.31,surface("FF9225",0,.6,1,.24),.16)
    flame("Hot heart",.055,-.16,.82,.20,surface("FFCF50",0,.6,1,.40),-.16)

def door():
    oak=surface("9A6B43")
    box("Door leaf",(0,0,0),(1.17,.18,1.97),surface("594333"),.055)
    for i in range(3): box("Joined oak plank",((i-1)*.35,-.096,0),(.342,.06,1.85),oak if i%2==0 else surface("A67647"),.022)
    for x in [-.51,.51]: box("Stile",(x,-.149,0),(.12,.08,1.95),surface("B08558"),.026)
    for z in [-.77,.04,.77]: box("Oak rail",(0,-.16,z),(1.1,.11,.16),surface("B38150"),.025)
    iron=surface("354748",.60)
    for z in [-.77,.77]:
        box("Strap hinge",(-.32,-.226,z),(.49,.045,.085),iron,.021)
        for x in [-.48,-.14]: box("Peened rivet",(x,-.253,z),(.045,.028,.045),surface("C1AD7F",.5),.013)
    box("Latch plate",(.34,-.174,-.18),(.16,.06,.25),iron,.035)
    box("Brass thumb latch",(.30,-.234,-.17),(.23,.09,.066),surface("DAAF69",.6),.028)

def lantern():
    black=surface("374846",.60)
    brass=surface("B58B54",.63)
    for z,w,t,mat in [(-.70,1,.15,black),(-.58,.91,.10,brass),(.34,1.02,.13,black),(.43,.81,.12,brass)]:
        box("Lantern rim",(0,0,z),(w,w*.74,t),mat,.055)
    box("Amber panes",(0,0,-.12),(.68,.48,.84),surface("F6B34D",.04,.24,1,.29),.09)
    for x in [-.39,.39]:
        for y in [-.275,.275]:
            box("Iron corner",(x,y,-.13),(.09,.09,.89),black,.030)
    box("Wick behind glass",(0,-.25,-.19),(.17,.04,.42),surface("FFE99E",0,.25,1,.7),.054)
    stroke("Bent hanging bail",[(.34*math.cos(i*math.pi/24),0,.46+.40*math.sin(i*math.pi/24)) for i in range(25)],.058,black)

def ingot():
    def corners(w,d,z):
        return [(x*w,y*d,z) for x,y in [(-.88,-1),(.88,-1),(1,-.73),(1,.73),(.88,1),(-.88,1),(-1,.73),(-1,-.73)]]
    loft("Cast iron bullion",[corners(1,.55,-.34),corners(1,.55,-.22),corners(.79,.38,.32)],surface("A0ACAF",.79,.29),.05)
    stamp=surface("566466",.65)
    for x in [-.20,-.03]:
        stroke("Foundry touchmark",[(x,-.13,.328),(x+.08,.13,.328)],.023,stamp)

def crystal():
    obj=loft("Satori, amber crystal",[ring(.12,.13,-.77,6,phase=.2),ring(.59,.49,-.27,6,phase=.2),ring(.55,.44,.30,6,phase=.2),ring(.18,.16,.74,6,-.13,0,.2)],surface("E68A27",.44,.23),.016)
    for col in ["F5B345","B9581D","F4C56C","E47321"]:obj.data.materials.append(surface(col,.47,.22))
    for p in obj.data.polygons:p.material_index=(p.index*7%11)%5
    stroke("Honey facet",[(.04,-.44,-.26),(.01,-.43,.30),(-.12,-.16,.70)],.018,surface("FFDA88",.43,.20))

def bread():
    # A parametric oval with scored cuts. The exposed crumb lies in the cuts.
    rings=[]
    cut_values=[]
    for j in range(57):
        lat=-math.pi/2+.004+(math.pi-.008)*j/56
        row=[]
        for k in range(100):
            a=math.tau*k/100
            x=1.06*math.cos(lat)*math.cos(a)
            y=.63*math.cos(lat)*math.sin(a)
            z=.53*math.sin(lat) if lat>=0 else .34*math.sin(lat)
            nearest=10
            for axis in [-.48,0,.48]:
                q=(x-axis-.41*y)/.085
                t=(y+.02)/.36
                nearest=min(nearest,q*q+t*t)
            cut=math.exp(-nearest*1.35) if lat>.22 else 0
            z-=.095*cut
            row.append((x,y,z))
            cut_values.append(cut)
        rings.append(row)
    loaf=loft("Scored country loaf",rings,surface("AD632C"))
    for col in ["C48543","E6A85E","F0C782","99532A"]:
        loaf.data.materials.append(surface(col))
    for face in loaf.data.polygons:
        face.use_smooth=True
        q=sum(cut_values[i] for i in face.vertices)/len(face.vertices)
        if q>.48: face.material_index=3
        elif q>.28: face.material_index=2
        elif q>.12: face.material_index=1
        elif face.center.z<-.17: face.material_index=4

def area(name,loc,energy,size,tint):
    data=bpy.data.lights.new(name,"AREA")
    data.energy=energy
    data.shape="DISK"
    data.size=size
    data.color=tint
    ob=bpy.data.objects.new(name,data)
    scene.collection.objects.link(ob)
    ob.location=loc
    ob.rotation_euler=(-Vector(loc)).to_track_quat("-Z","Y").to_euler()

area("Warm softbox",(-3,-4,5),420,4.0,(1,.90,.77))
area("Cool fill",(3,-1,3),190,3,(.78,.91,1))
area("Edge light",(0,4,4),350,3,(1,.91,.72))
cam=bpy.data.objects.new("Orthographic product camera",bpy.data.cameras.new("Study camera"))
scene.collection.objects.link(cam)
scene.camera=cam
cam.data.type="ORTHO"
models=[("grass",turf),("stone",stone),("oak",log),("glass",glass),("hearth",hearth),("door",door),("lantern",lantern),("ingot",ingot),("satori",crystal),("green",lambda:log(True)),("bread",bread)]

def frame_camera(direction):
    orientation=(-direction).to_track_quat("-Z","Y")
    cam.rotation_euler=orientation.to_euler()
    bpy.context.view_layer.update()
    points=[]
    depsgraph=bpy.context.evaluated_depsgraph_get()
    for source in group.objects:
        evaluated=source.evaluated_get(depsgraph)
        model=evaluated.to_mesh()
        points.extend(orientation.inverted() @ (evaluated.matrix_world @ vertex.co) for vertex in model.vertices)
        evaluated.to_mesh_clear()
    low=[min(v[i] for v in points) for i in range(3)]
    high=[max(v[i] for v in points) for i in range(3)]
    centre=orientation @ Vector([(a+b)/2 for a,b in zip(low,high)])
    cam.location=centre+direction.normalized()*8
    cam.data.ortho_scale=max(high[0]-low[0],high[1]-low[1])*1.075

selected=set(sys.argv[sys.argv.index("--")+2:])
scene_only="--scene-only" in selected
selected.discard("--scene-only")
hero_camera=None
for slug, build in models:
    if selected and slug not in selected:
        continue
    group=bpy.data.collections.new(slug)
    scene.collection.children.link(group)
    build()
    for view, direction in [("",Vector((3.3,-6,3.7))),("-reverse",Vector((-3.1,5,3.4)))]:
        frame_camera(direction)
        if not view and slug=="hearth":
            hero_camera=(cam.location.copy(),cam.rotation_euler.copy(),cam.data.ortho_scale)
        if not scene_only:
            scene.render.filepath=str(out/(slug+view+".png"))
            bpy.ops.render.render(write_still=True)
    group.hide_render=True

if not selected:
    for slug,_ in models:
        collection=bpy.data.collections[slug]
        collection.hide_render=collection.hide_viewport=slug!="hearth"
    cam.location,cam.rotation_euler,cam.data.ortho_scale=hero_camera
    for screen in bpy.data.screens:
        for editor in screen.areas:
            if editor.type=="VIEW_3D":
                editor.spaces.active.region_3d.view_perspective="CAMERA"
    scene.render.filepath="//hearth.png"
    bpy.context.preferences.filepaths.save_version=0
    bpy.ops.wm.save_as_mainfile(filepath=str(out/"hud-model-study.blend"),compress=True)
