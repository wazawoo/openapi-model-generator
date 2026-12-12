use clap::Parser;
use indexmap::IndexMap;
use openapi_model_generator::generator::Generator;
use openapi_model_generator::{Error, Result, cli::Args, parser};
use openapiv3::OpenAPI;
use std::fs;
use std::io;
use std::path::PathBuf;

fn ensure_file_exists(path: &PathBuf, arg_name: &str) -> Result<()> {
    if !path.exists() {
        return Err(Error::from(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{arg_name} path {path:?} does not exist"),
        )));
    }

    if !path.is_file() {
        return Err(Error::from(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{arg_name} path {path:?} is not a file"),
        )));
    }

    Ok(())
}

pub fn validate_input_file(path: &PathBuf) -> Result<()> {
    println!("Checking input file: {path:?}");
    ensure_file_exists(path, "Input")?;

    fs::File::open(path).map(|_| {
        println!("Input file is valid and readable.");
    })?;

    Ok(())
}

pub fn create_output_dir(path: &PathBuf) -> Result<()> {
    println!("Checking output directory: {path:?}");

    if path.exists() {
        if path.is_dir() {
            println!("Output directory already exists.");
            Ok(())
        } else {
            Err(Error::from(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("Path {path:?} exists but is not a directory"),
            )))
        }
    } else {
        println!("Creating directory: {path:?}");
        fs::create_dir_all(path)?;
        println!("Directory created.");
        Ok(())
    }
}

pub fn get_list_from_1col_csv(csv_path: Option<&PathBuf>, arg_name: &str) -> Result<Vec<String>> {
    let Some(csv_path) = csv_path else {
        return Ok(vec![]);
    };
    ensure_file_exists(csv_path, arg_name)?;

    let mut list: Vec<String> = vec![];
    let expected_column_count = 1;

    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(false)
        .from_path(csv_path)?;
    for (i, result) in rdr.records().enumerate() {
        match result {
            Ok(record) => {
                println!("{:?}", record);
                let row_size = record.len();
                if row_size != expected_column_count {
                    return Err(Error::CsvOther(format!(
                        "Row {i} had {row_size} columns (expected {expected_column_count})"
                    )));
                }

                if let Some(model) = record.get(0) {
                    list.push(model.into());
                }
            }
            Err(e) => return Err(Error::Csv(e)),
        }
    }
    Ok(list)
}

pub fn get_map_from_2col_csv(csv_path: Option<&PathBuf>, arg_name: &str) -> Result<IndexMap<String, String>> {
    let Some(csv_path) = csv_path else {
        return Ok(IndexMap::new());
    };
    ensure_file_exists(csv_path, arg_name)?;

    let mut map: IndexMap<String, String> = IndexMap::new();
    let expected_column_count = 2;

    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(false)
        .from_path(csv_path)?;
    for (i, result) in rdr.records().enumerate() {
        match result {
            Ok(record) => {
                println!("{:?}", record);
                let row_size = record.len();
                if row_size != expected_column_count {
                    return Err(Error::CsvOther(format!(
                        "Row {i} had {row_size} columns (expected {expected_column_count})"
                    )));
                }

                if let Some(model) = record.get(0)
                    && let Some(replacement) = record.get(1)
                {
                    map.insert(model.into(), replacement.into());
                }
            }
            Err(e) => return Err(Error::Csv(e)),
        }
    }
    Ok(map)
}

fn main() -> Result<()> {
    let args = Args::parse();

    if let Err(e) = validate_input_file(&args.input) {
        eprintln!("Failed to validate input file: {e}");
        std::process::exit(1);
    }

    if let Err(e) = create_output_dir(&args.output) {
        eprintln!("Failed to create output directory: {e}");
        std::process::exit(1);
    }

    let models_to_skip = get_list_from_1col_csv(args.skip_models_csv.as_ref(), "skip-models-csv")?;
    let type_name_replacements = get_map_from_2col_csv(args.replace_models_csv.as_ref(), "replace-models-csv")?;
    let tests_header = get_list_from_1col_csv(args.tests_header.as_ref(), "tests-header")?;
    let test_params = get_map_from_2col_csv(args.test_parameters.as_ref(), "test-parameters")?;
    let routes_header = get_list_from_1col_csv(args.routes_header.as_ref(), "routes-header")?;
    let client_name = args.client_name;
    let request_protocol = args.request_protocol;

    let content = fs::read_to_string(&args.input)?;

    let openapi: OpenAPI = if args.input.extension().is_some_and(|ext| ext == "yaml") {
        serde_yaml::from_str(&content)?
    } else {
        serde_json::from_str(&content)?
    };

    let (models, requests, responses, routes) = parser::parse_openapi(&openapi)?;

    let generator = Generator {
        models,
        requests,
        responses,
        routes,
        generate_request_models: args.generate_request_models,
        generate_response_models: args.generate_response_models,
        models_to_skip,
        type_name_replacements,
        tests_header,
        test_params,
        routes_header,
        client_name,
        request_protocol,
    };

    let rust_code = generator.generate_models()?;
    let output_models_path = args.output.join("models.rs");
    fs::write(&output_models_path, rust_code.trim())?;

    let rust_routes = generator.generate_routes()?;
    let output_routes_path = args.output.join("routes.rs");
    fs::write(&output_routes_path, rust_routes.trim())?;

    let rust_lib = generator.generate_lib()?;
    let output_lib_path = args.output.join("mod.rs");
    fs::write(&output_lib_path, rust_lib.trim())?;

    let tests = generator.generate_tests()?;
    let output_lib_path = args.output.join("tests.rs");
    fs::write(&output_lib_path, tests.trim())?;

    let readme = generator.generate_readme()?;
    let output_lib_path = args.output.join("README.md");
    fs::write(&output_lib_path, readme.trim())?;

    println!("Models generated successfully to {output_models_path:?}");

    Ok(())
}
