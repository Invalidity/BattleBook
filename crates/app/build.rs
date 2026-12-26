fn main() {
    println!("cargo::rerun-if-changed=../../assets/icon.ico");

    // Puts the icon and version details into battlebook.exe. Needs the MSVC
    // resource compiler, which comes with the Visual Studio Build Tools.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon.ico");
        res.set("ProductName", "BattleBook");
        res.set("FileDescription", "BattleBook, an unofficial AQW companion");
        res.compile().expect("embed the icon in battlebook.exe");
    }
}
