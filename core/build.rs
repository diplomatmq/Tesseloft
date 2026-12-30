fn main() {
    println!("cargo:rerun-if-changed=../packaging/modules-public.hex");
    println!("cargo:rerun-if-changed=../packaging/glow-public.hex");
    println!("cargo:rerun-if-changed=tesseloft.ico");
    println!("cargo:rerun-if-changed=../packaging/test-public.hex");
    println!("cargo:rerun-if-env-changed=VEYRA_PUBLIC_KEY");
    println!("cargo:rerun-if-env-changed=VEYRA_CATALOG_URL");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("tesseloft.ico")
        .set("ProductName", "Tesseloft")
        .set("FileDescription", "Tesseloft")
        .set("OriginalFilename", "Tesseloft.exe");
    r.compile().unwrap();
}
