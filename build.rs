fn main() {
    println!("cargo:rerun-if-changed=assets");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon_with_id("assets/lys.ico", "1").set_icon_with_id("assets/lys-dark.ico", "2");
    // Windows shows FileDescription. The released file is Lys.exe.
    resource
        .set("ProductName", "Lys")
        .set("FileDescription", "Lys")
        .set("InternalName", "Lys")
        .set("OriginalFilename", "Lys.exe");
    // Version 6 of the common controls, needed for the placeholder of the address field.
    resource.set_manifest(
        r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>"#,
    );
    resource.compile().expect("failed to embed the Windows resources");
}
