"""Keeps only the icons named in src/icons.rs and ui/icons.slint. Run from the repository: python3 assets/fonts/subset-icons.py (needs fonttools)"""
import glob
import os
import re
from fontTools import subset

crate = glob.glob(os.path.expanduser("~/.cargo/registry/src/*/egui-phosphor-0.11*"))[0]
named = open("src/icons.rs").read() + open("ui/icons.slint").read()
wanted = sorted({int(code, 16) for code in re.findall(r'"\\u\{(\w+)\}"', named)})
for source, target in [("Phosphor.ttf", "phosphor-used.ttf"), ("Phosphor-Fill.ttf", "phosphor-fill-used.ttf")]:
    options = subset.Options(layout_features=[], notdef_outline=True, recalc_timestamp=False)
    font = subset.load_font(f"{crate}/res/{source}", options)
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=wanted)
    subsetter.subset(font)
    subset.save_font(font, f"assets/fonts/{target}", options)
