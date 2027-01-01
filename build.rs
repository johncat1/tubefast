fn main() {
    let drawing = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/main.slint", drawing).expect("the interface should compile");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=TUBEFAST_BETA_NUMBER");
    println!("cargo:rerun-if-env-changed=TUBEFAST_MOONLIGHT_NUMBER");
    let release = std::env::var("CARGO_PKG_VERSION").expect("cargo sets the package version");
    let number = |name: &str| std::env::var(name).unwrap_or_default().trim().to_owned();
    let version = match (
        number("TUBEFAST_MOONLIGHT_NUMBER").as_str(),
        number("TUBEFAST_BETA_NUMBER").as_str(),
    ) {
        ("", "") => release,
        ("", beta) => format!("{release}-beta.{beta}"),
        (moonlight, _) => format!("{release}-moonlight.{moonlight}"),
    };
    println!("cargo:rustc-env=TUBEFAST_VERSION={version}");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "Nightboat")
        .set("FileDescription", "Nightboat")
        .set("InternalName", "Nightboat")
        .set("OriginalFilename", "Nightboat.exe")
        .compile()
        .expect("the application icon should embed");
}
