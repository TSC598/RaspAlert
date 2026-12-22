// 実行ファイルにアイコンを埋め込む
fn main() {
    println!("cargo:rerun-if-changed=assets/raspalert.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/raspalert.ico");
        r.compile().expect("アイコンの埋め込みに失敗");
    }
}
