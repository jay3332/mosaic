fn main() {
    tauri::Builder::default().run(tauri::generate_context!()).expect("the window can't be opened");
}
