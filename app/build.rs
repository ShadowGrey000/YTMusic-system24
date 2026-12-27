fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    winresource::WindowsResource::new()
        .set_icon("icon.ico")
        .set("ProductName", "YT Music // system24")
        .set("FileDescription", "YT Music // system24")
        .compile()
        .expect("could not embed the icon");
}
