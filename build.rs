fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=TUBEFAST_BETA_NUMBER");
    println!("cargo:rerun-if-env-changed=TUBEFAST_MIDNIGHT_NUMBER");
    let release = std::env::var("CARGO_PKG_VERSION").expect("cargo sets the package version");
    let number = |name: &str| std::env::var(name).unwrap_or_default().trim().to_owned();
    let version = match (number("TUBEFAST_MIDNIGHT_NUMBER").as_str(), number("TUBEFAST_BETA_NUMBER").as_str()) {
        ("", "") => release,
        ("", beta) => format!("{release}-beta.{beta}"),
        (midnight, _) => format!("{release}-midnight.{midnight}"),
    };
    println!("cargo:rustc-env=TUBEFAST_VERSION={version}");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .compile()
        .expect("the application icon should embed");
}
