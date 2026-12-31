"""Keeps only the icons named in src/icons.rs. Run from the repository: python3 assets/fonts/subset-icons.py (needs fonttools)"""
import glob
import os
import re
from fontTools import subset

crate = glob.glob(os.path.expanduser("~/.cargo/registry/src/*/egui-phosphor-0.11*"))[0]
listed = open("src/icons.rs").read().split("icons! {", 1)[1].split("}", 1)[0].split()
codes = dict(re.findall(r'pub const (\w+): &str = "\\u\{(\w+)\}"', open(f"{crate}/src/variants/regular.rs").read()))
wanted = [int(codes[name], 16) for name in listed]
for source, target in [("Phosphor.ttf", "phosphor-used.ttf"), ("Phosphor-Fill.ttf", "phosphor-fill-used.ttf")]:
    options = subset.Options(layout_features=[], notdef_outline=True, recalc_timestamp=False)
    font = subset.load_font(f"{crate}/res/{source}", options)
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=wanted)
    subsetter.subset(font)
    subset.save_font(font, f"assets/fonts/{target}", options)
