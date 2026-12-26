import re,sys
path=sys.argv[1]
src=open(path).read()
m=re.search(r"\n(    for \(id, values\) in \[\n.*?)\n    let \(config, series\) = scene\(&name\);", src, re.S)
block=m.group(1)
def fix(line):
    mm=re.match(r"(\s*)if (.*name == .*) \{$", line)
    if mm:
        cond=mm.group(2).replace("name == ","*n == ")
        return f"{mm.group(1)}if names.iter().any(|n| {cond}) {{"
    return line
block="\n".join(fix(l) for l in block.split("\n"))
page=open('/tmp/sc/scripts/page_test.rs').read().replace("    SETUP_COLUMNS\n", block+"\n")
open(path,'a').write(page)
