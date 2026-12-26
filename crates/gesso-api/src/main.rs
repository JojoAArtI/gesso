use gesso_api::codegen;

fn main() -> std::io::Result<()> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    std::fs::create_dir_all(format!("{root}/packages/sdk"))?;
    for (path, text) in codegen::files() {
        std::fs::write(format!("{root}/{path}"), text)?;
        println!("Wrote {path}");
    }
    Ok(())
}
