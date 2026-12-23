fn main() {
    println!("cargo::rustc-check-cfg=cfg(binary)");
    let encodings = [
        "BIG_ENDIAN",
        "LITTLE_ENDIAN",
        "NETWORK_LITTLE_ENDIAN",
        "NETWORK_BIG_ENDIAN",
    ];
    if encodings
        .iter()
        .any(|name| std::env::var_os(format!("CARGO_FEATURE_{name}")).is_some())
    {
        println!("cargo::rustc-cfg=binary");
    }
}
