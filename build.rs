fn main() {
    println!("cargo:rerun-if-changed=assets/tinyhand.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/tinyhand.ico")
        .set("ProductName", "TinyHand for Windows")
        .set("FileDescription", "TinyHand presentation pointer")
        .compile()
        .expect("compile Windows icon resource");
}
