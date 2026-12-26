import re,sys
p=sys.argv[1]; s=open(p).read()
def stub(name, body):
    global s
    m=re.search(r"\nfn "+name+r"\(.*?\) (-> [^{]*)?\{\n", s)
    assert m, name
    start=m.end()
    # find matching closing brace at column 0
    end=s.index("\n}\n", start)
    s=s[:start]+"    "+body+"\n"+s[end+1:]
for n in ["tree_columns","tree_scene","ribbon_scene","genomic_scene","upload_cells","cells"]:
    stub(n,"unimplemented!()")
for n in ["genomic_columns","ribbon_columns","tile_columns"]:
    stub(n,"Vec::new()")
open(p,'w').write(s)
