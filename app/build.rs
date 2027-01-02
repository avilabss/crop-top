//! Hands the lines of identity.xcconfig to the code as environment variables.

fn main() {
    println!("cargo:rerun-if-env-changed=REPORTS_SERVER");
    let file = "../identity.xcconfig";
    println!("cargo:rerun-if-changed={file}");
    let text = std::fs::read_to_string(file).expect("identity.xcconfig lies in the folder above");
    for line in text.lines().filter(|line| !line.starts_with("//")) {
        if let Some((key, value)) = line.split_once(" = ") {
            println!("cargo:rustc-env={key}={}", value.trim());
        }
    }
}
