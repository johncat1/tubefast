#[cfg(windows)]
pub fn offer() {
    use slint::fontique_012::fontique::{FallbackKey, Script, ScriptExt};
    const FAMILIES: [&str; 24] = [
        "Segoe UI",
        "Segoe UI Symbol",
        "Yu Gothic UI",
        "Yu Gothic",
        "Meiryo",
        "MS Gothic",
        "Microsoft YaHei UI",
        "Microsoft YaHei",
        "Malgun Gothic",
        "Microsoft JhengHei UI",
        "Microsoft JhengHei",
        "SimSun",
        "Nirmala UI",
        "Leelawadee UI",
        "Ebrima",
        "Gadugi",
        "Sylfaen",
        "Segoe UI Historic",
        "Myanmar Text",
        "Javanese Text",
        "Mongolian Baiti",
        "Microsoft Himalaya",
        "Cambria Math",
        "Segoe UI Emoji",
    ];
    const SHARED: [[u8; 4]; 4] = [*b"Zyyy", *b"Zinh", *b"Zzzz", *b"Latn"];
    let mut fonts = slint::fontique_012::shared_collection();
    let found: Vec<_> = FAMILIES.iter().filter_map(|name| fonts.family_id(name)).collect();
    let scripts = Script::all_samples().iter().map(|(script, _)| *script);
    for script in scripts.chain(SHARED.map(Script::from_bytes)) {
        fonts.set_fallbacks(FallbackKey::new(script, None), found.iter().copied());
    }
}

#[cfg(not(windows))]
pub fn offer() {}
