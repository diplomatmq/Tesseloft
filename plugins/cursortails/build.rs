fn main() {
    let mut out = String::from("pub const CURSORS:[[&[u8];11];5]=[");
    for i in 0..5 {
        out.push('[');
        for name in [
            "arrow",
            "hand",
            "text",
            "wait",
            "horizontal",
            "vertical",
            "diagonal1",
            "diagonal2",
            "move",
            "no",
            "busy",
        ] {
            out.push_str(&format!("include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/assets/cursors/{i}/{name}.cur\")),"));
        }
        out.push_str("],");
    }
    out.push_str("];");
    std::fs::write(
        std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("assets.rs"),
        out,
    )
    .unwrap();
}
