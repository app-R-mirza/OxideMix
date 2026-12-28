use oxidemix_core::generate_switcher_json_schema;

fn main() {
    let schema = generate_switcher_json_schema();
    match serde_json::to_string_pretty(&schema) {
        Ok(json) => println!("{json}"),
        Err(err) => {
            eprintln!("failed to serialize generated schema: {err}");
            std::process::exit(1);
        }
    }
}
