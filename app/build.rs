fn main() {
    println!("cargo:rerun-if-changed=ve.rc");
    println!("cargo:rerun-if-changed=ve.ico");
    println!("cargo:rerun-if-env-changed=VE_RC");
    if let Some(rc) = std::env::var_os("VE_RC") {
        let res = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("ve.res");
        let ok = std::process::Command::new(rc)
            .args(["/nologo", "/fo"])
            .arg(&res)
            .arg("ve.rc")
            .status()
            .expect("Windows resource compiler");
        assert!(ok.success());
        println!("cargo:rustc-link-arg-bin=vito-explorer={}", res.display());
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        // Let the portable program explain a missing Windows feature before
        // the first MSMQ call imports mqrt.dll.
        println!("cargo:rustc-link-arg-bin=vito-explorer=/DELAYLOAD:mqrt.dll");
        println!("cargo:rustc-link-arg-bin=vito-explorer=delayimp.lib");
    }
}
