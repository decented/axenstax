"""Editable vector studies for the hand tools, worn kit, blueprint and status marks."""
import io
import sys
from PIL import Image
from pathlib import Path
import cairosvg

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)

def path(d, fill, stroke=None, width=1.5):
    edge = f' stroke="{stroke}" stroke-width="{width}" stroke-linejoin="round" stroke-linecap="round"' if stroke else ''
    return f'<path d="{d}" fill="{fill}"{edge}/>'

def outline(d, fill):
    return path(d,fill,"#283635",2.4)

def line(d, colour, width=1.6):
    return path(d,"none",colour,width)

def grad(name, colours, end=("80%","100%")):
    stops="".join(f'<stop offset="{i/(len(colours)-1):.2f}" stop-color="{c}"/>' for i,c in enumerate(colours))
    return f'<linearGradient id="{name}" x2="{end[0]}" y2="{end[1]}">{stops}</linearGradient>'

def write(slug, shapes, defs=""):
    svg=f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><defs>{defs}</defs>{shapes}</svg>'
    if slug.startswith(("iron-","diamond-")):
        # Measure beyond the original artboard so the axe blade has its full bevel.
        probe=svg.replace('viewBox="0 0 100 100"', 'viewBox="-10 -10 120 120"')
        data=cairosvg.svg2png(bytestring=probe.encode(),output_width=360,output_height=360)
        bounds=Image.open(io.BytesIO(data)).getchannel("A").getbbox()
        x,y,right,bottom=[v/3-10 for v in bounds]
        size=max(right-x,bottom-y)*1.075
        view=f'{(right+x-size)/2:.2f} {(bottom+y-size)/2:.2f} {size:.2f} {size:.2f}'
        svg=svg.replace('viewBox="0 0 100 100"',f'viewBox="{view}"')
    (out/(slug+".svg")).write_text(svg)
    cairosvg.svg2png(bytestring=svg.encode(),write_to=str(out/(slug+".png")),output_width=160,output_height=160)

wood=grad("wood",["#efd8a2","#c18e52","#966039","#593b2e"])
hide=grad("hide",["#be8a5b","#966544","#613e31","#433630"])
iron=["#f0e9cf","#c0ced0","#8199a1","#485e6a"]
diamond=["#d0fff1","#73e8d0","#26a0a5","#115e74"]
brass=grad("brass",["#ffe2a5","#d6a254","#9c6c3f"])

def handle():
    # A single ash haft passes through the tool socket.
    art=outline("M45 17Q49 13 54 16L54 50Q53 60 55 84L56 94Q54 99 47 98Q44 97 44 93L46 66Z","url(#wood)")
    art+=line("M48 30L49 55M50 61Q49 69 50 76","#e4b778",1.7)
    art+=outline("M45 76L54 74L55 91L45 94Z","url(#hide)")
    art+=line("M46 80L53 78M46 85L54 83M46 90L54 88","#ce9b65",1.45)
    return art

def pin(x,y):
    return f'<circle cx="{x}" cy="{y}" r="2.9" fill="#574532"/><circle cx="{x-.35}" cy="{y-.5}" r="1.8" fill="#f5c27d"/>'

def tool(kind,tier,tones):
    metal="url(#metal)"
    defs=wood+hide+brass+grad("metal",tones)
    bright,light,mid,dark=tones
    if kind=="pickaxe":
        art=handle()
        art+=outline("M9 40Q17 23 34 16Q43 12 50 13Q63 12 75 21Q83 26 90 39Q74 28 61 25L55 26L54 33L45 33L43 25Q26 25 9 40Z",metal)
        art+=path("M12 37Q25 20 43 17L57 17Q73 18 86 34Q71 24 57 23L42 22Q26 24 12 37Z",light)
        art+=line("M19 30Q33 18 44 17M58 17Q68 18 75 23",bright,1.8)
        art+=outline("M45 12L54 12L56 23L54 32L45 32L43 23Z",dark)+pin(49.5,21)
        angle=35
    elif kind=="axe":
        art=handle()
        art+=outline("M35 12L51 8Q60 13 67 11Q75 10 80 6Q90 22 84 40Q80 49 72 54Q72 40 65 34Q60 29 52 30L38 31Z",metal)
        art+=path("M65 17Q75 16 79 12Q85 25 80 38L73 47Q73 36 65 30Z",light)
        art+=path("M79 12Q86 26 80 39L73 47Q80 32 76 19Z",bright)
        art+=outline("M36 12L48 9L52 13L52 30L38 31L35 26Z",mid)+pin(44,20)
        art+=line("M55 15Q59 19 65 17",bright,1.8)
        angle=30
    elif kind=="sword":
        art=outline("M45 71L54 70L55 92Q54 96 48 97L44 93Z","url(#hide)")
        art+=line("M46 79L53 76M46 85L54 82M46 91L54 88","#d7a975",1.8)
        art+=outline("M41 94L48 90L57 92L56 97L48 99L42 98Z","url(#brass)")
        art+=outline("M43 65L42 25L50 2L58 24L56 64L51 72Z",metal)
        art+=path("M50 6L50 65L44 60L44 25Z",light)
        art+=line("M50 8L45 25L45 54",bright,1.8)
        art+=path("M51 16L53 55L51 60Z",dark)
        art+=outline("M31 66L40 64L47 60L53 60L59 64L69 65L72 71L61 70L51 68L41 71L29 72Z","url(#brass)")+pin(50,65)
        angle=38
    else:
        art=handle()
        art+=outline("M43 37Q32 33 29 24L28 10Q36 5 49 3Q63 6 71 11L68 25Q64 35 55 38L53 48L46 48Z",metal)
        art+=path("M31 12Q39 7 49 6L49 31Q39 27 34 23Z",light)
        art+=path("M33 24Q40 31 45 31L49 15L52 32L62 27Q60 34 54 36L52 44L47 44L45 35Z",mid)
        art+=line("M32 12Q39 8 48 7M51 7L64 11",bright,2)
        art+=outline("M45 39L54 39L54 46L45 47Z",dark)+pin(49.5,43)
        art+=outline("M40 89L58 87L60 93L55 96L42 98L38 95Z","url(#wood)")
        angle=34
    # The longest axis follows the familiar hotbar diagonal.
    write(f"{tier}-{kind}",f'<g transform="rotate({angle} 50 50)">{art}</g>',defs)

for tier,tones in [("iron",iron),("diamond",diamond)]:
    for kind in ["pickaxe","axe","sword","shovel"]:
        tool(kind,tier,tones)

# A brow ridge, nasal guard and dark interior establish the helmet's open face.
helmet=outline("M14 48Q15 21 38 13Q49 8 63 13Q82 19 87 42L89 54L84 77L72 88L65 77L65 57L39 59L37 82L26 91L15 77Z","url(#metal)")
helmet+=path("M22 42Q25 21 45 17Q38 28 36 43Z","#d1d8d0")
helmet+=path("M48 15Q61 12 73 24L84 44L59 41Z","#90a6a9")
helmet+=outline("M25 53Q50 42 79 48L72 57L66 73L63 59L39 64L35 77L28 78Z","#233638")
helmet+=outline("M13 44Q41 32 75 38L87 44L88 51Q68 45 57 48L53 70L46 73L44 50L15 57Z","url(#metal)")
helmet+=line("M18 46Q41 36 64 39","#edf0df",2.5)
helmet+=line("M20 60L22 74L28 81M77 56L73 72","#b6c5bf",2)
helmet+=pin(21,50)+pin(77,45)
write("helmet",helmet,grad("metal",iron))

def boot(dx,dy,shade):
    art=outline("M10 20L39 15L42 29L38 51L41 61Q55 59 60 68Q65 78 55 82L15 86Q8 85 8 79L13 63L14 40Z",shade)
    art+=outline("M9 20L37 14L42 20L41 28L11 34Z","#966541")
    art+=path("M12 21L36 17L38 20L13 25Z","#47342d")
    art+=outline("M9 74Q17 77 32 73L55 70L60 73L59 79Q43 87 15 89L7 85Z","#443b32")
    art+=line("M15 79Q35 80 55 73","#c39762",1.8)
    art+=path("M16 38L25 35L21 56L14 65Z","#b38357")
    art+=outline("M16 55L36 48L38 54L16 63Z","#614731")
    art+=path("M27 51L34 49L35 54L28 56Z","#cc9c59")
    art+=line("M37 64Q48 61 54 67","#cd9663",2)
    return f'<g transform="translate({dx} {dy})">{art}</g>'

write("boots",boot(23,-10,"#805b43")+boot(5,4,"url(#hide)"),hide)
plan=outline("M18 19L69 9L84 67L82 76L28 90L17 35Z","url(#paper)")
plan+=path("M23 26L67 17L78 67L33 78Z","#416d96")
plan+=line("M32 35L60 29L66 50L58 52L60 61L40 66ZM39 43L49 41L52 52L62 50M42 56L52 54","#c0e3df",2.4)
plan+=line("M30 30L66 22M37 72L70 64","#88b6c6",1.5)
plan+=outline("M13 16L68 6Q74 5 76 12Q77 18 71 20L20 31Q12 31 10 25Q8 20 13 16Z","url(#roll)")
plan+=outline("M26 81L80 67Q86 65 89 73Q91 80 84 83L32 96Q24 96 22 90Q21 84 26 81Z","url(#roll)")
plan+=line("M18 19L65 9M31 83L79 71","#9bbcc8",2)
plan+=path("M27 85Q34 84 33 90Q32 93 29 92Q26 92 27 88L29 88","#344e69")
write("plan",plan,grad("paper",["#799db1","#396890","#274f77"])+grad("roll",["#bad0cd","#638ba1","#385b7c"]))

heart=outline("M50 89C42 82 10 61 8 39C6 21 18 12 31 13Q44 13 50 25Q58 10 74 13C90 15 96 30 90 45C83 63 64 81 50 89Z","url(#heart)")
heart+=path("M13 36Q12 19 27 18Q37 17 42 25Q28 20 19 36Q15 43 13 36Z","#ffc5a4")
heart+=path("M52 78Q75 59 85 39Q81 63 52 84Z","#943b40")
write("heart",heart,grad("heart",["#ff9e85","#e85f55","#b03e47"]))
hunger=outline("M51 50L71 64Q76 60 81 65L83 70Q92 68 94 77Q95 84 88 86Q85 94 78 91Q71 88 73 80L53 65Z","url(#bone)")
hunger+=outline("M13 21Q30 6 48 15Q62 21 65 36Q67 46 61 57L54 66Q44 74 30 69Q12 66 8 51Q3 34 13 21Z","url(#roast)")
hunger+=path("M14 36Q15 21 31 18Q41 17 45 23Q29 22 21 35Q15 42 14 36Z","#ffca7c")
hunger+=line("M43 51Q52 50 56 43M51 57L56 53","#a55431",2.5)
write("hunger",hunger,grad("bone",["#fff2ce","#c5ab82"])+grad("roast",["#efa75a","#d0853c","#a25933"]))
leaf=outline("M12 80Q5 41 32 25Q49 16 86 11Q89 42 69 65Q49 88 23 80L15 91L9 88Z","url(#leaf)")
leaf+=path("M19 74Q27 40 71 22Q41 45 21 76Z","#cae99a")
leaf+=line("M18 83Q37 54 70 31M38 58L39 43M49 47L63 46","#467351",2.7)
write("leaf",leaf,grad("leaf",["#afd278","#72a25c","#3c7150"]))

# Each depleted vessel retains the silhouette and a light outer edge against dark worlds.
from xml.etree import ElementTree as ET

def vital_states(slug, full, definitions, values):
    root=ET.fromstring(f'<g>{full}</g>')
    body=""
    for element,fill in zip(root,values):
        element.set("fill",fill)
        if element.get("stroke"):
            element.set("stroke","#8a9b94")
        body+=ET.tostring(element,encoding="unicode")
    write(slug+"-empty",body)
    clip='<clipPath id="half"><rect width="50" height="100"/></clipPath>'
    write(slug+"-half",body+'<g clip-path="url(#half)">'+full+'</g>',definitions+clip)

vital_states("heart",heart,grad("heart",["#ff9e85","#e85f55","#b03e47"]),["#3b4b4e","#607171","#344346"])
vital_states("hunger",hunger,grad("bone",["#fff2ce","#c5ab82"])+grad("roast",["#efa75a","#d0853c","#a25933"]),["#818981","#3b4b4e","#607171","none"])
