fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=../../proto");
    tonic_prost_build::configure()
        .generate_default_stubs(true)
        .compile_protos(&["../../proto/evd/v1/evd.proto"], &["../../proto"])?;
    Ok(())
}
