//! `aquifer schema`: print, export and validate the manifest JSON Schema.

use anyhow::{Context as _, bail};

use super::args::{SchemaArgs, SchemaCommand};
use super::manage;

pub fn run(args: SchemaArgs) -> anyhow::Result<()> {
    match args.command {
        SchemaCommand::Show => {
            println!(
                "{}",
                serde_json::to_string_pretty(&crate::schema::manifest_schema())?
            );
        }
        SchemaCommand::Export { out } => {
            std::fs::create_dir_all(&out).with_context(|| format!("create {}", out.display()))?;
            let path = out.join("manifest.schema.json");
            let mut text = serde_json::to_string_pretty(&crate::schema::manifest_schema())?;
            text.push('\n');
            std::fs::write(&path, text).with_context(|| format!("write {}", path.display()))?;
            println!("wrote {}", path.display());
        }
        SchemaCommand::Validate(args) => {
            let values = manage::read_manifest_values(&args.path)?;
            let mut failures = 0;
            for (file, value) in values {
                match crate::schema::validate_value(&value) {
                    Ok(()) => println!("ok      {file}"),
                    Err(errors) => {
                        failures += 1;
                        eprintln!("invalid {file}:");
                        for error in errors {
                            eprintln!("  - {error}");
                        }
                    }
                }
            }
            if failures > 0 {
                bail!("{failures} invalid manifest(s)");
            }
        }
    }
    Ok(())
}
