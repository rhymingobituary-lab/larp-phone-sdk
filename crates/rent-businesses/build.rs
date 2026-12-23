use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const SOURCE: &str = "LARP_RENT_CATALOG_SOURCE";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-env-changed={SOURCE}");
    let mut output = String::from("&[\n");
    if let Some(path) = env::var_os(SOURCE) {
        let path = PathBuf::from(path);
        println!("cargo:rerun-if-changed={}", path.display());
        import(&path, &mut output)?;
    } else {
        println!(
            "cargo:warning=No business listings embedded. Set {SOURCE} to a local Rent Mod script."
        );
    }
    output.push_str("]\n");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    fs::write(out_dir.join("rent_catalog.rs"), output)?;
    Ok(())
}

fn import(path: &Path, output: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    let source = fs::read_to_string(path)?;
    let mut lines = source.lines().enumerate();
    if !lines.any(|(_, line)| line.trim() == "local SHOPS = {") {
        return Err("Rent Mod script is missing its SHOPS table".into());
    }

    let mut count = 0;
    for (line_number, line) in lines {
        let line = line.trim();
        if line == "}" {
            return if count > 0 {
                Ok(())
            } else {
                Err("Rent Mod SHOPS table is empty".into())
            };
        }
        if line.is_empty() || line.starts_with("--") {
            continue;
        }
        append_listing(line, output)
            .ok_or_else(|| format!("Unsupported Rent Mod SHOPS row at line {}", line_number + 1))?;
        count += 1;
    }
    Err("Rent Mod SHOPS table has no closing brace".into())
}

fn quoted_field(input: &str) -> Option<(&str, &str)> {
    let (value, rest) = input.trim_start().strip_prefix('"')?.split_once('"')?;
    if value.is_empty() || value.contains('\\') {
        return None;
    }
    Some((value, rest.trim_start().strip_prefix(',')?))
}

fn append_listing(line: &str, output: &mut String) -> Option<()> {
    // Read the v1.0 table's literals as data. No Lua interpreter is involved.
    let body = line
        .strip_prefix('{')?
        .trim_end_matches(',')
        .strip_suffix('}')?;
    let (name, rest) = quoted_field(body)?;
    let (kind, rest) = quoted_field(rest)?;
    let (area, rest) = quoted_field(rest)?;
    let mut values = rest.split(',').map(str::trim);
    let x: f32 = values.next()?.parse().ok()?;
    let y: f32 = values.next()?.parse().ok()?;
    let z: f32 = values.next()?.parse().ok()?;
    let price: u32 = values.next()?.parse().ok()?;
    let daily_rent: u32 = values.next()?.parse().ok()?;
    if values.next().is_some()
        || ![x, y, z].into_iter().all(f32::is_finite)
        || price == 0
        || daily_rent == 0
    {
        return None;
    }
    writeln!(
        output,
        "    ({name:?}, {kind:?}, {area:?}, {x:?}, {y:?}, {z:?}, {price}, {daily_rent}),"
    )
    .ok()
}
