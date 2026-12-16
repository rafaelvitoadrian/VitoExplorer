fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        // Let the portable program explain a missing Windows feature before
        // the first MSMQ call imports mqrt.dll.
        println!("cargo:rustc-link-arg-bin=vito-explorer=/DELAYLOAD:mqrt.dll");
        println!("cargo:rustc-link-arg-bin=vito-explorer=delayimp.lib");
    }
}
