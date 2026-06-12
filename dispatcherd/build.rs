fn main() {
    println!("cargo:rerun-if-changed=migrations");
    println!("cargo:rerun-if-changed=src/ui/templates/");
    println!("cargo:rerun-if-changed=src/ui/static/");
    println!("cargo:rerun-if-changed=src/ui/css/");

    let output = std::process::Command::new("tailwindcss")
        .args([
            "--input",
            "src/ui/css/style.css",
            "--output",
            "src/ui/static/style-min.css",
            "--minify",
        ])
        .output()
        .expect("Failed to run tailwindcss — is it installed and in PATH?");

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        panic!("Tailwind build failed:\n{stdout}\n{stderr}");
    }
}
