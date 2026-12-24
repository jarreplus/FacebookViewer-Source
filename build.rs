use std::{env, fmt::Write, fs, path::PathBuf};
// Compile the four columns together. A missing translation or argument fails the build.
fn main() {
    println!("cargo:rerun-if-changed=locales/messages.tsv");
    let catalog = fs::read_to_string("locales/messages.tsv").unwrap();
    let mut lines = catalog.lines();
    assert_eq!(lines.next(), Some("key\tko\ten\tzh-Hans\tja"));
    let mut code = String::new();
    for line in lines {
        let fields: Vec<_> = line.split('\t').collect();
        let key = fields[0];
        assert_eq!(fields.len(), 5, "{key}");
        assert!(fields.iter().all(|v| !v.trim().is_empty()), "{key}");
        let n = fields[1].matches('@').count();
        let mut values = vec![];
        for s in &fields[1..] {
            let mut s = s.replace("\\r", "\r").replace("\\n", "\n");
            for i in 0..n {
                let token = format!("@{i}");
                assert!(s.contains(&token), "{key}: missing {token}");
                s = s.replace(&token, &format!("{{v{i}}}"));
            }
            assert!(!s.contains('@'), "{key}");
            values.push(format!("{s:?}"));
        }
        if n == 0 {
            writeln!(
                code,
                "pub fn {key}()->&'static str{{[{}][index()]}}",
                values.join(",")
            )
            .unwrap();
        } else {
            let args = (0..n)
                .map(|i| format!("v{i}: &impl std::fmt::Display"))
                .collect::<Vec<_>>()
                .join(",");
            writeln!(code, "pub fn {key}({args})->String{{match index(){{").unwrap();
            for (i, s) in values.iter().enumerate() {
                writeln!(code, "{i}=>format!({s}),").unwrap();
            }
            code.push_str("_=>unreachable!(),}}\n");
        }
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("messages.rs"),
        code,
    )
    .unwrap();
}
