fn main() {
    println!("cargo:rerun-if-changed=src/audio.m");
    println!("cargo:rerun-if-changed=src/account.m");
    cc::Build::new()
        .file("src/audio.m")
        .file("src/account.m")
        .flag("-fobjc-arc")
        .flag("-fblocks")
        .compile("mac_audio");
    for framework in [
        "AppKit",
        "AVFoundation",
        "CoreMedia",
        "AVFAudio",
        "Security",
        "AuthenticationServices",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
